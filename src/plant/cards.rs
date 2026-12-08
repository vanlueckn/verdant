//! Cards: at a far level of detail, a small branch with everything it carries (its own
//! branches, twigs, leaves, blossoms, fruits and organs) is drawn as a few flat cards
//! with pictures of it, instead of thousands of triangles.
//!
//! This borrows the idea of clusters from virtual geometry (Nanite and its kin): the
//! plant is a hierarchy, every branch of a chosen order is a cluster, and a coarse level
//! replaces whole clusters with something that looks the same from far away. A level
//! further out picks a lower order, so its clusters are bigger and fewer.
//!
//! The pictures are not drawn by hand. The full plant is grown once more with a
//! [`Recording`] on, which notes which triangles each cluster built; [`plan`] lays a
//! card through each cluster and keeps those triangles in card space, and [`render`]
//! draws them into one atlas when a texture is asked for. The cards of a cluster are a
//! billboard cloud (Décoret et al., 2003): each takes the triangles that lie close to
//! its plane, so every leaf is drawn once and near where it is. Each card shows only
//! its own cluster, so a level with cards is still the same plant with less.
//!
//! Every card goes through a joint of the branch it stands for, and that point takes
//! the joint's wind, so it is fixed to the wood and moves with it: nothing floats.
//! Each corner takes the wind of the joint nearest to it, with a little flutter.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::Arc,
};

use bevy::math::{Quat, Vec2, Vec3};

use super::{Builder, Lod, MaterialSpec, Part, PlantKind, PlantSpec, build, season::Change};
use crate::{
    meshdata::{Anchor, MeshData, TubePoint, Wind},
    rng::Rng,
    texture::{self, Paint, Rgb, TextureData, TextureSpec},
};

/// The name of the part the cards are built into.
pub(crate) const PART: &str = "cards";

/// How far a card's corners flutter, as for a leaf's tip.
const CARD_FLUTTER: f32 = 0.4;

/// The share of the atlas the pictures cover; the rest is the gaps between them.
const ATLAS_FILL: f32 = 0.6;

/// How far from its card a part may lie and still be drawn on it, as a share of the
/// cluster's size. Smaller keeps the picture truer from the side, with more cards.
const CARD_DEPTH: f32 = 0.08;

/// The most cards one cluster is drawn with.
const MOST_CARDS: usize = 6;

/// A further card is laid only while the best plane left scores at least this share of
/// the cluster's area. The score is weighted (a leaf by how much of it the plane shows,
/// wood less), so leftovers seen edge-on, or wood alone, need more area than this.
const LEAST_SHARE: f32 = 0.03;

/// How many joints of a cluster's branch are tried as the point a card goes through.
const JOINTS_TRIED: usize = 8;

/// A leaf is turned towards its card until the card shows at least this share of it.
/// Pressed flat onto a card it stands across, a leaf was a streak where the full plant
/// has a leaf.
const LEAST_SHOWN: f32 = 0.6;

/// A thin piece larger than this share of its cluster (a hanging strand) is not turned:
/// its far end would move too far.
const TURNED_SIZE: f32 = 0.25;

/// The most cards one ring of a conifer's branches gets before the views: further away
/// a whole ring is one cluster, and what its one plane leaves bare its views show.
const RING_CARDS: usize = 1;

/// A direction gets a card of its own when the cards laid so far show less of the
/// cluster from there than it shows by this share of its fullest view.
const VIEW_SHARE: f32 = 0.25;

/// The most cards one cluster of a conifer gets for views the others leave bare.
const MOST_VIEWS: usize = 2;

/// The order of branch whose branches and foliage a level with `depth` cards draws as
/// cards, on a plant with `levels` orders of branches: `depth` orders up from the
/// twigs, never the stems themselves. `None` where there are no cards.
pub(crate) fn cluster_level(depth: u32, levels: u32) -> Option<u32> {
    if depth == 0 || levels < 2 {
        return None;
    }
    Some(levels.saturating_sub(depth).max(1))
}

/// What the recording pass noted about one cluster.
pub(crate) struct Recorded {
    /// The joints of the branch the cluster grows from, with their wind.
    pub(super) joints: Vec<TubePoint>,
    pub(super) phase: f32,
    /// The middle of the crown: cards face away from it.
    crown: Vec3,
    /// How many indices every part had when the cluster began.
    starts: Vec<usize>,
    /// The triangles the cluster built: part, first index, end.
    pub(super) ranges: Vec<(usize, usize, usize)>,
    /// Shed, or left out: nothing of it was built.
    muted: bool,
}

/// Turned on in a [`Builder`] to note the triangles of every cluster.
pub(crate) struct Recording {
    depth: u32,
    /// A conifer's rings of branches are the clusters, not its branches.
    rings: bool,
    pub(super) clusters: Vec<Recorded>,
}

/// The cards of a level: the atlas they share and the cards of every cluster, in the
/// order the plant grows its clusters.
pub(crate) struct Plan {
    atlas: CardAtlas,
    clusters: Vec<Vec<Card>>,
}

/// One card: four corners and the point on the branch it is fixed at, whose triangles
/// fan out from it.
struct Card {
    /// Corners, then the anchor.
    vertices: [(Vec3, Vec2, Wind); 5],
    normal: Vec3,
}

impl Card {
    fn emit(&self, mesh: &mut MeshData) {
        let first = mesh.positions.len() as u32;
        for &(pos, uv, wind) in &self.vertices {
            mesh.vertex(pos, self.normal, uv, wind);
        }
        mesh.anchors.push(Anchor {
            pos: self.vertices[4].0,
            thick: false,
        });
        for i in 0..4 {
            mesh.triangle(first + 4, first + i, first + (i + 1) % 4);
        }
    }
}

/// The picture of all the cards of a level, drawn when a texture is asked for.
#[derive(Clone)]
pub struct CardAtlas(Arc<Bake>);

impl PartialEq for CardAtlas {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.id == other.0.id
    }
}

impl std::fmt::Debug for CardAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "CardAtlas({:016x}, {} triangles)",
            self.0.id,
            self.0.tris.len()
        )
    }
}

impl CardAtlas {
    /// The colour the atlas is on the whole.
    pub fn main_color(&self) -> Rgb {
        self.0.average
    }

    /// How many triangles of the full plant its pictures show.
    pub fn triangles(&self) -> usize {
        self.0.tris.len()
    }

    /// The picture, `size` pixels square, see [`render`].
    pub fn render(&self, size: u32) -> TextureData {
        render(self, size)
    }
}

/// What the atlas is drawn from.
struct Bake {
    sources: Vec<Source>,
    tris: Vec<BakeTri>,
    /// Each card's triangles and where its picture lies in the atlas.
    tiles: Vec<Tile>,
    average: Rgb,
    /// A conifer's: its needles are thinner than a pixel, so [`render`] raises the
    /// pictures' alpha until as many pixels pass the cut as the needles cover.
    keep_coverage: bool,
    /// Two bakes with the same id are the same picture.
    id: u64,
}

/// One card's picture: its triangles and its rectangle in the atlas, 0 to 1.
struct Tile {
    tris: std::ops::Range<usize>,
    origin: Vec2,
    size: Vec2,
}

/// One texture the cluster triangles were drawn with.
struct Source {
    spec: TextureSpec,
    paint: Paint,
    /// The gradient along the plant (linear colour, how much the far end takes, how
    /// light the part's own colour is), as the shader applies it.
    gradient: Option<([f32; 3], f32, f32)>,
}

/// One triangle of the full plant, in the atlas.
struct BakeTri {
    /// Where it lies in the atlas, 0 to 1, y down.
    xy: [Vec2; 3],
    /// How far in front of the card's plane, metres: the nearer one wins.
    depth: [f32; 3],
    uv: [Vec2; 3],
    /// Its normal in the card's frame: x along the picture, y up it, z out of it.
    normal: [Vec3; 3],
    tint: [f32; 3],
    source: u32,
}

impl Builder {
    /// The order of branch drawn as cards (or recorded for them) on a plant with
    /// `levels` orders of branches.
    pub(crate) fn cluster_level(&self, levels: u32) -> Option<u32> {
        let depth = match &self.recording {
            Some(recording) => recording.depth,
            None => self.lod.cards,
        };
        cluster_level(depth, levels)
    }

    /// Whether a conifer's clusters are its rings of branches at this level: where
    /// cards go two orders up, a ring and all its branches carry are drawn by cards
    /// fixed to the trunk. Voxels stay with the branches.
    pub(crate) fn ring_level(&self) -> bool {
        match &self.recording {
            Some(recording) => recording.rings,
            None => self.lod.rings && !self.lod.voxels,
        }
    }

    /// Called on a branch of the cluster order once its own wood is built, before what
    /// grows from it. Returns whether what follows is drawn by cards: then the caller
    /// grows it muted. `joints` is the branch's path, `phase` its wind phase.
    pub(crate) fn begin_cluster(&mut self, joints: &[TubePoint], phase: f32, crown: Vec3) -> bool {
        let index = self.clusters as usize;
        self.clusters += 1;
        if let Some(recording) = &mut self.recording {
            recording.clusters.push(Recorded {
                joints: joints.to_vec(),
                phase,
                crown,
                starts: self.parts.iter().map(|p| p.mesh.indices.len()).collect(),
                ranges: Vec::new(),
                muted: self.muted,
            });
            return false;
        }
        // Voxels for the whole plant are added once it is grown.
        if self.voxels {
            return true;
        }
        let Some(plan) = self.cards.clone() else {
            return false;
        };
        if let Some(cards) = plan.clusters.get(index)
            && !cards.is_empty()
        {
            let atlas = plan.atlas.clone();
            let mesh = self.part(PART, || material(atlas));
            for card in cards {
                card.emit(mesh);
            }
        }
        true
    }

    /// Whether voxels stand in for the clusters at this level. They are made from the
    /// full plant, every cluster of it, so a plant thins out none of its clusters then.
    pub(crate) fn voxel_level(&self) -> bool {
        self.voxels
    }

    /// Where the cards of the cluster begun last are fixed to its branch: joints of
    /// its path. Empty when cards don't draw it.
    pub(crate) fn cluster_anchors(&self) -> Vec<Vec3> {
        let (Some(plan), Some(index)) = (&self.cards, self.clusters.checked_sub(1)) else {
            return Vec::new();
        };
        plan.clusters
            .get(index as usize)
            .map(|cards| cards.iter().map(|card| card.vertices[4].0).collect())
            .unwrap_or_default()
    }

    /// Called after everything that grows from a cluster's branch.
    pub(crate) fn end_cluster(&mut self) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        let Some(cluster) = recording.clusters.last_mut() else {
            return;
        };
        if cluster.muted {
            return;
        }
        for (i, part) in self.parts.iter().enumerate() {
            let start = cluster.starts.get(i).copied().unwrap_or(0);
            let end = part.mesh.indices.len();
            if end > start {
                cluster.ranges.push((i, start, end));
            }
        }
    }
}

fn material(atlas: CardAtlas) -> MaterialSpec {
    MaterialSpec {
        texture: TextureSpec::Cards(atlas),
        roughness: 0.7,
        thin: true,
        glow: Default::default(),
        look: Default::default(),
    }
}

/// The full plant grown once more, noting the triangles of every cluster of the order
/// `depth` picks: what each cluster built, and the parts it built them into.
pub(crate) fn record(spec: &PlantSpec, depth: u32, rings: bool) -> Option<(Recording, Vec<Part>)> {
    let mut builder = Builder {
        lod: Lod::FULL,
        look: *spec.params.look(),
        recording: Some(Recording {
            depth,
            rings,
            clusters: Vec::new(),
        }),
        ..Builder::default()
    };
    let mut rng = Rng::new(spec.seed as u64 ^ ((spec.kind() as u64) << 40));
    build(spec, &mut rng, &mut builder);
    let recording = builder.recording.take()?;
    Some((recording, std::mem::take(&mut builder.parts)))
}

/// Grows the full plant of `spec` once more, noting what every cluster of the order
/// `depth` cards stand for builds (each ring of a conifer's branches, with `rings`),
/// and lays the cards over them.
pub(crate) fn plan(spec: &PlantSpec, depth: u32, rings: bool) -> Option<Arc<Plan>> {
    // The levels of one plant are grown one after another, and two levels with the same
    // clusters have the same cards: the last plan is kept, so they share it and its
    // atlas instead of growing the plant and laying the cards once more.
    thread_local! {
        static LAST: std::cell::RefCell<Option<(PlantSpec, u32, bool, Option<Arc<Plan>>)>> =
            const { std::cell::RefCell::new(None) };
    }
    if let Some(plan) = LAST.with_borrow(|last| match last {
        Some((s, d, r, plan)) if *d == depth && *r == rings && s == spec => Some(plan.clone()),
        _ => None,
    }) {
        return plan;
    }
    let plan = lay(spec, depth, rings);
    LAST.set(Some((spec.clone(), depth, rings, plan.clone())));
    plan
}

/// [`plan`], laid afresh.
fn lay(spec: &PlantSpec, depth: u32, rings: bool) -> Option<Arc<Plan>> {
    let rings = rings && spec.kind() == PlantKind::Conifer;
    // A ring is seen whole from above and from its sides: one plane and its views.
    let most_cards = if rings { RING_CARDS } else { MOST_CARDS };
    // Only a conifer's branches are flat enough to leave a view bare; trees and bushes
    // keep the cards they had before view cards.
    let most_views = if spec.kind() == PlantKind::Conifer {
        MOST_VIEWS
    } else {
        0
    };
    let (recording, parts) = record(spec, depth, rings)?;
    let parts = &parts;
    let height = parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter().map(|p| p[1]))
        .fold(0.0f32, f32::max)
        .max(0.01);

    // The textures of the parts, as `grow` paints them.
    let mut sources: Vec<Source> = Vec::new();
    let mut source_of = Vec::with_capacity(parts.len());
    let mut tints = Vec::with_capacity(parts.len());
    // The season changes the pictures and leaves out what it takes off; where the
    // cards lie and what they hold on to stays the summer's.
    let seasons = spec.params.seasons();
    let mut dropped = Vec::with_capacity(parts.len());
    for part in parts {
        let look = spec.params.look().of(part.name);
        let (texture, drop) = match seasons.change(spec.kind(), part.name, &part.material.texture) {
            Change::Paint(texture) => (texture, false),
            Change::Drop => (part.material.texture.clone(), true),
            Change::Keep => (part.material.texture.clone(), false),
        };
        dropped.push(drop);
        let paint = look.paint(&texture);
        let gradient = look.gradient.is_on().then(|| {
            let own = linear3(texture.main_color());
            (
                linear3(look.gradient.color),
                look.gradient.amount.clamp(0.0, 1.0),
                0.3 * own[0] + 0.55 * own[1] + 0.15 * own[2],
            )
        });
        tints.push(look.tint(&part.mesh, height, &part.material.texture));
        let index = sources
            .iter()
            .position(|s| s.spec == texture && s.paint == paint && s.gradient == gradient)
            .unwrap_or_else(|| {
                sources.push(Source {
                    spec: texture.clone(),
                    paint,
                    gradient,
                });
                sources.len() - 1
            });
        source_of.push(index as u32);
    }

    // Lay the cards: a billboard cloud for every cluster. Each card is a plane through
    // a joint of the cluster's branch and takes the triangles that lie close to it, so
    // every triangle is drawn once, near where it really is, and the cards of one
    // cluster don't show the same leaves twice.
    struct Laid {
        cluster: usize,
        anchor: Vec3,
        x: Vec3,
        y: Vec3,
        n: Vec3,
        lo: Vec2,
        hi: Vec2,
        /// Part, triangle, and the turn of its leaf towards the card (pivot, rotation).
        faces: Vec<(usize, [u32; 3], Option<(Vec3, Quat)>)>,
    }
    struct Face {
        part: usize,
        index: [u32; 3],
        p: [Vec3; 3],
        centre: Vec3,
        normal: Vec3,
        area: f32,
        thin: bool,
    }
    let directions = directions();
    let mut laid: Vec<Laid> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut points = Vec::new();
    for (c, cluster) in recording.clusters.iter().enumerate() {
        faces.clear();
        for &(part, start, end) in &cluster.ranges {
            let mesh = &parts[part].mesh;
            let thin = parts[part].material.thin;
            for t in mesh.indices[start..end].as_chunks::<3>().0 {
                let p = t.map(|i| Vec3::from_array(mesh.positions[i as usize]));
                let cross = (p[1] - p[0]).cross(p[2] - p[0]);
                let area = 0.5 * cross.length();
                if area <= 1e-12 {
                    continue;
                }
                faces.push(Face {
                    part,
                    index: *t,
                    p,
                    centre: (p[0] + p[1] + p[2]) / 3.0,
                    normal: cross / (2.0 * area),
                    area,
                    thin,
                });
            }
        }
        if faces.is_empty() || cluster.joints.is_empty() {
            continue;
        }
        points.clear();
        points.extend(faces.iter().flat_map(|f| f.p));
        let centre = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let (axes, _) = principal_axes(&points, centre);
        let (lo, hi) = points.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let near = CARD_DEPTH * (hi - lo).max_element().max(1e-3);
        // Planes go through joints past the foot, where something grows.
        let joints: Vec<Vec3> = cluster
            .joints
            .iter()
            .skip(usize::from(cluster.joints.len() > 2))
            .map(|j| j.pos)
            .collect();
        let step = joints.len().div_ceil(JOINTS_TRIED).max(1);
        let through: Vec<Vec3> = joints.iter().step_by(step).copied().collect();
        let normals: Vec<Vec3> = axes.iter().chain(&directions).copied().collect();
        // What a face adds to a card facing `n`: a leaf what it shows that way, wood
        // about the same from every side.
        let weight = |f: &Face, n: Vec3| {
            if f.thin {
                f.area * (0.2 + 0.8 * f.normal.dot(n).abs())
            } else {
                f.area * 0.4
            }
        };
        // A face is drawn on a card when it lies close to the card's plane: a leaf by
        // its middle, wood by all of it, since a twig across the card would show as a
        // stick out of place.
        let fits = |f: &Face, q: Vec3, n: Vec3| {
            if f.thin {
                (f.centre - q).dot(n).abs() <= near
            } else {
                f.p.iter().all(|p| (*p - q).dot(n).abs() <= near)
            }
        };
        let total: f32 = faces.iter().map(|f| f.area).sum();
        let mut owner = vec![usize::MAX; faces.len()];
        let mut planes: Vec<(Vec3, Vec3)> = Vec::new();
        while planes.len() < most_cards {
            let mut best = (0.0f32, Vec3::ZERO, Vec3::Y);
            for &n in &normals {
                for &q in &through {
                    let score: f32 = faces
                        .iter()
                        .zip(&owner)
                        .filter(|(f, o)| **o == usize::MAX && fits(f, q, n))
                        .map(|(f, _)| weight(f, n))
                        .sum();
                    if score > best.0 {
                        best = (score, q, n);
                    }
                }
            }
            let floor = if planes.is_empty() {
                0.0
            } else {
                LEAST_SHARE * total
            };
            if best.0 <= floor {
                break;
            }
            let (_, q, n) = best;
            for (f, o) in faces.iter().zip(owner.iter_mut()) {
                if *o == usize::MAX && fits(f, q, n) {
                    *o = planes.len();
                }
            }
            planes.push((q, n));
        }
        if planes.is_empty() {
            let anchor = joints
                .iter()
                .copied()
                .min_by(|a, b| {
                    a.distance_squared(centre)
                        .total_cmp(&b.distance_squared(centre))
                })
                .unwrap_or(cluster.joints[0].pos);
            planes.push((anchor, axes[2]));
        }
        // The rest go to the card they lie nearest, a leaf to one that also faces it.
        for (f, o) in faces.iter().zip(owner.iter_mut()) {
            if *o == usize::MAX {
                *o = (0..planes.len())
                    .min_by(|&a, &b| {
                        let d = |k: usize| {
                            let (q, n) = planes[k];
                            let off = (f.centre - q).dot(n).abs() / near;
                            if f.thin {
                                off + 2.0 * (1.0 - f.normal.dot(n).abs())
                            } else {
                                off
                            }
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap_or(0);
            }
        }
        // A leaf (thin triangles that share corners) goes whole to the card of its
        // largest triangle, turned towards it until the card shows enough of it.
        let mut root: Vec<usize> = (0..faces.len()).collect();
        let mut seen: HashMap<(usize, u32), usize> = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            if !f.thin {
                continue;
            }
            for &v in &f.index {
                match seen.get(&(f.part, v)) {
                    Some(&j) => {
                        let (a, b) = (find(&mut root, i), find(&mut root, j));
                        root[a] = b;
                    }
                    None => {
                        seen.insert((f.part, v), i);
                    }
                }
            }
        }
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); faces.len()];
        for (i, face) in faces.iter().enumerate() {
            if face.thin {
                let r = find(&mut root, i);
                members[r].push(i);
            }
        }
        let mut turn: Vec<Option<(Vec3, Quat)>> = vec![None; faces.len()];
        let extent = (hi - lo).max_element().max(1e-3);
        for leaf in members.iter().filter(|m| !m.is_empty()) {
            let largest = *leaf
                .iter()
                .max_by(|&&a, &&b| faces[a].area.total_cmp(&faces[b].area))
                .expect("a leaf has a triangle");
            let k = owner[largest];
            for &m in leaf {
                owner[m] = k;
            }
            let along = faces[largest].normal;
            let (mut sum, mut middle, mut area) = (Vec3::ZERO, Vec3::ZERO, 0.0);
            for &m in leaf {
                let f = &faces[m];
                sum += f.normal * f.area * f.normal.dot(along).signum();
                middle += f.centre * f.area;
                area += f.area;
            }
            let middle = middle / area;
            let size = leaf
                .iter()
                .flat_map(|&m| faces[m].p)
                .map(|p| p.distance(middle))
                .fold(0.0f32, f32::max);
            if size > TURNED_SIZE * extent {
                continue;
            }
            let n = planes[k].1;
            let mut normal = sum.normalize_or(along);
            if normal.dot(n) < 0.0 {
                normal = -normal;
            }
            let shown = normal.dot(n);
            if shown >= LEAST_SHOWN {
                continue;
            }
            let axis = normal.cross(n);
            if axis.length_squared() < 1e-12 {
                continue;
            }
            let angle = shown.clamp(-1.0, 1.0).acos() - LEAST_SHOWN.acos();
            let q = Quat::from_axis_angle(axis.normalize(), angle);
            for &m in leaf {
                turn[m] = Some((middle, q));
            }
        }
        let card = |anchor: Vec3, n: Vec3, mine: Vec<(usize, [u32; 3], Option<(Vec3, Quat)>)>| {
            // Facing away from the middle of the crown, the picture upright where it
            // can be; x, y, n stay right-handed.
            let n = if n.dot(anchor - cluster.crown) < 0.0 {
                -n
            } else {
                n
            };
            let up = Vec3::Y - n * n.y;
            let y = if up.length() > 0.2 {
                up.normalize()
            } else {
                (axes[0] - n * axes[0].dot(n)).normalize_or(n.any_orthonormal_vector())
            };
            let x = y.cross(n).normalize();
            let mut lo = Vec2::splat(f32::INFINITY);
            let mut hi = Vec2::splat(f32::NEG_INFINITY);
            for &(part, index, t) in &mine {
                for i in index {
                    let p = Vec3::from_array(parts[part].mesh.positions[i as usize]);
                    let p = t.map_or(p, |(c, q)| c + q * (p - c));
                    let d = p - anchor;
                    let q = Vec2::new(d.dot(x), d.dot(y));
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
            }
            // The anchor lies well inside, so that no triangle of the fan is a sliver.
            let reach = (hi - lo).max_element().max(1e-3);
            lo = lo.min(Vec2::splat(-0.08 * reach)) - Vec2::splat(0.02 * reach);
            hi = hi.max(Vec2::splat(0.08 * reach)) + Vec2::splat(0.02 * reach);
            Laid {
                cluster: c,
                anchor,
                x,
                y,
                n,
                lo,
                hi,
                faces: mine,
            }
        };
        for (k, &(anchor, n)) in planes.iter().enumerate() {
            let mine: Vec<(usize, [u32; 3], Option<(Vec3, Quat)>)> = faces
                .iter()
                .zip(&owner)
                .zip(&turn)
                .filter(|((_, o), _)| **o == k)
                .map(|((f, _), t)| (f.part, f.index, *t))
                .collect();
            if mine.is_empty() {
                continue;
            }
            laid.push(card(anchor, n, mine));
        }
        // Views the cloud leaves bare. Every face is drawn on one card, the one it lies
        // in, and a card seen edge-on fades out: a flat branch (a spruce's) seen from
        // the side would show nothing, where the full plant shows its hanging sprigs.
        // Where the cards show too little of what a direction sees, one more card
        // faces that way with a picture of the whole cluster from there. It fades out
        // edge-on like the others, so each view gets the cards that face it.
        {
            let seen = |d: Vec3| -> f32 {
                faces
                    .iter()
                    .filter(|f| f.thin)
                    .map(|f| f.area * f.normal.dot(d).abs())
                    .sum()
            };
            // What a card adds to a view: its picture, foreshortened and faded as the
            // shader fades it (`card_kept` in `wind.wesl`).
            let kept = |facing: f32| {
                let t = ((facing - 0.2) / 0.25).clamp(0.0, 1.0);
                facing * t * t * (3.0 - 2.0 * t)
            };
            let mut shown: Vec<(Vec3, f32)> = planes
                .iter()
                .enumerate()
                .map(|(k, &(_, n))| {
                    let picture: f32 = faces
                        .iter()
                        .zip(&owner)
                        .zip(&turn)
                        .filter(|((f, o), _)| f.thin && **o == k)
                        .map(|((f, _), t)| {
                            let normal = t.map_or(f.normal, |(_, q)| q * f.normal);
                            f.area * normal.dot(n).abs()
                        })
                        .sum();
                    (n, picture)
                })
                .collect();
            let views: Vec<(Vec3, f32)> = normals.iter().map(|&d| (d, seen(d))).collect();
            let fullest = views.iter().map(|v| v.1).fold(0.0f32, f32::max);
            for _ in 0..most_views {
                let mut best = (0.0f32, Vec3::ZERO, 0.0f32);
                for &(d, truth) in &views {
                    let has: f32 = shown.iter().map(|&(n, a)| a * kept(n.dot(d).abs())).sum();
                    if truth - has > best.0 {
                        best = (truth - has, d, truth);
                    }
                }
                if best.0 < VIEW_SHARE * fullest || fullest <= 0.0 {
                    break;
                }
                let (_, d, truth) = best;
                shown.push((d, truth));
                // Through the joint the cluster lies nearest to, seen along `d`.
                let off = |q: Vec3| -> f32 {
                    faces
                        .iter()
                        .map(|f| f.area * (f.centre - q).dot(d).abs())
                        .sum()
                };
                let anchor = joints
                    .iter()
                    .copied()
                    .min_by(|a, b| off(*a).total_cmp(&off(*b)))
                    .unwrap_or(cluster.joints[0].pos);
                let all = faces.iter().map(|f| (f.part, f.index, None)).collect();
                laid.push(card(anchor, d, all));
            }
        }
    }
    if laid.is_empty() {
        return None;
    }
    let tiles = pack(&laid.iter().map(|l| l.hi - l.lo).collect::<Vec<_>>());

    let mut clusters: Vec<Vec<Card>> = (0..recording.clusters.len()).map(|_| Vec::new()).collect();
    let mut tris = Vec::new();
    let mut drawn = Vec::with_capacity(laid.len());
    let mut colour = [0.0f32; 3];
    let mut covered = 0.0f32;
    for (card, &(origin, size)) in laid.iter().zip(&tiles) {
        let cluster = &recording.clusters[card.cluster];
        let span = card.hi - card.lo;
        // Card space to the atlas: x to the right, y down the picture.
        let to_atlas = |q: Vec2| {
            origin
                + Vec2::new(
                    (q.x - card.lo.x) / span.x * size.x,
                    (card.hi.y - q.y) / span.y * size.y,
                )
        };
        let to_card = |p: Vec3| {
            let d = p - card.anchor;
            (Vec2::new(d.dot(card.x), d.dot(card.y)), d.dot(card.n))
        };
        // Every corner moves with the joint of the branch nearest to it.
        let wind_at = |p: Vec3, flutter: f32| {
            let joint = cluster
                .joints
                .iter()
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(p)
                        .total_cmp(&b.pos.distance_squared(p))
                })
                .expect("a cluster has joints");
            Wind::new(joint.sway, flutter, cluster.phase).with_limb(joint.limb)
        };
        let corners = [
            Vec2::new(card.lo.x, card.lo.y),
            Vec2::new(card.hi.x, card.lo.y),
            Vec2::new(card.hi.x, card.hi.y),
            Vec2::new(card.lo.x, card.hi.y),
        ];
        let vertex = |q: Vec2, flutter: f32| {
            let pos = card.anchor + card.x * q.x + card.y * q.y;
            (pos, to_atlas(q), wind_at(pos, flutter))
        };
        clusters[card.cluster].push(Card {
            vertices: [
                vertex(corners[0], CARD_FLUTTER),
                vertex(corners[1], CARD_FLUTTER),
                vertex(corners[2], CARD_FLUTTER),
                vertex(corners[3], CARD_FLUTTER),
                vertex(Vec2::ZERO, 0.0),
            ],
            normal: card.n,
        });
        let first = tris.len();
        for &(part, t, turned) in &card.faces {
            if dropped[part] {
                continue;
            }
            let mesh = &parts[part].mesh;
            let thin = parts[part].material.thin;
            let tint = &tints[part];
            let mut tri = BakeTri {
                xy: [Vec2::ZERO; 3],
                depth: [0.0; 3],
                uv: [Vec2::ZERO; 3],
                normal: [Vec3::Z; 3],
                tint: [0.0; 3],
                source: source_of[part],
            };
            for (k, &i) in t.iter().enumerate() {
                let i = i as usize;
                let p = Vec3::from_array(mesh.positions[i]);
                let p = turned.map_or(p, |(c, q)| c + q * (p - c));
                let (q, depth) = to_card(p);
                tri.xy[k] = to_atlas(q);
                tri.depth[k] = depth;
                tri.uv[k] = Vec2::from_array(mesh.uvs[i]);
                let mut normal = Vec3::from_array(mesh.normals[i]);
                if let Some((_, q)) = turned {
                    normal = q * normal;
                }
                // A leaf seen from behind shows its other face.
                if thin && normal.dot(card.n) < 0.0 {
                    normal = -normal;
                }
                tri.normal[k] =
                    Vec3::new(normal.dot(card.x), normal.dot(card.y), normal.dot(card.n));
                tri.tint[k] = tint.get(i).copied().unwrap_or(0.0);
            }
            let area = (tri.xy[1] - tri.xy[0])
                .perp_dot(tri.xy[2] - tri.xy[0])
                .abs();
            let main = sources[source_of[part] as usize].spec.main_color();
            for k in 0..3 {
                colour[k] += main[k] * area;
            }
            covered += area;
            tris.push(tri);
        }
        drawn.push(Tile {
            tris: first..tris.len(),
            origin,
            size,
        });
    }
    let average = if covered > 0.0 {
        colour.map(|c| c / covered)
    } else {
        [0.3, 0.45, 0.2]
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for tri in &tris {
        for k in 0..3 {
            for v in [
                tri.xy[k].x,
                tri.xy[k].y,
                tri.depth[k],
                tri.uv[k].x,
                tri.uv[k].y,
                tri.normal[k].x,
                tri.normal[k].y,
                tri.normal[k].z,
                tri.tint[k],
            ] {
                v.to_bits().hash(&mut hasher);
            }
        }
        tri.source.hash(&mut hasher);
    }
    for source in &sources {
        format!("{:?} {:?} {:?}", source.spec, source.paint, source.gradient).hash(&mut hasher);
    }
    let keep_coverage = spec.kind() == PlantKind::Conifer;
    if keep_coverage {
        keep_coverage.hash(&mut hasher);
    }
    let atlas = CardAtlas(Arc::new(Bake {
        sources,
        tris,
        tiles: drawn,
        average,
        keep_coverage,
        id: hasher.finish(),
    }));
    Some(Arc::new(Plan { atlas, clusters }))
}

/// The axes along which `points` spread most, second most and least, with how far
/// they spread along each (variance).
fn principal_axes(points: &[Vec3], centre: Vec3) -> ([Vec3; 3], [f32; 3]) {
    let mut m = [[0.0f32; 3]; 3];
    for p in points {
        let d = (*p - centre).to_array();
        for (i, row) in m.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell += d[i] * d[j];
            }
        }
    }
    let n = points.len().max(1) as f32;
    for row in &mut m {
        for cell in row {
            *cell /= n;
        }
    }
    // Jacobi rotations on the symmetric 3 × 3 matrix.
    let mut v = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 {
        let (mut p, mut q, mut largest) = (0, 1, 0.0f32);
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() > largest {
                (p, q, largest) = (i, j, m[i][j].abs());
            }
        }
        if largest < 1e-12 {
            break;
        }
        let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
        let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
        let t = if theta == 0.0 { 1.0 } else { t };
        let c = 1.0 / (t * t + 1.0).sqrt();
        let s = t * c;
        for row in &mut m {
            let (mkp, mkq) = (row[p], row[q]);
            row[p] = c * mkp - s * mkq;
            row[q] = s * mkp + c * mkq;
        }
        for k in 0..3 {
            let (mpk, mqk) = (m[p][k], m[q][k]);
            m[p][k] = c * mpk - s * mqk;
            m[q][k] = s * mpk + c * mqk;
        }
        for row in &mut v {
            let (vkp, vkq) = (row[p], row[q]);
            row[p] = c * vkp - s * vkq;
            row[q] = s * vkp + c * vkq;
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&a, &b| m[b][b].total_cmp(&m[a][a]));
    let axis = |k: usize| Vec3::new(v[0][k], v[1][k], v[2][k]).normalize_or(Vec3::X);
    let a = axis(order[0]);
    let b = (axis(order[1]) - a * axis(order[1]).dot(a)).normalize_or(a.any_orthonormal_vector());
    let c = a.cross(b);
    (
        [a, b, c],
        [
            m[order[0]][order[0]].max(0.0),
            m[order[1]][order[1]].max(0.0),
            m[order[2]][order[2]].max(0.0),
        ],
    )
}

/// Directions spread evenly over a half sphere: the facings tried for cards.
fn directions() -> Vec<Vec3> {
    let count = 40;
    let golden = std::f32::consts::PI * (3.0 - 5.0f32.sqrt());
    (0..count)
        .map(|i| {
            let y = 1.0 - (i as f32 + 0.5) / count as f32;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = golden * i as f32;
            Vec3::new(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

/// Places rectangles of `sizes` (metres) in the unit square at one common scale, as
/// large as fits: the corner and size of each, in atlas units.
fn pack(sizes: &[Vec2]) -> Vec<(Vec2, Vec2)> {
    let area: f32 = sizes.iter().map(|s| s.x * s.y).sum::<f32>().max(1e-9);
    let pad = 1.0 / 256.0;
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|&a, &b| sizes[b].y.total_cmp(&sizes[a].y));
    let mut scale = (ATLAS_FILL / area).sqrt();
    loop {
        let mut placed = vec![(Vec2::ZERO, Vec2::ZERO); sizes.len()];
        let (mut x, mut y, mut shelf) = (pad, pad, 0.0f32);
        let mut fits = true;
        for &i in &order {
            let size = sizes[i] * scale;
            if x + size.x + pad > 1.0 {
                x = pad;
                y += shelf + pad;
                shelf = 0.0;
            }
            if x + size.x + pad > 1.0 || y + size.y + pad > 1.0 {
                fits = false;
                break;
            }
            placed[i] = (Vec2::new(x, y), size);
            x += size.x + pad;
            shelf = shelf.max(size.y);
        }
        if fits {
            return placed;
        }
        scale *= 0.93;
    }
}

pub(super) fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub(super) fn linear3(c: Rgb) -> [f32; 3] {
    c.map(linear)
}

/// The atlas of `atlas`, `size` pixels square: colour with the cut-out in alpha, and a
/// normal map that keeps the leaves' facing.
pub fn render(atlas: &CardAtlas, size: u32) -> TextureData {
    let bake = &atlas.0;
    let size = size.clamp(64, 2048);
    let size_us = size as usize;
    // Two by two samples a pixel, for soft edges. Each card is drawn on its own, so
    // the samples of one picture at a time are held.
    let ss = 2usize;
    let images: Vec<TextureData> = bake
        .sources
        .iter()
        .map(|s| texture::render_with(&s.spec, &s.paint, 512))
        .collect();
    let mut rgba = vec![0u8; size_us * size_us * 4];
    let mut normals = [128u8, 128, 255, 255].repeat(size_us * size_us);
    let mut filled = vec![false; size_us * size_us];
    let (mut depth, mut colour, mut normal) = (Vec::new(), Vec::new(), Vec::new());
    for tile in &bake.tiles {
        let scale = size as f32;
        let x0 = (tile.origin.x * scale).floor().max(0.0) as usize;
        let y0 = (tile.origin.y * scale).floor().max(0.0) as usize;
        let x1 = (((tile.origin.x + tile.size.x) * scale).ceil() as usize).min(size_us);
        let y1 = (((tile.origin.y + tile.size.y) * scale).ceil() as usize).min(size_us);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (w, h) = ((x1 - x0) * ss, (y1 - y0) * ss);
        depth.clear();
        depth.resize(w * h, f32::NEG_INFINITY);
        colour.clear();
        colour.resize(w * h, [0u8; 3]);
        normal.clear();
        normal.resize(w * h, Vec3::Z);
        let corner = Vec2::new(x0 as f32, y0 as f32);
        for tri in &bake.tris[tile.tris.clone()] {
            let image = &images[tri.source as usize];
            let source = &bake.sources[tri.source as usize];
            let p = tri.xy.map(|q| (q * scale - corner) * ss as f32);
            let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let lo = p[0].min(p[1]).min(p[2]).max(Vec2::ZERO);
            let hi = p[0]
                .max(p[1])
                .max(p[2])
                .min(Vec2::new(w as f32 - 1.0, h as f32 - 1.0));
            if lo.x > hi.x || lo.y > hi.y {
                continue;
            }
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
                    let d = w0 * tri.depth[0] + w1 * tri.depth[1] + w2 * tri.depth[2];
                    if d <= depth[at] {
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
                    depth[at] = d;
                    colour[at] = rgb;
                    normal[at] = (tri.normal[0] * w0 + tri.normal[1] * w1 + tri.normal[2] * w2)
                        .normalize_or(Vec3::Z);
                }
            }
        }
        // Down to the pixels: alpha is the share of samples covered.
        for y in y0..y1 {
            for x in x0..x1 {
                let (mut sum, mut nsum, mut count) = ([0u32; 3], Vec3::ZERO, 0u32);
                for sy in 0..ss {
                    for sx in 0..ss {
                        let at = ((y - y0) * ss + sy) * w + (x - x0) * ss + sx;
                        if depth[at] > f32::NEG_INFINITY {
                            for k in 0..3 {
                                sum[k] += colour[at][k] as u32;
                            }
                            nsum += normal[at];
                            count += 1;
                        }
                    }
                }
                let Some(samples) = std::num::NonZeroU32::new(count) else {
                    continue;
                };
                let i = y * size_us + x;
                for k in 0..3 {
                    rgba[i * 4 + k] = ((sum[k] + count / 2) / samples) as u8;
                }
                let all = (ss * ss) as u32;
                rgba[i * 4 + 3] = ((count * 255 + all / 2) / all) as u8;
                filled[i] = true;
                // Never facing into the card: the picture is seen from the front.
                let facing = Vec3::new(nsum.x, nsum.y, nsum.z.max(0.0) + 0.15 * count as f32)
                    .normalize_or(Vec3::Z);
                for k in 0..3 {
                    normals[i * 4 + k] = ((facing[k] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
                }
            }
        }
        // Thin parts cover a quarter or half of a pixel each, and a cut-out draws only
        // pixels that are at least half covered: a picture of needles seen from the
        // side would draw nothing. As many pixels pass the cut as the picture covers.
        // Conifers only: trees' and bushes' pictures stay as they were.
        if bake.keep_coverage {
            let mut counts = [0u32; 256];
            let mut covered = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let a = rgba[(y * size_us + x) * 4 + 3];
                    counts[a as usize] += 1;
                    covered += a as u64;
                }
            }
            let wanted = (covered as f32 / 255.0).round() as u32;
            let (mut passing, mut cut) = (0u32, 255usize);
            while cut > 1 && passing + counts[cut] <= wanted {
                passing += counts[cut];
                cut -= 1;
            }
            if cut < 127 && wanted > 0 {
                let gain = 128.0 / (cut + 1) as f32;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let a = &mut rgba[(y * size_us + x) * 4 + 3];
                        *a = (*a as f32 * gain).min(255.0) as u8;
                    }
                }
            }
        }
    }
    // Spread the colour into the empty pixels around each picture, so that smaller
    // mip levels don't darken its edges.
    for _ in 0..6 {
        let before = filled.clone();
        for y in 0..size_us {
            for x in 0..size_us {
                let i = y * size_us + x;
                if before[i] {
                    continue;
                }
                let (mut sum, mut count) = ([0u32; 3], 0u32);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= size as i32 || ny >= size as i32 {
                        continue;
                    }
                    let j = ny as usize * size_us + nx as usize;
                    if before[j] {
                        for k in 0..3 {
                            sum[k] += rgba[j * 4 + k] as u32;
                        }
                        count += 1;
                    }
                }
                if let Some(neighbours) = std::num::NonZeroU32::new(count) {
                    for k in 0..3 {
                        rgba[i * 4 + k] = ((sum[k] + count / 2) / neighbours) as u8;
                    }
                    filled[i] = true;
                }
            }
        }
    }
    TextureData {
        size,
        rgba,
        normal: normals,
        masked: true,
        tiles: false,
    }
}

/// The texel of `image` at `uv`, blended from the four nearest, repeating where the
/// image tiles.
pub(super) fn sample(image: &TextureData, uv: Vec2) -> [u8; 4] {
    let s = image.size as i32;
    let fx = uv.x * s as f32 - 0.5;
    let fy = uv.y * s as f32 - 0.5;
    let (x, y) = (fx.floor() as i32, fy.floor() as i32);
    let (tx, ty) = (fx - x as f32, fy - y as f32);
    let at = |x: i32, y: i32| {
        let (x, y) = if image.tiles {
            (x.rem_euclid(s), y.rem_euclid(s))
        } else {
            (x.clamp(0, s - 1), y.clamp(0, s - 1))
        };
        ((y * s + x) * 4) as usize
    };
    let corners = [
        (at(x, y), (1.0 - tx) * (1.0 - ty)),
        (at(x + 1, y), tx * (1.0 - ty)),
        (at(x, y + 1), (1.0 - tx) * ty),
        (at(x + 1, y + 1), tx * ty),
    ];
    let mut out = [0u8; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let v: f32 = corners
            .iter()
            .map(|&(i, w)| image.rgba[i + k] as f32 * w)
            .sum();
        *o = (v + 0.5).min(255.0) as u8;
    }
    out
}

/// The root of `i` in a union of sets, flattening the path on the way.
fn find(root: &mut [usize], mut i: usize) -> usize {
    while root[i] != i {
        root[i] = root[root[i]];
        i = root[i];
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_axes_follow_the_spread() {
        let points: Vec<Vec3> = (0..200)
            .map(|i| {
                let t = i as f32 / 200.0;
                Vec3::new(
                    4.0 * (t * 7.3).sin(),
                    0.1 * (t * 31.0).cos(),
                    1.5 * (t * 13.1).cos(),
                )
            })
            .collect();
        let centre = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let (axes, spread) = principal_axes(&points, centre);
        assert!(axes[0].x.abs() > 0.95, "{axes:?}");
        assert!(axes[1].z.abs() > 0.95, "{axes:?}");
        assert!(axes[2].y.abs() > 0.95, "{axes:?}");
        assert!(spread[0] > spread[1] && spread[1] > spread[2]);
    }

    #[test]
    fn packing_keeps_tiles_apart_and_inside() {
        let sizes: Vec<Vec2> = (0..40)
            .map(|i| Vec2::new(0.5 + (i % 7) as f32 * 0.3, 0.4 + (i % 5) as f32 * 0.5))
            .collect();
        let tiles = pack(&sizes);
        for (i, &(a, sa)) in tiles.iter().enumerate() {
            assert!(a.min_element() >= 0.0 && (a + sa).max_element() <= 1.0);
            for &(b, sb) in &tiles[i + 1..] {
                let apart = a.x + sa.x <= b.x
                    || b.x + sb.x <= a.x
                    || a.y + sa.y <= b.y
                    || b.y + sb.y <= a.y;
                assert!(apart);
            }
        }
    }
}
