//! Engine-independent mesh buffers and the few primitives every plant is assembled from:
//! tubes (trunks, branches, stems), strips (blades, leaves, petals, fronds), flat cards
//! (blossoms) and ellipsoids (fruits, berries, flower centres).
//!
//! Every vertex carries a wind weight, see [`Wind`].

use bevy::math::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Per-vertex wind weights, exported as one RGBA vertex attribute.
///
/// * `bend` (R): how far the vertex follows the bending of the whole plant; 0 at the
///   ground, 1 at the top. Filled in by [`MeshData::bake_bend`].
/// * `sway` (G): how far it follows the slower, independent swaying of its branch;
///   grows along each branch from where the branch leaves the trunk.
/// * `flutter` (B): the small, fast trembling of leaf and petal edges.
/// * `phase` (A): a random number per branch or leaf so that neighbours don't move in step.
///
/// `limb` says which way the limbs between the vertex and the ground point; it goes into
/// two more vertex attributes, see [`Limb`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Wind {
    pub sway: f32,
    pub flutter: f32,
    pub phase: f32,
    pub limb: Limb,
}

impl Wind {
    pub const fn new(sway: f32, flutter: f32, phase: f32) -> Self {
        Self {
            sway,
            flutter,
            phase,
            limb: Limb::ZERO,
        }
    }

    /// The same wind on a vertex whose limbs point as `limb` says.
    pub const fn with_limb(self, limb: Limb) -> Self {
        Self { limb, ..self }
    }
}

/// Which way the limbs a vertex hangs from point, weighted by how much each adds to its
/// sway: the sum of `a aᵀ Δsway` over every stretch of limb between the ground and the
/// vertex, where `a` is the stretch's direction and `Δsway` how much the sway weight
/// grows along it. A symmetric 3×3 matrix, stored as `[xx, yy, zz, xy, xz, yz]`.
///
/// The shader moves a vertex by `sway · o − limb · o` for a swing `o`: each stretch of
/// limb passes on only the part of the swing across it, so a limb turns about its foot
/// instead of being pushed along itself and drawn out. Zero (the default) moves the
/// vertex by the whole swing, as for grass and flowers. What grows from a limb starts
/// with the limb's value where it is fixed, so that it moves with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limb(pub [f32; 6]);

impl Limb {
    pub const ZERO: Self = Self([0.0; 6]);

    /// This, and a stretch pointing along `dir` over which the sway weight grows by `grows`.
    pub fn and(self, dir: Vec3, grows: f32) -> Self {
        let a = dir.normalize_or_zero();
        let m = &self.0;
        Self([
            m[0] + a.x * a.x * grows,
            m[1] + a.y * a.y * grows,
            m[2] + a.z * a.z * grows,
            m[3] + a.x * a.y * grows,
            m[4] + a.x * a.z * grows,
            m[5] + a.y * a.z * grows,
        ])
    }

    /// The value `k` of the way from this one to `other`.
    pub fn lerp(self, other: Self, k: f32) -> Self {
        Self(std::array::from_fn(|i| {
            self.0[i] + (other.0[i] - self.0[i]) * k
        }))
    }

    /// The matrix times `v`.
    pub fn times(&self, v: Vec3) -> Vec3 {
        let m = &self.0;
        Vec3::new(
            m[0] * v.x + m[3] * v.y + m[4] * v.z,
            m[3] * v.x + m[1] * v.y + m[5] * v.z,
            m[4] * v.x + m[5] * v.y + m[2] * v.z,
        )
    }

    /// Fills in the `limb` of every point of a limb that starts as `start`, from the
    /// points' positions and sway weights.
    pub fn fill(path: &mut [TubePoint], start: Self) {
        let mut limb = start;
        for i in 0..path.len() {
            if i > 0 {
                let (a, b) = (path[i - 1], path[i]);
                limb = limb.and(b.pos - a.pos, b.sway - a.sway);
            }
            path[i].limb = limb;
        }
    }
}

/// How a mesh is thinned out for a lower level of detail, see [`crate::plant::Lod`].
///
/// None of it draws random numbers, so every level of a plant has the same shape.
#[derive(Clone, Copy, Debug)]
pub struct Thinning {
    /// Multiplies the faces around tubes and balls and the segments along leaves.
    pub mesh: f32,
    /// Share of the leaves and cards that are built at all.
    pub keep: f32,
    /// The built ones are this much longer and wider, to cover for the missing ones.
    pub grow_length: f32,
    pub grow_width: f32,
    /// No leaf is grown past this length; one that is longer already stays as it is.
    /// A leaf a metre long at the top of a tree, grown threefold, would stand metres
    /// above the full plant.
    pub longest: f32,
    /// Leaves and cards asked for so far.
    count: u32,
}

impl Default for Thinning {
    fn default() -> Self {
        Self {
            mesh: 1.0,
            keep: 1.0,
            grow_length: 1.0,
            grow_width: 1.0,
            longest: f32::INFINITY,
            count: 0,
        }
    }
}

impl Thinning {
    /// Fewer faces, every leaf kept.
    pub fn coarse(mesh: f32) -> Self {
        Self {
            mesh: mesh.clamp(0.05, 1.0),
            ..Self::default()
        }
    }

    /// `keep` of the leaves, each grown to cover for the ones that are gone: all of it
    /// in width for blades (`widen`), or evenly in length and width. `left` is the
    /// share of the leaves that is left on the whole plant, which is less than `keep`
    /// where twigs go as well.
    pub fn fewer(mesh: f32, keep: f32, left: f32, widen: bool) -> Self {
        let keep = keep.clamp(0.02, 1.0);
        let left = left.clamp(0.02, 1.0);
        let (grow_length, grow_width) = if widen {
            (1.0, (1.0 / left).min(4.0))
        } else {
            let grow = left.powf(-0.5).min(3.0);
            (grow, grow)
        };
        Self {
            keep,
            grow_length,
            grow_width,
            ..Self::coarse(mesh)
        }
    }

    fn scaled(&self, count: u32, min: u32) -> u32 {
        if self.mesh >= 1.0 {
            count
        } else {
            ((count as f32 * self.mesh).round() as u32).clamp(min.min(count), count)
        }
    }

    /// Whether the next leaf is built. The kept ones are spread evenly over the plant,
    /// and a level that keeps fewer keeps a subset of what the level above it kept.
    fn next(&mut self) -> bool {
        let i = self.count;
        self.count += 1;
        self.keep >= 1.0 || (i as f32 * 0.618_034 + 0.5).fract() < self.keep
    }
}

/// How the leaves of a mesh are shaped beyond a bent strip. The default shapes
/// nothing, and a leaf is then built exactly as it was before this existed.
///
/// None of it draws random numbers: the same plant has the same branches whatever its
/// leaves look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeafForm {
    /// Turns the leaf about its midrib between foot and tip, radians.
    pub twist: f32,
    /// Rolls the last stretch of the leaf up, radians: positive towards its face,
    /// negative under.
    pub roll: f32,
    /// Height of the waves along its edges, as a share of the leaf's half-width.
    pub wave: f32,
    /// Waves along each edge.
    pub waves: f32,
    /// Strips across the leaf. 0 takes as few as the shape needs; a leaf a metre wide
    /// wants more, so that waves and folds are round.
    pub columns: u32,
}

impl LeafForm {
    /// Whether leaves are left as the plant builds them.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// Segments along a leaf the plant would build with `segments`: enough for the
    /// roll, the twist and the waves to be round.
    fn segments(&self, segments: u32) -> u32 {
        if self.is_plain() {
            return segments;
        }
        let roll = (self.roll.abs() / 0.14).ceil() as u32;
        let twist = (self.twist.abs() / 0.3).ceil() as u32;
        let waves = if self.wave != 0.0 {
            (self.waves.abs() * 5.0).ceil() as u32
        } else {
            0
        };
        segments.max(roll).max(twist).max(waves).clamp(2, 28)
    }

    /// Strips across a leaf, an even number so that one row of vertices is the midrib.
    fn strips(&self) -> u32 {
        let wanted = match self.columns {
            0 if self.wave != 0.0 => 4,
            0 => 2,
            n => n,
        };
        (wanted.clamp(2, 16) + 1) / 2 * 2
    }
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// `[bend, sway, flutter, phase]`, each in `[0, 1]`.
    pub wind: Vec<[f32; 4]>,
    /// The [`Limb`] of every vertex.
    pub limb: Vec<[f32; 6]>,
    pub indices: Vec<u32>,
    /// How much of its material's glow each vertex gives off, 0 to 1; empty when the
    /// glow is the same everywhere. Set by `grow` once the vertices are final, see
    /// [`crate::plant::Glow::along`].
    pub glow: Vec<f32>,
    /// How far each vertex has turned to its material's gradient colour, 0 to 1; empty
    /// when no gradient runs along the plant. Set by `grow` like `glow`, see
    /// [`crate::plant::Look::tint`].
    pub tint: Vec<f32>,
    /// How much of the light from the sky reaches each vertex past the plant's own
    /// crown, 0 to 1, to multiply the ambient light by; empty when the plant has no
    /// crown shade. Set once the vertices are final, see
    /// [`crate::plant::PlantLook::crown_shade`].
    pub shade: Vec<f32>,
    /// How leaves built from here on are shaped.
    pub form: LeafForm,
    /// Volume of the solid shapes in the mesh (tubes, ellipsoids, domes), m³. Weights
    /// are estimated from it.
    pub volume: f32,
    /// Level of detail the primitives below are built at.
    pub thinning: Thinning,
    /// Vertices that bend with the plant as if they were at another height, see
    /// [`MeshData::bake_bend`]: `(vertex, height)`.
    pub(crate) pinned: Vec<(u32, f32)>,
    /// Points where something is fixed to the plant: the foot of a leaf, the ends of a
    /// branch, the poles of a fruit. [`MeshData::simplify`] leaves the mesh around
    /// them as it is.
    pub(crate) anchors: Vec<Anchor>,
    /// The tubes in the mesh, in the order they were built.
    pub(crate) tubes: Vec<Tube>,
    /// Vertices of small solid shapes (fruits, seeds, flower centres), which are not
    /// simplified.
    pub(crate) fixed: Vec<u32>,
}

/// A point where something is fixed to the plant.
#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub pos: Vec3,
    /// What is fixed here is a branch or a fruit, which is as thick as what it is fixed
    /// to and can pass through its surface some way from this point; a leaf doesn't.
    pub thick: bool,
}

/// Where a tube is in its mesh.
#[derive(Clone, Debug)]
pub(crate) struct Tube {
    /// Its first vertex; every ring is `ring` vertices, one ring after the other.
    first: u32,
    ring: u32,
    /// Where its triangles start in the index list: two per side between each pair of
    /// rings, then one per side that closes the end.
    index: usize,
    /// Centre and radius of every ring.
    path: Vec<(Vec3, f32)>,
}

/// One vertex with all it carries, laid out for the mesh optimizer.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Packed([f32; 20]);

impl meshopt::DecodePosition for Packed {
    fn decode_position(&self) -> [f32; 3] {
        [self.0[0], self.0[1], self.0[2]]
    }
}

/// A repeatable value in `[-1, 1]` for a pair of numbers.
fn hash_signed(a: u32, b: u32) -> f32 {
    let h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA6B).rotate_left(13);
    let h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((h >> 8) & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// One cross-section of a tube.
#[derive(Clone, Copy, Debug)]
pub struct TubePoint {
    pub pos: Vec3,
    pub radius: f32,
    pub sway: f32,
    /// See [`Limb`]; [`Limb::fill`] works it out along a path.
    pub limb: Limb,
}

/// One cross-section of a strip: its centre, half-width vector and facing.
#[derive(Clone, Copy, Debug)]
pub struct StripPoint {
    pub pos: Vec3,
    pub side: Vec3,
    pub normal: Vec3,
    /// Texture coordinate along the strip (0 at the tip, 1 at the base, like a leaf image).
    pub v: f32,
    pub wind: Wind,
}

/// Any vector at right angles to `v`.
pub fn perpendicular(v: Vec3) -> Vec3 {
    let other = if v.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    v.cross(other).normalize_or(Vec3::X)
}

impl MeshData {
    /// Surface area of the mesh (one side), m².
    pub fn area(&self) -> f32 {
        self.indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] =
                    [t[0], t[1], t[2]].map(|i| Vec3::from_array(self.positions[i as usize]));
                (b - a).cross(c - a).length() * 0.5
            })
            .sum()
    }

    /// Whether `other` has the same vertices and triangles, to the bit: everything a
    /// file of the mesh holds.
    pub fn same_vertices(&self, other: &MeshData) -> bool {
        self.positions == other.positions
            && self.normals == other.normals
            && self.uvs == other.uvs
            && self.wind == other.wind
            && self.limb == other.limb
            && self.indices == other.indices
            && self.glow == other.glow
            && self.tint == other.tint
            && self.shade == other.shade
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Reorders the mesh for the graphics card, without changing how it looks: vertices
    /// that are the same in every way become one, triangles are put in the order that
    /// reuses the most recent vertices and draws the outside of the plant first, and
    /// vertices are stored in the order the triangles ask for them. The triangles stay
    /// the same; only their order and the number of vertices change.
    ///
    /// This is [meshoptimizer](https://github.com/zeux/meshoptimizer)'s indexing, vertex
    /// cache, overdraw and vertex fetch passes. Call it after [`MeshData::bake_bend`].
    /// The centre and radius of every ring of every tube, tube by tube. Empty once the
    /// mesh is optimized.
    pub(crate) fn tube_paths(&self) -> impl Iterator<Item = &[(Vec3, f32)]> {
        self.tubes.iter().map(|t| t.path.as_slice())
    }

    pub fn optimize(&mut self) {
        // Vertex numbers change, so what was pinned can no longer be found.
        self.pinned.clear();
        self.fixed.clear();
        self.tubes.clear();
        if self.indices.is_empty() {
            return;
        }
        // Glow and tint are carried along when they are set already (a plant's remains
        // are cut after they are); otherwise they are 0 for every vertex, which changes
        // nothing.
        let (glows, tints) = (
            self.glow.len() == self.positions.len(),
            self.tint.len() == self.positions.len(),
        );
        let packed: Vec<Packed> = (0..self.positions.len())
            .map(|i| {
                let (p, n, uv, w, l) = (
                    self.positions[i],
                    self.normals[i],
                    self.uvs[i],
                    self.wind[i],
                    self.limb[i],
                );
                let glow = if glows { self.glow[i] } else { 0.0 };
                let tint = if tints { self.tint[i] } else { 0.0 };
                // Zero and minus zero are the same place.
                Packed(
                    [
                        p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1], w[0], w[1], w[2], w[3],
                        l[0], l[1], l[2], l[3], l[4], l[5], glow, tint,
                    ]
                    .map(|v| v + 0.0),
                )
            })
            .collect();
        let (count, remap) = meshopt::generate_vertex_remap(&packed, Some(&self.indices));
        let mut indices = meshopt::remap_index_buffer(Some(&self.indices), count, &remap);
        let packed = meshopt::remap_vertex_buffer(&packed, count, &remap);
        meshopt::optimize_vertex_cache_in_place(&mut indices, count);
        meshopt::optimize_overdraw_in_place_decoder(&mut indices, &packed, 1.05);
        let packed = meshopt::optimize_vertex_fetch(&mut indices, &packed);

        self.indices = indices;
        self.positions = packed.iter().map(|v| [v.0[0], v.0[1], v.0[2]]).collect();
        self.normals = packed.iter().map(|v| [v.0[3], v.0[4], v.0[5]]).collect();
        self.uvs = packed.iter().map(|v| [v.0[6], v.0[7]]).collect();
        self.wind = packed
            .iter()
            .map(|v| [v.0[8], v.0[9], v.0[10], v.0[11]])
            .collect();
        self.limb = packed
            .iter()
            .map(|v| std::array::from_fn(|i| v.0[12 + i]))
            .collect();
        if glows {
            self.glow = packed.iter().map(|v| v.0[18]).collect();
        }
        if tints {
            self.tint = packed.iter().map(|v| v.0[19]).collect();
        }
    }

    /// The centre and radius of every ring of every tube, to move them with the mesh.
    pub(crate) fn tube_paths_mut(&mut self) -> impl Iterator<Item = &mut Vec<(Vec3, f32)>> {
        self.tubes.iter_mut().map(|t| &mut t.path)
    }

    /// Every tube: its first vertex, the vertices to a ring, and the centre and radius
    /// of every ring. The ring after the last is the vertex that closes its end.
    pub(crate) fn tube_layout(&self) -> impl Iterator<Item = (u32, u32, &[(Vec3, f32)])> {
        self.tubes
            .iter()
            .map(|t| (t.first, t.ring, t.path.as_slice()))
    }

    /// A new vertex `t` of the way from vertex `a` to vertex `b`, with all that they
    /// carry in between.
    pub(crate) fn between(&mut self, a: u32, b: u32, t: f32) -> u32 {
        let (a, b) = (a as usize, b as usize);
        let index = self.positions.len() as u32;
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        let pos: [f32; 3] =
            std::array::from_fn(|k| lerp(self.positions[a][k], self.positions[b][k]));
        let normal = Vec3::from_array(self.normals[a])
            .lerp(Vec3::from_array(self.normals[b]), t)
            .normalize_or(Vec3::from_array(self.normals[a]));
        let uv = std::array::from_fn(|k| lerp(self.uvs[a][k], self.uvs[b][k]));
        let wind: [f32; 4] = std::array::from_fn(|k| lerp(self.wind[a][k], self.wind[b][k]));
        let limb = std::array::from_fn(|k| lerp(self.limb[a][k], self.limb[b][k]));
        self.positions.push(pos);
        self.normals.push(normal.to_array());
        self.uvs.push(uv);
        // A phase is not a quantity in between: keep the nearer one.
        self.wind.push(if t < 0.5 {
            [wind[0], wind[1], wind[2], self.wind[a][3]]
        } else {
            [wind[0], wind[1], wind[2], self.wind[b][3]]
        });
        self.limb.push(limb);
        for list in [&mut self.glow, &mut self.tint, &mut self.shade] {
            if list.len() > a.max(b) {
                let value = lerp(list[a], list[b]);
                list.push(value);
            }
        }
        index
    }

    /// Drops the vertices no triangle uses and keeps the order of the rest. What was
    /// noted by vertex number (tubes, pins, fixed vertices) and the anchors are
    /// forgotten: call it only once the mesh is simplified.
    pub(crate) fn compact(&mut self) {
        let mut new = vec![u32::MAX; self.positions.len()];
        let mut kept = 0u32;
        for &i in &self.indices {
            if new[i as usize] == u32::MAX {
                new[i as usize] = 0;
            }
        }
        let used: Vec<usize> = (0..self.positions.len())
            .filter(|&i| new[i] != u32::MAX)
            .collect();
        for &i in &used {
            new[i] = kept;
            kept += 1;
        }
        fn pick<T: Copy>(list: &[T], used: &[usize]) -> Vec<T> {
            if list.is_empty() {
                Vec::new()
            } else {
                used.iter().map(|&i| list[i]).collect()
            }
        }
        self.positions = pick(&self.positions, &used);
        self.normals = pick(&self.normals, &used);
        self.uvs = pick(&self.uvs, &used);
        self.wind = pick(&self.wind, &used);
        self.limb = pick(&self.limb, &used);
        self.glow = pick(&self.glow, &used);
        self.tint = pick(&self.tint, &used);
        self.shade = pick(&self.shade, &used);
        for i in &mut self.indices {
            *i = new[*i as usize];
        }
        self.tubes.clear();
        self.pinned.clear();
        self.fixed.clear();
        self.anchors.clear();
    }

    /// Adds the triangles of `other` to this mesh. Per-vertex lists that only one of
    /// the two has are filled for the other's vertices with what an empty list stands
    /// for: glow and shade 1, tint 0.
    pub(crate) fn append(&mut self, other: &MeshData) {
        let offset = self.positions.len() as u32;
        let (mine, theirs) = (self.positions.len(), other.positions.len());
        for (list, more, none) in [
            (&mut self.glow, &other.glow, 1.0),
            (&mut self.tint, &other.tint, 0.0),
            (&mut self.shade, &other.shade, 1.0),
        ] {
            if list.is_empty() && more.is_empty() {
                continue;
            }
            list.resize(mine, none);
            if more.len() == theirs {
                list.extend_from_slice(more);
            } else {
                list.resize(mine + theirs, none);
            }
        }
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.uvs.extend_from_slice(&other.uvs);
        self.wind.extend_from_slice(&other.wind);
        self.limb.extend_from_slice(&other.limb);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
        self.volume += other.volume;
    }

    /// Takes triangles out of the mesh where that moves its surface by no more than
    /// `error` metres: what is flat, or finer than can be seen from where this level of
    /// detail is shown. Open edges (the ends of branches, the outlines of leaves) stay
    /// where they are, and so does the mesh around every one of `anchors`, the points
    /// where something is fixed to the plant (see [`MeshData::anchors`]): a branch
    /// keeps its ring of vertices where a twig, leaf or fruit sits on it, so nothing
    /// comes off. Vertices are only removed, never moved, so those left keep their wind
    /// weights. Call it after
    /// [`MeshData::bake_bend`] and before [`MeshData::optimize`], which drops the
    /// vertices that are no longer used. This is meshoptimizer's simplifier.
    pub fn simplify(&mut self, error: f32, anchors: &[Anchor]) {
        if self.indices.is_empty() || error <= 0.0 {
            return;
        }
        // Triangles on either side of a removed vertex should agree on which way they
        // face, on how they move in wind and on where they are in the texture, or the
        // mesh would shade, sway and be painted differently from the full one.
        const NORMAL: f32 = 0.5;
        const WIND: f32 = 1.5;
        const TEXTURE: f32 = 1.0;
        let attributes: Vec<f32> = (0..self.positions.len())
            .flat_map(|i| {
                let (n, w, uv) = (self.normals[i], self.wind[i], self.uvs[i]);
                [n[0], n[1], n[2], w[0], w[1], w[2], w[3], uv[0], uv[1]]
            })
            .collect();
        let weights = [
            NORMAL, NORMAL, NORMAL, WIND, WIND, WIND, WIND, TEXTURE, TEXTURE,
        ];
        let mut locks = vec![false; self.positions.len()];
        for &v in &self.fixed {
            locks[v as usize] = true;
        }
        self.thin_tubes(error, anchors, &mut locks);
        let simplified = meshopt::simplify_with_attributes_and_locks_decoder(
            &self.indices,
            &self.positions,
            &attributes,
            &weights,
            weights.len() * std::mem::size_of::<f32>(),
            &locks,
            0,
            error,
            meshopt::SimplifyOptions::LockBorder | meshopt::SimplifyOptions::ErrorAbsolute,
            None,
        );
        if !simplified.is_empty() {
            self.indices = simplified;
        }
    }

    /// The points where something is fixed to this mesh or this mesh to something.
    pub fn anchors(&self) -> &[Anchor] {
        &self.anchors
    }

    /// Simplifies the tubes ring by ring, which keeps a thin twig a tube where taking
    /// single vertices out would pinch it apart.
    ///
    /// The rings at both ends of every stretch of tube that an anchor is in or on are
    /// held. For a branch or fruit fixed at a joint that is the stretch before it and
    /// the one after: a twig that leaves its branch at a shallow angle comes out of it
    /// well past the joint it starts at. A leaf at a joint holds that ring only. Of the other rings, those go that the tube passes within
    /// `error` of without them. What is left of a tube is locked for the simplifier
    /// that follows, unless the tube is thick enough there to lose single vertices.
    fn thin_tubes(&mut self, error: f32, anchors: &[Anchor], locks: &mut [bool]) {
        let mut indices = Vec::with_capacity(self.indices.len());
        let mut copied = 0;
        for tube in &self.tubes {
            let (first, ring, path) = (tube.first, tube.ring, &tube.path);
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for (pos, radius) in path {
                lo = lo.min(*pos - radius * 1.5 - 1e-3);
                hi = hi.max(*pos + radius * 1.5 + 1e-3);
            }
            let mut held = vec![false; path.len()];
            for anchor in anchors {
                let a = anchor.pos;
                if a.cmplt(lo).any() || a.cmpgt(hi).any() {
                    continue;
                }
                for (k, pair) in path.windows(2).enumerate() {
                    let ((p, rp), (q, rq)) = (pair[0], pair[1]);
                    let along = q - p;
                    let t =
                        ((a - p).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    if a.distance(p + along * t) <= rp.max(rq) * 1.5 + 1e-3 {
                        held[k] |= anchor.thick || t < 0.95;
                        held[k + 1] |= anchor.thick || t > 0.05;
                    }
                }
            }

            // From each ring that stays, skip as many as the tube can do without.
            let last = path.len() - 1;
            let mut kept = vec![0usize];
            while kept[kept.len() - 1] < last {
                let from = kept[kept.len() - 1];
                let mut to = from + 1;
                while to < last && !held[to] {
                    let next = to + 1;
                    let ((p, rp), (q, rq)) = (path[from], path[next]);
                    let straight = (from + 1..next).all(|m| {
                        let (c, r) = path[m];
                        let along = q - p;
                        let t = ((c - p).dot(along) / along.length_squared().max(1e-12))
                            .clamp(0.0, 1.0);
                        c.distance(p + along * t) + (r - (rp + (rq - rp) * t)).abs() <= error
                    });
                    if !straight {
                        break;
                    }
                    to = next;
                }
                kept.push(to);
            }

            let sides = ring - 1;
            let walls = tube.index + last * sides as usize * 6;
            indices.extend_from_slice(&self.indices[copied..tube.index]);
            for pair in kept.windows(2) {
                for s in 0..sides {
                    let a = first + pair[0] as u32 * ring + s;
                    let d = first + pair[1] as u32 * ring + s;
                    indices.extend_from_slice(&[a, a + 1, d + 1, a, d + 1, d]);
                }
            }
            copied = walls;

            for &k in &kept {
                // Twice the error across is the least that still has an inside once a
                // vertex has gone from a ring.
                if held[k] || path[k].1 < error * 2.0 {
                    let from = (first + ring * k as u32) as usize;
                    locks[from..from + ring as usize].fill(true);
                }
            }
            if path[last].1 < error * 2.0 {
                locks[(first + ring * path.len() as u32) as usize] = true;
            }
        }
        indices.extend_from_slice(&self.indices[copied..]);
        self.indices = indices;
    }

    /// How many vertices the graphics card has to work out per triangle, with a cache
    /// of 16 vertices: 3 is the worst, about 0.5 the best a closed mesh can reach.
    pub fn cache_misses_per_triangle(&self) -> f32 {
        if self.indices.is_empty() {
            return 0.0;
        }
        meshopt::analyze_vertex_cache(&self.indices, self.positions.len(), 16, 0, 0).acmr
    }

    pub fn vertex(&mut self, pos: Vec3, normal: Vec3, uv: Vec2, wind: Wind) -> u32 {
        let index = self.positions.len() as u32;
        self.positions.push(pos.to_array());
        self.normals.push(normal.normalize_or(Vec3::Y).to_array());
        self.uvs.push(uv.to_array());
        self.wind.push([
            0.0,
            wind.sway.clamp(0.0, 1.0),
            wind.flutter.clamp(0.0, 1.0),
            wind.phase.rem_euclid(1.0),
        ]);
        self.limb.push(wind.limb.0);
        index
    }

    /// The `[xx, yy, zz]` of every vertex's [`Limb`].
    pub fn limb_diagonal(&self) -> Vec<[f32; 3]> {
        self.limb.iter().map(|l| [l[0], l[1], l[2]]).collect()
    }

    /// The `[xy, xz, yz]` of every vertex's [`Limb`].
    pub fn limb_across(&self) -> Vec<[f32; 3]> {
        self.limb.iter().map(|l| [l[3], l[4], l[5]]).collect()
    }

    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Two triangles for the quad `a b c d` (counter-clockwise).
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Sets the whole-plant bend weight of every vertex from its height. The base of a
    /// leaf that was grown for a lower level of detail takes the height of the point it
    /// is fixed at: it is wide, and its corners would otherwise lean ahead of or behind
    /// the twig that holds it.
    pub fn bake_bend(&mut self, plant_height: f32) {
        let h = plant_height.max(1e-4);
        for (p, w) in self.positions.iter().zip(self.wind.iter_mut()) {
            w[0] = (p[1] / h).clamp(0.0, 1.0);
        }
        for &(vertex, y) in &self.pinned {
            self.wind[vertex as usize][0] = (y / h).clamp(0.0, 1.0);
        }
    }

    /// Smallest and largest corner of the bounding box.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.positions.iter().map(|p| Vec3::from_array(*p));
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// A tube along `path`, `sides` faces around. `uv_repeat.x` is how many times the
    /// texture wraps around, `uv_repeat.y` how many times per metre of length. A tube
    /// that ends thin is closed with a point.
    pub fn tube(
        &mut self,
        path: &[TubePoint],
        sides: u32,
        uv_repeat: Vec2,
        phase: f32,
        v_start: f32,
    ) {
        self.tube_rough(path, &[], sides, uv_repeat, phase, v_start);
    }

    /// A tube that starts at the ground and goes on `sink` metres straight down into it,
    /// as thick as at its foot. The texture above the ground is where it would be without
    /// the sunk part, and the sunk part adds nothing to the volume. With `sink` 0 this is
    /// [`tube_rough`](Self::tube_rough).
    #[allow(clippy::too_many_arguments)]
    pub fn tube_sunk(
        &mut self,
        path: &[TubePoint],
        rough: &[f32],
        sides: u32,
        uv_repeat: Vec2,
        phase: f32,
        v_start: f32,
        sink: f32,
    ) {
        if sink <= 0.0 || path.len() < 2 {
            return self.tube_rough(path, rough, sides, uv_repeat, phase, v_start);
        }
        let foot = path[0];
        let sunk: Vec<TubePoint> = std::iter::once(TubePoint {
            pos: foot.pos - Vec3::Y * sink,
            ..foot
        })
        .chain(path.iter().copied())
        .collect();
        let bumps: Vec<f32> = rough.first().into_iter().chain(rough).copied().collect();
        self.tube_rough(
            &sunk,
            &bumps,
            sides,
            uv_repeat,
            phase,
            v_start - sink * uv_repeat.y,
        );
        self.volume -= std::f32::consts::PI * foot.radius * foot.radius * sink;
        // Levels of detail keep the ring at the ground, as they keep a tube's first.
        self.anchors.push(Anchor {
            pos: foot.pos,
            thick: true,
        });
    }

    /// A tube with an uneven surface: `rough[i]` is how far, in metres, the ridges and
    /// furrows of thick bark stand out at `path[i]`.
    pub fn tube_rough(
        &mut self,
        path: &[TubePoint],
        rough: &[f32],
        sides: u32,
        uv_repeat: Vec2,
        phase: f32,
        v_start: f32,
    ) {
        if path.len() < 2 {
            return;
        }
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            self.volume += std::f32::consts::FRAC_PI_3
                * (b.pos - a.pos).length()
                * (a.radius * a.radius + a.radius * b.radius + b.radius * b.radius);
        }
        // Twigs and fruits start inside the tube they sit on, and a tube with few
        // sides is a good deal thinner between its edges: thick ones keep four.
        let sides = self.thinning.scaled(sides.max(3), 4);
        let first = self.positions.len() as u32;
        let ring = sides + 1;
        for pos in [path[0].pos, path[path.len() - 1].pos] {
            self.anchors.push(Anchor { pos, thick: true });
        }
        self.tubes.push(Tube {
            first,
            ring,
            index: self.indices.len(),
            path: path
                .iter()
                .enumerate()
                .map(|(i, p)| (p.pos, p.radius + rough.get(i).copied().unwrap_or(0.0)))
                .collect(),
        });

        // Parallel transport of the frame keeps the tube from twisting.
        let tangent_at = |i: usize| -> Vec3 {
            let a = path[i.saturating_sub(1)].pos;
            let b = path[(i + 1).min(path.len() - 1)].pos;
            (b - a).normalize_or(Vec3::Y)
        };
        let mut tangent = tangent_at(0);
        let mut side = perpendicular(tangent);
        let mut v = v_start;
        for (i, point) in path.iter().enumerate() {
            let t = tangent_at(i);
            side = (Quat::from_rotation_arc(tangent, t) * side).normalize_or(perpendicular(t));
            tangent = t;
            let up = tangent.cross(side);
            if i > 0 {
                v += (point.pos - path[i - 1].pos).length() * uv_repeat.y;
            }
            for s in 0..ring {
                let a = s as f32 / sides as f32 * std::f32::consts::TAU;
                let normal = side * a.cos() + up * a.sin();
                // Ridges run up the tube, wandering a little from ring to ring.
                let ridge = match rough.get(i) {
                    Some(&depth) if depth > 0.0 => {
                        depth
                            * (0.7 * hash_signed(0, s % sides)
                                + 0.3 * hash_signed(i as u32 + 1, s % sides))
                    }
                    _ => 0.0,
                };
                self.vertex(
                    point.pos + normal * (point.radius + ridge),
                    normal,
                    Vec2::new(s as f32 / sides as f32 * uv_repeat.x, v),
                    Wind::new(point.sway, 0.0, phase).with_limb(point.limb),
                );
            }
        }
        for i in 0..path.len() as u32 - 1 {
            for s in 0..sides {
                let a = first + i * ring + s;
                let b = a + 1;
                let c = a + ring + 1;
                let d = a + ring;
                self.quad(a, b, c, d);
            }
        }
        // Close the end.
        let last = path[path.len() - 1];
        let tip = self.vertex(
            last.pos + tangent * last.radius * 0.5,
            tangent,
            Vec2::new(uv_repeat.x * 0.5, v + last.radius * uv_repeat.y),
            Wind::new(last.sway, 0.0, phase).with_limb(last.limb),
        );
        let base = first + (path.len() as u32 - 1) * ring;
        for s in 0..sides {
            self.triangle(base + s, base + s + 1, tip);
        }
    }

    /// A ribbon through `points`; `u` runs from `u_range.0` on the left edge to
    /// `u_range.1` on the right.
    pub fn strip(&mut self, points: &[StripPoint], u_range: (f32, f32)) {
        if points.len() < 2 {
            return;
        }
        let first = self.positions.len() as u32;
        for p in points {
            self.vertex(p.pos - p.side, p.normal, Vec2::new(u_range.0, p.v), p.wind);
            self.vertex(p.pos + p.side, p.normal, Vec2::new(u_range.1, p.v), p.wind);
        }
        for i in 0..points.len() as u32 - 1 {
            let a = first + i * 2;
            self.quad(a, a + 1, a + 3, a + 2);
        }
    }

    /// A leaf, petal or frond: a textured strip that starts at `base`, grows along `dir`
    /// facing `normal`, and curls by `bend` radians over its length (positive curls towards
    /// `normal`; a leaf that faces up droops with a negative bend). `fold` lifts the edges into a
    /// V. The image's bottom centre is the leaf's base.
    pub fn leaf(&mut self, leaf: &Leaf) {
        if !self.thinning.next() {
            return;
        }
        let thinning = self.thinning;
        let grown = thinning.grow_length > 1.0 || thinning.grow_width > 1.0;
        let room = (thinning.longest / leaf.length).max(1.0);
        let leaf = &Leaf {
            length: leaf.length * thinning.grow_length.min(room),
            width: leaf.width * thinning.grow_width.min(room),
            segments: thinning.scaled(self.form.segments(leaf.segments.max(1)), 1),
            ..*leaf
        };
        if !self.form.is_plain() {
            return self.sheet(leaf, grown);
        }
        let dir = leaf.dir.normalize_or(Vec3::Y);
        let mut normal =
            (leaf.normal - dir * leaf.normal.dot(dir)).normalize_or(perpendicular(dir));
        let across = dir.cross(normal).normalize();
        let segments = leaf.segments.max(1);
        let step = leaf.length / segments as f32;
        let turn = Quat::from_axis_angle(across, leaf.bend / segments as f32);
        self.anchors.push(Anchor {
            pos: leaf.base,
            thick: false,
        });
        let mut d = dir;
        let mut pos = leaf.base;
        let mut points = Vec::with_capacity(segments as usize + 1);
        let mut limb = leaf.wind.limb;
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let width = leaf.width * 0.5 * leaf.taper.map_or(1.0, |f| f(t));
            let shaded = match leaf.puff {
                Some((centre, amount)) => {
                    let out = (pos - centre).normalize_or(normal);
                    normal.lerp(out, amount).normalize_or(normal)
                }
                None => normal,
            };
            points.push(StripPoint {
                pos,
                side: across * width,
                normal: shaded,
                v: 1.0 - t,
                wind: Wind::new(
                    leaf.wind.sway + leaf.sway_gain * t,
                    leaf.wind.flutter * t,
                    leaf.wind.phase,
                )
                .with_limb(limb),
            });
            d = turn * d;
            normal = turn * normal;
            if let Some(floor) = leaf.floor
                && d.y < 0.0
                && pos.y + d.y * step < floor
            {
                let flat =
                    Vec3::new(d.x, ((floor - pos.y) / step).clamp(d.y, 0.0), d.z).normalize_or(d);
                normal = Quat::from_rotation_arc(d, flat) * normal;
                d = flat;
            }
            limb = limb.and(d, leaf.sway_gain / segments as f32);
            pos += d * step;
        }
        if leaf.fold > 0.0 && points.len() >= 2 {
            // A folded leaf is two strips sharing the midrib.
            let lift = leaf.fold;
            let left: Vec<StripPoint> = points
                .iter()
                .map(|p| {
                    let n = p.normal;
                    StripPoint {
                        pos: p.pos - p.side * 0.5 + n * p.side.length() * lift * 0.5,
                        side: p.side * 0.5 - n * p.side.length() * lift * 0.5,
                        normal: (n - p.side.normalize_or_zero() * lift).normalize_or(n),
                        ..*p
                    }
                })
                .collect();
            let right: Vec<StripPoint> = points
                .iter()
                .map(|p| {
                    let n = p.normal;
                    StripPoint {
                        pos: p.pos + p.side * 0.5 + n * p.side.length() * lift * 0.5,
                        side: p.side * 0.5 + n * p.side.length() * lift * 0.5,
                        normal: (n + p.side.normalize_or_zero() * lift).normalize_or(n),
                        ..*p
                    }
                })
                .collect();
            let mid = (leaf.u_range.0 + leaf.u_range.1) * 0.5;
            let first = self.positions.len() as u32;
            self.strip(&left, (leaf.u_range.0, mid));
            let second = self.positions.len() as u32;
            self.strip(&right, (mid, leaf.u_range.1));
            if grown {
                self.pinned
                    .extend([first, first + 1, second, second + 1].map(|v| (v, leaf.base.y)));
            }
        } else {
            let first = self.positions.len() as u32;
            self.strip(&points, leaf.u_range);
            if grown {
                self.pinned
                    .extend([first, first + 1].map(|v| (v, leaf.base.y)));
            }
        }
    }

    /// A leaf as [`MeshData::leaf`] builds it, shaped by `self.form`: a sheet several
    /// strips wide that can twist, roll up at the tip and wave along its edges. `leaf`
    /// is already at this level's size and segments.
    fn sheet(&mut self, leaf: &Leaf, grown: bool) {
        use std::f32::consts::TAU;
        let form = self.form;
        let dir = leaf.dir.normalize_or(Vec3::Y);
        let mut normal =
            (leaf.normal - dir * leaf.normal.dot(dir)).normalize_or(perpendicular(dir));
        let across = dir.cross(normal).normalize();
        let segments = leaf.segments.max(2);
        let strips = {
            let wanted = form.strips();
            (self.thinning.scaled(wanted, 2) / 2 * 2).max(2)
        };
        let step = leaf.length / segments as f32;
        // The roll is a curl of its own, all of it in the last stretch of the leaf.
        let rolled = |t: f32| {
            let k = ((t - 0.5) / 0.5).clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        };
        let weights: Vec<f32> = (0..segments)
            .map(|i| rolled((i as f32 + 0.5) / segments as f32))
            .collect();
        let whole: f32 = weights.iter().sum::<f32>().max(1e-6);
        self.anchors.push(Anchor {
            pos: leaf.base,
            thick: false,
        });
        let columns = strips + 1;
        let mut d = dir;
        let mut pos = leaf.base;
        let mut limb = leaf.wind.limb;
        // Position, the facing of its row, texture coordinate and wind of every vertex,
        // row by row.
        let mut grid: Vec<(Vec3, Vec3, Vec2, Wind)> =
            Vec::with_capacity((columns * (segments + 1)) as usize);
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let half = leaf.width * 0.5 * leaf.taper.map_or(1.0, |f| f(t));
            let (sin, cos) = (form.twist * t).sin_cos();
            let side = across * cos + normal * sin;
            let face = normal * cos - across * sin;
            let shaded = match leaf.puff {
                Some((centre, amount)) => {
                    let out = (pos - centre).normalize_or(face);
                    face.lerp(out, amount).normalize_or(face)
                }
                None => face,
            };
            let wind = Wind::new(
                leaf.wind.sway + leaf.sway_gain * t,
                leaf.wind.flutter * t,
                leaf.wind.phase,
            )
            .with_limb(limb);
            // Waves start a little way up the leaf: its foot stays where it is fixed.
            let ramp = (t / 0.15).clamp(0.0, 1.0);
            for j in 0..columns {
                let x = j as f32 / strips as f32 * 2.0 - 1.0;
                let out = x.abs();
                let wave = form.wave
                    * out.powf(1.5)
                    * ramp
                    * (TAU * form.waves * t + if x < 0.0 { 1.9 } else { 0.0 }).sin();
                let lift = (leaf.fold * out + wave) * half;
                let u =
                    leaf.u_range.0 + (leaf.u_range.1 - leaf.u_range.0) * j as f32 / strips as f32;
                grid.push((
                    pos + side * (half * x) + face * lift,
                    shaded,
                    Vec2::new(u, 1.0 - t),
                    wind,
                ));
            }
            if i == segments {
                break;
            }
            let turn = Quat::from_axis_angle(
                across,
                leaf.bend / segments as f32 + form.roll * weights[i as usize] / whole,
            );
            d = turn * d;
            normal = turn * normal;
            if let Some(floor) = leaf.floor
                && d.y < 0.0
                && pos.y + d.y * step < floor
            {
                let flat =
                    Vec3::new(d.x, ((floor - pos.y) / step).clamp(d.y, 0.0), d.z).normalize_or(d);
                normal = Quat::from_rotation_arc(d, flat) * normal;
                d = flat;
            }
            limb = limb.and(d, leaf.sway_gain / segments as f32);
            pos += d * step;
        }
        let at = |i: u32, j: u32| grid[(i * columns + j) as usize].0;
        let first = self.positions.len() as u32;
        for i in 0..=segments {
            for j in 0..columns {
                let (pos, facing, uv, wind) = grid[(i * columns + j) as usize];
                // The surface's own normal, from its neighbours, so that light shows
                // the waves and the roll.
                let along = at((i + 1).min(segments), j) - at(i.saturating_sub(1), j);
                let over = at(i, (j + 1).min(strips)) - at(i, j.saturating_sub(1));
                let surface = over.cross(along).normalize_or(facing);
                let normal = match leaf.puff {
                    Some((_, amount)) => surface.lerp(facing, amount).normalize_or(surface),
                    None => surface,
                };
                self.vertex(pos, normal, uv, wind);
            }
        }
        for i in 0..segments {
            for j in 0..strips {
                let a = first + i * columns + j;
                self.quad(a, a + 1, a + columns + 1, a + columns);
            }
        }
        if grown {
            self.pinned
                .extend((0..columns).map(|j| (first + j, leaf.base.y)));
        }
    }

    /// A flat square card centred on `centre`, facing `normal`.
    ///
    /// `anchor` is the point of the card that is fixed to the plant (it has to lie on
    /// the card): the corners flutter, the anchor only moves with what it sits on.
    pub fn card(
        &mut self,
        anchor: Vec3,
        centre: Vec3,
        normal: Vec3,
        size: f32,
        spin: f32,
        wind: Wind,
    ) {
        if !self.thinning.next() {
            return;
        }
        // A bigger card grows away from the point it is fixed at.
        let grow = self.thinning.grow_length;
        let (centre, size) = (anchor + (centre - anchor) * grow, size * grow);
        let n = normal.normalize_or(Vec3::Y);
        let x = Quat::from_axis_angle(n, spin) * perpendicular(n);
        let y = n.cross(x);
        let h = size * 0.5;
        self.anchors.push(Anchor {
            pos: anchor,
            thick: false,
        });
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let first = self.positions.len() as u32;
        for (cx, cy) in corners {
            self.vertex(
                centre + x * cx * h + y * cy * h,
                n,
                Vec2::new(cx * 0.5 + 0.5, 0.5 - cy * 0.5),
                wind,
            );
        }
        let offset = anchor - centre;
        let (ax, ay) = (
            (offset.dot(x) / h).clamp(-0.9, 0.9),
            (offset.dot(y) / h).clamp(-0.9, 0.9),
        );
        self.vertex(
            anchor,
            n,
            Vec2::new(ax * 0.5 + 0.5, 0.5 - ay * 0.5),
            Wind {
                flutter: 0.0,
                ..wind
            },
        );
        for i in 0..4 {
            self.triangle(first + 4, first + i, first + (i + 1) % 4);
        }
    }

    /// An ellipsoid with radii `radii`, its long axis along `axis`.
    pub fn ellipsoid(
        &mut self,
        centre: Vec3,
        radii: Vec3,
        axis: Vec3,
        rings: u32,
        sectors: u32,
        wind: Wind,
    ) {
        let rings = self.thinning.scaled(rings.max(2), 3);
        let sectors = self.thinning.scaled(sectors.max(3), 4);
        self.volume += 4.0 / 3.0 * std::f32::consts::PI * radii.x * radii.y * radii.z;
        let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y));
        let first = self.positions.len() as u32;
        for pole in [-1.0, 0.0, 1.0] {
            self.anchors.push(Anchor {
                pos: centre + rot * Vec3::Y * radii.y * pole,
                thick: true,
            });
        }
        self.fixed
            .extend(first..first + (rings + 1) * (sectors + 1));
        for r in 0..=rings {
            let phi = r as f32 / rings as f32 * std::f32::consts::PI;
            for s in 0..=sectors {
                let theta = s as f32 / sectors as f32 * std::f32::consts::TAU;
                let unit = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                let normal = rot * (unit / radii.max(Vec3::splat(1e-5))).normalize_or(Vec3::Y);
                self.vertex(
                    centre + rot * (unit * radii),
                    normal,
                    Vec2::new(s as f32 / sectors as f32, r as f32 / rings as f32),
                    wind,
                );
            }
        }
        let ring = sectors + 1;
        for r in 0..rings {
            for s in 0..sectors {
                let a = first + r * ring + s;
                self.quad(a, a + 1, a + ring + 1, a + ring);
            }
        }
    }

    /// A shape turned on a lathe, see [`Lathe`]. It is fixed at its base and is not
    /// simplified.
    pub fn lathe(&mut self, lathe: &Lathe) {
        let profile = lathe.profile;
        if profile.len() < 2 {
            return;
        }
        let ribs = if lathe.ribs >= 2 && lathe.rib_depth > 0.0 {
            lathe.ribs
        } else {
            0
        };
        let sectors = if ribs > 0 {
            // A crease and a bulge each need a vertex.
            ribs * self
                .thinning
                .scaled((lathe.sectors.max(3) / ribs).max(2), 2)
        } else {
            self.thinning.scaled(lathe.sectors.max(3), 4)
        };
        self.volume += lathe.volume();
        let axis = lathe.axis.normalize_or(Vec3::Y);
        let side = (lathe.toward - axis * lathe.toward.dot(axis)).normalize_or(perpendicular(axis));
        let (length, radius) = (lathe.length, lathe.radius);
        let first = self.positions.len() as u32;
        let ring = sectors + 1;
        let rows = profile.len() as u32;
        self.anchors.push(Anchor {
            pos: lathe.base,
            thick: true,
        });
        self.fixed.extend(first..first + rows * ring);
        // Distance along the outline, for the texture.
        let mut run = vec![0.0f32; profile.len()];
        for i in 1..profile.len() {
            let (a, b) = (profile[i - 1], profile[i]);
            run[i] = run[i - 1] + ((b.0 - a.0) * length).hypot((b.1 - a.1) * radius);
        }
        let whole = run[profile.len() - 1].max(1e-9);
        for (i, &(along, out)) in profile.iter().enumerate() {
            // The axis is an arc that turns by `bend` over its length.
            let turn = lathe.bend * along;
            let (centre, forward) = if lathe.bend.abs() < 1e-4 {
                (lathe.base + axis * along * length, axis)
            } else {
                let r = length / lathe.bend;
                (
                    lathe.base + axis * r * turn.sin() + side * r * (1.0 - turn.cos()),
                    axis * turn.cos() + side * turn.sin(),
                )
            };
            let across = side * turn.cos() - axis * turn.sin();
            let other = forward.cross(across);
            // The outline's own direction here, in metres, and what faces out of it.
            let (before, after) = (
                profile[i.saturating_sub(1)],
                profile[(i + 1).min(profile.len() - 1)],
            );
            let (d_along, d_out) = ((after.0 - before.0) * length, (after.1 - before.1) * radius);
            let scale = d_along.hypot(d_out).max(1e-9);
            let (n_out, n_along) = (d_along / scale, -d_out / scale);
            for s in 0..ring {
                let theta = s as f32 / sectors as f32 * std::f32::consts::TAU;
                let crease = if ribs > 0 {
                    1.0 - lathe.rib_depth * (1.0 - (theta * ribs as f32 * 0.5).cos().abs())
                } else {
                    1.0
                };
                let radial = across * theta.cos() + other * theta.sin();
                if out <= 0.0 {
                    // On the axis the ring is one point: every vertex of it is the
                    // same, so the optimizer welds them into one. A thorn is then six
                    // vertices to four triangles, where a ring of its own at the tip
                    // made it more vertices than a graphics card's cache makes use of.
                    self.vertex(
                        centre,
                        (forward * n_along).normalize_or(forward),
                        Vec2::new(0.5, run[i] / whole),
                        lathe.wind,
                    );
                    continue;
                }
                self.vertex(
                    centre + radial * out * radius * crease,
                    (radial * n_out + forward * n_along).normalize_or(radial),
                    Vec2::new(s as f32 / sectors as f32, run[i] / whole),
                    lathe.wind,
                );
            }
        }
        for i in 0..rows - 1 {
            let (near, far) = (profile[i as usize].1, profile[i as usize + 1].1);
            // A point given twice is a crease: two rings with the normals of either side,
            // and nothing between them.
            if profile[i as usize] == profile[i as usize + 1] {
                continue;
            }
            for s in 0..sectors {
                let a = first + i * ring + s;
                // Where the outline meets the axis the ring is one point.
                if near > 0.0 {
                    self.triangle(a, a + 1, a + ring + 1);
                }
                if far > 0.0 {
                    self.triangle(a, a + ring + 1, a + ring);
                }
            }
        }
    }

    /// The upper half of an ellipsoid (a dome), closed by a flat underside facing `-axis`.
    pub fn dome(
        &mut self,
        centre: Vec3,
        radius: f32,
        height: f32,
        axis: Vec3,
        sectors: u32,
        wind: Wind,
    ) {
        let rings = 3;
        let sectors = self.thinning.scaled(sectors.max(5), 5);
        self.volume += 2.0 / 3.0 * std::f32::consts::PI * radius * radius * height;
        let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y));
        let first = self.positions.len() as u32;
        self.anchors.push(Anchor {
            pos: centre,
            thick: true,
        });
        self.fixed
            .extend(first..first + (rings + 1) * (sectors + 1));
        for r in 0..=rings {
            let phi = r as f32 / rings as f32 * std::f32::consts::FRAC_PI_2;
            for s in 0..=sectors {
                let theta = s as f32 / sectors as f32 * std::f32::consts::TAU;
                let unit = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                let pos = Vec3::new(unit.x * radius, unit.y * height, unit.z * radius);
                // Planar UVs: the texture is seen from above.
                let uv = Vec2::new(unit.x * 0.5 + 0.5, unit.z * 0.5 + 0.5);
                self.vertex(centre + rot * pos, rot * unit, uv, wind);
            }
        }
        let ring = sectors + 1;
        for r in 0..rings {
            for s in 0..sectors {
                let a = first + r * ring + s;
                self.quad(a, a + 1, a + ring + 1, a + ring);
            }
        }
        // The underside, so that stems and petals pass through a surface on the way in.
        let down = rot * Vec3::NEG_Y;
        let under = self.positions.len() as u32;
        self.vertex(centre, down, Vec2::splat(0.5), wind);
        for s in 0..=sectors {
            let theta = s as f32 / sectors as f32 * std::f32::consts::TAU;
            let unit = Vec3::new(theta.cos(), 0.0, theta.sin());
            self.vertex(
                centre + rot * (unit * radius),
                down,
                Vec2::new(unit.x * 0.5 + 0.5, unit.z * 0.5 + 0.5),
                wind,
            );
        }
        for s in 0..sectors {
            self.triangle(under, under + 1 + s, under + 2 + s);
        }
    }
}

/// A shape turned on a lathe: an outline spun about an axis, which may bend. Caps,
/// bulbs, pods, bells, orbs and thorns are all this with different outlines.
#[derive(Clone, Copy)]
pub struct Lathe<'a> {
    /// Where the axis starts, and where the shape is fixed to the plant.
    pub base: Vec3,
    pub axis: Vec3,
    /// Length along the axis, metres.
    pub length: f32,
    /// The radius where the outline is widest, metres.
    pub radius: f32,
    /// The outline from the base to the far end: how far along the axis (0 to 1) and
    /// how far from it (0 to 1). The outside is on the right of the way it runs, seen
    /// with the axis pointing up, so it may turn back along the axis: the underside of
    /// a cap, the inner wall of a bell.
    pub profile: &'a [(f32, f32)],
    /// How far the axis turns over its length, radians, towards `toward`.
    pub bend: f32,
    pub toward: Vec3,
    /// Bulges around the shape with creases between them; 0 or 1 leaves it round.
    pub ribs: u32,
    /// How deep the creases are, as a share of the radius.
    pub rib_depth: f32,
    /// Faces around; with ribs, at least two to each.
    pub sectors: u32,
    /// The whole shape moves as one piece with this.
    pub wind: Wind,
}

impl Lathe<'_> {
    /// What the shape holds, m³: its walls only where the outline turns back.
    pub fn volume(&self) -> f32 {
        let mut volume = 0.0;
        for pair in self.profile.windows(2) {
            let ((a0, r0), (a1, r1)) = (pair[0], pair[1]);
            volume += (a1 - a0) * (r0 * r0 + r0 * r1 + r1 * r1);
        }
        (volume * std::f32::consts::FRAC_PI_3 * self.length * self.radius * self.radius).abs()
    }

    /// The largest area it shows from the side, m².
    pub fn outline(&self) -> f32 {
        let mut area = 0.0;
        for pair in self.profile.windows(2) {
            let ((a0, r0), (a1, r1)) = (pair[0], pair[1]);
            area += (a1 - a0).max(0.0) * (r0 + r1);
        }
        area * self.length * self.radius
    }
}

/// Parameters of [`MeshData::leaf`].
#[derive(Clone, Copy)]
pub struct Leaf {
    pub base: Vec3,
    pub dir: Vec3,
    pub normal: Vec3,
    pub length: f32,
    pub width: f32,
    pub bend: f32,
    pub fold: f32,
    pub segments: u32,
    /// Wind at the tip; `flutter` fades to zero at the base.
    pub wind: Wind,
    /// Extra sway gained along the leaf (long fronds and blades swing at the tip).
    pub sway_gain: f32,
    pub u_range: (f32, f32),
    /// Blend shading normals towards "away from this point" for a soft, full crown.
    pub puff: Option<(Vec3, f32)>,
    /// Width multiplier along the leaf for shapes cut in geometry instead of alpha.
    pub taper: Option<fn(f32) -> f32>,
    /// The leaf flattens out instead of dropping below this height.
    pub floor: Option<f32>,
}

impl Default for Leaf {
    fn default() -> Self {
        Self {
            base: Vec3::ZERO,
            dir: Vec3::Y,
            normal: Vec3::Z,
            length: 0.1,
            width: 0.05,
            bend: 0.0,
            fold: 0.0,
            segments: 2,
            wind: Wind::default(),
            sway_gain: 0.0,
            u_range: (0.0, 1.0),
            puff: None,
            floor: None,
            taper: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lathe_turns_a_ball_that_faces_outwards() {
        let rings = 24;
        let profile: Vec<(f32, f32)> = (0..=rings)
            .map(|i| {
                let phi = i as f32 / rings as f32 * std::f32::consts::PI;
                ((1.0 - phi.cos()) * 0.5, phi.sin())
            })
            .collect();
        for (bend, ribs) in [(0.0, 0), (0.8, 0), (0.0, 6), (-0.6, 5)] {
            let lathe = Lathe {
                base: Vec3::new(0.3, 1.0, -0.2),
                axis: Vec3::new(0.2, -1.0, 0.1),
                length: 0.4,
                radius: 0.2,
                profile: &profile,
                bend,
                toward: Vec3::X,
                ribs,
                rib_depth: 0.2,
                sectors: 24,
                wind: Wind::default(),
            };
            let mut mesh = MeshData::default();
            mesh.lathe(&lathe);
            // A ball 0.4 m across.
            let ball = 4.0 / 3.0 * std::f32::consts::PI * 0.2f32.powi(3);
            assert!((lathe.volume() - ball).abs() < ball * 0.02);
            assert_eq!(mesh.volume, lathe.volume());
            assert!(mesh.triangle_count() > 0);
            for t in mesh.indices.chunks(3) {
                let [a, b, c] =
                    [t[0], t[1], t[2]].map(|i| Vec3::from_array(mesh.positions[i as usize]));
                let face = (b - a).cross(c - a);
                assert!(face.length() > 1e-12, "a triangle without area");
                for i in t {
                    let normal = Vec3::from_array(mesh.normals[*i as usize]);
                    assert!((normal.length() - 1.0).abs() < 1e-3);
                    assert!(
                        face.dot(normal) > 0.0,
                        "bend {bend}, ribs {ribs}: a face turned in"
                    );
                }
            }
        }
    }

    #[test]
    fn a_lathe_faces_both_walls_of_a_bell() {
        // Up the outside, back down the inside.
        let profile = [(0.0, 0.0), (0.3, 0.7), (1.0, 1.0), (0.3, 0.5), (0.1, 0.0)];
        let mut mesh = MeshData::default();
        mesh.lathe(&Lathe {
            base: Vec3::ZERO,
            axis: Vec3::Y,
            length: 1.0,
            radius: 1.0,
            profile: &profile,
            bend: 0.0,
            toward: Vec3::X,
            ribs: 0,
            rib_depth: 0.0,
            sectors: 12,
            wind: Wind::default(),
        });
        let ring = 13;
        // The outer wall faces away from the axis, the inner wall towards it.
        let outer = Vec3::from_array(mesh.normals[ring]);
        let inner = Vec3::from_array(mesh.normals[3 * ring]);
        let out = Vec3::from_array(mesh.positions[ring]).normalize();
        assert!(outer.dot(out) > 0.3, "{outer}");
        assert!(inner.dot(out) < -0.3, "{inner}");
        for t in mesh.indices.chunks(3) {
            let [a, b, c] =
                [t[0], t[1], t[2]].map(|i| Vec3::from_array(mesh.positions[i as usize]));
            let normal = Vec3::from_array(mesh.normals[t[0] as usize]);
            assert!((b - a).cross(c - a).dot(normal) > 0.0);
        }
    }

    #[test]
    fn a_limb_turns_across_itself() {
        // A limb along +X whose sway weight grows from 0 to 1: swung across, its tip
        // moves the whole way; swung along itself, not at all.
        let mut path = [0.0, 1.0].map(|x| TubePoint {
            pos: Vec3::X * x,
            radius: 0.1,
            sway: x,
            limb: Limb::ZERO,
        });
        Limb::fill(&mut path, Limb::ZERO);
        let tip = path[1];
        let moved = |swing: Vec3| swing * tip.sway - tip.limb.times(swing);
        assert!((moved(Vec3::Z) - Vec3::Z).length() < 1e-6);
        assert!(moved(Vec3::X).length() < 1e-6);
        // Halfway along, the limb is halfway between its ends.
        let half = path[0].limb.lerp(tip.limb, 0.5);
        assert!((half.times(Vec3::X) - Vec3::X * 0.5).length() < 1e-6);
    }
}
