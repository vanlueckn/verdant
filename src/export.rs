//! Writes a plant as a binary glTF (`.glb`) file: one mesh with a primitive per part,
//! PBR materials, and the colour and normal textures embedded as PNGs.
//!
//! The wind weights go into the custom vertex attribute `_WIND` (or `COLOR_0` for
//! engines that only read standard attributes) and the limb matrix
//! ([`Limb`](crate::meshdata::Limb)) into `_LIMB_DIAGONAL` (xx, yy, zz) and `_LIMB_ACROSS`
//! (xy, xz, yz); the node's `extras` hold the plant's wind response and the full
//! [`PlantSpec`](crate::plant::PlantSpec) it was built from.
//!
//! A part that glows ([`Glow`](crate::plant::Glow)) gets standard glTF emission: its
//! colour as `emissiveFactor`, its strength as `KHR_materials_emissive_strength` and its
//! glow map, where the pattern has one, as `emissiveTexture`, so any viewer shows a
//! steady glow. Where the glow changes along the plant, the custom attribute `_GLOW`
//! (one float per vertex, 0 to 1) scales it; that and the pulse (in the node's `extras`)
//! need a shader of the engine's own.
//!
//! The look of a part ([`Look`]) goes out the same way. A gradient
//! along each leaf or petal is in its colour texture; one along the plant is the custom
//! attribute `_TINT` (one float per vertex) with its colour in the material's `extras`.
//! Iridescence is `KHR_materials_iridescence`, and a translucency other than a plain
//! leaf's is `KHR_materials_diffuse_transmission` (not ratified when this was written).
//!
//! A plant with crown shade ([`PlantLook::crown_shade`](crate::plant::PlantLook)) gets
//! the custom attribute `_SHADE`: one float per vertex, 0 to 1, the share of the sky's
//! light that reaches it past the crown, for an engine to multiply its ambient light by.
//!
//! Collision shapes ([`ExportOptions::collision`]) go out as `KHR_implicit_shapes`
//! capsules and spheres on nodes with `KHR_physics_rigid_bodies` colliders, all under
//! one node (`name_collision`) that is in the scene beside the plant.
//!
//! Levels of detail ([`Lod`]) are further meshes in the same file that share the
//! materials and textures of the full one, tied together with the `MSFT_lod` extension,
//! or a file each ([`ExportOptions::lod_files`]).
//!
//! An octahedral impostor ([`ExportOptions::impostor`], see
//! [`impostor`](crate::plant::impostor)) is one more level after the last: a quad facing
//! +z through the middle of the plant, with the material `octahedral_impostor`. Its
//! colour texture is the atlas of pictures, its `normalTexture` the normals in the
//! plant's own frame (not a tangent-space map) with the sky light past the crown in
//! alpha, its `occlusionTexture` — a slot renderers load as linear data — how far the
//! plant stands out of each picture's plane towards the camera
//! ([`impostor::encode_depth`]), and the material's `extras.verdant.octahedral_impostor`
//! says how the atlas is laid out. Only a renderer that turns the quad to the camera
//! and picks the pictures draws it right; any other shows the whole atlas on a square.

use std::{
    io,
    path::{Path, PathBuf},
};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use serde_json::{Value, json};

use crate::{
    meshdata::MeshData,
    plant::{
        CollisionOptions, Lod, Look, MaterialSpec, Plant, PlantSpec, Season, cards, generate,
        impostor::{self, Bounds, ImpostorOptions, Octahedral},
        voxels,
    },
    texture::{self, GlowPattern, Paint, TextureSpec},
};

#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Width and height of the textures, pixels.
    pub texture_size: u32,
    /// Store the wind weights as `COLOR_0` instead of `_WIND`.
    pub wind_as_color: bool,
    /// Number of levels of detail, the full plant included (1 to 6); 1 writes the full
    /// plant only.
    pub lods: usize,
    /// Write each lower level to a file of its own (`name_lod1.glb`, ...) instead of
    /// into the same file. Only [`write_glb`] looks at this.
    pub lod_files: bool,
    /// Draw the small branches of the last two levels as cards, see
    /// [`Lod::levels_with`].
    pub cards: bool,
    /// Draw the small branches of the last level as voxels, see [`Lod::levels_for`].
    pub voxels: bool,
    /// Also write the plant's parameters next to the model, as `name.json`. Only
    /// [`write_glb`] and [`write_seasons`] look at this.
    pub params_file: bool,
    /// Add collision shapes for a physics engine, see [`Plant::collision`]; `None`
    /// writes none. With [`ExportOptions::lod_files`], only the full plant's file has
    /// them.
    pub collision: Option<CollisionOptions>,
    /// Add an octahedral impostor as the last level; `None` adds none. With
    /// [`ExportOptions::lod_files`], it goes into the full plant's file.
    pub impostor: Option<ImpostorOptions>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            texture_size: 512,
            wind_as_color: false,
            lods: 4,
            lod_files: false,
            cards: false,
            voxels: false,
            params_file: false,
            collision: None,
            impostor: None,
        }
    }
}

const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

#[derive(Default)]
struct Document {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Document {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let mut view =
            json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len() });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.bin.extend_from_slice(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    fn floats<const N: usize>(&mut self, data: &[[f32; N]], bounds: bool) -> usize {
        let bytes: Vec<u8> = data
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.view(&bytes, Some(ARRAY_BUFFER));
        let kind = match N {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            _ => "VEC4",
        };
        let mut accessor = json!({ "bufferView": view, "componentType": FLOAT, "count": data.len(), "type": kind });
        if bounds {
            let mut lo = [f32::MAX; N];
            let mut hi = [f32::MIN; N];
            for v in data {
                for i in 0..N {
                    lo[i] = lo[i].min(v[i]);
                    hi[i] = hi[i].max(v[i]);
                }
            }
            accessor["min"] = json!(lo.as_slice());
            accessor["max"] = json!(hi.as_slice());
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn indices(&mut self, data: &[u32]) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(ELEMENT_ARRAY_BUFFER));
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_INT, "count": data.len(), "type": "SCALAR"
        }));
        self.accessors.len() - 1
    }
}

/// An sRGB colour value as the linear one glTF factors are given in.
fn linear(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn png(rgba: &[u8], size: u32) -> io::Result<Vec<u8>> {
    png_of(rgba, size, ExtendedColorType::Rgba8)
}

/// A square picture of `size` as PNG bytes, its pixels laid out as `colour` says.
fn png_of(pixels: &[u8], size: u32, colour: ExtendedColorType) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(pixels, size, size, colour)
        .map_err(io::Error::other)?;
    Ok(out)
}

/// PNG files written beside the glTF files of one export, which they share: the same
/// picture is written once.
struct PictureFiles {
    dir: PathBuf,
    stem: String,
    /// The pictures written so far and their file names.
    written: Vec<(Vec<u8>, String)>,
    paths: Vec<PathBuf>,
}

impl PictureFiles {
    /// The name of the file holding `png`, written if it is new.
    fn add(&mut self, png: &[u8]) -> io::Result<String> {
        if let Some((_, name)) = self.written.iter().find(|(bytes, _)| bytes == png) {
            return Ok(name.clone());
        }
        let name = format!("{}_{}.png", self.stem, self.written.len());
        let path = self.dir.join(&name);
        std::fs::write(&path, png)?;
        self.paths.push(path);
        self.written.push((png.to_vec(), name.clone()));
        Ok(name)
    }
}

/// A file name as a relative URI: everything but the characters RFC 3986 leaves
/// unreserved is percent-encoded, so `my grass.bin` is `my%20grass.bin`.
fn uri(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The glTF image of `png`: in the buffer of `doc`, or a file of `files`.
fn picture(
    doc: &mut Document,
    files: Option<&mut PictureFiles>,
    png: &[u8],
    name: String,
) -> io::Result<Value> {
    Ok(match files {
        Some(files) => json!({ "name": name, "uri": uri(&files.add(png)?) }),
        None => {
            let view = doc.view(png, None);
            json!({ "name": name, "mimeType": "image/png", "bufferView": view })
        }
    })
}

/// The plant as the bytes of a `.glb` file, with [`ExportOptions::lods`] levels of
/// detail in it. `plant` has to be the full plant.
pub fn glb(plant: &Plant, options: &ExportOptions) -> io::Result<Vec<u8>> {
    let levels: Vec<(Lod, Plant)> = Lod::levels_for(options.lods, options.cards, options.voxels)
        .into_iter()
        .map(|lod| (lod, plant.at_lod(&lod)))
        .collect();
    glb_levels(&levels, options)
}

/// Writes the vertices and triangles of `mesh` into `doc`: the attributes of its
/// primitive, and its indices.
fn geometry(doc: &mut Document, mesh: &MeshData, wind_attribute: &str) -> (Value, usize) {
    let position = doc.floats(&mesh.positions, true);
    let normal = doc.floats(&mesh.normals, false);
    let uv = doc.floats(&mesh.uvs, false);
    let wind = doc.floats(&mesh.wind, false);
    let limb_diagonal = doc.floats(&mesh.limb_diagonal(), false);
    let limb_across = doc.floats(&mesh.limb_across(), false);
    let indices = doc.indices(&mesh.indices);
    let mut attributes = json!({
        "POSITION": position,
        "NORMAL": normal,
        "TEXCOORD_0": uv,
        "_LIMB_DIAGONAL": limb_diagonal,
        "_LIMB_ACROSS": limb_across,
    });
    attributes[wind_attribute] = json!(wind);
    if !mesh.glow.is_empty() {
        let glow: Vec<[f32; 1]> = mesh.glow.iter().map(|&g| [g]).collect();
        attributes["_GLOW"] = json!(doc.floats(&glow, false));
    }
    if !mesh.tint.is_empty() {
        let tint: Vec<[f32; 1]> = mesh.tint.iter().map(|&t| [t]).collect();
        attributes["_TINT"] = json!(doc.floats(&tint, false));
    }
    if !mesh.shade.is_empty() {
        let shade: Vec<[f32; 1]> = mesh.shade.iter().map(|&t| [t]).collect();
        attributes["_SHADE"] = json!(doc.floats(&shade, false));
    }
    (attributes, indices)
}

/// The quad of an impostor framing `bounds`, written into `doc`.
fn quad_geometry(doc: &mut Document, bounds: Bounds) -> (Value, usize) {
    let (positions, normals, uvs, indices) = Octahedral::quad(bounds);
    let position = doc.floats(&positions, true);
    let normal = doc.floats(&normals, false);
    let uv = doc.floats(&uvs, false);
    let indices = doc.indices(&indices);
    (
        json!({ "POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv }),
        indices,
    )
}

/// One `.glb` holding `levels`, the most detailed first, and the impostor of the
/// first when [`ExportOptions::impostor`] asks for one and the first is the full plant.
pub fn glb_levels(levels: &[(Lod, Plant)], options: &ExportOptions) -> io::Result<Vec<u8>> {
    let mut doc = Document::default();
    let baked = options
        .impostor
        .zip(levels.first().filter(|(lod, _)| lod.is_full()))
        .map(|(o, (_, full))| impostor::bake(full, Bounds::framed(full, &o), o));
    let root = gltf(
        levels,
        options,
        &mut doc,
        None,
        None,
        baked.as_ref().map(|b| (b, None)),
    )?;
    let mut text = serde_json::to_vec(&root).map_err(io::Error::other)?;
    while text.len() % 4 != 0 {
        text.push(b' ');
    }
    let mut bin = doc.bin;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

/// The glTF document of `levels`, with what it needs written into `doc`: the
/// pictures, unless `files` takes them, and the geometry, unless `shared` gives the
/// primitive of each part of each level (attributes and indices) already in `doc`.
///
/// `impostor` adds the impostor as a last level, with its quad's primitive when it is
/// already in `doc`.
fn gltf(
    levels: &[(Lod, Plant)],
    options: &ExportOptions,
    doc: &mut Document,
    mut files: Option<&mut PictureFiles>,
    shared: Option<&[Vec<(Value, usize)>]>,
    impostor: Option<(&Octahedral, Option<(Value, usize)>)>,
) -> io::Result<Value> {
    let Some((_, plant)) = levels.first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "no level to export",
        ));
    };
    let mut images = Vec::new();
    let mut samplers = Vec::new();
    let mut textures = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    // Levels share the material of a part, and parts with the same texture share its
    // images: (spec, colour texture, normal texture). A recipe plant may have several
    // parts of one name with different materials (bark of two colours), and the cards
    // of two levels show different pictures: both are told apart by the whole material.
    let mut material_of: Vec<(&str, &MaterialSpec, usize)> = Vec::new();
    let mut rendered: Vec<(&TextureSpec, Paint, usize, usize)> = Vec::new();
    // Glow maps, shared the same way: (spec, pattern, texture).
    let mut glow_maps: Vec<(&TextureSpec, Paint, GlowPattern, usize)> = Vec::new();
    let mut glows = false;
    let (mut tinted, mut iridescent, mut translucent) = (false, false, false);
    let mut shaded = false;
    let wind_attribute = if options.wind_as_color {
        "COLOR_0"
    } else {
        "_WIND"
    };
    let name = format!("{}_{}", plant.spec.kind().slug(), plant.spec.seed);
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    let mut summary = Vec::new();
    let has_impostor = impostor.is_some();
    let level_count = levels.len() + usize::from(has_impostor);
    // Where each level ends on the screen, the impostor's last when there is one.
    let mut ends: Vec<f32> = levels.iter().map(|(lod, _)| lod.screen_height).collect();
    if has_impostor {
        ends = impostor::handovers(&ends);
    }

    for (index, (lod, level)) in levels.iter().enumerate() {
        let mut primitives = Vec::new();
        for (k, part) in level.parts.iter().enumerate() {
            let material = match material_of
                .iter()
                .find(|(n, m, _)| *n == part.name && **m == part.material)
            {
                Some(&(.., material)) => material,
                None => {
                    let spec = &part.material.texture;
                    let paint = part.material.paint();
                    let found = rendered.iter().find(|(s, p, ..)| *s == spec && *p == paint);
                    let (color, normal) = match found {
                        Some(&(.., color, normal)) => (color, normal),
                        None => {
                            let data = texture::render_with(spec, &paint, options.texture_size);
                            let wrap = if data.tiles { 10497 } else { 33071 };
                            samplers.push(json!({
                                "magFilter": 9729, "minFilter": 9987, "wrapS": wrap, "wrapT": wrap
                            }));
                            let sampler = samplers.len() - 1;
                            let mut add = |pixels: &[u8], suffix: &str| -> io::Result<usize> {
                                images.push(picture(
                                    doc,
                                    files.as_deref_mut(),
                                    &png(pixels, data.size)?,
                                    format!("{}_{}_{suffix}", part.name, spec.name()),
                                )?);
                                textures.push(
                                    json!({ "sampler": sampler, "source": images.len() - 1 }),
                                );
                                Ok(textures.len() - 1)
                            };
                            let color = add(&data.rgba, "color")?;
                            let normal = add(&data.normal, "normal")?;
                            rendered.push((spec, paint, color, normal));
                            (color, normal)
                        }
                    };
                    let mut material = json!({
                        "name": part.name,
                        "pbrMetallicRoughness": {
                            "baseColorTexture": { "index": color },
                            "metallicFactor": 0.0,
                            "roughnessFactor": part.material.roughness,
                        },
                        "normalTexture": { "index": normal },
                        "doubleSided": part.material.thin,
                    });
                    if spec.masked() {
                        material["alphaMode"] = json!("MASK");
                        material["alphaCutoff"] = json!(0.5);
                    }
                    let glow = &part.material.glow;
                    if glow.is_on() {
                        glows = true;
                        material["emissiveFactor"] = json!(glow.color.map(linear));
                        material["extensions"] = json!({
                            "KHR_materials_emissive_strength": {
                                "emissiveStrength": glow.strength.max(0.0),
                            }
                        });
                        let found = glow_maps.iter().find(|(s, p, pattern, _)| {
                            *s == spec && *p == paint && *pattern == glow.pattern
                        });
                        let map = match found {
                            Some(&(.., map)) => Some(map),
                            None => {
                                match texture::render_glow(
                                    spec,
                                    &paint,
                                    glow.pattern,
                                    options.texture_size,
                                ) {
                                    Some(pixels) => {
                                        let size =
                                            (pixels.len() as f64 / 4.0).sqrt().round() as u32;
                                        images.push(picture(
                                            doc,
                                            files.as_deref_mut(),
                                            &png(&pixels, size)?,
                                            format!("{}_{}_glow", part.name, spec.name()),
                                        )?);
                                        // The sampler of the colour texture: same wrapping.
                                        textures.push(json!({
                                            "sampler": textures[color]["sampler"],
                                            "source": images.len() - 1,
                                        }));
                                        glow_maps.push((
                                            spec,
                                            paint,
                                            glow.pattern,
                                            textures.len() - 1,
                                        ));
                                        Some(textures.len() - 1)
                                    }
                                    None => None,
                                }
                            }
                        };
                        if let Some(map) = map {
                            material["emissiveTexture"] = json!({ "index": map });
                        }
                    }
                    let look = &part.material.look;
                    if look.iridescence > 0.0 {
                        iridescent = true;
                        // One thickness everywhere: without a thickness texture a
                        // viewer takes the maximum.
                        material["extensions"]["KHR_materials_iridescence"] = json!({
                            "iridescenceFactor": look.iridescence.min(1.0),
                            "iridescenceIor": 1.3,
                            "iridescenceThicknessMinimum": look.film,
                            "iridescenceThicknessMaximum": look.film,
                        });
                    }
                    // Voxels are solid but stand in for leaves, and let light through
                    // as they do.
                    let leafy = part.material.thin
                        || matches!(part.material.texture, TextureSpec::Voxels(_));
                    if leafy && look.translucency != Look::LEAF_TRANSLUCENCY {
                        translucent = true;
                        material["extensions"]["KHR_materials_diffuse_transmission"] = json!({
                            "diffuseTransmissionFactor": part.material.translucency(),
                        });
                    }
                    if !part.mesh.tint.is_empty() {
                        tinted = true;
                        // What a shader needs to draw the gradient along the plant:
                        // base colour towards `color` by `amount` times the attribute.
                        material["extras"] = json!({ "verdant": { "tint": {
                            "attribute": "_TINT",
                            "color": look.gradient.color.map(linear),
                            "amount": look.gradient.amount.clamp(0.0, 1.0),
                        } } });
                    }
                    materials.push(material);
                    material_of.push((part.name, &part.material, materials.len() - 1));
                    materials.len() - 1
                }
            };

            if !part.mesh.shade.is_empty() {
                shaded = true;
            }
            let (attributes, indices) = match shared {
                Some(shared) => shared[index][k].clone(),
                None => geometry(doc, &part.mesh, wind_attribute),
            };
            primitives.push(json!({
                "attributes": attributes,
                "indices": indices,
                "material": material,
                "mode": 4,
            }));
        }
        // The names engines pair up into LOD groups on import.
        let level_name = if level_count > 1 {
            format!("{name}_LOD{index}")
        } else {
            name.clone()
        };
        meshes.push(json!({ "name": level_name, "primitives": primitives }));
        nodes.push(json!({ "name": level_name, "mesh": index }));
        let mut entry = json!({
            "node": index,
            "triangles": level.triangle_count(),
            "mesh": lod.mesh,
            "keep": lod.keep,
            "screen_height": ends[index],
            "simplify": lod.simplify,
        });
        // What was built: a level falls back to plain branches where cards or voxels
        // would draw nothing or cost more. Written only when there are any, so that a
        // file without them is what it was before they existed.
        if level.parts.iter().any(|p| p.name == cards::PART) {
            entry["cards"] = json!(lod.cards);
        }
        if level.parts.iter().any(|p| p.name == voxels::PART) {
            entry["voxels"] = json!(true);
        }
        summary.push(entry);
    }

    if let Some((bake, quad)) = impostor {
        let index = meshes.len();
        let size = bake.size();
        // Clamped: a picture at the atlas's edge must not take its colour from the far
        // side.
        samplers.push(json!({
            "magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071
        }));
        let sampler = samplers.len() - 1;
        let mut add = |pixels: &[u8], colour, suffix: &str| -> io::Result<usize> {
            images.push(picture(
                doc,
                files.as_deref_mut(),
                &png_of(pixels, size, colour)?,
                format!("{}_{suffix}", impostor::MATERIAL),
            )?);
            textures.push(json!({ "sampler": sampler, "source": images.len() - 1 }));
            Ok(textures.len() - 1)
        };
        let color = add(&bake.albedo, ExtendedColorType::Rgba8, "color")?;
        let normal = add(&bake.normal, ExtendedColorType::Rgba8, "normal")?;
        let depth = add(&bake.depth, ExtendedColorType::L8, "depth")?;
        materials.push(json!({
            "name": impostor::MATERIAL,
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": color },
                "metallicFactor": 0.0,
                "roughnessFactor": 0.8,
            },
            "normalTexture": { "index": normal },
            // The slot a renderer loads as linear data; an impostor has no occlusion.
            "occlusionTexture": { "index": depth },
            "alphaMode": "MASK",
            "alphaCutoff": 0.5,
            "doubleSided": true,
            "extras": { "verdant": { "octahedral_impostor": {
                "layout": "hemi-octahedral",
                "frames": bake.options.frames,
                "frame_size": bake.options.frame_size,
                "center": bake.bounds.center.to_array(),
                "radius": bake.bounds.radius,
                "normal": "object space, alpha the sky light past the crown",
                "depth": "occlusionTexture, red: 0.5 + distance towards the camera from the picture's plane / (2 · radius)",
            } } },
        }));
        let material = materials.len() - 1;
        let (attributes, indices) = match quad {
            Some(quad) => quad,
            None => quad_geometry(doc, bake.bounds),
        };
        let level_name = format!("{name}_LOD{index}");
        meshes.push(json!({ "name": level_name, "primitives": [{
            "attributes": attributes,
            "indices": indices,
            "material": material,
            "mode": 4,
        }] }));
        nodes.push(json!({ "name": level_name, "mesh": index }));
        summary.push(json!({
            "node": index,
            "triangles": 2,
            "screen_height": ends[index],
            "impostor": {
                "frames": bake.options.frames,
                "frame_size": bake.options.frame_size,
            },
        }));
    }

    nodes[0]["extras"] = json!({ "verdant": {
        "height": plant.height,
        "radius": plant.radius,
        "mass": plant.mass,
        "wind": plant.wind,
        "wind_attribute": wind_attribute,
        "limb_attributes": ["_LIMB_DIAGONAL", "_LIMB_ACROSS"],
        "lods": summary,
        "spec": plant.spec,
    } });
    let mut root = json!({
        "asset": { "version": "2.0", "generator": concat!("verdant ", env!("CARGO_PKG_VERSION")) },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "meshes": meshes,
        "materials": materials,
        "textures": textures,
        "images": images,
        "samplers": samplers,
        "accessors": doc.accessors.clone(),
        "bufferViews": doc.views.clone(),
        "buffers": [{ "byteLength": doc.bin.len() }],
    });
    let mut extensions: Vec<&str> = Vec::new();
    if glows {
        // Emission is in the materials; this says what a shader needs for the rest.
        nodes[0]["extras"]["verdant"]["glow"] = json!({
            "attribute": "_GLOW",
            "pulse": plant.spec.params.glow().pulse,
        });
        extensions.push("KHR_materials_emissive_strength");
    }
    if tinted {
        nodes[0]["extras"]["verdant"]["tint_attribute"] = json!("_TINT");
    }
    if shaded {
        nodes[0]["extras"]["verdant"]["shade_attribute"] = json!("_SHADE");
    }
    if iridescent {
        extensions.push("KHR_materials_iridescence");
    }
    if translucent {
        extensions.push("KHR_materials_diffuse_transmission");
    }
    if level_count > 1 {
        // MSFT_lod: the full plant is the node in the scene and lists the lower levels;
        // the coverage values say how much of the screen the plant fills when each
        // level, and at last nothing, takes over. With an impostor the last level hands
        // over to it earlier and it runs on to where the plant was culled
        // (`impostor::handovers`).
        nodes[0]["extensions"] =
            json!({ "MSFT_lod": { "ids": (1..level_count).collect::<Vec<_>>() } });
        let coverage: Vec<f32> = ends.iter().map(|end| end * end).collect();
        nodes[0]["extras"]["MSFT_screencoverage"] = json!(coverage);
        extensions.push("MSFT_lod");
    }
    if let Some(collision) = options.collision.map(|o| plant.collision(&o))
        && !collision.is_empty()
    {
        // KHR_implicit_shapes gives a capsule along its node's Y axis, centred on the
        // node, `height` long between the centres of its round ends.
        let mut shapes = Vec::new();
        let mut children = Vec::new();
        let mut collider = |nodes: &mut Vec<Value>, node: Value| {
            nodes.push(node);
            children.push(nodes.len() - 1);
        };
        for (i, c) in collision.capsules.iter().enumerate() {
            let axis = c.b - c.a;
            let rotation = bevy::math::Quat::from_rotation_arc(
                bevy::math::Vec3::Y,
                axis.normalize_or(bevy::math::Vec3::Y),
            );
            shapes.push(json!({ "type": "capsule", "capsule": {
                "height": axis.length(), "radiusBottom": c.radius, "radiusTop": c.radius,
            } }));
            collider(
                &mut nodes,
                json!({
                    "name": format!("{name}_capsule{i}"),
                    "translation": ((c.a + c.b) * 0.5).to_array(),
                    "rotation": rotation.to_array(),
                    "extensions": { "KHR_physics_rigid_bodies": {
                        "collider": { "geometry": { "shape": shapes.len() - 1 } }
                    } },
                }),
            );
        }
        for (i, s) in collision.spheres.iter().enumerate() {
            shapes.push(json!({ "type": "sphere", "sphere": { "radius": s.radius } }));
            collider(
                &mut nodes,
                json!({
                    "name": format!("{name}_sphere{i}"),
                    "translation": s.centre.to_array(),
                    "extensions": { "KHR_physics_rigid_bodies": {
                        "collider": { "geometry": { "shape": shapes.len() - 1 } }
                    } },
                }),
            );
        }
        nodes.push(json!({ "name": format!("{name}_collision"), "children": children }));
        root["scenes"][0]["nodes"] = json!([0, nodes.len() - 1]);
        root["extensions"] = json!({ "KHR_implicit_shapes": { "shapes": shapes } });
        nodes[0]["extras"]["verdant"]["collision"] = json!({
            "node": nodes.len() - 1,
            "capsules": collision.capsules.len(),
            "spheres": collision.spheres.len(),
        });
        extensions.extend(["KHR_implicit_shapes", "KHR_physics_rigid_bodies"]);
    }
    if !extensions.is_empty() {
        root["extensionsUsed"] = json!(extensions);
    }
    root["nodes"] = json!(nodes);
    Ok(root)
}

/// Writes the plant to `path`, creating the folder if needed, and returns the files
/// written: the model, then one per lower level with [`ExportOptions::lod_files`]
/// (`name_lod1.glb`, ...), then the parameter file with [`ExportOptions::params_file`].
/// `plant` has to be the full plant.
pub fn write_glb(plant: &Plant, path: &Path, options: &ExportOptions) -> io::Result<Vec<PathBuf>> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut written = Vec::new();
    if options.lod_files {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        for (index, lod) in Lod::levels_for(options.lods, options.cards, options.voxels)
            .into_iter()
            .enumerate()
        {
            let file = if index == 0 {
                path.to_path_buf()
            } else {
                path.with_file_name(format!("{stem}_lod{index}.glb"))
            };
            // Collision shapes are the full plant's: they go into its file only, not
            // fitted again to each lower level.
            let level_options = ExportOptions {
                collision: options.collision.filter(|_| index == 0),
                ..options.clone()
            };
            std::fs::write(
                &file,
                glb_levels(&[(lod, plant.at_lod(&lod))], &level_options)?,
            )?;
            written.push(file);
        }
    } else {
        std::fs::write(path, glb(plant, options)?)?;
        written.push(path.to_path_buf());
    }
    if options.params_file {
        let file = path.with_extension("json");
        plant.spec.save(&file)?;
        written.push(file);
    }
    Ok(written)
}

/// Writes the plant of `spec` in every [`Season`] as glTF files that share one buffer:
/// `stem.bin` with the geometry of every level, `stem_summer.gltf`,
/// `stem_autumn.gltf` and `stem_winter.gltf`, and the pictures as PNG files
/// (`stem_0.png`, ...) beside them, each written once. The season of `spec` itself
/// is not looked at. Returns the files written, the glTF files first.
///
/// A season keeps the mesh of every part it does not take off (see
/// [`season`](crate::plant::season)): an autumn file draws every primitive of the summer
/// one with other materials, a winter file leaves some out. Should a part not be the
/// summer plant's to the bit, nothing is written and the error names it.
pub fn write_seasons(
    spec: &PlantSpec,
    dir: &Path,
    stem: &str,
    options: &ExportOptions,
) -> io::Result<Vec<PathBuf>> {
    if options.lod_files {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the seasons share one buffer and keep every level in each file: no level files",
        ));
    }
    let lods = Lod::levels_for(options.lods, options.cards, options.voxels);
    let grown: Vec<(Season, Vec<(Lod, Plant)>)> = Season::ALL
        .into_iter()
        .map(|season| {
            let mut spec = spec.clone();
            spec.params.seasons_mut().season = season;
            let full = generate(&spec);
            let levels = lods.iter().map(|lod| (*lod, full.at_lod(lod))).collect();
            (season, levels)
        })
        .collect();
    let summer = &grown[0].1;
    let wind_attribute = if options.wind_as_color {
        "COLOR_0"
    } else {
        "_WIND"
    };
    // The summer plant's geometry, once.
    let mut doc = Document::default();
    let geometry: Vec<Vec<(Value, usize)>> = summer
        .iter()
        .map(|(_, level)| {
            level
                .parts
                .iter()
                .map(|part| geometry(&mut doc, &part.mesh, wind_attribute))
                .collect()
        })
        .collect();
    // The impostor of every season frames the summer plant, so the seasons share its
    // quad.
    let bounds = match options.impostor {
        Some(o) => Bounds::framed(&summer[0].1, &o),
        None => Bounds::of(&summer[0].1),
    };
    let quad = options.impostor.map(|_| quad_geometry(&mut doc, bounds));
    // Each season's parts, found among the summer's in the order they come.
    let mut shared = Vec::new();
    for (season, levels) in &grown {
        let mut primitives = Vec::new();
        for (index, (_, level)) in levels.iter().enumerate() {
            let parts = &summer[index].1.parts;
            let mut next = 0;
            let mut found = Vec::new();
            for part in &level.parts {
                let Some(at) = (next..parts.len()).find(|&j| {
                    parts[j].name == part.name && parts[j].mesh.same_vertices(&part.mesh)
                }) else {
                    return Err(io::Error::other(format!(
                        "the {} plant's part '{}' at level {index} is not the summer one's",
                        season.slug(),
                        part.name
                    )));
                };
                found.push(geometry[index][at].clone());
                next = at + 1;
            }
            primitives.push(found);
        }
        shared.push(primitives);
    }
    std::fs::create_dir_all(dir)?;
    let mut files = PictureFiles {
        dir: dir.to_path_buf(),
        stem: stem.to_string(),
        written: Vec::new(),
        paths: Vec::new(),
    };
    let bin_name = format!("{stem}.bin");
    let mut written = Vec::new();
    for ((season, levels), primitives) in grown.iter().zip(&shared) {
        let baked = options
            .impostor
            .map(|o| impostor::bake(&levels[0].1, bounds, o));
        let mut root = gltf(
            levels,
            options,
            &mut doc,
            Some(&mut files),
            Some(primitives),
            baked.as_ref().map(|b| (b, quad.clone())),
        )?;
        root["buffers"] = json!([{ "uri": uri(&bin_name), "byteLength": doc.bin.len() }]);
        root["nodes"][0]["extras"]["verdant"]["season"] = json!(season.slug());
        let path = dir.join(format!("{stem}_{}.gltf", season.slug()));
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&root).map_err(io::Error::other)?,
        )?;
        written.push(path);
    }
    let bin = dir.join(&bin_name);
    std::fs::write(&bin, &doc.bin)?;
    written.push(bin);
    written.extend(files.paths);
    if options.params_file {
        let file = dir.join(format!("{stem}.json"));
        spec.save(&file)?;
        written.push(file);
    }
    Ok(written)
}
