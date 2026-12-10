//! Trees and bushes: stems that branch recursively. The last level of twigs carries
//! the leaves and, if enabled, blossoms and fruits or berries.

use std::f32::consts::TAU;

use bevy::math::{Quat, Vec2, Vec3};

use super::{
    Builder, FLOWER_KG_PER_M2, FRUIT_KG_PER_M3, GRAVITY, Glow, LEAF_KG_PER_M2, Look, MaterialSpec,
    Taper, WindResponse, WoodyParams, add_bark, bark_material, detailed,
    hedge::{OVERSHOOT, SHORTEST_CUT, Shears},
    leaf_material,
    light::{Canopy, Foliage},
    organs,
};
use crate::{
    meshdata::{Leaf, Limb, TubePoint, Wind, perpendicular},
    rng::Rng,
    texture::{BarkStyle, Rgb, TextureSpec, leaf_card_aspect, mix3},
};

const GOLDEN_ANGLE: f32 = 2.399_963;
/// The share of a branch's cross-section that is left at its very tip, past everything
/// that grows from it.
const TIP_SHARE: f32 = 0.03;

#[derive(Clone, Default)]
pub(super) struct Load {
    /// Weight, kg.
    pub(super) mass: f32,
    /// Distance from the foot of the branch to the centre of that weight, metres.
    pub(super) arm: f32,
    /// The horizontal part of `arm`: the lever the weight pulls on.
    pub(super) reach: f32,
    /// The length of leafy twig the branch feeds, metres. The pipe model takes the
    /// cross-section of a branch to be in proportion to the foliage it supplies.
    pub(super) pipes: f32,
    /// Where along the branch (0 at the foot, 1 at the tip) its child branches leave it,
    /// and the `pipes` of each.
    pub(super) forks: Vec<(f32, f32)>,
    /// What the wind gets hold of: the area of everything carried, each part times its
    /// drag coefficient, m².
    pub(super) drag: f32,
    /// Distance from the foot of the branch to where the wind pushes on all that.
    pub(super) lever: f32,
}

/// The part of a twig, from its foot, that carries no leaves.
const TWIG_BARE: f32 = 0.25;
/// Share of a leaf card that is leaf: the rest of it is see-through.
pub(super) const LEAF_COVER: f32 = 0.6;
/// How far a branch in half shade turns towards the light with every joint.
const PHOTOTROPISM: f32 = 1.0;
/// The shortest and the longest a branch grows for the light it gets, next to one that
/// gets as much as its siblings.
const VIGOUR: (f32, f32) = (0.6, 1.2);
/// The largest share of its twigs a plant sheds for want of light.
const MOST_SHED: f32 = 0.4;
/// Broken branches draw from a generator of their own, seeded by this and the seed,
/// so that a plant without them draws exactly what it did.
const BROKEN_SEED: u64 = 0x4252_4f4b_454e;
/// What is left of a broken branch: a share of its length, from and to.
const BROKEN_LEFT: (f32, f32) = (0.15, 0.45);
/// How far a broken branch hangs down, radians, at most.
const BROKEN_DROOP: f32 = 0.5;
/// Dead limbs and withered leaves draw from generators of their own, seeded by these
/// and the seed, so that a plant without them draws exactly what it did.
const DEAD_SEED: u64 = 0x4445_4144_4c49;
const WITHERED_SEED: u64 = 0x5749_5448_4552;
/// How much more often than on average a limb dies or a leaf withers at `top` of the
/// crown (0 its foot, 1 its top). An old tree's roots fail first, and what is furthest
/// from them dies back first: the top of the crown thins and the lower limbs stay
/// green. 2.5 t^1.5 averages 1 over the crown.
pub(super) fn dieback(top: f32) -> f32 {
    2.5 * top.clamp(0.0, 1.0).powf(1.5)
}

/// How often a main limb dies, against a smaller one.
const MAIN_LIMB_DEATHS: f32 = 0.4;
/// What dead wood weathers to once its bark has gone.
pub(super) const WEATHERED: Rgb = [0.66, 0.64, 0.6];
/// A dead leaf, brown, and darker at its curled edges; each species' own a little,
/// `DEAD_LEAF_OWN` of the way to its green.
const DEAD_LEAF: Rgb = [0.45, 0.31, 0.15];
const DEAD_LEAF_EDGE: Rgb = [0.3, 0.19, 0.09];
const DEAD_LEAF_OWN: f32 = 0.2;
/// What a withering leaf yellows towards before it browns, `YELLOWING_OWN` of the way
/// from its own green: a birch goes a clear yellow, an oak a duller one, a red maple
/// orange.
const YELLOWING_LEAF: Rgb = [0.8, 0.64, 0.14];
const YELLOWING_EDGE: Rgb = [0.62, 0.4, 0.1];
const YELLOWING_OWN: f32 = 0.75;
/// The share of withered leaves still yellow at the foot of the crown, and at its top:
/// higher up they have gone further.
const STILL_YELLOW: (f32, f32) = (0.6, 0.3);
/// The shortest a young shoot is drawn, as a share of its full length: shorter ones
/// would be leaves on a point.
const SHORTEST_SHOOT: f32 = 0.1;

/// The push of a fresh breeze (wind of strength 1, about 10 m/s) on what stands square
/// to it: ½ ρ v² with air at 1.2 kg/m³, N/m².
pub(crate) const WIND_PRESSURE: f32 = 60.0;
/// Drag coefficient of leaves and petals, on their area. A flat plate alone has more
/// than 1. Leaves turn, fold and stream out of the wind (Vogel), and stand behind one
/// another: a whole crown has about 0.3 on its outline at this speed (Mayhead), with
/// several layers of leaf behind every part of that outline.
pub(crate) const LEAF_DRAG: f32 = 0.1;
/// Drag coefficient of wood, on length × thickness: a cylinder, at all angles to the wind.
pub(crate) const WOOD_DRAG: f32 = 0.7;
/// Drag coefficient of a fruit, on its outline: a sphere.
pub(crate) const FRUIT_DRAG: f32 = 0.5;
/// The furthest the wind turns a branch out of its place, radians.
pub(crate) const FURTHEST: f32 = 0.25;
/// How far the tip of a leaf swings on its stalk, as a share of its length.
pub(super) const LEAF_SWING: f32 = 0.15;
/// How fast the wind itself rises and falls where plants stand, Hz. A plant whose own
/// frequency is higher follows the wind; one that is slower swings at its own pace.
pub(crate) const WIND_HZ: f32 = 0.3;

/// What is known about the plant from earlier passes over it.
struct Known<'a> {
    /// The loads of all branches, in the order they are grown. With them, branches sag
    /// and thicken under what they carry and give way to the wind.
    plan: Option<Vec<Load>>,
    /// The shade in the crown: branches turn towards the light.
    canopy: Option<&'a Canopy>,
    /// What becomes of each branch, in the order they are grown.
    fates: Option<&'a [Fate]>,
    /// The furthest any part of the plant swings in wind of strength 1, metres. The
    /// sway weights of the mesh are shares of it. Infinite while it is being found out.
    swing: f32,
}

/// What the light a branch gets makes of it.
#[derive(Clone, Copy)]
struct Fate {
    /// Its length, next to what it would be without competition for light.
    vigour: f32,
    /// The branch died for want of light and fell off.
    shed: bool,
}

/// How often a cut shoot is halved and tried again before it is cut where it fits.
const CUTS: u32 = 10;
/// How far a hedge's leaves turn from pointing out of it to lying along its surface.
const FLATTEN: f32 = 0.8;

/// What one pass over the plant found out.
struct Grown {
    loads: Vec<Load>,
    /// The foliage of every twig, shed or not.
    foliage: Vec<Foliage>,
    /// For every branch, the branch it grows from; the stems have none.
    parents: Vec<Option<usize>>,
    /// The furthest any part swings in wind of strength 1, metres.
    swing: f32,
    /// How far the wind pushes the tops of the stems over, metres, on average.
    lean: f32,
    /// The lowest frequency at which a stem swings by itself, Hz.
    hz: f32,
}

/// A weight and the sum of weight × position, from which the centre of mass follows.
#[derive(Clone, Copy, Default)]
pub(super) struct Weight(pub(super) f32, pub(super) Vec3);

impl Weight {
    pub(super) fn add(&mut self, mass: f32, pos: Vec3) {
        self.0 += mass;
        self.1 += pos * mass;
    }
    pub(super) fn merge(&mut self, other: Weight) {
        self.0 += other.0;
        self.1 += other.1;
    }
}

struct Grower<'a> {
    p: &'a WoodyParams,
    detail: f32,
    seed: u32,
    out: &'a mut Builder,
    /// Leaves are shaded as if they faced away from here, which rounds the crown.
    crown_centre: Vec3,
    /// Bark texture repeats per metre along a branch.
    bark_v: f32,
    known: Known<'a>,
    /// The loads measured in this pass.
    loads: Vec<Load>,
    foliage: Vec<Foliage>,
    /// The furthest any part swings, metres.
    swing: f32,
    /// How far the top of each stem is pushed over, metres, and how fast it swings, Hz.
    stems: Vec<(f32, f32)>,
    parents: Vec<Option<usize>>,
    /// How many of the branches being grown right now are left out of the plant.
    muted: u32,
    /// How many of them are left out because they grew from a broken branch: their
    /// leaves shade nothing.
    broken: u32,
    /// The body a hedge is clipped to, if it is clipped.
    shears: Option<Shears>,
}

struct Branch {
    start: Vec3,
    dir: Vec3,
    length: f32,
    /// Radius of the wood at the foot, without bark.
    radius: f32,
    /// The thickest the branch may grow to carry its load: a little thinner than what
    /// it grows from.
    max_radius: f32,
    level: u32,
    /// How far the place it grows from swings in wind of strength 1, metres.
    sway: f32,
    /// How far that place turns, radians.
    tilt: f32,
    /// The limbs between that place and the ground, see [`Limb`].
    limb: Limb,
    /// Wind phase, shared by everything that grows from the same limb.
    phase: f32,
    v_start: f32,
    /// The branch this one grows from.
    parent: Option<usize>,
    /// How thick that branch is where this one leaves it, bark included; a stem grows
    /// from nothing and has no such limit.
    collar: f32,
    /// The length it would have if no branch answered to light. Which branches there
    /// are is decided by it, so that every pass grows the same ones.
    nominal: f32,
    /// Broken off: a stub with nothing growing from it.
    broken: bool,
    /// Dead, or growing from a dead limb: grey wood with nothing green on it.
    dead: bool,
    /// How high in the crown it grows, 0 at the lowest limb and 1 at the top, by where
    /// its limb leaves the stem; the same in every pass, bent or not.
    top: f32,
    /// How far a young twig has grown, 0 to 1 (see `WoodyParams::shoots`).
    shoot: f32,
}

pub(crate) fn build(
    p: &WoodyParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
) -> WindResponse {
    // Light first. Grow the plant once to see where its foliage would be and how it
    // shades itself; branches then grow by the light they get and turn towards it.
    // Grow it again that way to see which twigs are still left in the dark: those are
    // shed. Every pass draws the same random numbers, so it is the same plant each time.
    let throwaway = |known: Known| {
        let mut scrap = Builder::default();
        scrap.mute(true);
        pass(p, detail, seed, &mut rng.clone(), &mut scrap, known, 1)
    };
    let mut canopy = None;
    let mut fates = None;
    if p.light > 0.0 || p.shed > 0.0 {
        let first = throwaway(Known {
            plan: None,
            canopy: None,
            fates: None,
            swing: f32::INFINITY,
        });
        let shade = Canopy::new(&first.foliage, |_| false);
        let mut decided = vigour(p, &first, &shade);
        let second = throwaway(Known {
            plan: None,
            canopy: Some(&shade),
            fates: Some(&decided),
            swing: f32::INFINITY,
        });
        shed(p, &second, &mut decided);
        canopy = Some(shade);
        fates = Some(decided);
    }
    let known = |plan: Option<Vec<Load>>, swing: f32| Known {
        plan,
        canopy: canopy.as_ref(),
        fates: fates.as_deref(),
        swing,
    };

    // Then weight. Grow the plant three more times: once to see how it forks, which
    // decides how thick every branch is; once more to weigh every branch with what it
    // carries, and to see how far the wind moves it; and a last time with the branches
    // answering to that weight.
    let forks = throwaway(known(None, f32::INFINITY));
    let weighed = throwaway(known(Some(forks.loads), f32::INFINITY));
    // Sway weights are shares of the widest swing; a little room is left, since the
    // branches of the last pass hang a little differently.
    let swing = (weighed.swing * 1.25).max(1e-4);
    let grown = pass(
        p,
        detail,
        seed,
        rng,
        out,
        known(Some(weighed.loads), swing),
        0,
    );

    // In metres here; `grow` turns both into shares of the plant's height.
    WindResponse {
        bend: grown.lean,
        sway: swing,
        flutter: (if p.stems > 1 { 0.008 } else { 0.012 }) * p.leaf_flutter,
        rate: (grown.hz / WIND_HZ).clamp(0.3, 1.0),
        limbs: true,
    }
}

fn pass(
    p: &WoodyParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
    known: Known,
    muted: u32,
) -> Grown {
    let stems = p.stems.max(1);
    let bushy = stems > 1;
    let crown_centre = Vec3::Y
        * p.height
        * if bushy {
            0.5
        } else {
            (p.branch_start + 1.0) * 0.5
        };
    let mut grower = Grower {
        p,
        detail,
        seed,
        out,
        crown_centre,
        // One tile of bark is about as tall as the trunk is around.
        bark_v: 1.0 / (TAU * p.trunk_radius).max(0.05),
        known,
        loads: Vec::new(),
        foliage: Vec::new(),
        swing: 0.0,
        stems: Vec::new(),
        parents: Vec::new(),
        muted,
        broken: 0,
        shears: Shears::new(&p.clip, p.height, p.leaf_size, p.leaves),
    };
    let shears = grower.shears;
    for s in 0..stems {
        let mut r = rng.fork();
        let (start, dir, length) = if let Some(shears) = &shears {
            // A hedge is a row: its stems are planted along it, and lean every way.
            let a = s as f32 * GOLDEN_ANGLE + r.signed() * 0.3;
            let outward = Vec3::new(a.cos(), 0.0, a.sin());
            let mut lean = p.stem_spread.to_radians() * r.range(0.45, 1.0);
            // The row ends a little inside the ends of the hedge: a stem planted on
            // its edge would be cut back at once, and its limbs would leave it at the
            // ground.
            let row = (shears.length() * 0.5 - shears.room()).max(0.0);
            let gap = row * 2.0 / stems as f32;
            let foot = shears.keep_in(Vec3::new(
                (-row + (s as f32 + 0.5 + 0.25 * a.sin()) * gap).clamp(-row, row),
                0.0,
                a.cos() * shears.width() * 0.1,
            ));
            // So would a stem leaning out of a side or an end: each leans only so far
            // that it stays inside up to where the top's own margin begins (tested
            // higher, the top itself rules every lean out).
            let reach = (p.height - shears.room() * 2.0).max(p.height * 0.5);
            let mut dir = Vec3::Y * lean.cos() + outward * lean.sin();
            for _ in 0..8 {
                if shears.holds_by(foot + dir * reach, shears.room() * 0.5) {
                    break;
                }
                lean *= 0.6;
                dir = Vec3::Y * lean.cos() + outward * lean.sin();
            }
            // They grow on past its top, and are cut there.
            (foot, dir, p.height * r.range(0.7, 1.0) * OVERSHOOT)
        } else if bushy {
            let a = s as f32 * GOLDEN_ANGLE + r.signed() * 0.3;
            let outward = Vec3::new(a.cos(), 0.0, a.sin());
            // The first stem stands in the middle; the others lean apart.
            let lean = if s == 0 {
                0.0
            } else {
                p.stem_spread.to_radians() * r.range(0.45, 1.0)
            };
            let dir = Vec3::Y * lean.cos() + outward * lean.sin();
            (
                outward * p.trunk_radius * 2.0 * (s.min(1) as f32),
                dir,
                p.height * r.range(0.7, 1.0),
            )
        } else {
            let lean = r.unit_vec3() * 0.04 * p.gnarl;
            (Vec3::ZERO, (Vec3::Y + lean).normalize(), p.height * 0.92)
        };
        let branch = Branch {
            start,
            dir,
            length,
            radius: p.trunk_radius * if bushy { r.range(0.7, 1.0) } else { 1.0 },
            max_radius: f32::INFINITY,
            level: 0,
            sway: 0.0,
            tilt: 0.0,
            limb: Limb::ZERO,
            phase: r.f32(),
            v_start: 0.0,
            parent: None,
            collar: f32::INFINITY,
            nominal: length,
            broken: false,
            dead: false,
            top: 1.0,
            shoot: 1.0,
        };
        grower.grow(&branch, &mut r);
    }
    let count = grower.stems.len().max(1) as f32;
    Grown {
        loads: grower.loads,
        foliage: grower.foliage,
        parents: grower.parents,
        swing: grower.swing,
        lean: grower.stems.iter().map(|s| s.0).sum::<f32>() / count,
        hz: grower
            .stems
            .iter()
            .map(|s| s.1)
            .fold(f32::INFINITY, f32::min),
    }
}

impl Grower<'_> {
    /// The sway weight of a part that swings `metres` far in wind of strength 1.
    fn sway(&self, metres: f32) -> f32 {
        (metres / self.known.swing.max(1e-6)).clamp(0.0, 1.0)
    }

    /// Grows a branch and everything on it, and returns what it all weighs and what
    /// the wind gets hold of: drag area in place of weight.
    fn grow(&mut self, b: &Branch, r: &mut Rng) -> (Weight, Weight) {
        let p = self.p;
        let index = self.loads.len();
        self.loads.push(Load::default());
        self.parents.push(b.parent);
        // What the branch carries besides leaves draws from generators of its own, so
        // that a plant with none of it is grown from the same numbers as ever.
        let mut dice = p.organs.any().then(|| organs::Dice::new(self.seed, index));
        let load = self
            .known
            .plan
            .as_ref()
            .and_then(|plan| plan.get(index).cloned());
        // Strength: the bending stress at the foot of a round branch is 4M / (π r³).
        // The branch is at least thick enough to keep that below what the wood
        // withstands.
        let foot = match &load {
            Some(load) => {
                let needed = p.wood.radius_for(GRAVITY * load.mass * load.reach);
                b.radius.max(needed.min(b.max_radius))
            }
            None => b.radius,
        };
        let taper = load.as_ref().and_then(|load| {
            if load.forks.is_empty() {
                // A twig loses its leaves evenly from where they start to its tip.
                (load.pipes > 0.0).then(|| Taper::even(TWIG_BARE, TIP_SHARE))
            } else {
                Taper::forked(&load.forks, TIP_SHARE)
            }
        });
        let last_level = b.level >= p.levels;
        let mut segments = detailed((8.0 - 1.5 * b.level as f32).max(3.0), self.detail, 2);
        if last_level {
            // Leaves, blossoms and fruits sit in pairs at the joints of their twig: wind
            // bends a twig joint by joint, and anything fixed between two joints would
            // come off it.
            segments = segments.max(self.leaf_nodes(b).div_ceil(2));
        }
        let sides = detailed((10.0 - 2.5 * b.level as f32).max(3.0), self.detail, 3);
        let bushy = p.stems > 1;

        let floor = p.height * 0.03
            + if p.leaves {
                p.leaf_size * (0.3 + p.leaf_droop * 0.6).min(1.0)
            } else {
                0.0
            };
        // Walk the branch: it wanders, and turns towards (or away from) the sky. Every
        // walk draws the same numbers, however long the branch.
        let walk = |length: f32, r: &mut Rng| {
            let mut dir = b.dir;
            let mut pos = b.start;
            let mut path = Vec::with_capacity(segments as usize + 1);
            let mut dirs = Vec::with_capacity(segments as usize + 1);
            let mut wood = Vec::with_capacity(segments as usize + 1);
            let step = length / segments as f32;
            for i in 0..=segments {
                let t = i as f32 / segments as f32;
                let mut radius = foot
                    * match &taper {
                        // A broken branch ends where it broke, nearly as thick as it was.
                        _ if b.broken => 1.0 - 0.3 * t,
                        Some(taper) => taper.radius(t),
                        None => (1.0 - t).powf(0.75).max(0.08),
                    };
                if b.level == 0 && !bushy {
                    // Root flare.
                    radius *= 1.0 + 0.7 * (-t * 14.0).exp();
                }
                path.push(TubePoint {
                    pos,
                    radius,
                    sway: 0.0,
                    limb: Limb::ZERO,
                });
                dirs.push(dir);
                wood.push(radius);
                let wander = r.unit_vec3() * p.gnarl * if b.level == 0 { 0.12 } else { 0.3 };
                let tropism = if b.level == 0 {
                    Vec3::Y * 0.12
                } else {
                    // Weeping trees hold their limbs up and let the twigs hang.
                    let weep = if p.upward < 0.0 {
                        (b.level as f32 / p.levels.max(1) as f32).powi(2)
                    } else {
                        1.0
                    };
                    Vec3::Y * p.upward * (0.22 + 0.1 * b.level as f32) * weep
                };
                // Towards the light: away from the shade of the rest of the crown.
                let light = match self.known.canopy {
                    Some(canopy) if b.level > 0 => canopy.brighter(pos) * p.light * PHOTOTROPISM,
                    _ => Vec3::ZERO,
                };
                dir = (dir + wander + tropism + light).normalize_or(dir);
                // Sag: the weight further out bends the branch down. The curvature of a
                // beam is M / (E I), with I = π r⁴ / 4 for a round one; a branch that
                // already hangs straight down is not bent any further.
                if let Some(load) = &load {
                    let level_part = Vec2::new(dir.x, dir.z).length();
                    let moment = GRAVITY * load.mass * load.arm * level_part * (1.0 - t).powi(3);
                    dir = p.wood.sag(dir, moment, radius, step);
                }
                // Hanging branches trail above the ground instead of diving into it.
                if b.level > 0 && dir.y < 0.0 && pos.y + dir.y * step < floor {
                    dir.y = ((floor - pos.y) / step).clamp(dir.y, 0.0);
                    dir = dir.normalize_or(Vec3::X);
                }
                pos += dir * step;
            }
            (path, dirs, wood)
        };
        // A hedge is cut back: the branch ends where it would leave the clipped body.
        // What grows from it is as long as it would have been, and is cut in turn.
        let length = match &self.shears {
            Some(shears) => {
                let fits = |length: f32| {
                    let (path, _, _) = walk(length, &mut r.clone());
                    path.iter().skip(1).all(|point| shears.holds(point.pos))
                };
                if fits(b.length) {
                    b.length
                } else {
                    let (mut lo, mut hi) = (0.0f32, b.length);
                    for _ in 0..CUTS {
                        let mid = (lo + hi) * 0.5;
                        if fits(mid) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    // Never so short that it ends inside the wood it leaves.
                    let stub = if b.collar.is_finite() {
                        SHORTEST_CUT.max(b.collar * 3.0)
                    } else {
                        SHORTEST_CUT
                    };
                    lo.max(stub.min(b.length))
                }
            }
            None => b.length,
        };
        let (mut path, dirs, wood) = walk(length, r);
        let step = length / segments as f32;
        let around = (b.radius / p.trunk_radius.max(1e-4) * 3.0)
            .round()
            .clamp(1.0, 3.0);
        // Wind: what the branch carries is pushed sideways with a force that bends the
        // branch as a beam fixed at its foot. The bending moment falls off towards
        // where the force acts; the curvature it causes, M / (E I), adds up to a turn,
        // and the turn to a deflection. That deflection, on top of what the place the
        // branch grows from does, is how far each joint swings.
        let mut swing = vec![b.sway; segments as usize + 1];
        let mut tilts = vec![b.tilt; segments as usize + 1];
        if let Some(load) = &load {
            let force = WIND_PRESSURE * load.drag;
            let (mut turn, mut moved) = (0.0f32, 0.0f32);
            // What the force does to the place it acts on, and so how stiff the branch is.
            let mut given = 0.0f32;
            for i in 0..segments as usize {
                let s = (i as f32 + 0.5) * step;
                let moment = force * (load.lever - s).max(0.0);
                let bent = p.wood.curvature(moment, (wood[i] + wood[i + 1]) * 0.5) * step;
                moved += (turn + bent * 0.5) * step;
                turn += bent;
                let along = (i + 1) as f32 * step;
                // Beam theory holds for small turns. A branch that is turned far lies
                // along the wind and is not pushed much further: no stretch of it turns
                // by more than `FURTHEST`. Each joint moves by the turn of the stretch
                // before it, so that no stretch is drawn out by more than that either.
                tilts[i + 1] = FURTHEST * ((b.tilt + turn) / FURTHEST).tanh();
                swing[i + 1] = swing[i] + (tilts[i] + tilts[i + 1]) * 0.5 * step;
                if along <= load.lever + step * 0.5 {
                    given = moved;
                }
            }
            if b.level == 0 {
                // Its own frequency: that of the load on a spring as stiff as the stem.
                let stiffness = force / given.max(1e-9);
                let hz = (stiffness / load.mass.max(1e-6)).sqrt() / TAU;
                self.stems.push((swing[segments as usize], hz));
                // A stem does not swing against itself: the whole plant leans with it,
                // which is the bend of the plant. The stems of a bush all lean with
                // the wind together, by as much as they do on average; if they swung
                // as well, they would move twice as far.
                swing.fill(0.0);
                tilts.fill(0.0);
            }
        }
        for (point, metres) in path.iter_mut().zip(&mut swing) {
            // What hangs from a broken branch is gone and sets no scale.
            if self.broken == 0 {
                self.swing = self.swing.max(*metres);
            }
            // Nothing swings further than the scale of the sway weights reaches. Cut
            // off here, at the joints, so that whatever grows between two joints gets
            // the same share as the wood it sits on.
            *metres = metres.min(self.known.swing);
            point.sway = self.sway(*metres);
        }
        // The swing turns the branch about its foot rather than pushing it along itself.
        Limb::fill(&mut path, b.limb);
        // Bark goes on top of the wood: thick near the ground, thin towards the top.
        let rough = add_bark(&p.wood, &mut path, p.height);
        let mut weight = Weight::default();
        let mut drag = Weight::default();
        for pair in path.windows(2) {
            let (a, c) = (pair[0], pair[1]);
            let length = (c.pos - a.pos).length();
            let volume = std::f32::consts::FRAC_PI_3
                * length
                * (a.radius * a.radius + a.radius * c.radius + c.radius * c.radius);
            weight.add(volume * p.wood.density, (a.pos + c.pos) * 0.5);
            drag.add(
                length * (a.radius + c.radius) * WOOD_DRAG,
                (a.pos + c.pos) * 0.5,
            );
        }
        // A branch is drawn no thicker at its foot than the wood it leaves. One that
        // leaves the last stretch of its parent, which narrows to the tip, would
        // otherwise be a sleeve around that tip without touching it. Only the mesh:
        // the weight above is that of the whole branch.
        path[0].radius = path[0].radius.min(b.collar);
        // A stem goes on into the ground if the wood says so.
        let sink = if b.level == 0 { p.wood.sink } else { 0.0 };
        // Swollen wood and strand trunks are drawn in place of the one tube.
        let drawn = match &mut dice {
            Some(dice) => organs::wood(
                &p.organs,
                &mut dice.wood,
                b.level == 0,
                last_level,
                &path,
                &rough,
            ),
            None => None,
        };
        let (bark, bark_of) = self.bark_of(b);
        match &drawn {
            None => {
                self.out.part(bark, bark_of).tube_sunk(
                    &path,
                    &rough,
                    sides,
                    Vec2::new(around, self.bark_v),
                    b.phase,
                    b.v_start,
                    sink,
                );
            }
            Some(drawn) => {
                // The wood inside is what it was; the flesh around it weighs on it.
                weight.add(drawn.flesh * p.organs.flesh.density, drawn.centre);
                drag.add(drawn.area * WOOD_DRAG, drawn.centre);
                let mesh = self.out.part(bark, bark_of);
                let before = mesh.volume;
                for (i, (tube, rough)) in drawn.tubes.iter().enumerate() {
                    // Strands are thinner than the stem they wind about.
                    let sides = if i == 0 {
                        sides
                    } else {
                        (sides * 2 / 3).max(4)
                    };
                    mesh.tube_sunk(
                        tube,
                        rough,
                        sides,
                        Vec2::new(around, self.bark_v),
                        b.phase,
                        b.v_start,
                        sink,
                    );
                }
                // The mass of the plant counts the wood as wood and the flesh as flesh,
                // whatever tubes they are drawn as.
                mesh.volume = before
                    + drawn.plain
                    + drawn.flesh * p.organs.flesh.density / p.wood.density.max(1.0);
            }
        }

        // Where the branch is at `t`, where it points, how thick its wood is, how far it
        // swings there, metres, and its limbs down to the ground.
        let at = |t: f32| -> (Vec3, Vec3, f32, f32, Limb) {
            let f = t.clamp(0.0, 1.0) * segments as f32;
            let f = if last_level { f.round() } else { f };
            let i = (f as usize).min(segments as usize - 1);
            let k = f - i as f32;
            (
                path[i].pos.lerp(path[i + 1].pos, k),
                dirs[i].lerp(dirs[i + 1], k).normalize_or(b.dir),
                wood[i] + (wood[i + 1] - wood[i]) * k,
                swing[i] + (swing[i + 1] - swing[i]) * k,
                path[i].limb.lerp(path[i + 1].limb, k),
            )
        };

        // Where the branch is drawn to at `t`: its wood, bark and flesh.
        let outer = |t: f32| -> f32 {
            let f = t.clamp(0.0, 1.0) * segments as f32;
            let f = if last_level { f.round() } else { f };
            let i = (f as usize).min(segments as usize - 1);
            let k = f - i as f32;
            let (a, c) = match &drawn {
                Some(drawn) => (drawn.outline[i], drawn.outline[i + 1]),
                None => (path[i].radius, path[i + 1].radius),
            };
            a + (c - a) * k
        };
        let scale = self.known.swing;
        let socket = |t: f32| -> organs::Socket {
            let (pos, dir, _, swing, limb) = at(t);
            organs::Socket {
                pos,
                dir,
                radius: outer(t),
                step,
                swing,
                scale,
                limb,
                phase: b.phase,
            }
        };
        if let Some(dice) = &mut dice {
            let seed = self.seed;
            let o = &p.organs;
            let mut carried = Vec::with_capacity(3);
            if o.fringe.density > 0.0 && b.level <= o.fringe.levels {
                carried.push(organs::fringe(
                    &o.fringe,
                    self.detail,
                    &mut dice.fringe,
                    self.out,
                    length,
                    &socket,
                ));
            }
            if o.thorns.density > 0.0 && b.level <= o.thorns.levels {
                carried.push(organs::thorns(
                    &o.thorns,
                    self.detail,
                    &mut dice.thorns,
                    self.out,
                    length,
                    &socket,
                    seed,
                    p.wood.density,
                ));
            }
            // Strings hang from the limbs, not from the stems.
            if o.beard.density > 0.0 && b.level >= 1 {
                carried.push(organs::beards(
                    &o.beard,
                    self.detail,
                    &mut dice.beards,
                    self.out,
                    length,
                    &socket,
                    floor,
                    seed,
                    p.wood.density,
                ));
            }
            for carried in carried {
                self.carry(&mut weight, &mut drag, carried);
            }
        }

        if last_level {
            // What the twig holds up to the light, whether or not the plant is in leaf.
            let area = self.leaf_nodes(b) as f32
                * p.leaf_size
                * p.leaf_size
                * leaf_card_aspect(p.leaf_shape, p.leaf_spray)
                * LEAF_COVER;
            // What grows from a broken branch is not there to shade anything. A dead
            // twig still counts as it was when its limb grew: the crown took its shape
            // while it was alive, and dying takes only its leaves.
            if self.broken == 0 {
                for t in [0.4, 0.7, 1.0] {
                    self.foliage.push(Foliage {
                        pos: at(t).0,
                        area: area / 3.0,
                        twig: index,
                    });
                }
            }
            // A dead twig bears nothing.
            if !b.dead {
                let (leaves, catch) = self.foliage(b, index, &at, r);
                weight.merge(leaves);
                drag.merge(catch);
            }
            if let (Some(dice), false) = (&mut dice, b.dead) {
                let seed = self.seed;
                let carried = organs::tip(
                    &p.organs.tip,
                    self.detail,
                    &mut dice.tip,
                    self.out,
                    &socket(1.0),
                    &|| bark_material(p.bark, p.bark_color, seed),
                    self.bark_v,
                    p.wood.density,
                );
                self.carry(&mut weight, &mut drag, carried);
            }
            self.loads[index] = Load {
                pipes: b.length,
                ..load_of(weight, drag, b.start)
            };
            return (weight, drag);
        }

        // A branch of the order drawn as cards keeps its own wood; what grows from it is
        // shown by its cards, and grown muted so that the rest stays as it was.
        let cluster = self.out.cluster_level(p.levels) == Some(b.level);
        let carded = cluster && self.out.begin_cluster(&path, b.phase, self.crown_centre);
        if carded {
            self.muted += 1;
            self.out.mute(true);
        }

        // Child branches.
        let count = ((p.branches as f32)
            * 0.62f32.powi(b.level as i32)
            * if b.level == 0 { 1.0 } else { p.ramify.max(0.0) })
        .round()
        .max(2.0) as u32;
        let start = if b.level == 0 {
            p.branch_start.clamp(0.02, 0.9)
        } else {
            0.22
        };
        let spin = r.f32() * TAU;
        let mut forks = Vec::with_capacity(count as usize);
        let mut shift = 0.0;
        for k in 0..count {
            let mut cr = r.fork();
            let (slot, turn, level) = p.arrangement.place(k, b.dir.y.abs() > 0.8);
            // The branches of a pair leave at the same height.
            let own = cr.f32();
            if slot == k {
                shift = own;
            }
            let tn = (slot as f32 + shift * 0.8) / count as f32;
            let t = (start + (1.0 - start) * tn).min(0.97);
            let (pos, parent_dir, radius, sway, limb) = at(t);
            let (spin, base) = turn_base(parent_dir, spin, level);
            let azimuth = spin + turn + cr.signed() * 0.35;
            let angle = (p.branch_angle * cr.range(0.75, 1.2)).to_radians()
                // Branches near the top point more steeply upwards.
                * (1.0 - 0.45 * tn * tn);
            let hinge = Quat::from_axis_angle(parent_dir, azimuth) * base;
            let dir = Quat::from_axis_angle(hinge, angle) * parent_dir;
            // Crown outline: round (longest in the middle) or conical (longest at the bottom).
            let round = 0.5 + 0.5 * (std::f32::consts::PI * tn.powf(0.8)).sin();
            let cone = 1.0 - 0.72 * tn;
            let profile = round + (cone - round) * p.crown_taper.clamp(0.0, 1.0);
            let grown = p.branch_length * profile * cr.range(0.8, 1.15);
            let nominal = b.nominal * grown;
            if nominal < 0.02 {
                continue;
            }
            // A young plant's newest shoots are still short. Which twigs there are is
            // still decided on their full length, so they lengthen as the plant ages.
            let shoot = if b.level + 1 >= p.levels && p.shoots < 1.0 {
                p.shoots.max(SHORTEST_SHOOT)
            } else {
                1.0
            };
            let length = b.length * grown * shoot;
            let child_index = self.loads.len();
            // How thick this branch is where the child leaves it, bark included.
            let collar = {
                let f = (t * segments as f32).min(segments as f32 - 0.001);
                let i = f as usize;
                path[i].radius + (path[i + 1].radius - path[i].radius) * (f - i as f32)
            };
            // The core of a strand trunk is thinner than the trunk.
            let collar = match &drawn {
                Some(drawn) => collar * drawn.collar,
                None => collar,
            };
            let fate = self
                .known
                .fates
                .and_then(|fates| fates.get(child_index).copied());
            // Everything on a broken branch is gone with what broke off.
            let shed = fate.is_some_and(|fate| fate.shed) || b.broken;
            // A branch in good light grows longer than its siblings in the shade.
            let length = length * fate.map_or(1.0, |fate| fate.vigour);
            // Limbs, not twigs, break; by the branch's number alone, so every pass and
            // level of detail breaks the same ones. Shedding still wins over it.
            let broken = (p.broken > 0.0 && b.level + 1 < p.levels).then(|| {
                let mut dice = Rng::new(
                    (u64::from(self.seed) << 32)
                        ^ (child_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ BROKEN_SEED,
                );
                let breaks = dice.f32() < p.broken.min(1.0);
                let left = dice.range(BROKEN_LEFT.0, BROKEN_LEFT.1);
                let droop = dice.f32() * BROKEN_DROOP;
                breaks.then_some((left, droop))
            });
            let broken = broken.flatten();
            // How high in the crown the child grows: a limb by where it leaves the
            // stem, what grows from it a little above or below that.
            let top = if b.level == 0 {
                tn
            } else {
                (b.top + (tn - 0.5) * 0.15).clamp(0.0, 1.0)
            };
            // Limbs die the same way, by number; a broken one is gone already. `dead`
            // is about the share of the crown that dies, so each order of limbs that
            // can die takes its root of it; a main limb dies less often than that and
            // takes a large piece of the crown with it when it does.
            let dies = !b.dead
                && broken.is_none()
                && p.dead > 0.0
                && b.level + 1 < p.levels
                && Rng::new(
                    (u64::from(self.seed) << 32)
                        ^ (child_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ DEAD_SEED,
                )
                .f32()
                    < (1.0 - (1.0 - p.dead.min(1.0)).powf(1.0 / (p.levels - 1).max(1) as f32))
                        * if b.level == 0 { MAIN_LIMB_DEATHS } else { 1.0 }
                        * dieback(top);
            let (length, dir) = match broken {
                Some((left, droop)) => {
                    // It hangs a little lower than it grew, about where it leaves.
                    let level = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X);
                    let axis = Vec3::Y.cross(level).normalize_or(Vec3::Z);
                    // Long enough to come out of the wood it leaves.
                    let left = (length * left).max(collar * 3.0).min(length);
                    (left, Quat::from_axis_angle(axis, droop) * dir)
                }
                None => (length, dir),
            };
            let child = Branch {
                start: pos,
                dir,
                length,
                radius: match &taper {
                    _ if shed => 0.0,
                    _ if broken.is_some() => (radius * 0.62).min(foot * 0.55),
                    Some(taper) => foot * taper.child(forks.len()),
                    None => (radius * 0.62).min(foot * 0.55),
                }
                .max(p.trunk_radius * 0.02),
                max_radius: radius * 0.9,
                level: b.level + 1,
                sway,
                limb,
                tilt: {
                    let f = (t.clamp(0.0, 1.0) * segments as f32).min(segments as f32 - 0.001);
                    let i = f as usize;
                    tilts[i] + (tilts[i + 1] - tilts[i]) * (f - i as f32)
                },
                // A limb gets its own rhythm only where it leaves a part that doesn't sway
                // (a stem); anything else would tear it off its parent.
                phase: if b.level > 0 { b.phase } else { cr.f32() },
                v_start: cr.f32(),
                parent: Some(index),
                collar,
                nominal,
                broken: broken.is_some(),
                dead: b.dead || dies,
                top,
                shoot,
            };
            // A lower level of detail leaves out some twigs with all they carry.
            let bare = !p.leaves && !p.flowers && !p.organs.dress_twigs();
            let left_out = child.level >= p.levels && !self.out.keeps_twig(bare);
            // A branch that is left out or was shed is still grown, so that the random
            // numbers stay the same, but nothing of it is built. A dead limb keeps its
            // twigs, bare: an old oak's dead top stands above its living crown.
            let muted = left_out || shed;
            if muted {
                self.muted += 1;
                self.out.mute(true);
            }
            if b.broken {
                self.broken += 1;
            }
            let carried = self.grow(&child, &mut cr);
            if b.broken {
                self.broken -= 1;
            }
            if muted {
                self.muted -= 1;
                if self.muted == 0 {
                    self.out.mute(false);
                }
            }
            // What was shed weighs nothing and takes no share of the wood. A broken
            // branch weighs what is left of it, and feeds no leaves.
            if !shed {
                weight.merge(carried.0);
                drag.merge(carried.1);
            }
            if !shed && !child.broken {
                forks.push((t, self.loads[child_index].pipes));
            }
        }
        if carded {
            self.muted -= 1;
            if self.muted == 0 {
                self.out.mute(false);
            }
        }
        if cluster {
            self.out.end_cluster();
        }
        self.loads[index] = Load {
            pipes: forks.iter().map(|f| f.1).sum(),
            forks,
            ..load_of(weight, drag, b.start)
        };
        (weight, drag)
    }

    /// The part a branch's wood is drawn in, and its material: dead wood is grey and
    /// smooth, its bark gone.
    fn bark_of(&self, b: &Branch) -> (&'static str, impl FnOnce() -> MaterialSpec + use<>) {
        let (p, seed) = (self.p, self.seed);
        let (style, color, dead) = (p.bark, p.bark_color, b.dead);
        let name = if dead { "dead wood" } else { "bark" };
        (name, move || {
            if dead {
                let grey = [0, 1, 2].map(|i| color[i] + (WEATHERED[i] - color[i]) * 0.85);
                bark_material(BarkStyle::Smooth, grey, seed)
            } else {
                bark_material(style, color, seed)
            }
        })
    }

    /// Adds what organs weigh and catch of the wind to the branch they sit on.
    fn carry(&mut self, weight: &mut Weight, drag: &mut Weight, carried: organs::Carried) {
        weight.0 += carried.mass;
        weight.1 += carried.moment;
        drag.0 += carried.drag;
        drag.1 += carried.drag_moment;
        if self.broken == 0 {
            self.swing = self.swing.max(carried.swing);
        }
    }

    /// How many places along a twig carry leaves, blossoms and fruits.
    fn leaf_nodes(&self, b: &Branch) -> u32 {
        // A young shoot has most of its leaves already, crowded on it before it
        // lengthens.
        let length = if b.shoot < 1.0 {
            b.length / b.shoot * b.shoot.powf(0.25)
        } else {
            b.length
        };
        ((self.p.leaf_density * length * self.detail.clamp(0.5, 1.5)).round() as u32).max(2)
    }

    /// Leaves, blossoms and fruits along one twig.
    fn foliage(
        &mut self,
        b: &Branch,
        index: usize,
        at: &dyn Fn(f32) -> (Vec3, Vec3, f32, f32, Limb),
        r: &mut Rng,
    ) -> (Weight, Weight) {
        let p = self.p;
        let mut weight = Weight::default();
        let mut drag = Weight::default();
        let leaf_aspect = leaf_card_aspect(p.leaf_shape, p.leaf_spray);
        let nodes = self.leaf_nodes(b);
        let segments = detailed(2.0, self.detail, 1);
        let mut shift = 0.0;
        for i in 0..nodes {
            let terminal = i + 1 == nodes;
            let (slot, turn, level) = p.arrangement.place(i, false);
            let t = if terminal {
                1.0
            } else {
                // The leaves of a pair sit at the same joint.
                let own = r.f32();
                if slot == i {
                    shift = own;
                }
                TWIG_BARE + (1.0 - TWIG_BARE) * (slot as f32 + shift) / nodes as f32
            };
            let (pos, twig, _, swing, limb) = at(t);
            let sway = self.sway(swing);
            let phase = b.phase;
            let (spin, base) = turn_base(twig, 0.0, level);
            let azimuth = spin + turn + r.signed() * if level { 0.25 } else { 0.5 };
            let hinge = Quat::from_axis_angle(twig, azimuth) * base;
            let spread = if terminal {
                r.range(0.0, 0.3)
            } else {
                r.range(0.7, 1.2)
            };
            let mut dir = Quat::from_axis_angle(hinge, spread) * twig;
            // Hanging foliage follows gravity rather than the twig.
            dir = (dir - Vec3::Y * p.leaf_droop * 0.6).normalize_or(dir);
            let outward = match &self.shears {
                Some(shears) => {
                    // A clipped hedge's leaves lie along its surface and face out of it.
                    let out = shears.normal(pos);
                    let across = dir.dot(out);
                    if across > 0.0 {
                        dir = (dir - out * across * FLATTEN).normalize_or(dir);
                    }
                    out
                }
                None => (pos - self.crown_centre).normalize_or(Vec3::Y),
            };

            if p.leaves {
                let length = p.leaf_size * r.range(0.75, 1.2);
                weight.add(
                    length * length * leaf_aspect * LEAF_KG_PER_M2,
                    pos + dir * length * 0.5,
                );
                drag.add(
                    length * length * leaf_aspect * LEAF_COVER * LEAF_DRAG,
                    pos + dir * length * 0.5,
                );
                if self.broken == 0 {
                    self.swing = self.swing.max(swing + LEAF_SWING * length);
                }
                let tip = self.sway(swing + LEAF_SWING * length);
                let facing = match &self.shears {
                    Some(_) => (Vec3::Y * 0.3 + outward + r.unit_vec3() * 0.35).normalize(),
                    None => (Vec3::Y * 0.8 + outward * 0.6 + r.unit_vec3() * 0.35).normalize(),
                };
                let bend = -p.leaf_droop * r.range(0.4, 1.0);
                // A withering leaf yellows on the twig, then hangs on, brown, curled
                // about its midrib and drooping. Both numbers come from the leaf's own
                // generator, drawn whether it withers or not.
                let (withered, yellow) = if p.withered > 0.0 {
                    let mut dice = Rng::new(
                        (u64::from(self.seed) << 32)
                            ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            ^ u64::from(i).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                            ^ WITHERED_SEED,
                    );
                    let withers = dice.f32() < p.withered.min(1.0) * dieback(b.top);
                    let still =
                        STILL_YELLOW.0 + (STILL_YELLOW.1 - STILL_YELLOW.0) * b.top.clamp(0.0, 1.0);
                    (withers, dice.f32() < still)
                } else {
                    (false, false)
                };
                let dry = withered && !yellow;
                let (part, color, accent) = match (withered, yellow) {
                    (true, true) => (
                        "yellowing leaves",
                        mix3(p.leaf_color, YELLOWING_LEAF, YELLOWING_OWN),
                        mix3(p.leaf_accent, YELLOWING_EDGE, YELLOWING_OWN),
                    ),
                    (true, false) => (
                        "dead leaves",
                        mix3(DEAD_LEAF, p.leaf_color, DEAD_LEAF_OWN),
                        mix3(DEAD_LEAF_EDGE, p.leaf_accent, DEAD_LEAF_OWN),
                    ),
                    _ => ("leaves", p.leaf_color, p.leaf_accent),
                };
                self.out
                    .part(part, || {
                        leaf_material(p.leaf_shape, color, accent, p.leaf_spray)
                    })
                    .leaf(&Leaf {
                        base: pos,
                        dir,
                        normal: facing,
                        // A yellowing leaf has only begun to curl.
                        length: if dry { length * 0.85 } else { length },
                        width: length * leaf_aspect * if dry { 0.8 } else { 1.0 },
                        bend: match (withered, dry) {
                            (_, true) => bend - 0.6,
                            (true, false) => bend - 0.2,
                            _ => bend,
                        },
                        fold: match (withered, dry) {
                            (_, true) => 0.7,
                            (true, false) => 0.25,
                            _ => 0.0,
                        },
                        segments,
                        wind: Wind::new(sway, 0.8, phase).with_limb(limb),
                        sway_gain: tip - sway,
                        puff: Some((self.shears.map_or(self.crown_centre, |s| s.core(pos)), 0.65)),
                        // A hedge's leaves stand upright on its sides: half the card's
                        // width hangs below its midrib.
                        floor: Some(match self.shears {
                            Some(_) => 0.02 + length * leaf_aspect * 0.5,
                            None => 0.02,
                        }),
                        ..Leaf::default()
                    });
            }

            // Densities above 1 put several blossoms at a node.
            let mut blossoms = p.flower_density.max(0.0);
            while p.flowers && r.chance(blossoms.min(1.0)) {
                blossoms -= 1.0;
                let size = p.flower_size * r.range(0.75, 1.15);
                let facing = (outward + Vec3::Y * 0.5 + r.unit_vec3() * 0.7).normalize_or(Vec3::Y);
                // The blossom sits on the twig: the twig meets the card inside its outline.
                let slide = r.unit_vec3();
                let slide =
                    (slide - facing * slide.dot(facing)).normalize_or(perpendicular(facing));
                let centre = pos + slide * size * r.range(0.0, 0.3);
                weight.add(size * size * FLOWER_KG_PER_M2, centre);
                drag.add(size * size * LEAF_COVER * LEAF_DRAG, centre);
                let blossom = || MaterialSpec {
                    texture: TextureSpec::Blossom {
                        color: p.flower_color,
                        centre: p.flower_centre,
                        petals: p.flower_petals,
                    },
                    roughness: 0.6,
                    thin: true,
                    glow: Glow::default(),
                    look: Look::default(),
                };
                // The head turns by the number a single blossom turns its card by.
                let spin = r.f32() * TAU;
                if p.flower_head > 1 {
                    if self.out.keeps_whole() {
                        self.umbel(p, pos, facing, size, spin, (sway, limb, phase), &blossom);
                    }
                } else {
                    self.out.part("flowers", blossom).card(
                        pos,
                        centre,
                        facing,
                        size,
                        spin,
                        Wind::new(sway, 0.6, phase).with_limb(limb),
                    );
                }
                if blossoms <= 0.0 {
                    break;
                }
            }

            if p.fruits && r.chance(p.fruit_density) {
                let cluster = p.fruit_cluster.max(1);
                let hang = pos - Vec3::Y * (p.fruit_hang + p.fruit_size * 0.5);
                for c in 0..cluster {
                    let size = p.fruit_size * r.range(0.8, 1.1);
                    let jitter = if cluster == 1 {
                        Vec3::ZERO
                    } else {
                        let a = c as f32 * GOLDEN_ANGLE;
                        Vec3::new(a.cos(), -0.6 * (c as f32 / cluster as f32), a.sin()) * size * 1.5
                    };
                    // Each fruit hangs from the twig on its own stalk.
                    let stalk = (size * 0.05).max(0.0008);
                    weight.add(
                        4.0 / 3.0
                            * std::f32::consts::PI
                            * size.powi(3)
                            * 0.5
                            * 0.47
                            * 0.5
                            * FRUIT_KG_PER_M3,
                        hang + jitter,
                    );
                    drag.add(
                        std::f32::consts::FRAC_PI_4 * size * size * FRUIT_DRAG,
                        hang + jitter,
                    );
                    if !self.out.keeps_whole() {
                        continue;
                    }
                    self.out
                        .part("bark", || bark_material(p.bark, p.bark_color, self.seed))
                        .tube(
                            &[
                                TubePoint {
                                    pos,
                                    radius: stalk,
                                    sway,
                                    limb,
                                },
                                TubePoint {
                                    pos: hang + jitter,
                                    radius: stalk * 0.8,
                                    sway,
                                    limb,
                                },
                            ],
                            3,
                            Vec2::new(1.0, self.bark_v),
                            phase,
                            0.0,
                        );
                    self.out
                        .part("fruits", || MaterialSpec {
                            texture: TextureSpec::Fruit {
                                color: p.fruit_color,
                                blush: p.fruit_blush,
                            },
                            roughness: 0.35,
                            thin: false,
                            glow: Glow::default(),
                            look: Look::default(),
                        })
                        .ellipsoid(
                            hang + jitter,
                            Vec3::new(size * 0.5, size * 0.47, size * 0.5),
                            Vec3::Y,
                            // Berries are too small to need a round outline.
                            detailed(if p.fruit_size < 0.03 { 2.0 } else { 4.0 }, self.detail, 2),
                            detailed(if p.fruit_size < 0.03 { 5.0 } else { 7.0 }, self.detail, 4),
                            Wind::new(sway, 0.0, phase).with_limb(limb),
                        );
                }
            }
        }
        (weight, drag)
    }

    /// A flat-topped head of `p.flower_head` florets, `width` across, on a stalk from
    /// the twig at `pos` (an umbel): rays fan out from the top of the stalk to the
    /// florets, set by the golden angle, so the head draws no random numbers. All of it
    /// is fixed to the joint it grows from and takes its wind.
    #[allow(clippy::too_many_arguments)]
    fn umbel(
        &mut self,
        p: &WoodyParams,
        pos: Vec3,
        facing: Vec3,
        width: f32,
        spin: f32,
        (sway, limb, phase): (f32, Limb, f32),
        blossom: &dyn Fn() -> MaterialSpec,
    ) {
        let n = p.flower_head;
        // Heads face the sky, leaning the way the blossom would have faced.
        let axis = (facing + Vec3::Y * 1.5).normalize_or(Vec3::Y);
        let (u, v) = {
            let u = perpendicular(axis);
            (u, axis.cross(u))
        };
        let stalk = (width * 0.025).max(0.0008);
        let base = pos + axis * width * 0.35;
        let floret = width * 0.85 / (n as f32).sqrt();
        let point = |at: Vec3, radius: f32| TubePoint {
            pos: at,
            radius,
            sway,
            limb,
        };
        let mut stalks = vec![[point(pos, stalk), point(base, stalk * 0.8)]];
        let mut florets = Vec::with_capacity(n as usize);
        for k in 0..n {
            let t = ((k as f32 + 0.5) / n as f32).sqrt();
            let a = k as f32 * GOLDEN_ANGLE + spin;
            let out = u * a.cos() + v * a.sin();
            // The rays reach a nearly flat top: the outer florets a little lower.
            let tip = base + axis * width * (0.25 - 0.1 * t * t) + out * t * width * 0.5;
            stalks.push([point(base, stalk * 0.45), point(tip, stalk * 0.3)]);
            florets.push((tip, (axis + out * t * 0.35).normalize(), a));
        }
        for ray in &stalks {
            self.out
                .part("bark", || bark_material(p.bark, p.bark_color, self.seed))
                .tube(ray, 3, Vec2::new(1.0, self.bark_v), phase, 0.0);
        }
        // The florets are a part of their own, which a level of detail does not thin
        // out: whether a head is drawn at all is `keeps_whole`'s to say, and a head
        // thinned again floret by floret left rays bare.
        if p.flower_rim <= 0.0 {
            for (tip, normal, a) in florets {
                self.out.part("umbels", blossom).card(
                    tip,
                    tip,
                    normal,
                    floret,
                    a,
                    Wind::new(sway, 0.6, phase).with_limb(limb),
                );
            }
            return;
        }
        // A rim: the outer ring of large sterile florets around small fertile ones,
        // which are the part `centres`, in the centre colour.
        let inner = || MaterialSpec {
            texture: TextureSpec::Blossom {
                color: p.flower_centre,
                centre: p.flower_centre,
                petals: p.flower_petals,
            },
            roughness: 0.6,
            thin: true,
            glow: Glow::default(),
            look: Look::default(),
        };
        for (k, (tip, normal, a)) in florets.into_iter().enumerate() {
            let t = ((k as f32 + 0.5) / n as f32).sqrt();
            let wind = Wind::new(sway, 0.6, phase).with_limb(limb);
            if t > RIM {
                // Facing up, out over the edge of the head.
                let up = (normal + axis).normalize_or(axis);
                let size = floret * (1.0 + p.flower_rim);
                self.out
                    .part("umbels", blossom)
                    .card(tip, tip, up, size, a, wind);
            } else {
                let size = floret * (1.0 - 0.45 * p.flower_rim.min(1.0));
                self.out
                    .part("centres", inner)
                    .card(tip, tip, normal, size, a, wind);
            }
        }
    }
}

/// Where on a flower head with a rim (`WoodyParams::flower_rim`) the outer ring of
/// florets starts, as a share of the head's radius.
const RIM: f32 = 0.8;

/// The angle and the axis that the turns of the shoots around `parent` start from. In
/// `level` rows the shoots leave to the left and right of the parent rather than
/// starting from the random `spin`, unless the parent stands upright.
fn turn_base(parent: Vec3, spin: f32, level: bool) -> (f32, Vec3) {
    let side = parent.cross(Vec3::Y);
    if level && side.length_squared() > 0.01 {
        (0.0, parent.cross(side).normalize())
    } else {
        (spin, perpendicular(parent))
    }
}

/// The load a branch that starts at `foot` carries, from the weight on it and from what
/// the wind gets hold of.
pub(super) fn load_of(weight: Weight, drag: Weight, foot: Vec3) -> Load {
    if weight.0 <= 0.0 {
        return Load::default();
    }
    let offset = weight.1 / weight.0 - foot;
    Load {
        mass: weight.0,
        arm: offset.length(),
        reach: Vec2::new(offset.x, offset.z).length(),
        drag: drag.0,
        lever: if drag.0 > 0.0 {
            (drag.1 / drag.0 - foot).length()
        } else {
            0.0
        },
        ..Load::default()
    }
}

/// The light each branch gets, as a share of the open sky: the mean over the foliage of
/// all its twigs. Branches that carry none get `None`.
fn light_of(grown: &Grown, canopy: &Canopy, skip: impl Fn(usize) -> bool) -> Vec<Option<f32>> {
    let mut sums = vec![(0.0f32, 0.0f32); grown.loads.len()];
    for f in &grown.foliage {
        if !skip(f.twig) {
            sums[f.twig].0 += f.area;
            sums[f.twig].1 += f.area * canopy.light_on(f);
        }
    }
    // Branches are numbered in the order they are grown, so every branch comes after
    // the one it grows from.
    for i in (0..sums.len()).rev() {
        if let Some(parent) = grown.parents[i] {
            sums[parent].0 += sums[i].0;
            sums[parent].1 += sums[i].1;
        }
    }
    sums.iter()
        .map(|&(area, light)| (area > 0.0).then(|| light / area))
        .collect()
}

/// How long each branch grows: in proportion to the light it gets next to the light the
/// branch it grows from gets on the whole, as in Borchert and Honda's model, where a
/// fork shares what it has to give by what each side earns.
fn vigour(p: &WoodyParams, grown: &Grown, canopy: &Canopy) -> Vec<Fate> {
    let light = light_of(grown, canopy, |_| false);
    (0..grown.loads.len())
        .map(|i| {
            let own = light[i];
            let parents = grown.parents[i].and_then(|parent| light[parent]);
            let vigour = match (own, parents) {
                (Some(own), Some(parents)) if parents > 0.0 => (own / parents)
                    .powf(p.light.max(0.0))
                    .clamp(VIGOUR.0, VIGOUR.1),
                _ => 1.0,
            };
            Fate {
                vigour,
                shed: false,
            }
        })
        .collect()
}

/// Marks the branches that are shed: twigs that get less than `p.shed` of the light,
/// and branches that have lost everything they carried. The darkest go first, and the
/// light is worked out again without them, since what is gone no longer shades the rest.
fn shed(p: &WoodyParams, grown: &Grown, fates: &mut [Fate]) {
    if p.shed <= 0.0 {
        return;
    }
    let twigs = grown.foliage.len() / 3;
    let mut gone = 0;
    for round in 0..4 {
        let canopy = Canopy::new(&grown.foliage, |f| fates[f.twig].shed);
        let light = light_of(grown, &canopy, |twig| fates[twig].shed);
        let mut dark: Vec<(f32, usize)> = grown
            .foliage
            .iter()
            .step_by(3)
            .filter(|f| !fates[f.twig].shed)
            .filter_map(|f| light[f.twig].map(|light| (light, f.twig)))
            .filter(|&(light, _)| light < p.shed)
            .collect();
        dark.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Half of them each round, and all that are left in the last.
        let take = if round == 3 {
            dark.len()
        } else {
            dark.len().div_ceil(2)
        };
        for &(_, twig) in dark.iter().take(take) {
            if (gone + 1) as f32 > twigs as f32 * MOST_SHED {
                break;
            }
            fates[twig].shed = true;
            gone += 1;
        }
    }
    shed_bare_branches(&grown.parents, &grown.foliage, fates);
}

/// Sheds every branch all of whose twigs were shed. A branch that never had a twig
/// was not shaded out and stays, and so does what it grows from; the stems always stay.
fn shed_bare_branches(parents: &[Option<usize>], foliage: &[Foliage], fates: &mut [Fate]) {
    let mut alive = vec![false; fates.len()];
    let mut twiggy = vec![false; fates.len()];
    for f in foliage {
        alive[f.twig] = !fates[f.twig].shed;
        twiggy[f.twig] = true;
    }
    // Branches grow after the branch they grow from, so going backwards every branch
    // is reached after all of its own.
    for i in (0..fates.len()).rev() {
        match parents[i] {
            Some(parent) => {
                alive[i] |= !twiggy[i];
                fates[i].shed = !alive[i];
                alive[parent] |= alive[i];
                twiggy[parent] |= twiggy[i];
            }
            None => fates[i].shed = false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_branches_whose_twigs_all_fell_are_shed() {
        // 0 is the stem. Branch 1 carries twigs 2 and 3; branch 4 carries a bare branch
        // 5 (it never grew a twig) and twig 6.
        let parents = [None, Some(0), Some(1), Some(1), Some(0), Some(4), Some(4)];
        let leaf = |twig: usize| Foliage {
            pos: Vec3::ZERO,
            area: 0.01,
            twig,
        };
        let foliage: Vec<Foliage> = [2, 3, 6].into_iter().flat_map(|t| [leaf(t); 3]).collect();
        let fates = |shed: &[usize]| -> Vec<Fate> {
            (0..parents.len())
                .map(|i| Fate {
                    vigour: 1.0,
                    shed: shed.contains(&i),
                })
                .collect()
        };
        let shed = |fates: &[Fate]| -> Vec<usize> {
            (0..fates.len()).filter(|&i| fates[i].shed).collect()
        };

        // Nothing in the dark: nothing falls, the bare branch included.
        let mut none = fates(&[]);
        shed_bare_branches(&parents, &foliage, &mut none);
        assert_eq!(shed(&none), Vec::<usize>::new());
        // Both twigs of branch 1 fell: it falls with them.
        let mut first = fates(&[2, 3]);
        shed_bare_branches(&parents, &foliage, &mut first);
        assert_eq!(shed(&first), vec![1, 2, 3]);
        // The twig of branch 4 fell, but its bare branch holds it on the plant.
        let mut second = fates(&[6]);
        shed_bare_branches(&parents, &foliage, &mut second);
        assert_eq!(shed(&second), vec![6]);
        // The stem stays even when every twig fell.
        let mut all = fates(&[2, 3, 6]);
        shed_bare_branches(&parents, &foliage, &mut all);
        assert!(!all[0].shed && !all[4].shed && !all[5].shed && all[1].shed);
    }
}
