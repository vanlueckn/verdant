//! Octahedral impostors: the whole plant as pictures taken from many directions over
//! the upper half of the sky, for the distance at which it is a few dozen pixels.
//!
//! A far plant is one quad turned to the camera. Its texture is an atlas of
//! `frames × frames` pictures; the picture in column `i`, row `j` shows the plant seen
//! from the direction [`direction`] gives for it, laid out by a hemi-octahedral map:
//! the middle of the atlas looks straight down, its border along the horizon. A
//! renderer finds the three pictures around the direction to the camera
//! ([`frames_around`]) and blends them by how close each is, so the plant turns
//! smoothly as the camera goes round it instead of jumping from one picture to the
//! next. Each picture is an orthographic view of the plant's bounding sphere
//! ([`Bounds`]), square on to its direction, with the plane's axes from [`basis`].
//!
//! Three pictures per direction. The colour (sRGB, alpha the share of the pixel the
//! plant covers, never cut, so a far crown lets through as much sky as the near one),
//! and the normal in the plant's own frame (`rgb = n · 0.5 + 0.5`), whose alpha is the
//! share of the sky's light that reaches the place past the crown (the canopy model
//! of [`light`](super::light)): a far crown is lit by the engine as the plant would
//! be, and its inside is as dark as the near crown's.
//!
//! The third, one channel, holds how far the plant stands out of the picture's
//! plane towards the camera ([`encode_depth`]). Three pictures taken some degrees
//! apart show a branch at the front of the crown in three places, a picture's plane
//! being the middle of the crown: looked up on that plane they cross-fade into a
//! ghost of it. Shifted by its depth, as a relief is, each shows the branch where the
//! ray to the camera meets it, and the three agree.
//!
//! The bake draws no random numbers and reads only the finished plant.

use bevy::math::{Vec2, Vec3};

use super::{
    Plant,
    cards::{linear, linear3, sample, srgb},
    light,
};
use crate::texture::{self, Paint, TextureData, TextureSpec};

/// The name of the impostor's material, which a renderer may find it by.
pub const MATERIAL: &str = "octahedral_impostor";

/// How finely the plant is pictured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImpostorOptions {
    /// Pictures along each side of the atlas, 2 or more. 12 makes 144 views, about 16°
    /// apart.
    pub frames: u32,
    /// Width and height of one picture, pixels.
    pub frame_size: u32,
}

impl Default for ImpostorOptions {
    fn default() -> Self {
        Self {
            frames: 12,
            frame_size: 128,
        }
    }
}

impl ImpostorOptions {
    /// Within what can be baked: 2 to 32 pictures a side, 16 to 512 pixels each.
    pub fn clamped(self) -> Self {
        Self {
            frames: self.frames.clamp(2, 32),
            frame_size: self.frame_size.clamp(16, 512),
        }
    }

    /// Width and height of the atlas, pixels.
    pub fn atlas_size(&self) -> u32 {
        self.frames * self.frame_size
    }
}

/// The sphere every picture shows whole: its centre in the plant's frame and its
/// radius, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub center: Vec3,
    pub radius: f32,
}

impl Bounds {
    /// The sphere about the middle of the plant's box that holds every vertex.
    pub fn of(plant: &Plant) -> Bounds {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for part in &plant.parts {
            for p in &part.mesh.positions {
                let p = Vec3::from_array(*p);
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        if !lo.is_finite() {
            return Bounds {
                center: Vec3::ZERO,
                radius: 0.01,
            };
        }
        let center = (lo + hi) * 0.5;
        let radius = plant
            .parts
            .iter()
            .flat_map(|part| part.mesh.positions.iter())
            .map(|p| Vec3::from_array(*p).distance(center))
            .fold(0.0f32, f32::max);
        Bounds {
            center,
            radius: radius.max(0.01),
        }
    }

    /// The sphere the pictures of `options` show: [`Bounds::of`] grown so the plant
    /// keeps a sixteenth of a picture clear of its edges. A renderer samples the
    /// atlas's smaller mip levels far off, where a texel spans several of the full
    /// level's; a plant touching its picture's edge (a tall tree seen from the side
    /// reaches the top and the bottom) would then bleed into the next picture.
    pub fn framed(plant: &Plant, options: &ImpostorOptions) -> Bounds {
        let bounds = Bounds::of(plant);
        let size = options.frame_size.max(16) as f32;
        let gutter = (size / 16.0).max(2.0);
        Bounds {
            radius: bounds.radius * size / (size - 2.0 * gutter),
            ..bounds
        }
    }
}

/// Where each level stops being drawn, as a share of the screen height, when an
/// impostor follows the levels whose own ends are `ends`: the impostor runs on to the
/// last level's end (where the plant was culled before), and the last level hands
/// over to it where it has a band of its own, at the geometric mean of the end before
/// it and its own end (five times its end where it is the only level). The last value
/// is the impostor's.
pub fn handovers(ends: &[f32]) -> Vec<f32> {
    let mut out = ends.to_vec();
    let Some(&last) = ends.last() else {
        return out;
    };
    let before = if ends.len() >= 2 {
        (ends[ends.len() - 2] * last).sqrt()
    } else {
        last * 5.0
    };
    *out.last_mut().unwrap() = before;
    out.push(last);
    out
}

/// The hemi-octahedral point (−1 to 1 each way) of a direction at or above the
/// horizon. The middle is straight up, the border of the square the horizon.
pub fn encode(dir: Vec3) -> Vec2 {
    let d = Vec3::new(dir.x, dir.y.max(0.0), dir.z);
    let sum = d.x.abs() + d.y + d.z.abs();
    if sum <= 0.0 {
        return Vec2::ZERO;
    }
    let p = Vec2::new(d.x, d.z) / sum;
    Vec2::new(p.x + p.y, p.x - p.y)
}

/// The direction (unit length, at or above the horizon) of a hemi-octahedral point.
pub fn decode(o: Vec2) -> Vec3 {
    let p = Vec2::new(o.x + o.y, o.x - o.y) * 0.5;
    Vec3::new(p.x, 1.0 - p.x.abs() - p.y.abs(), p.y).normalize_or(Vec3::Y)
}

/// The direction from the plant to the camera that the picture in column `i`, row
/// `j` of an atlas of `frames` a side was taken from. The corner pictures look along
/// the horizon.
pub fn direction(frames: u32, i: u32, j: u32) -> Vec3 {
    let n = (frames.max(2) - 1) as f32;
    decode(Vec2::new(
        2.0 * i as f32 / n - 1.0,
        2.0 * j as f32 / n - 1.0,
    ))
}

/// The axes of the picture taken from `dir` (towards the camera): right and up on the
/// picture. Up is the plant's up as far as it can be; looking straight down, it is −z.
pub fn basis(dir: Vec3) -> (Vec3, Vec3) {
    let right = Vec3::Y.cross(dir);
    let right = if right.length_squared() < 1e-8 {
        Vec3::X
    } else {
        right.normalize()
    };
    (right, dir.cross(right))
}

/// The three pictures around `dir` and how much of each to take (summing to 1): the
/// corners of the triangle of the grid the direction falls in.
pub fn frames_around(frames: u32, dir: Vec3) -> [((u32, u32), f32); 3] {
    let n = (frames.max(2) - 1) as f32;
    let f = (encode(dir) + Vec2::ONE) * 0.5 * n;
    let base = f.floor().clamp(Vec2::ZERO, Vec2::splat(n - 1.0));
    let k = (f - base).clamp(Vec2::ZERO, Vec2::ONE);
    let (i, j) = (base.x as u32, base.y as u32);
    if k.x > k.y {
        [
            ((i, j), 1.0 - k.x),
            ((i + 1, j), k.x - k.y),
            ((i + 1, j + 1), k.y),
        ]
    } else {
        [
            ((i, j), 1.0 - k.y),
            ((i, j + 1), k.y - k.x),
            ((i + 1, j + 1), k.x),
        ]
    }
}

/// The byte that stands for `distance` towards the camera from a picture's plane, in
/// pictures of a sphere of `radius`: `0.5 + distance / (2 · radius)`, so 0 is the far
/// side of the sphere, 255 its near side and 128 the plane through its centre, to
/// half a step (127.5 is the plane itself).
pub fn encode_depth(distance: f32, radius: f32) -> u8 {
    ((distance / radius * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The distance towards the camera a byte of the depth picture stands for.
pub fn decode_depth(byte: u8, radius: f32) -> f32 {
    (byte as f32 / 255.0 * 2.0 - 1.0) * radius
}

/// The baked atlas of a plant.
#[derive(Clone, Debug)]
pub struct Octahedral {
    pub options: ImpostorOptions,
    pub bounds: Bounds,
    /// RGBA, `options.atlas_size()` square: sRGB colour and the share covered.
    pub albedo: Vec<u8>,
    /// RGBA, the same size: the normal in the plant's frame and the sky light.
    pub normal: Vec<u8>,
    /// One byte a pixel, the same size: how far the plant stands out of the picture's
    /// plane towards the camera ([`encode_depth`]), the mean of what the pixel covers.
    pub depth: Vec<u8>,
}

impl Octahedral {
    pub fn size(&self) -> u32 {
        self.options.atlas_size()
    }

    /// The quad the impostor is drawn on, in the plant's frame: a square facing +z
    /// through the centre of the bounds, as wide as the sphere, mapping the whole
    /// atlas. A renderer turns it to the camera; its corners tell the vertex stage
    /// which corner it is. Positions, normals, texture coordinates and the triangles.
    pub fn quad(bounds: Bounds) -> ([[f32; 3]; 4], [[f32; 3]; 4], [[f32; 2]; 4], [u32; 6]) {
        let (c, r) = (bounds.center, bounds.radius);
        let corner = |x: f32, y: f32| [c.x + x * r, c.y + y * r, c.z];
        (
            [
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ],
            [[0.0, 0.0, 1.0]; 4],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            [0, 1, 2, 0, 2, 3],
        )
    }
}

/// One texture the plant's triangles were drawn with.
struct Source {
    spec: TextureSpec,
    paint: Paint,
    /// The gradient along the plant: linear colour, how much the far end takes, how
    /// light the part's own colour is.
    gradient: Option<([f32; 3], f32, f32)>,
}

/// A triangle of the plant, ready to be pictured.
struct Tri {
    pos: [Vec3; 3],
    uv: [Vec2; 3],
    normal: [Vec3; 3],
    /// The sky's light past the crown, 0 to 1, at each corner.
    light: [f32; 3],
    tint: [f32; 3],
    source: u32,
    /// Seen from both sides (a leaf): its normal is turned to the camera.
    thin: bool,
}

/// Samples along each side of a pixel.
const SAMPLES: usize = 3;

/// Pictures `plant` from every direction of the atlas, each picture showing `bounds`.
/// The pictures of a plant in another season are taken with the summer plant's
/// bounds, so that one quad serves every season.
pub fn bake(plant: &Plant, bounds: Bounds, options: ImpostorOptions) -> Octahedral {
    let options = options.clamped();
    let (sources, tris) = triangles(plant);
    let images: Vec<TextureData> = sources
        .iter()
        .map(|s| texture::render_with(&s.spec, &s.paint, 512))
        .collect();

    let frames = options.frames;
    let views: Vec<(u32, u32)> = (0..frames)
        .flat_map(|j| (0..frames).map(move |i| (i, j)))
        .collect();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, views.len());
    let chunk = views.len().div_ceil(workers);
    let pictures: Vec<((u32, u32), Picture)> = std::thread::scope(|scope| {
        let handles: Vec<_> = views
            .chunks(chunk)
            .map(|views| {
                let (tris, images, sources) = (&tris, &images, &sources);
                scope.spawn(move || {
                    views
                        .iter()
                        .map(|&(i, j)| {
                            let dir = direction(frames, i, j);
                            (
                                (i, j),
                                picture(
                                    tris,
                                    images,
                                    sources,
                                    bounds,
                                    dir,
                                    options.frame_size as usize,
                                ),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("an impostor picture"))
            .collect()
    });

    let size = options.atlas_size() as usize;
    let f = options.frame_size as usize;
    let mut albedo = vec![0u8; size * size * 4];
    let mut normal = vec![0u8; size * size * 4];
    let mut depth = vec![0u8; size * size];
    for ((i, j), picture) in pictures {
        for y in 0..f {
            let row = (j as usize * f + y) * size + i as usize * f;
            albedo[row * 4..(row + f) * 4]
                .copy_from_slice(&picture.albedo[y * f * 4..(y + 1) * f * 4]);
            normal[row * 4..(row + f) * 4]
                .copy_from_slice(&picture.normal[y * f * 4..(y + 1) * f * 4]);
            depth[row..row + f].copy_from_slice(&picture.depth[y * f..(y + 1) * f]);
        }
    }
    Octahedral {
        options,
        bounds,
        albedo,
        normal,
        depth,
    }
}

/// The textures and triangles of the plant's parts, with the sky light at every
/// corner. Cards and voxels are left out: the bake is of the full plant.
fn triangles(plant: &Plant) -> (Vec<Source>, Vec<Tri>) {
    // The crown that shades the plant: its leaves and needles, as they are now. A
    // bare winter tree has none and is lit everywhere.
    let mut foliage = Vec::new();
    for part in plant.parts.iter().filter(|p| p.material.thin) {
        let mesh = &part.mesh;
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| Vec3::from_array(mesh.positions[i as usize]));
            let area = 0.5 * (b - a).cross(c - a).length();
            if area > 0.0 {
                foliage.push(light::Foliage {
                    pos: (a + b + c) / 3.0,
                    area,
                    twig: 0,
                });
            }
        }
    }
    let canopy = (!foliage.is_empty()).then(|| light::Canopy::new(&foliage, |_| false));

    let mut sources: Vec<Source> = Vec::new();
    let mut tris = Vec::new();
    for part in &plant.parts {
        let spec = &part.material.texture;
        if matches!(spec, TextureSpec::Cards(_) | TextureSpec::Voxels(_)) {
            continue;
        }
        let look = &part.material.look;
        let paint = look.paint(spec);
        let gradient = look.gradient.is_on().then(|| {
            let own = linear3(spec.main_color());
            (
                linear3(look.gradient.color),
                look.gradient.amount.clamp(0.0, 1.0),
                0.3 * own[0] + 0.55 * own[1] + 0.15 * own[2],
            )
        });
        let source = match sources
            .iter()
            .position(|s| s.spec == *spec && s.paint == paint && s.gradient == gradient)
        {
            Some(at) => at,
            None => {
                sources.push(Source {
                    spec: spec.clone(),
                    paint,
                    gradient,
                });
                sources.len() - 1
            }
        } as u32;
        let mesh = &part.mesh;
        // The gradient along the plant, as `grow` left it on the vertices (empty where
        // the texture carries it).
        let tint = &mesh.tint;
        let light: Vec<f32> = mesh
            .positions
            .iter()
            .map(|p| {
                canopy
                    .as_ref()
                    .map_or(1.0, |c| c.light_at(Vec3::from_array(*p)))
            })
            .collect();
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            tris.push(Tri {
                pos: t.map(|i| Vec3::from_array(mesh.positions[i])),
                uv: t.map(|i| Vec2::from_array(mesh.uvs.get(i).copied().unwrap_or([0.0; 2]))),
                normal: t.map(|i| {
                    Vec3::from_array(mesh.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]))
                }),
                light: t.map(|i| light[i]),
                tint: t.map(|i| tint.get(i).copied().unwrap_or(0.0)),
                source,
                thin: part.material.thin,
            });
        }
    }
    (sources, tris)
}

/// One picture of the atlas, `size` square.
struct Picture {
    albedo: Vec<u8>,
    normal: Vec<u8>,
    depth: Vec<u8>,
}

/// The plant seen from `dir`, orthographically, framing `bounds`.
fn picture(
    tris: &[Tri],
    images: &[TextureData],
    sources: &[Source],
    bounds: Bounds,
    dir: Vec3,
    size: usize,
) -> Picture {
    let (right, up) = basis(dir);
    let w = size * SAMPLES;
    let scale = w as f32 * 0.5 / bounds.radius;
    let mut depth = vec![f32::NEG_INFINITY; w * w];
    let mut colour = vec![[0u8; 3]; w * w];
    let mut normal = vec![Vec3::ZERO; w * w];
    let mut sky = vec![0.0f32; w * w];
    for tri in tris {
        let q = tri.pos.map(|p| p - bounds.center);
        let p = q.map(|q| {
            Vec2::new(
                q.dot(right) * scale + w as f32 * 0.5,
                w as f32 * 0.5 - q.dot(up) * scale,
            )
        });
        let d = q.map(|q| q.dot(dir));
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        if area.abs() < 1e-9 {
            continue;
        }
        let lo = p[0].min(p[1]).min(p[2]).max(Vec2::ZERO);
        let hi = p[0].max(p[1]).max(p[2]).min(Vec2::splat(w as f32 - 1.0));
        if lo.x > hi.x || lo.y > hi.y {
            continue;
        }
        let image = &images[tri.source as usize];
        let source = &sources[tri.source as usize];
        for py in lo.y.floor() as usize..=hi.y.ceil() as usize {
            for px in lo.x.floor() as usize..=hi.x.ceil() as usize {
                let c = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
                let w0 = (p[2] - p[1]).perp_dot(c - p[1]) / area;
                let w1 = (p[0] - p[2]).perp_dot(c - p[2]) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let at = py * w + px;
                let z = w0 * d[0] + w1 * d[1] + w2 * d[2];
                if z <= depth[at] {
                    continue;
                }
                let uv = tri.uv[0] * w0 + tri.uv[1] * w1 + tri.uv[2] * w2;
                let texel = sample(image, uv);
                if image.masked && texel[3] < 128 {
                    continue;
                }
                let mut rgb = [texel[0], texel[1], texel[2]];
                if let Some((tint, amount, own)) = source.gradient {
                    let k = (w0 * tri.tint[0] + w1 * tri.tint[1] + w2 * tri.tint[2])
                        .clamp(0.0, 1.0)
                        * amount;
                    if k > 0.0 {
                        let base = rgb.map(|c| linear(c as f32 / 255.0));
                        let light = ((0.3 * base[0] + 0.55 * base[1] + 0.15 * base[2])
                            / own.max(0.004))
                        .clamp(0.55, 1.5);
                        for i in 0..3 {
                            let mixed = base[i] + (tint[i] * light - base[i]) * k;
                            rgb[i] = (srgb(mixed) * 255.0 + 0.5) as u8;
                        }
                    }
                }
                let mut n = (tri.normal[0] * w0 + tri.normal[1] * w1 + tri.normal[2] * w2)
                    .normalize_or(dir);
                // A leaf shows the camera the side it faces.
                if tri.thin && n.dot(dir) < 0.0 {
                    n = -n;
                }
                depth[at] = z;
                colour[at] = rgb;
                normal[at] = n;
                sky[at] = w0 * tri.light[0] + w1 * tri.light[1] + w2 * tri.light[2];
            }
        }
    }

    // Down to the pixels: alpha is the share of samples covered.
    let mut albedo = vec![0u8; size * size * 4];
    let mut normals = vec![0u8; size * size * 4];
    let mut depths = vec![0u8; size * size];
    let mut filled = vec![false; size * size];
    let all = (SAMPLES * SAMPLES) as u32;
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut nsum, mut lsum, mut count) = ([0u32; 3], Vec3::ZERO, 0.0f32, 0u32);
            let mut zsum = 0.0f32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let at = (y * SAMPLES + sy) * w + x * SAMPLES + sx;
                    if depth[at] > f32::NEG_INFINITY {
                        for k in 0..3 {
                            sum[k] += colour[at][k] as u32;
                        }
                        nsum += normal[at];
                        lsum += sky[at];
                        zsum += depth[at];
                        count += 1;
                    }
                }
            }
            if count == 0 {
                continue;
            }
            let i = y * size + x;
            for k in 0..3 {
                albedo[i * 4 + k] = ((sum[k] + count / 2) / count) as u8;
            }
            albedo[i * 4 + 3] = ((count * 255 + all / 2) / all) as u8;
            let n = nsum.normalize_or(dir);
            for k in 0..3 {
                normals[i * 4 + k] = ((n[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
            }
            normals[i * 4 + 3] = ((lsum / count as f32).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            depths[i] = encode_depth(zsum / count as f32, bounds.radius);
            filled[i] = true;
        }
    }
    spread(
        &mut albedo,
        &mut normals,
        &mut depths,
        &mut filled,
        size,
        dir,
    );
    Picture {
        albedo,
        normal: normals,
        depth: depths,
    }
}

/// Fills the empty pixels of a picture with the colour, normal, light and depth of
/// the covered ones nearby, leaving alpha at nothing, so that filtering and smaller
/// mip levels don't darken the plant's edge, turn its normals or pull its edge back
/// to the far side of the sphere. What is still empty after a few rings takes the
/// picture's mean.
fn spread(
    albedo: &mut [u8],
    normals: &mut [u8],
    depths: &mut [u8],
    filled: &mut [bool],
    size: usize,
    dir: Vec3,
) {
    for _ in 0..8 {
        let before = filled.to_vec();
        for y in 0..size {
            for x in 0..size {
                let i = y * size + x;
                if before[i] {
                    continue;
                }
                let (mut a, mut n, mut z, mut count) = ([0u32; 3], [0u32; 4], 0u32, 0u32);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= size as i32 || ny >= size as i32 {
                        continue;
                    }
                    let j = ny as usize * size + nx as usize;
                    if before[j] {
                        for k in 0..3 {
                            a[k] += albedo[j * 4 + k] as u32;
                        }
                        for k in 0..4 {
                            n[k] += normals[j * 4 + k] as u32;
                        }
                        z += depths[j] as u32;
                        count += 1;
                    }
                }
                if let Some(count) = std::num::NonZeroU32::new(count) {
                    let half = count.get() / 2;
                    for k in 0..3 {
                        albedo[i * 4 + k] = ((a[k] + half) / count) as u8;
                    }
                    for k in 0..4 {
                        normals[i * 4 + k] = ((n[k] + half) / count) as u8;
                    }
                    depths[i] = ((z + half) / count) as u8;
                    filled[i] = true;
                }
            }
        }
    }
    let covered: Vec<usize> = (0..size * size).filter(|&i| filled[i]).collect();
    let (mut a, mut n, mut z) = ([0u64; 3], [0u64; 4], 0u64);
    for &i in &covered {
        for k in 0..3 {
            a[k] += albedo[i * 4 + k] as u64;
        }
        for k in 0..4 {
            n[k] += normals[i * 4 + k] as u64;
        }
        z += depths[i] as u64;
    }
    let count = covered.len().max(1) as u64;
    let facing = dir * 0.5 + Vec3::splat(0.5);
    for i in 0..size * size {
        if filled[i] {
            continue;
        }
        for k in 0..3 {
            albedo[i * 4 + k] = (a[k] / count) as u8;
        }
        // An empty picture stands in the plane.
        depths[i] = if covered.is_empty() {
            encode_depth(0.0, 1.0)
        } else {
            (z / count) as u8
        };
        if covered.is_empty() {
            for k in 0..3 {
                normals[i * 4 + k] = (facing[k] * 255.0 + 0.5) as u8;
            }
            normals[i * 4 + 3] = 255;
        } else {
            for k in 0..4 {
                normals[i * 4 + k] = (n[k] / count) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_impostor_takes_the_last_band_and_the_last_level_hands_over_sooner() {
        let ends = handovers(&[0.5, 0.2, 0.01]);
        assert_eq!(ends.len(), 4);
        assert_eq!(ends[..2], [0.5, 0.2]);
        assert!((ends[2] - (0.2f32 * 0.01).sqrt()).abs() < 1e-6);
        assert_eq!(ends[3], 0.01);
        let alone = handovers(&[0.01]);
        assert!(
            (alone[0] - 0.05).abs() < 1e-6 && alone[1] == 0.01,
            "{alone:?}"
        );
        assert!(handovers(&[]).is_empty());
    }

    #[test]
    fn directions_round_trip_and_cover_the_upper_half() {
        for j in 0..12 {
            for i in 0..12 {
                let d = direction(12, i, j);
                assert!((d.length() - 1.0).abs() < 1e-5);
                assert!(d.y >= -1e-6, "{d}");
                let o = encode(d);
                let back = Vec2::new(2.0 * i as f32 / 11.0 - 1.0, 2.0 * j as f32 / 11.0 - 1.0);
                assert!(o.distance(back) < 1e-4, "{i} {j}: {o} against {back}");
            }
        }
        // The corners look along the horizon, the middle of an odd grid straight down.
        assert!(direction(12, 0, 0).y.abs() < 1e-6);
        assert!(direction(13, 6, 6).distance(Vec3::Y) < 1e-6);
    }

    #[test]
    fn the_three_frames_around_a_picture_are_that_picture() {
        for (i, j) in [(0, 0), (3, 7), (11, 11), (5, 5)] {
            let around = frames_around(12, direction(12, i, j));
            let best = around.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            assert_eq!(best.0, (i, j));
            assert!((best.1 - 1.0).abs() < 1e-4, "{around:?}");
        }
    }

    #[test]
    fn weights_sum_to_one_and_stay_on_the_grid() {
        let mut rng = 1u32;
        for _ in 0..2000 {
            let mut next = || {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                (rng >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
            };
            let d = Vec3::new(next(), next().abs(), next()).normalize_or(Vec3::Y);
            let around = frames_around(12, d);
            let sum: f32 = around.iter().map(|a| a.1).sum();
            assert!((sum - 1.0).abs() < 1e-5);
            for ((i, j), w) in around {
                assert!(i < 12 && j < 12 && w >= -1e-6);
            }
        }
    }

    #[test]
    fn the_basis_is_square_on_to_the_direction() {
        for d in [Vec3::Z, Vec3::Y, Vec3::new(1.0, 1.0, 0.0).normalize()] {
            let (r, u) = basis(d);
            assert!(r.dot(d).abs() < 1e-6 && u.dot(d).abs() < 1e-6 && r.dot(u).abs() < 1e-6);
            assert!(
                (r.cross(u) - d).length() < 1e-5,
                "right × up is towards the camera"
            );
        }
        let (r, u) = basis(Vec3::Z);
        assert!(r.distance(Vec3::X) < 1e-6 && u.distance(Vec3::Y) < 1e-6);
    }
}
