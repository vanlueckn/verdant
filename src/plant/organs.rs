//! What a woody plant carries besides leaves, blossoms and fruits: shapes turned on a
//! lathe (orbs, bulbs, pods, caps, bells), curls, flower heads, thorns, bristles and
//! hanging strings, and two ways of drawing its wood: swollen, and as a bundle of
//! strands.
//!
//! Each organ is built at a [`Socket`], a place on a branch with the wind of that
//! place, and tells what it weighs and how much wind it catches ([`Carried`]), so the
//! branch sags and sways under it like under anything else.
//!
//! Organs draw their random numbers from generators of their own ([`Dice`]), one per
//! branch: switching one on changes nothing else about the plant.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI, TAU};

use bevy::math::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::{
    Builder, FLOWER_KG_PER_M2, Glow, LEAF_KG_PER_M2, Look, MaterialSpec, bark_material, detailed,
};
use crate::{
    meshdata::{Lathe, Leaf, LeafForm, Limb, TubePoint, Wind, perpendicular},
    rng::Rng,
    texture::{BarkStyle, Rgb, TextureSpec},
};

/// Pods, bulbs and caps are hollow or spongy: about a third of a fruit, kg/m³.
pub(crate) const POD_KG_PER_M3: f32 = 300.0;
/// Drag coefficient of a round organ, as for fruits.
const POD_DRAG: f32 = 0.5;
/// How far the end of a hanging string swings beyond what it hangs from, as a share of
/// its length, in wind of strength 1.
const BEARD_SWING: f32 = 0.2;
/// Drag coefficient of a thin round string or thorn.
const STRING_DRAG: f32 = 1.0;
/// As for leaves: how much of a sliver's area the wind gets hold of.
const SLIVER_DRAG: f32 = 0.06;
/// How much of the drawn trunk the core of a strand trunk takes up, and so how thick a
/// branch leaving it may be drawn.
const CORE: f32 = 0.62;

/// The shape at the end of a twig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrganKind {
    #[default]
    None,
    /// A ball.
    Orb,
    /// A drop, widest towards its far end.
    Bulb,
    /// A spindle with a pointed end and a collar at its base.
    Pod,
    /// A mushroom cap.
    Cap,
    /// A bell, open at its far end.
    Bell,
    /// A club: the twig swells into a rounded end.
    Club,
    /// A tendril rolled up at its end.
    Curl,
    /// A flower head with petals.
    Blossom,
}

impl OrganKind {
    pub const ALL: [OrganKind; 9] = [
        OrganKind::None,
        OrganKind::Orb,
        OrganKind::Bulb,
        OrganKind::Pod,
        OrganKind::Cap,
        OrganKind::Bell,
        OrganKind::Club,
        OrganKind::Curl,
        OrganKind::Blossom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OrganKind::None => "None",
            OrganKind::Orb => "Orb",
            OrganKind::Bulb => "Bulb",
            OrganKind::Pod => "Pod",
            OrganKind::Cap => "Cap",
            OrganKind::Bell => "Bell",
            OrganKind::Club => "Club",
            OrganKind::Curl => "Curl",
            OrganKind::Blossom => "Blossom",
        }
    }
}

/// What the twigs carry at their ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipOrgan {
    pub kind: OrganKind,
    /// The share of the twigs that carry one.
    pub share: f32,
    /// How long it is, metres; a blossom is this far across.
    pub size: f32,
    /// How wide it is next to its length; for a curl, how thick.
    pub width: f32,
    /// Bulges around a turned shape, with creases between them.
    pub ribs: u32,
    pub rib_depth: f32,
    /// How far the axis of a turned shape bends over its length, radians.
    pub bend: f32,
    /// The length of the stalk a turned shape hangs from, metres; 0 seats it on the
    /// end of the twig, pointing the way the twig does.
    pub hang: f32,
    /// The colour: of a turned shape, that of its far end; of a blossom, that of its
    /// petals.
    pub color: Rgb,
    /// The second colour: where a turned shape sits on its twig, the inside of a petal.
    pub blush: Rgb,
    /// How often a curl turns.
    pub turns: f32,
    pub petals: u32,
    pub petal_layers: u32,
    /// How far the petals of a blossom stand up: 0 flat, 1 closed.
    pub cup: f32,
    /// The colour of the middle of a blossom.
    pub centre: Rgb,
}

impl Default for TipOrgan {
    fn default() -> Self {
        Self {
            kind: OrganKind::None,
            share: 1.0,
            size: 0.25,
            width: 0.6,
            ribs: 0,
            rib_depth: 0.25,
            bend: 0.0,
            hang: 0.0,
            color: [0.75, 0.3, 0.45],
            blush: [0.95, 0.75, 0.4],
            turns: 1.75,
            petals: 7,
            petal_layers: 3,
            cup: 0.5,
            centre: [0.9, 0.7, 0.2],
        }
    }
}

/// Strings hanging from the branches, with beads at their joints or moss along them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beard {
    /// Strings to a metre of branch; 0 is none.
    pub density: f32,
    /// The longest a string is, metres.
    pub length: f32,
    /// Its radius, metres.
    pub thickness: f32,
    pub color: Rgb,
    /// Beads on each string.
    pub beads: u32,
    /// How far across a bead is, metres.
    pub bead_size: f32,
    pub bead_color: Rgb,
    /// Slivers of moss at each joint of a string.
    pub fuzz: u32,
    /// How long a sliver is, metres.
    pub fuzz_size: f32,
    pub fuzz_color: Rgb,
}

impl Default for Beard {
    fn default() -> Self {
        Self {
            density: 0.0,
            length: 0.8,
            thickness: 0.004,
            color: [0.45, 0.5, 0.35],
            beads: 0,
            bead_size: 0.03,
            bead_color: [0.9, 0.8, 0.5],
            fuzz: 0,
            fuzz_size: 0.08,
            fuzz_color: [0.55, 0.62, 0.42],
        }
    }
}

/// Bristles standing out of the wood.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fringe {
    /// Bristles to a metre of wood; 0 is none.
    pub density: f32,
    /// How far a bristle stands out of the wood, metres.
    pub length: f32,
    pub width: f32,
    /// The orders of branches that carry them besides the stems: 0 is the stems alone.
    pub levels: u32,
    pub base: Rgb,
    pub tip: Rgb,
}

impl Default for Fringe {
    fn default() -> Self {
        Self {
            density: 0.0,
            length: 0.12,
            width: 0.012,
            levels: 0,
            base: [0.25, 0.2, 0.3],
            tip: [0.85, 0.8, 0.95],
        }
    }
}

/// Thorns along the wood.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Thorns {
    /// Thorns to a metre of wood; 0 is none.
    pub density: f32,
    /// How far a thorn stands out of the wood, metres. On thin wood they are shorter.
    pub length: f32,
    /// How wide a thorn is where it leaves the wood, metres.
    pub width: f32,
    /// The orders of branches that carry them besides the stems. A file that leaves
    /// it out gets 4, the most the panel's trees have: a deeper tree, which only a
    /// file can ask for, needs it set to carry thorns on every order.
    pub levels: u32,
    pub color: Rgb,
}

impl Default for Thorns {
    fn default() -> Self {
        Self {
            density: 0.0,
            length: 0.08,
            width: 0.014,
            // Every order a tree of the panel can have: its branching ends at 4.
            levels: 4,
            color: [0.3, 0.2, 0.16],
        }
    }
}

/// How much thicker the wood is drawn than it is: a swollen foot, a belly, club ends.
/// Only the drawing: the wood inside carries the plant as before, and the flesh around
/// it weighs on it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flesh {
    /// How much thicker a stem is at the ground, falling off upwards: 1 is twice.
    pub base: f32,
    /// How much thicker a stem is at `belly_at`.
    pub belly: f32,
    /// Where along a stem its belly is, 0 to 1.
    pub belly_at: f32,
    /// How thick the ends of the twigs are next to their feet; 0 leaves them pointed.
    pub club: f32,
    /// What the flesh weighs, kg/m³.
    pub density: f32,
}

impl Default for Flesh {
    fn default() -> Self {
        Self {
            base: 0.0,
            belly: 0.0,
            belly_at: 0.4,
            club: 0.0,
            density: 300.0,
        }
    }
}

/// A stem drawn as strands twisting around one another.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strands {
    /// How many strands; fewer than 2 draws the stem as one.
    pub count: u32,
    /// How often the strands wind around the stem over its length.
    pub twist: f32,
    /// How far the strands run out over the ground as roots, in trunk widths.
    pub roots: f32,
}

impl Default for Strands {
    fn default() -> Self {
        Self {
            count: 0,
            twist: 0.6,
            roots: 0.5,
        }
    }
}

/// Everything in this module that a woody plant may carry. All of it is off by
/// default, and a plant without any is built as before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Organs {
    pub tip: TipOrgan,
    pub beard: Beard,
    pub fringe: Fringe,
    pub thorns: Thorns,
    pub flesh: Flesh,
    pub strands: Strands,
}

impl Organs {
    pub fn any(&self) -> bool {
        self.tip.kind != OrganKind::None
            || self.beard.density > 0.0
            || self.fringe.density > 0.0
            || self.thorns.density > 0.0
            || self.flesh.base != 0.0
            || self.flesh.belly != 0.0
            || self.flesh.club > 0.0
            || self.strands.count >= 2
    }

    /// Whether the twigs carry something that shows as much as leaves would. A level
    /// of detail then leaves out as few of them as of leafy twigs.
    pub fn dress_twigs(&self) -> bool {
        self.tip.kind != OrganKind::None || self.flesh.club > 0.0
    }
}

/// The generators the organs of one branch draw from. Each kind of organ has its own,
/// so that switching one on or off leaves the others as they were.
pub(crate) struct Dice {
    pub wood: Rng,
    pub fringe: Rng,
    pub thorns: Rng,
    pub beards: Rng,
    pub tip: Rng,
}

impl Dice {
    /// For the branch that is grown as number `index` of the plant with seed `seed`:
    /// the same in every pass over the plant and at every level of detail.
    pub fn new(seed: u32, index: usize) -> Self {
        let mut r = Rng::new(
            ((seed as u64) << 32)
                ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                ^ 0x6f72_6761_6e73,
        );
        Self {
            wood: r.fork(),
            fringe: r.fork(),
            thorns: r.fork(),
            beards: r.fork(),
            tip: r.fork(),
        }
    }
}

/// A place on a branch where an organ sits.
#[derive(Clone, Copy)]
pub(crate) struct Socket {
    /// On the axis of the branch.
    pub pos: Vec3,
    /// The way the branch runs here.
    pub dir: Vec3,
    /// How thick the branch is drawn here.
    pub radius: f32,
    /// The length of a stretch of the branch between two joints.
    pub step: f32,
    /// How far this place swings in wind of strength 1, metres.
    pub swing: f32,
    /// The swing a sway weight of 1 stands for, metres.
    pub scale: f32,
    pub limb: Limb,
    pub phase: f32,
}

impl Socket {
    /// The sway weight of something that swings `metres` far.
    fn sway(&self, metres: f32) -> f32 {
        (metres / self.scale.max(1e-6)).clamp(0.0, 1.0)
    }

    /// The wind of what is fixed here and moves with this place as one piece.
    fn wind(&self) -> Wind {
        Wind::new(self.sway(self.swing), 0.0, self.phase).with_limb(self.limb)
    }

    /// Whether something leaving the axis along `dir` comes out through the bark well
    /// above the ground. The foot of a leaning trunk has its rim off the ground on one
    /// side, and what leaves lower than that comes out under the rim, joined to nothing.
    fn clears_ground(&self, dir: Vec3) -> bool {
        (self.pos + dir * self.radius).y > self.radius * 0.4
    }

    fn point(&self, pos: Vec3, radius: f32) -> TubePoint {
        TubePoint {
            pos,
            radius,
            sway: self.sway(self.swing),
            limb: self.limb,
        }
    }
}

/// What organs add to the branch they sit on.
#[derive(Clone, Copy, Default)]
pub(crate) struct Carried {
    /// kg, and the sum of mass × position.
    pub mass: f32,
    pub moment: Vec3,
    /// Area held into the wind, m², and the sum of area × position.
    pub drag: f32,
    pub drag_moment: Vec3,
    /// The furthest any of it swings in wind of strength 1, metres.
    pub swing: f32,
}

impl Carried {
    fn add(&mut self, mass: f32, drag: f32, pos: Vec3) {
        self.mass += mass;
        self.moment += pos * mass;
        self.drag += drag;
        self.drag_moment += pos * drag;
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// A count of rows or joints at this level of detail.
fn rows(count: f32, detail: f32, min: u32, out: &Builder) -> u32 {
    let full = detailed(count, detail, min);
    if out.lod.is_full() {
        full
    } else {
        ((full as f32 * out.lod.mesh.clamp(0.2, 1.0)).round() as u32).max(min)
    }
}

fn skin(color: Rgb, blush: Rgb, roughness: f32) -> MaterialSpec {
    MaterialSpec {
        texture: TextureSpec::Fruit { color, blush },
        roughness,
        thin: false,
        glow: Glow::default(),
        look: Look::default(),
    }
}

pub(crate) fn sliver(base: Rgb, tip: Rgb) -> MaterialSpec {
    MaterialSpec {
        texture: TextureSpec::Blade {
            base,
            tip,
            dry: tip,
        },
        roughness: 0.7,
        thin: true,
        glow: Glow::default(),
        look: Look::default(),
    }
}

/// A sliver narrows to a point.
pub(crate) fn pointed(t: f32) -> f32 {
    1.0 - 0.9 * t
}

/// What a tube holds, m³, the area it shows from the side, m², and the sum of volume ×
/// position.
fn tube_size(path: &[TubePoint]) -> (f32, f32, Vec3) {
    let (mut volume, mut area, mut moment) = (0.0, 0.0, Vec3::ZERO);
    for pair in path.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let length = (c.pos - a.pos).length();
        let v =
            FRAC_PI_3 * length * (a.radius * a.radius + a.radius * c.radius + c.radius * c.radius);
        volume += v;
        area += length * (a.radius + c.radius);
        moment += (a.pos + c.pos) * 0.5 * v;
    }
    (volume, area, moment)
}

// ---------------------------------------------------------------------------------
// Flower heads
// ---------------------------------------------------------------------------------

/// A flower head: a domed middle with layers of petals around it.
pub(crate) struct Head {
    pub centre_size: f32,
    pub centre_color: Rgb,
    pub petals: u32,
    pub petal_layers: u32,
    pub petal_length: f32,
    pub petal_width: f32,
    pub cup: f32,
    pub curl: f32,
    pub pointed: f32,
    pub petal_color: Rgb,
    pub petal_inner: Rgb,
}

/// Builds a flower head at `centre`, looking along `axis`. Flowers, the blooms of
/// grasses and the blossoms of trees are all this.
pub(crate) fn head(
    p: &Head,
    detail: f32,
    r: &mut Rng,
    out: &mut Builder,
    centre: Vec3,
    axis: Vec3,
    scale: f32,
    wind: Wind,
) {
    let size = p.centre_size * scale;
    out.part("centres", || MaterialSpec {
        texture: TextureSpec::Centre {
            color: p.centre_color,
        },
        roughness: 0.85,
        thin: false,
        glow: Glow::default(),
        look: Look::default(),
    })
    .dome(
        centre - axis * size * 0.12,
        size,
        size * 0.35,
        axis,
        detailed(8.0, detail, 5),
        wind,
    );

    let x = perpendicular(axis);
    let layers = p.petal_layers.max(1);
    let spin = r.f32() * TAU;
    for layer in 0..layers {
        let lf = layer as f32;
        // Inner layers stand a little more upright and are a little shorter.
        let elevation = (p.cup * FRAC_PI_2 * 0.95 + lf * 0.22).clamp(-1.4, 1.5);
        let length = p.petal_length * scale * (1.0 - 0.14 * lf);
        for k in 0..p.petals.max(1) {
            let a = spin + (k as f32 + 0.5 * lf) / p.petals.max(1) as f32 * TAU + r.signed() * 0.04;
            let radial = Quat::from_axis_angle(axis, a) * x;
            let dir = radial * elevation.cos() + axis * elevation.sin();
            let normal = axis * elevation.cos() - radial * elevation.sin();
            out.part("petals", || MaterialSpec {
                texture: TextureSpec::Petal {
                    color: p.petal_color,
                    inner: p.petal_inner,
                    pointed: p.pointed,
                },
                roughness: 0.6,
                thin: true,
                glow: Glow::default(),
                look: Look::default(),
            })
            .leaf(&Leaf {
                // Petals start inside the centre.
                base: centre + radial * size * 0.6,
                dir,
                normal,
                length: length * r.range(0.92, 1.05),
                width: p.petal_width * scale,
                bend: p.curl + r.signed() * 0.08,
                fold: 0.0,
                segments: detailed(3.0, detail, 2),
                // On a tree the head turns with the limbs it hangs from; a flower's
                // stalk has none.
                wind: Wind::new(wind.sway, 0.7, wind.phase).with_limb(wind.limb),
                sway_gain: 0.0,
                ..Leaf::default()
            });
        }
    }
}

// ---------------------------------------------------------------------------------
// At the end of a twig
// ---------------------------------------------------------------------------------

/// The outline of a turned shape, see [`Lathe::profile`], and how far along it the
/// end of the twig sits that carries it.
fn outline(kind: OrganKind, rows: u32) -> (Vec<(f32, f32)>, f32) {
    let rows = rows.max(4);
    match kind {
        OrganKind::Bulb => {
            // A ball drawn out towards its foot, with a neck.
            let points = (0..=rows)
                .map(|i| {
                    let phi = i as f32 / rows as f32 * PI;
                    let along = ((1.0 - phi.cos()) * 0.5).powf(0.69);
                    let neck = 1.0 - 0.5 * (1.0 - along).powi(4);
                    (along, phi.sin() * neck)
                })
                .collect();
            (points, 0.07)
        }
        OrganKind::Pod => {
            // A spindle with a point, behind a collar.
            let body = |a: f32| (PI * a).sin().max(0.0).powf(1.1) * (1.0 - a).powf(0.3);
            let peak = (1..40)
                .map(|i| body(i as f32 / 40.0))
                .fold(0.0f32, f32::max)
                .max(1e-6);
            let mut points = vec![(0.0, 0.0), (0.035, 0.42), (0.07, 0.8), (0.1, 0.45)];
            let rest = rows.max(5);
            for i in 0..=rest {
                let a = 0.13 + (1.0 - 0.13) * i as f32 / rest as f32;
                points.push((a, body(a) / peak));
            }
            (points, 0.05)
        }
        OrganKind::Cap => {
            // From the middle of the underside out to the rim, and over the top back
            // to the axis. The rim is a crease, given twice: smoothed over it, the
            // normals of the side of the cap pointed down its stalk.
            let mut points = vec![
                (0.3, 0.0),
                (0.26, 0.45),
                (0.12, 0.88),
                (0.0, 1.0),
                (0.0, 1.0),
            ];
            let top = rows.max(4);
            for i in 1..=top {
                let phi = i as f32 / top as f32 * FRAC_PI_2;
                points.push((phi.sin().powf(1.2), phi.cos()));
            }
            (points, 0.45)
        }
        OrganKind::Club => {
            // Out of the twig, wider and wider, to a round end.
            let mut points = vec![(0.0, 0.0), (0.02, 0.24), (0.25, 0.34), (0.5, 0.62)];
            let end = rows.max(4);
            for i in 0..=end {
                let phi = i as f32 / end as f32 * FRAC_PI_2;
                points.push((0.78 + 0.22 * phi.sin(), 0.22 + 0.78 * phi.cos()));
            }
            // The last row is on the axis.
            if let Some(last) = points.last_mut() {
                last.1 = 0.0;
            }
            (points, 0.3)
        }
        OrganKind::Bell => (
            vec![
                (0.0, 0.0),
                (0.08, 0.35),
                (0.3, 0.6),
                (0.7, 0.8),
                (0.95, 1.0),
                (1.0, 0.97),
                (0.9, 0.88),
                (0.6, 0.7),
                (0.25, 0.5),
                (0.12, 0.0),
            ],
            0.06,
        ),
        _ => {
            let points = (0..=rows)
                .map(|i| {
                    let phi = i as f32 / rows as f32 * PI;
                    ((1.0 - phi.cos()) * 0.5, phi.sin())
                })
                .collect();
            (points, 0.1)
        }
    }
}

/// What the end of a twig carries. `bark` is the material of the wood, for stalks and
/// curls, with its texture repeating `bark_v` times a metre; `wood` what a cubic metre
/// of it weighs.
pub(crate) fn tip(
    o: &TipOrgan,
    detail: f32,
    r: &mut Rng,
    out: &mut Builder,
    s: &Socket,
    bark: &dyn Fn() -> MaterialSpec,
    bark_v: f32,
    wood: f32,
) -> Carried {
    let mut carried = Carried::default();
    if o.kind == OrganKind::None {
        return carried;
    }
    let grows = r.chance(o.share);
    let size = o.size * r.range(0.85, 1.15);
    let spin = r.f32() * TAU;
    let vary = r.range(0.6, 1.2);
    if !grows || size <= 1e-4 {
        return carried;
    }
    let side = Quat::from_axis_angle(s.dir, spin) * perpendicular(s.dir);
    match o.kind {
        OrganKind::Curl => {
            // A tube whose heading turns faster and faster, which rolls its end up. It
            // starts inside the twig and moves with the twig's end as one piece.
            let joints = rows(10.0 + 8.0 * o.turns.abs(), detail, 6, out);
            let whole = size * (1.2 + 1.3 * o.turns.abs());
            let thick = (size * 0.07 * o.width).max(0.0008);
            let back = (thick * 2.0).min(s.step * 0.5);
            let lift = s.dir.cross(side);
            let mut path = Vec::with_capacity(joints as usize + 2);
            path.push(s.point(s.pos - s.dir * back, thick.min(s.radius * 0.6).max(1e-4)));
            let mut pos = s.pos;
            let step = whole / joints as f32;
            for k in 0..=joints {
                let u = k as f32 / joints as f32;
                path.push(s.point(pos, thick * (1.0 - 0.7 * u)));
                let turn = o.turns * TAU * ((k as f32 + 0.5) / joints as f32).powf(1.7);
                // A little out of its plane, so the coils lie beside one another.
                pos += (s.dir * turn.cos() + side * turn.sin() + lift * 0.12).normalize() * step;
            }
            let (volume, area, moment) = tube_size(&path);
            carried.mass += volume * wood;
            carried.moment += moment * wood;
            carried.drag += area * STRING_DRAG;
            carried.drag_moment += moment / volume.max(1e-12) * area * STRING_DRAG;
            out.part("bark", bark).tube(
                &path,
                detailed(5.0, detail, 4),
                Vec2::new(1.0, bark_v),
                s.phase,
                0.0,
            );
        }
        OrganKind::Blossom => {
            let width = (o.width / 0.6).clamp(0.2, 2.5);
            let h = Head {
                centre_size: size * 0.13,
                centre_color: o.centre,
                petals: o.petals,
                petal_layers: o.petal_layers,
                petal_length: size * 0.5,
                petal_width: size * 0.4 * width,
                cup: o.cup,
                curl: 0.25,
                pointed: 0.25,
                petal_color: o.color,
                petal_inner: o.blush,
            };
            // The end of the twig is inside the middle of the head.
            let centre = s.pos + s.dir * h.centre_size * 0.05;
            let petals = (h.petals.max(1) * h.petal_layers.max(1)) as f32;
            carried.add(
                petals * h.petal_length * h.petal_width * 0.7 * FLOWER_KG_PER_M2,
                PI * 0.25 * size * size * SLIVER_DRAG * 4.0,
                centre,
            );
            head(&h, detail, r, out, centre, s.dir, 1.0, s.wind());
        }
        _ => {
            let (profile, seat) = outline(o.kind, rows(10.0, detail, 5, out));
            let mut length = size;
            let radius = (size * 0.5 * o.width).max(1e-4);
            let wind = s.wind();
            let (base, axis) = if o.hang > 0.0 {
                // Never into the ground.
                let room = s.pos.y - 0.02;
                length = length.min(room.max(length * 0.3));
                let drop = (o.hang * vary).min((room - length).max(0.0));
                let stalk = (radius * 0.08).clamp(0.0012, 0.012);
                let end = s.pos - Vec3::Y * drop;
                let path = [
                    s.point(s.pos, stalk.min(s.radius * 0.6).max(1e-4)),
                    s.point(s.pos - Vec3::Y * (drop * 0.25), stalk),
                    s.point(end, stalk * 0.8),
                ];
                let (volume, area, moment) = tube_size(&path);
                carried.mass += volume * wood;
                carried.moment += moment * wood;
                carried.drag += area * STRING_DRAG;
                carried.drag_moment += (s.pos + end) * 0.5 * area * STRING_DRAG;
                if drop > 1e-4 {
                    out.part("bark", bark)
                        .tube(&path, 3, Vec2::new(1.0, bark_v), s.phase, 0.0);
                }
                // The stalk ends inside the shape.
                let back = (seat * length).min(drop * 0.5);
                (end + Vec3::Y * back, Vec3::NEG_Y)
            } else {
                // The shape starts inside the twig and comes out of its end.
                let back = if o.kind == OrganKind::Cap {
                    seat * length
                } else {
                    (seat * length).min(s.step * 0.5)
                };
                (s.pos - s.dir * back, s.dir)
            };
            let lathe = Lathe {
                base,
                axis,
                length,
                radius,
                profile: &profile,
                bend: o.bend * vary,
                toward: if o.hang > 0.0 {
                    Quat::from_axis_angle(Vec3::Y, spin) * Vec3::X
                } else {
                    side
                },
                ribs: o.ribs,
                rib_depth: o.rib_depth,
                sectors: detailed(12.0, detail, 6),
                wind,
            };
            carried.add(
                lathe.volume() * POD_KG_PER_M3,
                lathe.outline() * POD_DRAG,
                base + axis * length * 0.5,
            );
            out.part("pods", || skin(o.color, o.blush, 0.45))
                .lathe(&lathe);
        }
    }
    carried
}

// ---------------------------------------------------------------------------------
// Along the wood
// ---------------------------------------------------------------------------------

/// How many organs a stretch of wood `length` long carries at `density` to a metre.
fn count(density: f32, length: f32, detail: f32) -> u32 {
    (density.max(0.0) * length * detail.clamp(0.5, 1.5))
        .round()
        .min(4000.0) as u32
}

/// Thorns along a branch `length` long; `at` gives the socket at a share of the way
/// along it.
pub(crate) fn thorns(
    o: &Thorns,
    detail: f32,
    r: &mut Rng,
    out: &mut Builder,
    length: f32,
    at: &dyn Fn(f32) -> Socket,
    seed: u32,
    wood: f32,
) -> Carried {
    let mut carried = Carried::default();
    for _ in 0..count(o.density, length, detail) {
        let t = r.range(0.04, 0.97);
        let around = r.f32() * TAU;
        let lean = r.range(0.1, 0.5);
        let long = o.length * r.range(0.6, 1.15);
        let keep = out.keeps_whole();
        let s = at(t);
        let radial = Quat::from_axis_angle(s.dir, around) * perpendicular(s.dir);
        let axis = (radial + s.dir * lean).normalize_or(radial);
        if !s.clears_ground(axis) {
            continue;
        }
        // Thin wood carries small thorns.
        let long = long.min(s.radius * 12.0);
        let width = o.width.min(s.radius * 1.6) * (long / o.length.max(1e-4)).min(1.0).sqrt();
        if long < 1e-4 || width < 1e-5 {
            continue;
        }
        carried.add(
            FRAC_PI_3 * 0.25 * width * width * long * wood,
            0.5 * width * long * STRING_DRAG,
            s.pos + radial * (s.radius + long * 0.4),
        );
        if !keep {
            continue;
        }
        // A cone from the axis of the branch: its foot is inside the wood whatever
        // the level of detail makes of the branch.
        let whole = s.radius * 1.1 + long;
        out.part("thorns", || bark_material(BarkStyle::Smooth, o.color, seed))
            .lathe(&Lathe {
                base: s.pos,
                axis,
                length: whole,
                radius: (width * 0.5 * whole / long).min(s.radius * 0.8),
                profile: &[(0.0, 1.0), (1.0, 0.0)],
                bend: 0.0,
                toward: s.dir,
                ribs: 0,
                rib_depth: 0.0,
                sectors: detailed(5.0, detail, 4),
                wind: s.wind(),
            });
    }
    carried
}

/// Bristles along a branch `length` long.
pub(crate) fn fringe(
    o: &Fringe,
    detail: f32,
    r: &mut Rng,
    out: &mut Builder,
    length: f32,
    at: &dyn Fn(f32) -> Socket,
) -> Carried {
    let mut carried = Carried::default();
    for _ in 0..count(o.density, length, detail) {
        let t = r.range(0.02, 0.98);
        let around = r.f32() * TAU;
        let lift = r.range(-0.25, 0.45);
        let roll = r.f32() * TAU;
        let long = o.length * r.range(0.55, 1.15);
        let s = at(t);
        let radial = Quat::from_axis_angle(s.dir, around) * perpendicular(s.dir);
        let dir = (radial * lift.cos() + s.dir * lift.sin()).normalize_or(radial);
        if !s.clears_ground(dir) {
            continue;
        }
        // A bristle that leans towards thicker wood, such as down into the flared foot
        // of a stout trunk, can end inside it and stick out of nothing.
        let reach = s.radius * 1.03 + long;
        let tip = s.pos + dir * reach;
        let end = at(t + dir.dot(s.dir) * reach / length.max(1e-6));
        let off = tip - end.pos;
        if (off - end.dir * off.dot(end.dir)).length() <= end.radius {
            continue;
        }
        let normal = Quat::from_axis_angle(dir, roll) * perpendicular(dir);
        carried.add(
            long * o.width * 0.5 * LEAF_KG_PER_M2,
            long * o.width * 0.5 * SLIVER_DRAG,
            s.pos + radial * (s.radius + long * 0.5),
        );
        let mesh = out.part("hairs", || sliver(o.base, o.tip));
        // Bristles are slivers whatever shape the leaves are given.
        mesh.form = LeafForm::default();
        // From the axis of the branch, like a thorn.
        mesh.leaf(&Leaf {
            base: s.pos,
            dir,
            normal,
            length: reach,
            width: o.width,
            bend: 0.0,
            fold: 0.0,
            segments: 1,
            wind: Wind::new(s.sway(s.swing), 0.5, s.phase).with_limb(s.limb),
            sway_gain: 0.0,
            u_range: (0.0, 0.5),
            taper: Some(pointed),
            ..Leaf::default()
        });
    }
    carried
}

/// Strings hanging from a branch `length` long, none of them lower than `floor`.
pub(crate) fn beards(
    o: &Beard,
    detail: f32,
    r: &mut Rng,
    out: &mut Builder,
    length: f32,
    at: &dyn Fn(f32) -> Socket,
    floor: f32,
    seed: u32,
    wood: f32,
) -> Carried {
    let mut carried = Carried::default();
    for _ in 0..count(o.density, length, detail) {
        let mut r = r.fork();
        let t = r.range(0.12, 1.0);
        let long = o.length * r.range(0.45, 1.0);
        let any = r.unit_vec3();
        let wave = r.f32() * TAU;
        let keep = out.keeps_whole();
        let s = at(t);
        // Out through the underside of the branch; a branch that stands or hangs
        // steeply has none, and any side will do.
        let mut down = Vec3::NEG_Y - s.dir * Vec3::NEG_Y.dot(s.dir);
        if down.length_squared() < 0.04 {
            down = any - s.dir * any.dot(s.dir);
        }
        let down = down.normalize_or(perpendicular(s.dir));
        let thick = o.thickness.max(0.0004);
        let top = s.pos + down * (s.radius * 1.15 + thick);
        let long = long.min(top.y - floor);
        if long < o.length * 0.1 || long < 0.01 {
            continue;
        }
        // The joints do not depend on the level of detail: the beads sit on them, and
        // a lower level takes rings out of the string between them.
        let joints = detailed((long / o.length.max(0.01) * 6.0).max(2.0), detail, 2).max(o.beads);
        let across = Vec3::new(any.x, 0.0, any.z).normalize_or(Vec3::X);
        let mut path = Vec::with_capacity(joints as usize + 2);
        path.push(s.point(s.pos, thick.min(s.radius * 0.6).max(1e-4)));
        path.push(s.point(top, thick));
        let mut swings = vec![s.swing, s.swing];
        for j in 1..=joints {
            let u = j as f32 / joints as f32;
            let hung = long * u;
            let metres = s.swing + BEARD_SWING * hung;
            swings.push(metres);
            path.push(TubePoint {
                pos: top - Vec3::Y * hung + across * (long * 0.03 * (wave + u * 4.0).sin() * u),
                radius: thick * (1.0 - 0.3 * u),
                sway: s.sway(metres),
                limb: s.limb,
            });
        }
        carried.swing = carried.swing.max(s.swing + BEARD_SWING * long);
        // A string turns about where it hangs from, like a twig about its foot.
        Limb::fill(&mut path, s.limb);
        let middle = top - Vec3::Y * long * 0.5;
        carried.add(
            PI * thick * thick * long * wood,
            long * 2.0 * thick * STRING_DRAG,
            middle,
        );
        let phase = s.phase;
        if keep {
            out.part("beards", || bark_material(BarkStyle::Smooth, o.color, seed))
                .tube(&path, 3, Vec2::new(1.0, 4.0), phase, 0.0);
        }
        for k in 0..o.beads {
            let j = ((k + 1) as f32 / o.beads as f32 * joints as f32).round() as usize;
            let point = path[(j + 1).min(path.len() - 1)];
            // A bead stands out of its string: one thinner than the string would hide in it.
            let size = (o.bead_size * r.range(0.8, 1.15)).max(thick * 3.5);
            carried.add(
                PI / 6.0 * size.powi(3) * super::FRUIT_KG_PER_M3,
                PI * 0.25 * size * size * POD_DRAG,
                point.pos,
            );
            if keep {
                out.part("beads", || skin(o.bead_color, o.bead_color, 0.35))
                    .ellipsoid(
                        point.pos,
                        Vec3::splat(size * 0.5),
                        Vec3::Y,
                        detailed(3.0, detail, 2),
                        detailed(6.0, detail, 4),
                        Wind::new(point.sway, 0.0, phase).with_limb(point.limb),
                    );
            }
        }
        for j in 1..=joints as usize {
            let point = path[j + 1];
            for _ in 0..o.fuzz {
                let lean = r.unit_vec3();
                let long = o.fuzz_size * r.range(0.6, 1.2);
                let dir = (Vec3::NEG_Y + Vec3::new(lean.x, 0.0, lean.z) * 0.7).normalize();
                let area = long * long * 0.3 * 0.5;
                carried.add(area * LEAF_KG_PER_M2, area * SLIVER_DRAG, point.pos);
                let metres = swings[j + 1] + BEARD_SWING * long;
                carried.swing = carried.swing.max(metres);
                if !keep {
                    continue;
                }
                let mesh = out.part("moss", || sliver(o.fuzz_color, o.color));
                mesh.form = LeafForm::default();
                mesh.leaf(&Leaf {
                    base: point.pos,
                    dir,
                    normal: perpendicular(dir),
                    length: long,
                    width: long * 0.3,
                    bend: lean.y * 0.4,
                    fold: 0.0,
                    segments: 1,
                    wind: Wind::new(point.sway, 0.6, phase).with_limb(point.limb),
                    sway_gain: s.sway(metres) - point.sway,
                    u_range: (0.0, 0.5),
                    taper: Some(pointed),
                    floor: Some(floor.min(0.02)),
                    ..Leaf::default()
                });
            }
        }
    }
    carried
}

// ---------------------------------------------------------------------------------
// How the wood is drawn
// ---------------------------------------------------------------------------------

/// The tubes a branch is drawn as, in place of the one tube along its joints.
pub(crate) struct Drawn {
    /// Each with the roughness of its bark at every point, as `tube_rough` takes it.
    pub tubes: Vec<(Vec<TubePoint>, Vec<f32>)>,
    /// How thick the branch is drawn at each of its joints: what sits on it starts
    /// from there.
    pub outline: Vec<f32>,
    /// A branch leaving this one is drawn no thicker at its foot than this share of
    /// the wood it leaves.
    pub collar: f32,
    /// What the one tube would have held, m³.
    pub plain: f32,
    /// What the flesh holds beyond that, m³, where its middle is, and the area it adds
    /// to what the wind gets hold of, m².
    pub flesh: f32,
    pub centre: Vec3,
    pub area: f32,
}

/// How a branch with the joints `path` is drawn, if not as it is. `stem` is a branch
/// from the ground, `twig` one of the last order.
pub(crate) fn wood(
    o: &Organs,
    r: &mut Rng,
    stem: bool,
    twig: bool,
    path: &[TubePoint],
    rough: &[f32],
) -> Option<Drawn> {
    let flesh = &o.flesh;
    let swollen = stem && (flesh.base != 0.0 || flesh.belly != 0.0);
    let clubbed = twig && flesh.club > 0.0;
    let stranded = stem && o.strands.count >= 2;
    if !(swollen || clubbed || stranded) || path.len() < 2 {
        return None;
    }
    let joints = path.len() - 1;
    let foot = path[0].radius;
    let shape = |t: f32, radius: f32| -> f32 {
        let mut radius = radius;
        if swollen {
            let belly = ((t - flesh.belly_at) / 0.2).powi(2);
            radius *= (1.0 + flesh.base * (-7.0 * t).exp() + flesh.belly * (-belly).exp()).max(0.2);
        }
        if clubbed {
            radius = radius.max(foot * flesh.club * smoothstep(0.1, 0.7, t));
        }
        radius
    };
    // More points than joints, so a swelling is round.
    let sub = if stem { 3 } else { 2 };
    let mut fine = Vec::with_capacity(joints * sub + 4);
    let mut fine_rough = Vec::with_capacity(joints * sub + 4);
    for i in 0..joints {
        let (a, c) = (path[i], path[i + 1]);
        for k in 0..sub {
            let f = k as f32 / sub as f32;
            fine.push(TubePoint {
                pos: a.pos.lerp(c.pos, f),
                radius: shape((i as f32 + f) / joints as f32, lerp(a.radius, c.radius, f)),
                sway: lerp(a.sway, c.sway, f),
                limb: a.limb.lerp(c.limb, f),
            });
            fine_rough.push(lerp(rough[i], rough[i + 1], f));
        }
    }
    let last = path[joints];
    let end = TubePoint {
        radius: shape(1.0, last.radius),
        ..last
    };
    if clubbed {
        // A round end: the last stretch closes in over about its own radius.
        let before = fine[fine.len() - 1];
        let stretch = (end.pos - before.pos).length();
        let reach = end.radius.min(stretch * 0.9);
        for (back, share) in [(1.0, 1.0), (0.5, 0.866), (0.15, 0.527), (0.0, 0.25)] {
            let f = 1.0 - back * reach / stretch.max(1e-6);
            fine.push(TubePoint {
                pos: before.pos.lerp(end.pos, f),
                radius: end.radius * share,
                sway: lerp(before.sway, end.sway, f),
                limb: before.limb.lerp(end.limb, f),
            });
            fine_rough.push(rough[joints]);
        }
    } else {
        fine.push(end);
        fine_rough.push(rough[joints]);
    }
    let outline = (0..=joints)
        .map(|i| shape(i as f32 / joints as f32, path[i].radius))
        .collect();
    let (plain, plain_area, plain_moment) = tube_size(path);
    let (full, full_area, full_moment) = tube_size(&fine);
    let extra = (full - plain).max(0.0);
    let mut drawn = Drawn {
        tubes: Vec::new(),
        outline,
        collar: 1.0,
        plain,
        flesh: extra,
        centre: if extra > 1e-9 {
            (full_moment - plain_moment) / (full - plain)
        } else {
            path[0].pos
        },
        area: (full_area - plain_area).max(0.0),
    };
    if !stranded {
        drawn.tubes.push((fine, fine_rough));
        return Some(drawn);
    }

    // A core, and around it strands that wind about the stem and close into it
    // towards the top. Every point of a strand moves with the stem beside it.
    let st = &o.strands;
    let points = fine.len();
    let merge = |j: usize| smoothstep(0.5, 0.92, j as f32 / (points - 1) as f32);
    let mut frames = Vec::with_capacity(points);
    let mut u = Vec3::ZERO;
    for j in 0..points {
        let ahead = fine[(j + 1).min(points - 1)].pos - fine[j.saturating_sub(1)].pos;
        let tangent = ahead.normalize_or(Vec3::Y);
        // Carried along the stem without turning about it.
        u = (u - tangent * u.dot(tangent)).normalize_or(perpendicular(tangent));
        frames.push((u, tangent.cross(u)));
    }
    let core = fine
        .iter()
        .enumerate()
        .map(|(j, point)| TubePoint {
            radius: point.radius * lerp(CORE, 1.0, merge(j)),
            ..*point
        })
        .collect();
    drawn.tubes.push((core, fine_rough.clone()));
    drawn.collar = CORE;
    let strands = st.count.min(12);
    let ground = fine[0];
    for k in 0..strands {
        let turn = (k as f32 + r.range(-0.25, 0.25)) / strands as f32 * TAU;
        // Thin enough to leave gaps between them, where the core shows.
        let thick = (1.7 / strands as f32).clamp(0.16, 0.5) * r.range(0.85, 1.15);
        let wave = r.f32() * TAU;
        let reach = r.range(0.6, 1.2);
        let swerve = r.signed() * 0.5;
        let mut tube = Vec::with_capacity(points + 4);
        let mut tube_rough = Vec::with_capacity(points + 4);
        for (j, point) in fine.iter().enumerate() {
            let t = j as f32 / (points - 1) as f32;
            let merged = merge(j);
            if merged >= 0.999 {
                // Inside the core from here on.
                break;
            }
            let angle = turn + st.twist * TAU * t;
            let (u, v) = frames[j];
            let off = point.radius
                * (1.0 - thick)
                * (1.0 - merged)
                * (1.0 + 0.08 * (wave + t * 9.0).sin());
            let centre = point.pos + (u * angle.cos() + v * angle.sin()) * off;
            let radius = point.radius * thick;
            if j == 0 && st.roots > 0.0 {
                // The strand comes out of the ground as a root: from a thin end a
                // little under it, over it and up into the stem.
                let out = centre - ground.pos;
                let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
                let out = Quat::from_axis_angle(Vec3::Y, swerve) * out;
                let far = st.roots * ground.radius * 3.5 * reach;
                for (share, rise, girth) in [
                    (1.0, -0.25, 0.15),
                    (0.62, 0.15, 0.4),
                    (0.3, 0.5, 0.7),
                    (0.1, 0.8, 0.92),
                ] {
                    let below = if rise < 0.0 { 0.02 } else { 0.0 };
                    tube.push(TubePoint {
                        pos: centre + out * far * share + Vec3::Y * (radius * rise - below),
                        radius: radius * girth,
                        sway: ground.sway,
                        limb: ground.limb,
                    });
                    tube_rough.push(fine_rough[0]);
                }
                continue;
            }
            tube.push(TubePoint {
                pos: centre,
                radius,
                ..*point
            });
            tube_rough.push(fine_rough[j]);
        }
        if tube.len() >= 2 {
            drawn.tubes.push((tube, tube_rough));
        }
    }
    Some(drawn)
}
