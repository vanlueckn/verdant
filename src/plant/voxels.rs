//! Voxels: at the farthest level of detail, the small branches of a tree, bush or conifer
//! with everything they carry are drawn as solid little cubes on a grid, each the colour of
//! what it holds, instead of as cards with see-through pictures.
//!
//! This is the far end of virtual geometry for foliage (Nanite's voxels): a leaf that is
//! smaller than a pixel can't be drawn as a leaf, and a card that is mostly holes costs
//! as much to draw as a full one. A cube is opaque, needs no picture and no cut-out, and
//! a crown of them reads as a crown when it is a handful of pixels tall.
//!
//! The clusters are the same as the cards': the full plant is grown once more with a
//! recording on (see [`cards::record`]), and the triangles of every cluster are sampled
//! into one grid over the whole plant. A cell is filled where leaves cover enough of it
//! or wood runs through it, and takes the average colour of what lies in it, gradient
//! and all. Only the faces between a filled cell and an empty one are built.
//!
//! Every cell sways with the bark the level still draws. A cell that bark runs well
//! inside takes its wind phase, and the phase spreads to the cells around. The cells of
//! one phase share their corners, each corner taking a blend of the wind of the bark of
//! that phase around it, so they bend as one piece and stay on the wood; stems of other
//! phases (the stems of a bush) are shells of their own that may pass through one
//! another, as their leaves do. A group of cells is only kept when drawn bark runs
//! through one of them, or the cluster's bark leads to one.

use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
};

use bevy::math::{IVec3, Vec2, Vec3};

use super::{
    MaterialSpec, Part, Plant, PlantSpec,
    cards::{self, linear, linear3, sample, srgb},
    season::Change,
};
use crate::{
    meshdata::{Limb, MeshData, Wind},
    texture::{self, Rgb, TextureData},
};

/// The name of the part the voxels are built into.
pub(crate) const PART: &str = "voxels";

/// Cells up the height of the plant.
pub(crate) const CELLS: f32 = 28.0;
/// The fewest cells up the plant a level is drawn with.
const COARSEST: f32 = 8.0;

/// How much the filled cells cover, against what the leaves in them cover. The densest
/// cells are filled first, until the cubes would hide as much as the leaves do: a cell
/// shows a whole face from every side, the leaves in it about half their area.
const FULLNESS: f32 = 0.6;

/// How much bark counts towards a cell's colour, against leaves of the same area.
const BARK_COLOUR: f32 = 0.1;
/// How far inside a cell (in cells) drawn bark has to run to hold the cube on it.
const DEEP: f32 = 0.2;
/// How many times the blend distance of a corner's wind its bark may lie away and
/// still count (see `Wood::wind_at`).
const REACH: f32 = 8.0;

/// How much a corner is lit as if it faced away from the middle of the crown, as the
/// normals of foliage are often made: a crown is then lit as one rounded mass, not as
/// blocks that shade one another. The rest is the average of the faces that meet at
/// the corner.
const CROWN_NORMAL: f32 = 0.6;

/// Pixels a side of each colour in the palette's picture.
const BLOCK: u32 = 8;

/// The voxels of a level: one mesh for the whole plant and the colours it is drawn in.
pub(crate) struct Plan {
    pub(super) palette: VoxelPalette,
    vertices: Vec<(Vec3, Vec3, Vec2, Wind)>,
    indices: Vec<u32>,
    /// The cells kept, each with its colour in the palette, for drawing as bricks.
    cells: Vec<(IVec3, usize)>,
    /// The cells the drawn bark runs through, and its colour (sRGB).
    bark: Vec<IVec3>,
    bark_colour: [u8; 3],
    cell: f32,
    shift: Vec3,
    middle: Vec3,
}

impl Plan {
    pub(super) fn emit(&self, mesh: &mut MeshData) {
        let first = mesh.positions.len() as u32;
        for &(pos, normal, uv, wind) in &self.vertices {
            mesh.vertex(pos, normal, uv, wind);
        }
        mesh.indices.extend(self.indices.iter().map(|&i| first + i));
    }
}

/// The colours of a level's voxels, drawn as a picture of little squares when a
/// texture is asked for.
#[derive(Clone)]
pub struct VoxelPalette(Arc<Palette>);

struct Palette {
    colours: Vec<[u8; 3]>,
    average: Rgb,
    /// Two palettes with the same id are the same picture.
    id: u64,
}

impl PartialEq for VoxelPalette {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.id == other.0.id
    }
}

impl std::fmt::Debug for VoxelPalette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VoxelPalette({:016x}, {} colours)",
            self.0.id,
            self.0.colours.len()
        )
    }
}

impl VoxelPalette {
    /// The colour of the voxels on the whole.
    pub fn main_color(&self) -> Rgb {
        self.0.average
    }

    /// How many colours it holds.
    pub fn len(&self) -> usize {
        self.0.colours.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.colours.is_empty()
    }

    /// Squares a row of the picture.
    fn across(&self) -> u32 {
        (self.0.colours.len() as f32).sqrt().ceil().max(1.0) as u32
    }

    /// Pixels a side of the picture.
    fn size(&self) -> u32 {
        (self.across() * BLOCK).next_power_of_two().clamp(16, 4096)
    }

    /// Where the colour `index` lies in the picture: the middle of its square.
    fn uv(&self, index: usize) -> Vec2 {
        let across = self.across() as usize;
        let size = self.size() as f32;
        let block = BLOCK as f32;
        Vec2::new(
            ((index % across) as f32 + 0.5) * block / size,
            ((index / across) as f32 + 0.5) * block / size,
        )
    }

    /// The picture: a square of each colour. Its size is set by how many there are.
    pub fn render(&self) -> TextureData {
        let size = self.size();
        let across = self.across() as usize;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size as usize {
            for x in 0..size as usize {
                let (bx, by) = (x / BLOCK as usize, y / BLOCK as usize);
                // Squares past the last colour take the last one, so that a smaller
                // copy of the picture blends nothing strange in at their edges.
                let index = if bx < across {
                    (by * across + bx).min(self.0.colours.len().saturating_sub(1))
                } else {
                    self.0.colours.len().saturating_sub(1)
                };
                let c = self.0.colours.get(index).copied().unwrap_or([128; 3]);
                let at = (y * size as usize + x) * 4;
                rgba[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        TextureData {
            size,
            rgba,
            normal: [128u8, 128, 255, 255].repeat((size * size) as usize),
            masked: false,
            tiles: false,
        }
    }
}

pub(super) fn material(palette: VoxelPalette) -> MaterialSpec {
    MaterialSpec {
        texture: texture::TextureSpec::Voxels(palette),
        roughness: 0.8,
        thin: false,
        glow: Default::default(),
        look: Default::default(),
    }
}

/// What lies in one cell of the grid.
#[derive(Default)]
struct Fill {
    /// Area of leaves, blossoms and fruits, as much as their pictures cover, m².
    area: f32,
    /// What the colour is weighed by.
    weight: f32,
    /// Colour, linear, times weight.
    colour: [f32; 3],
    /// The same in the plant's season, see [`Source::season`].
    turned: [f32; 3],
    /// What `turned` is weighed by: `weight` less what the season takes off.
    turned_weight: f32,
    /// Bark of the cluster runs through it.
    wood: bool,
}

/// The pictures of the parts as `grow` paints them, and their gradients.
struct Source {
    image: TextureData,
    /// What the plant's season does to the part's colour. The cells and their places
    /// in the palette are found from the summer colours, so that every season has the
    /// same cubes and the same texture coordinates; only the palette's colours are the
    /// season's.
    season: Seasonal,
    gradient: Option<([f32; 3], f32, f32)>,
    tints: Vec<f32>,
    bark: bool,
}

/// What a season does to the colour a part gives the voxels.
enum Seasonal {
    /// It shows as in summer.
    Same,
    /// It shows with this picture, whose main colour has this luminance (linear): a
    /// gradient's light is measured against it, as against the summer colour's.
    Picture(Arc<TextureData>, f32),
    /// The season took it off: it gives no colour. A cell of nothing but such parts
    /// takes the colour of the bark it holds, or the bark of the plant.
    Gone,
}

/// The luminance of a linear colour, as the gradient's light measures it.
fn luminance(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]
}

/// The bark drawn beside the voxels, a triangle at a time with its wind.
struct Wood {
    triangles: Vec<WoodTriangle>,
    /// The triangles of each phase.
    of_phase: HashMap<u32, Vec<usize>>,
}

struct WoodTriangle {
    p: [Vec3; 3],
    sway: [f32; 3],
    limb: [Limb; 3],
    phase: u32,
}

impl Wood {
    fn of(plant: &Plant) -> Self {
        let mut triangles = Vec::new();
        for part in &plant.parts {
            // Beards hang from the wood and swing further down the strand: cubes rooted
            // on them would swing with the strand, not with the crown around them.
            if !matches!(part.material.texture, texture::TextureSpec::Bark { .. })
                || part.name == "beards"
            {
                continue;
            }
            let m = &part.mesh;
            for t in m.indices.as_chunks::<3>().0 {
                let i = t.map(|i| i as usize);
                triangles.push(WoodTriangle {
                    p: i.map(|i| Vec3::from_array(m.positions[i])),
                    sway: i.map(|i| m.wind[i][1]),
                    limb: i.map(|i| Limb(m.limb[i])),
                    phase: m.wind[i[0]][3].to_bits(),
                });
            }
        }
        let mut of_phase: HashMap<u32, Vec<usize>> = HashMap::new();
        for (k, t) in triangles.iter().enumerate() {
            of_phase.entry(t.phase).or_default().push(k);
        }
        Self {
            triangles,
            of_phase,
        }
    }

    /// The wind at `pos` of the bark (of `phase`, if given): the winds of the nearest
    /// points of its triangles, weighted by distance so that the nearest bark leads and
    /// the wind changes smoothly from one corner to the next. `soft` is the distance
    /// within which bark counts alike; bark beyond [`REACH`] times it counts not at all,
    /// so that much far bark cannot outweigh the bark beside `pos`. With none that near,
    /// the wind is that of the nearest bark.
    fn wind_at(&self, pos: Vec3, phase: Option<u32>, soft: f32) -> Option<Wind> {
        let all: Vec<usize>;
        let ks: &[usize] = match phase {
            Some(phase) => self.of_phase.get(&phase)?,
            None => {
                all = (0..self.triangles.len()).collect();
                &all
            }
        };
        let mut total = 0.0f64;
        let mut sway = 0.0f64;
        let mut limb = [0.0f64; 6];
        let mut phase_of_nearest = (f32::MAX, 0u32);
        let mut nearest = (f32::MAX, 0.0f32, [0.0f32; 6]);
        let reach2 = (REACH * soft) * (REACH * soft);
        for &k in ks {
            let t = &self.triangles[k];
            let w = closest_on_triangle(pos, t.p);
            let at = t.p[0] * w[0] + t.p[1] * w[1] + t.p[2] * w[2];
            let d2 = at.distance_squared(pos);
            if d2 < phase_of_nearest.0 {
                phase_of_nearest = (d2, t.phase);
            }
            if phase.is_none() {
                continue;
            }
            let sway_here = t.sway[0] * w[0] + t.sway[1] * w[1] + t.sway[2] * w[2];
            let limb_here: [f32; 6] = std::array::from_fn(|i| {
                t.limb[0].0[i] * w[0] + t.limb[1].0[i] * w[1] + t.limb[2].0[i] * w[2]
            });
            if d2 < nearest.0 {
                nearest = (d2, sway_here, limb_here);
            }
            if d2 >= reach2 {
                continue;
            }
            let taper = (1.0 - (d2 / reach2) as f64).powi(2);
            let weight = taper / ((d2 + soft * soft) as f64).powi(2);
            total += weight;
            sway += weight * sway_here as f64;
            for (l, here) in limb.iter_mut().zip(limb_here) {
                *l += weight * here as f64;
            }
        }
        match phase {
            // Only the phase is asked for: that of the nearest bark.
            None => {
                (!ks.is_empty()).then(|| Wind::new(0.0, 0.0, f32::from_bits(phase_of_nearest.1)))
            }
            Some(phase) if total > 0.0 => Some(
                Wind::new((sway / total) as f32, 0.0, f32::from_bits(phase))
                    .with_limb(Limb(limb.map(|l| (l / total) as f32))),
            ),
            Some(phase) => (!ks.is_empty()).then(|| {
                Wind::new(nearest.1, 0.0, f32::from_bits(phase)).with_limb(Limb(nearest.2))
            }),
        }
    }
}

/// The weights of the corners of `t` at the point of it nearest `p` (Ericson, Real-Time
/// Collision Detection, 5.1.5).
fn closest_on_triangle(p: Vec3, t: [Vec3; 3]) -> [f32; 3] {
    let [a, b, c] = t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let denom = 1.0 / (va + vb + vc).max(1e-20);
    let (v, w) = (vb * denom, vc * denom);
    [1.0 - v - w, v, w]
}

/// The voxels for the clusters `depth` orders up from the twigs, in no more than
/// `budget` triangles: on a grid of [`CELLS`] cells up the plant, or a coarser one
/// where that takes more. `None` where even the coarsest takes more, or there is
/// nothing to draw.
pub(crate) fn plan(
    spec: &PlantSpec,
    depth: u32,
    budget: usize,
    drawn: &Plant,
) -> Option<Arc<Plan>> {
    let (recording, parts) = cards::record(spec, depth, false)?;
    let height = parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter().map(|p| p[1]))
        .fold(0.0f32, f32::max)
        .max(0.01);
    let mut images: Vec<(texture::TextureSpec, texture::Paint, Arc<TextureData>)> = Vec::new();
    let mut sources = Vec::with_capacity(parts.len());
    let seasons = spec.params.seasons();
    let mut picture = |spec: &texture::TextureSpec, paint: texture::Paint| match images
        .iter()
        .find(|(s, p, _)| s == spec && *p == paint)
    {
        Some((_, _, image)) => image.clone(),
        None => {
            let image = Arc::new(texture::render_with(spec, &paint, 128));
            images.push((spec.clone(), paint, image.clone()));
            image
        }
    };
    for part in &parts {
        let look = spec.params.look().of(part.name);
        let season = match seasons.change(spec.kind(), part.name, &part.material.texture) {
            Change::Paint(texture) => Seasonal::Picture(
                picture(&texture, look.paint(&texture)),
                luminance(linear3(texture.main_color())),
            ),
            // A bare tree's voxels stand for its twigs: the bark in them gives their
            // colour, the leaves that fell none.
            Change::Drop => Seasonal::Gone,
            Change::Keep => Seasonal::Same,
        };
        let paint = look.paint(&part.material.texture);
        let image = picture(&part.material.texture, paint);
        let gradient = look.gradient.is_on().then(|| {
            (
                linear3(look.gradient.color),
                look.gradient.amount.clamp(0.0, 1.0),
                luminance(linear3(part.material.texture.main_color())),
            )
        });
        sources.push(Source {
            image: (*image).clone(),
            season,
            gradient,
            tints: look.tint(&part.mesh, height, &part.material.texture),
            bark: matches!(part.material.texture, texture::TextureSpec::Bark { .. }),
        });
    }
    // A grid with nothing on it may still have something on a coarser one: more leaves
    // fall in each cell. The last grid tried is exactly [`COARSEST`].
    let wood = Wood::of(drawn);
    let bark_colour = drawn
        .parts
        .iter()
        .find(|p| matches!(p.material.texture, texture::TextureSpec::Bark { .. }))
        .map_or([96, 72, 56], |p| {
            p.material
                .texture
                .main_color()
                .map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
        });
    let mut cells = CELLS;
    loop {
        if let Some(mut plan) = voxelize(
            &recording,
            &parts,
            &sources,
            &wood,
            linear3(bark_colour.map(|c| c as f32 / 255.0)),
            height / cells,
            budget,
        ) {
            plan.bark_colour = bark_colour;
            return Some(Arc::new(plan));
        }
        if cells <= COARSEST {
            return None;
        }
        cells = (cells * 0.8).max(COARSEST);
    }
}

/// The voxels on a grid of cubes `cell` metres across, `None` where they take more than
/// `budget` triangles.
fn voxelize(
    recording: &cards::Recording,
    parts: &[Part],
    sources: &[Source],
    wood: &Wood,
    bark: [f32; 3],
    cell: f32,
    budget: usize,
) -> Option<Plan> {
    // The grid is set half a cell aside across, so that a trunk standing at the origin
    // runs through the middles of cells: on their sides it fills two cells across, and
    // the narrow top of a conifer is a tower twice as wide as it is.
    let shift = Vec3::new(0.5, 0.0, 0.5) * cell;
    let cell_of = |p: Vec3| ((p + shift) / cell).floor().as_ivec3();

    // Sample every triangle of every cluster into the grid, a few points a cell.
    let mut grid: HashMap<IVec3, Fill> = HashMap::new();
    // The cells the wood drawn at this level runs through, with the phase that has the
    // most bark in each.
    let mut roots: HashMap<IVec3, u32> = HashMap::new();
    // Every cell the drawn bark runs through, however near its side: the trunk of the
    // bricks.
    let mut barked: HashSet<IVec3> = HashSet::new();
    {
        let mut bark: HashMap<IVec3, HashMap<u32, f32>> = HashMap::new();
        for t in &wood.triangles {
            let longest = (t.p[1] - t.p[0])
                .length()
                .max((t.p[2] - t.p[1]).length())
                .max((t.p[0] - t.p[2]).length());
            let n = ((longest / (0.2 * cell)).ceil() as usize).clamp(1, 128);
            // The bark area each of the (n + 1)(n + 2) / 2 samples stands for.
            let area = (0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() + 1e-9)
                / ((n + 1) * (n + 2) / 2) as f32;
            for i in 0..=n {
                for j in 0..=n - i {
                    let (a, b) = (i as f32 / n as f32, j as f32 / n as f32);
                    let at = t.p[0] * (1.0 - a - b) + t.p[1] * a + t.p[2] * b;
                    // Only bark well inside a cell holds it: bark grazing a cell's side
                    // parts from the cube in the wind.
                    barked.insert(cell_of(at));
                    let local = (at + shift) / cell;
                    let inside = local - local.floor();
                    if inside.min_element() < DEEP || inside.max_element() > 1.0 - DEEP {
                        continue;
                    }
                    *bark
                        .entry(cell_of(at))
                        .or_default()
                        .entry(t.phase)
                        .or_default() += area;
                }
            }
        }
        for (c, phases) in bark {
            let phase = phases
                .into_iter()
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(phase, _)| phase);
            if let Some(phase) = phase {
                roots.insert(c, phase);
            }
        }
    }
    // The densest cell of every cluster, filled before the rest: filling by density
    // alone leaves out the small, sparse branches at the top of a conifer and the ends
    // of the long ones, which make its outline.
    let mut seeds: Vec<(IVec3, f32)> = Vec::new();
    for cluster in &recording.clusters {
        if cluster.ranges.is_empty() {
            continue;
        }
        let mut own: HashMap<IVec3, f32> = HashMap::new();
        for &(part, start, end) in &cluster.ranges {
            let mesh = &parts[part].mesh;
            let source = &sources[part];
            for t in mesh.indices[start..end].as_chunks::<3>().0 {
                let p = t.map(|i| Vec3::from_array(mesh.positions[i as usize]));
                let uv = t.map(|i| Vec2::from_array(mesh.uvs[i as usize]));
                let tint = t.map(|i| source.tints.get(i as usize).copied().unwrap_or(0.0));
                let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
                if area <= 1e-12 {
                    continue;
                }
                let longest = (p[1] - p[0])
                    .length()
                    .max((p[2] - p[1]).length())
                    .max((p[0] - p[2]).length());
                // The middles of the n² small triangles the triangle splits into, no
                // further apart than half a cell.
                let n = ((longest / (0.5 * cell)).ceil() as usize).clamp(2, 64);
                let weight = area / (n * n) as f32;
                let mut put = |a: f32, b: f32| {
                    let w = [1.0 - a - b, a, b];
                    let at = p[0] * w[0] + p[1] * w[1] + p[2] * w[2];
                    let texel = sample(&source.image, uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2]);
                    if source.image.masked && texel[3] < 128 {
                        return;
                    }
                    // `own` is the luminance of the main colour of the picture the
                    // texel comes from: the summer one, or the season's. The gradient's
                    // light is the texel against it, as the cards' bake measures it.
                    let shade = |texel: [u8; 4], own: f32| {
                        let mut rgb =
                            [texel[0], texel[1], texel[2]].map(|c| linear(c as f32 / 255.0));
                        if let Some((colour, amount, _)) = source.gradient {
                            let k = (tint[0] * w[0] + tint[1] * w[1] + tint[2] * w[2])
                                .clamp(0.0, 1.0)
                                * amount;
                            let light = ((0.3 * rgb[0] + 0.55 * rgb[1] + 0.15 * rgb[2])
                                / own.max(0.004))
                            .clamp(0.55, 1.5);
                            for i in 0..3 {
                                rgb[i] += (colour[i] * light - rgb[i]) * k;
                            }
                        }
                        rgb
                    };
                    let summer = source.gradient.map_or(0.0, |g| g.2);
                    let rgb = shade(texel, summer);
                    let turned = match &source.season {
                        Seasonal::Same => Some(rgb),
                        Seasonal::Picture(image, own) => Some(shade(
                            sample(image, uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2]),
                            *own,
                        )),
                        Seasonal::Gone => None,
                    };
                    let fill = grid.entry(cell_of(at)).or_default();
                    let shown = if source.bark {
                        fill.wood = true;
                        weight * BARK_COLOUR
                    } else {
                        fill.area += weight;
                        *own.entry(cell_of(at)).or_default() += weight;
                        weight
                    };
                    fill.weight += shown;
                    for i in 0..3 {
                        fill.colour[i] += rgb[i] * shown;
                    }
                    if let Some(turned) = turned {
                        fill.turned_weight += shown;
                        for i in 0..3 {
                            fill.turned[i] += turned[i] * shown;
                        }
                    }
                };
                let step = 1.0 / n as f32;
                for i in 0..n {
                    for j in 0..n - i {
                        put((i as f32 + 1.0 / 3.0) * step, (j as f32 + 1.0 / 3.0) * step);
                        if i + j + 1 < n {
                            put((i as f32 + 2.0 / 3.0) * step, (j as f32 + 2.0 / 3.0) * step);
                        }
                    }
                }
            }
        }
        let densest = own.into_iter().max_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then((b.0.x, b.0.y, b.0.z).cmp(&(a.0.x, a.0.y, a.0.z)))
        });
        seeds.extend(densest);
    }
    if grid.is_empty() || wood.triangles.is_empty() {
        return None;
    }

    // The cells filled: the densest first, until they hide as much as the leaves do.
    let mut dense: Vec<(IVec3, f32)> = grid
        .iter()
        .filter(|(_, f)| f.area > 0.0)
        .map(|(c, f)| (*c, f.area))
        .collect();
    dense.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then((a.0.x, a.0.y, a.0.z).cmp(&(b.0.x, b.0.y, b.0.z)))
    });
    let face = cell * cell;
    let hidden: f32 = dense.iter().map(|(_, area)| (0.5 * area).min(face)).sum();
    let mut filled: HashSet<IVec3> = HashSet::new();
    let mut covered = 0.0;
    for (c, _) in &seeds {
        if filled.insert(*c) {
            covered += face;
        }
    }
    for (c, _) in &dense {
        if covered >= FULLNESS * hidden {
            break;
        }
        if filled.insert(*c) {
            covered += face;
        }
    }

    // Every group of touching cells has to hang on the plant: on a cell a branch that
    // is still drawn runs well inside, or through a chain of cells the cluster's bark
    // runs through.
    let neighbours = |c: IVec3| {
        (-1..=1).flat_map(move |dx| {
            (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| c + IVec3::new(dx, dy, dz)))
        })
    };
    let mut kept: HashSet<IVec3> = HashSet::new();
    let mut seen: HashSet<IVec3> = HashSet::new();
    let mut order: Vec<IVec3> = filled.iter().copied().collect();
    order.sort_by_key(|c| (c.x, c.y, c.z));
    let mut loose: Vec<Vec<IVec3>> = Vec::new();
    for &start in &order {
        if !seen.insert(start) {
            continue;
        }
        let mut group = vec![start];
        let mut next = 0;
        while next < group.len() {
            let c = group[next];
            next += 1;
            for n in neighbours(c) {
                if filled.contains(&n) && seen.insert(n) {
                    group.push(n);
                }
            }
        }
        if group.iter().any(|c| roots.contains_key(c)) {
            kept.extend(group);
        } else {
            loose.push(group);
        }
    }
    // The loose groups, in order, find their way along the bark to a branch or a group
    // that already hangs on one. A group an earlier one's way ran through hangs on it.
    for group in loose {
        if group.iter().any(|c| kept.contains(c)) {
            kept.extend(group);
            continue;
        }
        let mut from: HashMap<IVec3, IVec3> = group.iter().map(|&c| (c, c)).collect();
        let mut queue: std::collections::VecDeque<IVec3> = group.iter().copied().collect();
        let mut reached = None;
        'search: while let Some(c) = queue.pop_front() {
            for n in neighbours(c) {
                if from.contains_key(&n) {
                    continue;
                }
                let on_wood = roots.contains_key(&n) || kept.contains(&n);
                if !on_wood && !grid.get(&n).is_some_and(|f| f.wood) {
                    continue;
                }
                from.insert(n, c);
                if on_wood {
                    reached = Some(n);
                    break 'search;
                }
                queue.push_back(n);
            }
        }
        // A group no bark leads from is left out.
        let Some(mut c) = reached else {
            continue;
        };
        kept.extend(group.iter().copied());
        loop {
            kept.insert(c);
            let back = from[&c];
            if back == c {
                break;
            }
            c = back;
        }
    }
    if kept.is_empty() {
        return None;
    }

    // A colour for every kept cell, the same ones shared.
    let mut cells: Vec<IVec3> = kept.iter().copied().collect();
    cells.sort_by_key(|c| (c.x, c.y, c.z));
    let mut colours: Vec<[u8; 3]> = Vec::new();
    let mut index_of: HashMap<[u8; 3], usize> = HashMap::new();
    let mut colour_of: HashMap<IVec3, usize> = HashMap::new();
    let mut sum = [0.0f32; 3];
    // A cell with bark only (one that ties a group to the wood) takes the colour of
    // the leaves around it: from far away it is part of the crown, not a block of wood.
    let leafy = |c: &IVec3| grid.get(c).filter(|f| f.area > 0.0);
    let mut everything = Fill::default();
    // In a fixed order: the sum of floats depends on it, and the same seed has to give
    // the same colours.
    for f in dense.iter().map(|(c, _)| &grid[c]) {
        everything.weight += f.weight;
        everything.turned_weight += f.turned_weight;
        for i in 0..3 {
            everything.colour[i] += f.colour[i];
            everything.turned[i] += f.turned[i];
        }
    }
    // The season's colour of each cell, summed by its place in the palette.
    let seasonal = sources.iter().any(|s| !matches!(s.season, Seasonal::Same));
    let mut turned: Vec<([f32; 3], f32)> = Vec::new();
    for c in &cells {
        let mut fill = Fill::default();
        let own = leafy(c);
        for n in neighbours(*c).filter(|n| own.is_none() || n == c) {
            if let Some(f) = leafy(&n).filter(|_| kept.contains(&n)) {
                fill.weight += f.weight;
                fill.turned_weight += f.turned_weight;
                for i in 0..3 {
                    fill.colour[i] += f.colour[i];
                    fill.turned[i] += f.turned[i];
                }
            }
        }
        // A cell on a branch with no leaves around it is many times thicker than the
        // branch: it takes the colour of the leaves of the whole plant, not the bark's.
        if fill.weight <= 0.0 {
            fill.weight = everything.weight;
            fill.colour = everything.colour;
            fill.turned_weight = everything.turned_weight;
            fill.turned = everything.turned;
        }
        let rgb = fill.colour.map(|v| v / fill.weight.max(1e-12));
        let shown = match () {
            _ if !seasonal => rgb,
            _ if fill.turned_weight > 0.0 => fill.turned.map(|v| v / fill.turned_weight),
            // Everything around it fell: the plant's bark.
            _ => bark,
        };
        for i in 0..3 {
            sum[i] += shown[i];
        }
        // Close colours are one: a level of a few hundred cells needs no more.
        let quantised = rgb.map(|v| ((srgb(v) * 255.0 + 0.5) as u8) & 0xfc);
        let index = *index_of.entry(quantised).or_insert_with(|| {
            colours.push(quantised);
            colours.len() - 1
        });
        colour_of.insert(*c, index);
        if seasonal {
            turned.resize(colours.len(), ([0.0; 3], 0.0));
            for i in 0..3 {
                turned[index].0[i] += shown[i];
            }
            turned[index].1 += 1.0;
        }
    }
    // In another season each place in the palette takes the mean of its cells'
    // colours in that season.
    if seasonal {
        for (colour, (total, count)) in colours.iter_mut().zip(&turned) {
            *colour = total.map(|v| (srgb(v / count.max(1.0)) * 255.0 + 0.5) as u8);
        }
    }
    let count = cells.len() as f32;
    let average = sum.map(|v| srgb(v / count));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    colours.hash(&mut hasher);
    let palette = VoxelPalette(Arc::new(Palette {
        colours,
        average,
        id: hasher.finish(),
    }));

    // Every cell sways with the drawn bark it hangs on. Stems that swing apart (the
    // stems of a bush each have a phase of their own) would draw out the cubes between
    // them, so each phase is a shell of its own: cells share corners only within one,
    // and a face is built where a cell meets another phase as well as where it meets
    // the air.
    // The wind of the drawn bark (of `phase`) around a corner: it moves with the wood
    // beside it. Blended over a cell and a half: nearer, neighbouring bark triangles
    // with limbs that differ draw the cubes out; much further, far bark outweighs the
    // bark a cube holds on to and it parts from it.
    let nearest = |pos: Vec3, phase: Option<u32>| wood.wind_at(pos, phase, 1.5 * cell);
    // A phase spreads from the cells its bark runs through to the cells nearest
    // them, so every shell holds on to wood of its own.
    let mut phase_of: HashMap<IVec3, u32> = HashMap::new();
    let mut queue: std::collections::VecDeque<IVec3> = std::collections::VecDeque::new();
    for &c in &cells {
        if let Some(&phase) = roots.get(&c) {
            phase_of.insert(c, phase);
            queue.push_back(c);
        }
    }
    while let Some(c) = queue.pop_front() {
        let phase = phase_of[&c];
        for n in neighbours(c) {
            if kept.contains(&n) && !phase_of.contains_key(&n) {
                phase_of.insert(n, phase);
                queue.push_back(n);
            }
        }
    }
    for &c in &cells {
        phase_of.entry(c).or_insert_with(|| {
            nearest((c.as_vec3() + 0.5) * cell - shift, None).map_or(0, |w| w.phase.to_bits())
        });
    }

    // The faces between a kept cell and an empty one, or one of another phase.
    let axes = [IVec3::X, IVec3::Y, IVec3::Z];
    let mut faces: Vec<(IVec3, IVec3, [IVec3; 4])> = Vec::new();
    for &c in &cells {
        for a in 0..3 {
            for positive in [true, false] {
                let out = if positive { axes[a] } else { -axes[a] };
                if phase_of.get(&(c + out)) == Some(&phase_of[&c]) {
                    continue;
                }
                let (u, v) = if positive {
                    (axes[(a + 1) % 3], axes[(a + 2) % 3])
                } else {
                    (axes[(a + 2) % 3], axes[(a + 1) % 3])
                };
                let base = if positive { c + axes[a] } else { c };
                faces.push((c, out, [base, base + u, base + u + v, base + v]));
            }
        }
    }
    // Two triangles a face: over the budget, the winds need not be worked out.
    if faces.len() * 2 > budget {
        return None;
    }
    let mut corner_normal: HashMap<(IVec3, u32), Vec3> = HashMap::new();
    for (c, out, corners) in &faces {
        for corner in corners {
            *corner_normal.entry((*corner, phase_of[c])).or_default() += out.as_vec3();
        }
    }
    let middle =
        cells.iter().map(|c| c.as_vec3() + 0.5).sum::<Vec3>() / cells.len() as f32 * cell - shift;
    let mut corner_wind: HashMap<(IVec3, u32), Wind> = HashMap::new();
    let mut shared: HashMap<(IVec3, u32, usize), u32> = HashMap::new();
    let mut vertices = Vec::with_capacity(faces.len() * 4);
    let mut indices = Vec::with_capacity(faces.len() * 6);
    for (c, _, corners) in &faces {
        let colour = colour_of[c];
        let phase = phase_of[c];
        let uv = palette.uv(colour);
        let at = corners.map(|corner| {
            *shared.entry((corner, phase, colour)).or_insert_with(|| {
                let pos = corner.as_vec3() * cell - shift;
                let round = corner_normal[&(corner, phase)].normalize_or_zero();
                let out = (pos - middle).normalize_or(Vec3::Y);
                let normal = (out * CROWN_NORMAL + round * (1.0 - CROWN_NORMAL)).normalize_or(out);
                let wind = *corner_wind.entry((corner, phase)).or_insert_with(|| {
                    nearest(pos, Some(phase)).unwrap_or(Wind::new(0.0, 0.0, 0.0))
                });
                vertices.push((pos, normal, uv, wind));
                vertices.len() as u32 - 1
            })
        });
        indices.extend_from_slice(&[at[0], at[1], at[2], at[0], at[2], at[3]]);
    }
    let mut bark: Vec<IVec3> = barked.into_iter().filter(|c| !kept.contains(c)).collect();
    bark.sort_by_key(|c| (c.x, c.y, c.z));
    Some(Plan {
        palette,
        vertices,
        indices,
        cells: cells.iter().map(|c| (*c, colour_of[c])).collect(),
        bark,
        bark_colour: [0; 3],
        cell,
        shift,
        middle,
    })
}

/// The voxels of a level as 4×4×4 bricks, for a renderer that traces them instead of
/// drawing cubes of triangles (see `NANITE_PLAN.md`). In the plant's own space.
#[derive(Clone, Debug, PartialEq)]
pub struct Bricks {
    /// Edge of a cell of the finest copy, in metres; each next copy's cells are twice
    /// as large.
    pub cell: f32,
    /// Where cell (0, 0, 0) of every copy starts.
    pub origin: Vec3,
    /// The middle of the crown: the light treats the crown as one mass rounded about it.
    pub middle: Vec3,
    /// The finest copy first, down to one whose cells fit in a brick or two.
    pub levels: Vec<BrickLevel>,
}

/// One copy of [`Bricks`].
#[derive(Clone, Debug, PartialEq, Default)]
pub struct BrickLevel {
    pub bricks: Vec<Brick>,
    /// sRGB colours of the filled cells, brick after brick, each brick's in the order
    /// of its mask's bits.
    pub colours: Vec<[u8; 3]>,
}

/// 4×4×4 cells: bit `x + 4y + 16z` of `mask` is cell (x, y, z) of the brick, which
/// starts at cell `4 * at` of its copy. Its filled cells' colours start at `first`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brick {
    pub at: IVec3,
    pub mask: u64,
    pub first: u32,
}

impl BrickLevel {
    fn of(cells: &[(IVec3, [f32; 3])]) -> Self {
        let mut by_brick: std::collections::BTreeMap<(i32, i32, i32), Vec<(u32, [f32; 3])>> =
            std::collections::BTreeMap::new();
        for (c, colour) in cells {
            let at = c.div_euclid(IVec3::splat(4));
            let l = *c - at * 4;
            let bit = (l.x + 4 * l.y + 16 * l.z) as u32;
            by_brick
                .entry((at.x, at.y, at.z))
                .or_default()
                .push((bit, *colour));
        }
        let mut level = BrickLevel::default();
        for ((x, y, z), mut filled) in by_brick {
            filled.sort_by_key(|(bit, _)| *bit);
            level.bricks.push(Brick {
                at: IVec3::new(x, y, z),
                mask: filled.iter().fold(0u64, |m, (bit, _)| m | 1 << bit),
                first: level.colours.len() as u32,
            });
            level.colours.extend(
                filled
                    .iter()
                    .map(|(_, c)| c.map(|v| (srgb(v) * 255.0 + 0.5) as u8)),
            );
        }
        level
    }
}

/// A cell of a coarser copy is filled where two or more of its eight are, or where one
/// is and nothing around it is: the outline of a thin spire stays, and a crown does not
/// grow fatter with every copy.
fn coarser(cells: &[(IVec3, [f32; 3])]) -> Vec<(IVec3, [f32; 3])> {
    let mut merged: std::collections::BTreeMap<(i32, i32, i32), (u32, [f32; 3])> =
        std::collections::BTreeMap::new();
    for (c, colour) in cells {
        let p = c.div_euclid(IVec3::splat(2));
        let entry = merged.entry((p.x, p.y, p.z)).or_insert((0, [0.0; 3]));
        entry.0 += 1;
        for i in 0..3 {
            entry.1[i] += colour[i];
        }
    }
    let many: HashSet<(i32, i32, i32)> = merged
        .iter()
        .filter(|(_, (n, _))| *n >= 2)
        .map(|(k, _)| *k)
        .collect();
    merged
        .into_iter()
        .filter(|((x, y, z), (n, _))| {
            // Or alone: no well filled cell around it.
            *n >= 2
                || (-1..=1).all(|dx| {
                    (-1..=1).all(|dy| (-1..=1).all(|dz| !many.contains(&(x + dx, y + dy, z + dz))))
                })
        })
        .map(|((x, y, z), (n, sum))| (IVec3::new(x, y, z), sum.map(|v| v / n as f32)))
        .collect()
}

impl Plan {
    /// The cells of this plan, with the trunk, as bricks: a copy for every halving of
    /// the cells, until the whole plant is at most four cells high.
    pub(super) fn bricks(&self) -> Bricks {
        let colours = &self.palette.0.colours;
        let mut cells: Vec<(IVec3, [f32; 3])> = self
            .cells
            .iter()
            .map(|(c, i)| (*c, colours[*i].map(|v| linear(v as f32 / 255.0))))
            .collect();
        // A trunk is about half as wide as the cell it runs through: half its light.
        let bark = self.bark_colour.map(|v| 0.5 * linear(v as f32 / 255.0));
        cells.extend(self.bark.iter().map(|c| (*c, bark)));
        cells.sort_by_key(|(c, _)| (c.x, c.y, c.z));
        let mut levels = vec![BrickLevel::of(&cells)];
        loop {
            let (lo, hi) = cells.iter().fold(
                (IVec3::splat(i32::MAX), IVec3::splat(i32::MIN)),
                |(lo, hi), (c, _)| (lo.min(*c), hi.max(*c)),
            );
            if cells.is_empty() || (hi - lo).max_element() < 4 || levels.len() >= 8 {
                break;
            }
            cells = coarser(&cells);
            levels.push(BrickLevel::of(&cells));
        }
        Bricks {
            cell: self.cell,
            origin: -self.shift,
            middle: self.middle,
            levels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nearest point found by sampling `t` finely, as the distance to `p`.
    fn nearest_by_sampling(p: Vec3, t: [Vec3; 3]) -> f32 {
        let n = 400;
        let mut best = f32::MAX;
        for i in 0..=n {
            for j in 0..=n - i {
                let (a, b) = (i as f32 / n as f32, j as f32 / n as f32);
                let at = t[0] * (1.0 - a - b) + t[1] * a + t[2] * b;
                best = best.min(at.distance(p));
            }
        }
        best
    }

    #[test]
    fn closest_on_triangle_finds_the_nearest_point() {
        // A small fixed generator: the test needs varied points, not a plant's dice.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 24) as f32 * 4.0 - 2.0
        };
        let mut triangles: Vec<[Vec3; 3]> = vec![
            // Degenerate: a line, and a point.
            [Vec3::ZERO, Vec3::X, Vec3::X * 2.0],
            [Vec3::ONE; 3],
        ];
        for _ in 0..40 {
            triangles.push(std::array::from_fn(|_| Vec3::new(next(), next(), next())));
        }
        for t in triangles {
            for _ in 0..25 {
                let p = Vec3::new(next(), next(), next()) * 1.5;
                let w = closest_on_triangle(p, t);
                assert!(w.iter().all(|w| (-1e-4..=1.0 + 1e-4).contains(w)), "{w:?}");
                assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{w:?}");
                let at = t[0] * w[0] + t[1] * w[1] + t[2] * w[2];
                let sampled = nearest_by_sampling(p, t);
                assert!(
                    at.distance(p) <= sampled + 1e-3,
                    "{p} on {t:?}: {} against {sampled}",
                    at.distance(p)
                );
            }
        }
    }
}
