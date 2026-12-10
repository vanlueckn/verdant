//! Plants from recipes: a plant described by data, not by code of its own.
//!
//! A recipe is a short list of axis rules. An [`AxisRule`] says how one stem grows: how
//! long and thick, how it curves and twists, what its skin is, and what grows on it.
//! Each [`Attach`] rule on it says what grows there (a further axis, an organ or a
//! leaf), where (along it, at its tip, at its foot, in rings) and how many. The first
//! rule is the one the stems rising from the ground follow. A rule may name itself, so
//! a recipe can describe a fractal; limits on depth and counts keep any recipe small
//! enough to build.
//!
//! The axes are grown like the branches of a woody plant: joint by joint, sagging under
//! what they carry, swinging in the wind about the axis they grow from, with the same
//! organs, bark, flesh and strands. What a woody plant adds on top (competition for
//! light, the pipe model, posture) belongs to trees, and a recipe sets its thickness
//! itself.

use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use bevy::math::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::{
    Builder, GRAVITY, Glow, GlowPlace, LEAF_KG_PER_M2, PlantGlow, PlantLook, Pulse, Seasons,
    WindResponse, Wood, add_bark, bark_material, detailed, leaf_material,
    organs::{self, Beard, Flesh, Fringe, OrganKind, Organs, Strands, Thorns, TipOrgan},
    woody::{
        FURTHEST, LEAF_COVER, LEAF_DRAG, LEAF_SWING, Load, WIND_HZ, WIND_PRESSURE, WOOD_DRAG,
        Weight, load_of,
    },
};
use crate::{
    meshdata::{Leaf, Limb, TubePoint, Wind, perpendicular},
    rng::Rng,
    texture::{BarkStyle, GlowPattern, LeafShape, Rgb, leaf_card_aspect},
};

/// How many of [`BarkStyle::ALL`], from the first, a random recipe picks its skins from.
const RANDOM_SKINS: u32 = 9;

const GOLDEN_ANGLE: f32 = 2.399_963;

/// The most rules a recipe has; any past these are left out.
pub const MOST_RULES: usize = 12;
/// The most attachment rules on one axis rule.
pub const MOST_ATTACHMENTS: usize = 8;
/// How many axes deep a plant grows: a stem, and up to this many orders on it.
pub const DEEPEST: u32 = 6;
/// The most stems a recipe raises from the ground.
pub const MOST_STEMS: u32 = 64;
/// The most axes in one plant, all orders together.
pub const MOST_AXES: usize = 400;
/// The most members one attachment rule places on one axis.
pub const MOST_MEMBERS: u32 = 256;
/// The most members at the tip or the base of an axis, where they all start at one
/// point.
pub const MOST_AT_A_POINT: u32 = 16;
/// What one plant may cost, about its triangles at full detail. Axes, leaves, organs
/// and what grows along the wood all draw on it in the order they are grown, and
/// whatever comes after it is spent is left out. A recipe that multiplies, hairs on
/// every one of a few hundred twigs, would otherwise make millions of triangles.
pub const MOST_COST: u32 = 80_000;

/// The longest stretch of an axis between two joints, metres.
const LONGEST_STEP: f32 = 0.1;

/// How far a joint may swing, as a share of its height above the ground.
const GROUND_HOLD: f32 = 1.0;

/// What each piece costs out of `MOST_COST`, about its triangles at full detail.
const LEAF_COST: u32 = 4;
const HAIR_COST: f32 = 2.0;
const THORN_COST: f32 = 10.0;
const BEARD_COST: f32 = 60.0;

/// A plant described by a recipe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecipeParams {
    /// Stems rising from the ground, each grown by the first rule.
    pub stems: u32,
    /// The radius of the patch of ground they rise from, metres.
    pub patch: f32,
    /// How far the outer stems lean out, degrees.
    pub spread: f32,
    /// What the axes are made of: how heavy and stiff, and their bark.
    pub wood: Wood,
    /// The axis rules; the first is that of the stems.
    pub rules: Vec<AxisRule>,
    /// Light the plant gives off; off unless set.
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
}

impl Default for RecipeParams {
    fn default() -> Self {
        Self {
            stems: 1,
            patch: 0.0,
            spread: 0.0,
            wood: green_wood(),
            rules: vec![AxisRule::default()],
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
        }
    }
}

/// How one kind of axis grows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxisRule {
    /// Metres.
    pub length: f32,
    /// How much lengths differ from one axis to the next: 0 none, 0.9 a lot.
    pub vary: f32,
    /// The radius at its foot, metres.
    pub radius: f32,
    /// The radius at its tip, as a share of that at its foot.
    pub tip: f32,
    /// Joints along it.
    pub segments: u32,
    /// How far it turns towards the sky, radians a metre; less than 0 hangs.
    pub upward: f32,
    /// How far it curves over its length, radians: more than 0 up, less than 0 down;
    /// an upright axis curves to one side.
    pub curve: f32,
    /// How often the plane it curves in turns about it over its length, which winds a
    /// curved axis into a spiral.
    pub twist: f32,
    /// How crooked it grows.
    pub wander: f32,
    pub bark: BarkStyle,
    pub color: Rgb,
    /// A swollen foot, a belly, a club end.
    pub flesh: Flesh,
    /// Drawn as strands twisting about one another.
    pub strands: Strands,
    /// On its skin, along all of it. Their `levels` are not used.
    pub thorns: Thorns,
    pub fringe: Fringe,
    pub beard: Beard,
    /// What grows on it.
    pub grows: Vec<Attach>,
}

impl Default for AxisRule {
    fn default() -> Self {
        Self {
            length: 1.0,
            vary: 0.15,
            radius: 0.02,
            tip: 0.4,
            segments: 8,
            upward: 0.0,
            curve: 0.0,
            twist: 0.0,
            wander: 0.2,
            bark: BarkStyle::Smooth,
            color: [0.32, 0.45, 0.2],
            flesh: Flesh::default(),
            strands: Strands::default(),
            thorns: Thorns::default(),
            fringe: Fringe::default(),
            beard: Beard::default(),
            grows: Vec::new(),
        }
    }
}

/// Where on an axis the members of an attachment rule sit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// Spread along it in a spiral, between `from` and `to`.
    #[default]
    Along,
    /// At its end, spread around it.
    Tip,
    /// At its foot, spread around it.
    Base,
    /// In `count` rings between `from` and `to`, `per_ring` in each.
    Rings,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Along, Place::Tip, Place::Base, Place::Rings];

    pub fn label(self) -> &'static str {
        match self {
            Place::Along => "Along",
            Place::Tip => "At the tip",
            Place::Base => "At the base",
            Place::Rings => "In rings",
        }
    }
}

/// What grows where an attachment rule says.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Grows {
    /// A further axis, by the rule of this index.
    Axis(usize),
    /// An organ: an orb, bulb, pod, cap, bell, club, curl or blossom.
    Organ(TipOrgan),
    Leaf(LeafRule),
}

impl Default for Grows {
    fn default() -> Self {
        Grows::Leaf(LeafRule::default())
    }
}

impl Grows {
    pub fn label(&self) -> &'static str {
        match self {
            Grows::Axis(_) => "Axis",
            Grows::Organ(_) => "Organ",
            Grows::Leaf(_) => "Leaf",
        }
    }
}

/// A leaf, as an attachment rule places it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeafRule {
    pub shape: LeafShape,
    /// Leaves on each card: 1 for a single leaf, more for a spray.
    pub spray: u32,
    /// Length, metres.
    pub size: f32,
    pub color: Rgb,
    /// The colour its edges turn towards.
    pub accent: Rgb,
    /// How much it hangs, radians.
    pub droop: f32,
}

impl Default for LeafRule {
    fn default() -> Self {
        Self {
            shape: LeafShape::Ovate,
            spray: 1,
            size: 0.15,
            color: [0.18, 0.4, 0.1],
            accent: [0.35, 0.5, 0.12],
            droop: 0.2,
        }
    }
}

/// What grows on an axis, where, and how many.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attach {
    pub grows: Grows,
    pub place: Place,
    /// How many; for rings, how many rings.
    pub count: u32,
    /// How many in each ring.
    pub per_ring: u32,
    /// Where along the axis they start and end, 0 at its foot to 1 at its tip.
    pub from: f32,
    pub to: f32,
    /// The angle between each and the axis, degrees: 0 goes on along it, 90 stands
    /// straight out.
    pub angle: f32,
    /// How large each is next to what its rule says; an axis that grows by its own
    /// rule needs less than 1 to end.
    pub scale: f32,
    /// How much smaller the ones further out along the axis are: 0 none, 1 down to
    /// nothing at `to`.
    pub shrink: f32,
    /// The chance that each one grows.
    pub share: f32,
}

impl Default for Attach {
    fn default() -> Self {
        Self {
            grows: Grows::default(),
            place: Place::Along,
            count: 6,
            per_ring: 3,
            from: 0.2,
            to: 1.0,
            angle: 60.0,
            scale: 1.0,
            shrink: 0.0,
            share: 1.0,
        }
    }
}

/// Soft green stems: light, bending, with a skin rather than bark.
fn green_wood() -> Wood {
    Wood {
        density: 700.0,
        flexibility: 2.0,
        strength: 30.0,
        bark_base: 0.002,
        bark_top: 0.0005,
        bark_falloff: 1.0,
        reaction: 1.0,
        sink: 0.0,
        ..Wood::default()
    }
}

/// The rules of `p` that are used, never none.
fn rules_of(p: &RecipeParams) -> std::borrow::Cow<'_, [AxisRule]> {
    if p.rules.is_empty() {
        std::borrow::Cow::Owned(vec![AxisRule::default()])
    } else {
        std::borrow::Cow::Borrowed(&p.rules[..p.rules.len().min(MOST_RULES)])
    }
}

// ---------------------------------------------------------------------------------------
// Growing
// ---------------------------------------------------------------------------------------

/// What is known about the plant from earlier passes over it.
struct Known {
    /// The loads of all axes, in the order they are grown.
    plan: Option<Vec<Load>>,
    /// The furthest any part swings in wind of strength 1, metres; infinite while it
    /// is being found out.
    swing: f32,
}

struct Grown {
    loads: Vec<Load>,
    swing: f32,
    lean: f32,
    hz: f32,
}

struct Axis {
    start: Vec3,
    dir: Vec3,
    rule: usize,
    /// How large it is next to what its rule says.
    scale: f32,
    /// The thickest it may be: a little thinner than what it grows from.
    max_radius: f32,
    /// How many axes it grows on; 0 for a stem.
    depth: u32,
    sway: f32,
    tilt: f32,
    limb: Limb,
    phase: f32,
    v_start: f32,
    /// How thick the axis it grows from is drawn where it leaves it.
    collar: f32,
    /// The wood of the axis it grows from; none for a stem.
    from: Option<Rc<Around>>,
}

struct Grower<'a> {
    p: &'a RecipeParams,
    rules: &'a [AxisRule],
    detail: f32,
    seed: u32,
    out: &'a mut Builder,
    known: Known,
    loads: Vec<Load>,
    swing: f32,
    /// How far the top of each stem is pushed over, metres, and how fast it swings, Hz.
    stems: Vec<(f32, f32)>,
    /// How many of the axes being grown right now are left out of the plant.
    muted: u32,
    /// How much of `MOST_COST` is spent so far.
    spent: u32,
    /// About how tall the plant is, for the bark and the shading of the leaves.
    height: f32,
    bark_v: f32,
}

pub(crate) fn build(
    p: &RecipeParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
) -> WindResponse {
    let throwaway = |known: Known| {
        let mut scrap = Builder::default();
        scrap.mute(true);
        pass(p, detail, seed, &mut rng.clone(), &mut scrap, known, 1)
    };
    // Grow it once to weigh every axis with what it carries; once more with the axes
    // sagging under that, to see how far the wind moves it; and a last time, the same
    // again, with the sway weights as shares of that.
    let weighed = throwaway(Known {
        plan: None,
        swing: f32::INFINITY,
    });
    let loads = weighed.loads;
    let swung = throwaway(Known {
        plan: Some(loads.clone()),
        swing: f32::INFINITY,
    });
    let swing = (swung.swing * 1.25).max(1e-4);
    let grown = pass(
        p,
        detail,
        seed,
        rng,
        out,
        Known {
            plan: Some(loads),
            swing,
        },
        0,
    );
    // In metres; `grow` turns both into shares of the plant's height.
    WindResponse {
        bend: grown.lean,
        sway: swing,
        flutter: 0.012,
        rate: (grown.hz / WIND_HZ).clamp(0.3, 1.0),
        limbs: true,
    }
}

fn pass(
    p: &RecipeParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
    known: Known,
    muted: u32,
) -> Grown {
    let rules = rules_of(p);
    let stem = &rules[0];
    let mut grower = Grower {
        p,
        rules: &rules,
        detail,
        seed,
        out,
        known,
        loads: Vec::new(),
        swing: 0.0,
        stems: Vec::new(),
        muted,
        spent: 0,
        height: stem.length.max(0.05),
        bark_v: 1.0 / (TAU * stem.radius).max(0.05),
    };
    let stems = p.stems.clamp(1, MOST_STEMS);
    for s in 0..stems {
        let mut r = rng.fork();
        let a = s as f32 * GOLDEN_ANGLE + r.signed() * 0.3;
        let outward = Vec3::new(a.cos(), 0.0, a.sin());
        // Spread over the patch like the seeds of a sunflower; the outer ones lean
        // out further.
        let reach = if stems == 1 {
            0.0
        } else {
            ((s as f32 + 0.5) / stems as f32).sqrt()
        };
        let lean = p.spread.clamp(0.0, 80.0).to_radians() * reach * r.range(0.7, 1.0);
        let axis = Axis {
            start: outward * p.patch.max(0.0) * reach,
            dir: Vec3::Y * lean.cos() + outward * lean.sin(),
            rule: 0,
            scale: 1.0,
            max_radius: f32::INFINITY,
            depth: 0,
            sway: 0.0,
            tilt: 0.0,
            limb: Limb::ZERO,
            phase: r.f32(),
            v_start: 0.0,
            collar: f32::INFINITY,
            from: None,
        };
        grower.grow(&axis, &mut r);
    }
    let count = grower.stems.len().max(1) as f32;
    Grown {
        loads: grower.loads,
        swing: grower.swing,
        lean: grower.stems.iter().map(|s| s.0).sum::<f32>() / count,
        hz: grower
            .stems
            .iter()
            .map(|s| s.1)
            .fold(f32::INFINITY, f32::min),
    }
}

/// Where the members of `a` sit on an axis: how far along it (0 to 1), how far round
/// it, and how far along the stretch the rule gives them (0 to 1).
fn members(a: &Attach, spin: f32, r: &mut Rng) -> Vec<(f32, f32, f32)> {
    let (from, to) = {
        let (x, y) = (a.from.clamp(0.0, 1.0), a.to.clamp(0.0, 1.0));
        (x.min(y), x.max(y))
    };
    let mut out = Vec::new();
    match a.place {
        Place::Along => {
            let n = a.count.min(MOST_MEMBERS);
            for k in 0..n {
                let along = ((k as f32 + 0.5 + r.signed() * 0.3) / n as f32).clamp(0.0, 1.0);
                let around = spin + k as f32 * GOLDEN_ANGLE + r.signed() * 0.3;
                out.push((from + (to - from) * along, around, along));
            }
        }
        Place::Rings => {
            let per = a.per_ring.clamp(1, 32);
            let rings = a.count.min(MOST_MEMBERS / per);
            for ring in 0..rings {
                let along = (ring as f32 + 0.5) / rings as f32;
                let offset = if ring % 2 == 1 { 0.5 } else { 0.0 };
                for j in 0..per {
                    let around = spin + (j as f32 + offset) / per as f32 * TAU;
                    out.push((from + (to - from) * along, around, along));
                }
            }
        }
        Place::Tip | Place::Base => {
            let n = a.count.min(MOST_AT_A_POINT);
            let t = if a.place == Place::Tip { 1.0 } else { 0.0 };
            for k in 0..n {
                out.push((t, spin + k as f32 / n as f32 * TAU, 0.0));
            }
        }
    }
    out
}

/// Whether something reaching from `pos` on an axis heading `dir` to `end` comes out
/// of wood drawn `radius` thick there, which goes on for `ahead` along the axis before
/// it ends. Leaves and organs start on the axis, and one that ends inside swollen flesh
/// is never seen and touches nothing.
fn shows(pos: Vec3, dir: Vec3, end: Vec3, radius: f32, ahead: f32) -> bool {
    let off = end - pos;
    (off - dir * off.dot(dir)).length() > radius || off.dot(dir) > ahead
}

/// The wood of an axis as drawn, for the axes growing on it to tell whether they are
/// inside it: the centre and drawn radius of every joint, and which way the last one
/// heads, where the cap closes it.
struct Around {
    rings: Vec<(Vec3, f32)>,
    end: Vec3,
    /// What the drawn tube's flat faces leave of a ring's radius.
    inside: f32,
}

impl Around {
    /// Whether a ball of `radius` at `p` lies wholly inside the wood.
    fn holds(&self, p: Vec3, radius: f32) -> bool {
        for pair in self.rings.windows(2) {
            let ((a, ra), (c, rc)) = (pair[0], pair[1]);
            let along = c - a;
            let t = (p - a).dot(along) / along.length_squared().max(1e-12);
            if (0.0..=1.0).contains(&t)
                && (p - a - along * t).length() + radius <= ra.min(rc) * self.inside
            {
                return true;
            }
        }
        // Round a joint, where the stretches either side of a bend leave a gap on its
        // outside: a ball a little smaller than the ring.
        if self
            .rings
            .iter()
            .any(|&(c, rc)| p.distance(c) + radius <= rc * self.inside * 0.95)
        {
            return true;
        }
        // Under the cap: a cone half as high as the last ring is wide.
        let Some(&(c, rc)) = self.rings.last() else {
            return false;
        };
        let rc = rc * self.inside;
        let along = (p - c).dot(self.end);
        let across = (p - c - self.end * along).length();
        along >= 0.0 && (rc * 0.5 - along - across * 0.5) / 1.25f32.sqrt() >= radius
    }
}

/// How far what grows on an axis of `rule` reaches out from it, at most; infinite for
/// what can reach out of anything (further axes, hanging beards).
fn carried_reach(rule: &AxisRule) -> f32 {
    if rule.fringe.density > 0.0 || rule.thorns.density > 0.0 || rule.beard.density > 0.0 {
        return f32::INFINITY;
    }
    rule.grows
        .iter()
        .map(|a| {
            let size = a.scale.clamp(0.0, 4.0);
            match &a.grows {
                Grows::Axis(_) => f32::INFINITY,
                Grows::Leaf(leaf) => leaf.size.clamp(0.0, 4.0) * size * 1.2,
                Grows::Organ(organ) => {
                    organ.size * size * (1.0 + organ.width.max(0.0)) + organ.hang.max(0.0)
                }
            }
        })
        .fold(0.0, f32::max)
}

/// What an organ costs out of `MOST_COST`: about its triangles at full detail, as
/// measured for each kind.
fn organ_cost(o: &TipOrgan) -> u32 {
    match o.kind {
        OrganKind::None => 0,
        OrganKind::Blossom => 60 + 10 * o.petals.min(64) * o.petal_layers.min(8),
        OrganKind::Curl => 460,
        _ if o.ribs > 0 => 640,
        _ => 320,
    }
}

impl Grower<'_> {
    fn sway(&self, metres: f32) -> f32 {
        (metres / self.known.swing.max(1e-6)).clamp(0.0, 1.0)
    }

    /// Grows an axis and everything on it, and returns what it all weighs and what the
    /// wind gets hold of: drag area in place of weight.
    fn grow(&mut self, b: &Axis, r: &mut Rng) -> (Weight, Weight) {
        let rules = self.rules;
        let rule = &rules[b.rule];
        let p = self.p;
        let index = self.loads.len();
        self.loads.push(Load::default());
        let mut dice = organs::Dice::new(self.seed, index);
        let load = self
            .known
            .plan
            .as_ref()
            .and_then(|plan| plan.get(index).cloned());

        let vary = 1.0 + rule.vary.clamp(0.0, 0.9) * r.signed();
        let length = (rule.length * b.scale * vary).max(0.005);
        let foot = (rule.radius * b.scale).min(b.max_radius).max(0.0004);
        let tip = rule.tip.clamp(0.02, 1.5);
        let attachments = &rule.grows[..rule.grows.len().min(MOST_ATTACHMENTS)];
        // Leaves and organs sit at the joints of their axis: the wind bends an axis
        // joint by joint, and anything fixed between two joints would come off it.
        let along = attachments
            .iter()
            .filter(|a| !matches!(a.grows, Grows::Axis(_)) && a.place == Place::Along)
            .map(|a| a.count.min(MOST_MEMBERS))
            .max()
            .unwrap_or(0);
        // Never far between joints, whatever the level of detail: what sits between two
        // joints takes their wind in between, and drifts off a long stretch of thin wood
        // that the wind turns.
        let close = (length / LONGEST_STEP).ceil() as u32;
        let segments = detailed(rule.segments.clamp(2, 48) as f32, self.detail, 2)
            .max(along.div_ceil(2))
            .max(close)
            .min(64);
        let stem_radius = rules[0].radius.max(1e-4);
        let round = (4.0 + 8.0 * (foot / stem_radius).sqrt()).clamp(3.0, 12.0);
        let sides = detailed(round, self.detail, 3);
        // What the wood costs at full detail: two triangles a side for every segment,
        // three times the segments where flesh is drawn, and a tube for each strand.
        let swollen = rule.flesh.base != 0.0 || rule.flesh.belly != 0.0 || rule.flesh.club > 0.0;
        let strands = if rule.strands.count >= 2 {
            1 + rule.strands.count
        } else {
            1
        };
        let full = rule
            .segments
            .clamp(2, 48)
            .max(along.div_ceil(2))
            .max(close)
            .min(64);
        self.spend(full * 2 * round.round() as u32 * if swollen { 3 } else { 1 } * strands);

        // Walk the axis: it curves in a plane that turns about it, wanders, and turns
        // towards (or away from) the sky.
        let spin = r.f32() * TAU;
        let mut dir = b.dir.normalize_or(Vec3::Y);
        let mut bend_axis = match dir.cross(Vec3::Y).try_normalize() {
            Some(side) if dir.cross(Vec3::Y).length_squared() > 0.01 => side,
            _ => Quat::from_axis_angle(dir, spin) * perpendicular(dir),
        };
        let mut pos = b.start;
        let n = segments as usize + 1;
        let mut path = Vec::with_capacity(n);
        let mut dirs = Vec::with_capacity(n);
        let mut wood = Vec::with_capacity(n);
        let step = length / segments as f32;
        let floor = 0.02 + self.height * 0.02;
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let radius = foot * (1.0 + (tip - 1.0) * t);
            path.push(TubePoint {
                pos,
                radius,
                sway: 0.0,
                limb: Limb::ZERO,
            });
            dirs.push(dir);
            wood.push(radius);
            let wander = r.unit_vec3() * rule.wander.clamp(0.0, 3.0) * 0.3;
            dir = Quat::from_axis_angle(bend_axis, rule.curve / segments as f32) * dir;
            bend_axis = Quat::from_axis_angle(dir, rule.twist * TAU / segments as f32) * bend_axis;
            dir = (dir + wander + Vec3::Y * rule.upward * step).normalize_or(dir);
            bend_axis = (bend_axis - dir * bend_axis.dot(dir)).normalize_or(perpendicular(dir));
            // Sag under what is carried further out.
            if let Some(load) = &load {
                let level_part = Vec2::new(dir.x, dir.z).length();
                let moment = GRAVITY * load.mass * load.arm * level_part * (1.0 - t).powi(3);
                dir = p.wood.sag(dir, moment, radius, step);
            }
            // Trailing over the ground rather than into it.
            if dir.y < 0.0 && pos.y + dir.y * step < floor {
                // Set the slope on a unit heading: normalizing after setting it made the
                // step steeper again, and runners went under the ground.
                let y = ((floor - pos.y) / step).clamp(dir.y, 0.0);
                let flat = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X);
                dir = flat * (1.0 - y * y).max(0.0).sqrt() + Vec3::Y * y;
            }
            pos += dir * step;
        }

        // A twig that stays inside the wood it leaves, as on a stem much thicker than it
        // is long, is grown unseen. The twigs around it held it at full detail; a lower
        // level leaves some of them out, and it hung in there touching nothing.
        let reach = carried_reach(rule);
        let sealed = reach.is_finite()
            && b.from
                .as_ref()
                .is_some_and(|from| path.iter().all(|p| from.holds(p.pos, p.radius + reach)));
        if sealed {
            self.muted += 1;
            self.out.mute(true);
        }

        // Wind, as for the branches of a woody plant: what the axis carries bends it as
        // a beam fixed at its foot.
        let mut swing = vec![b.sway; n];
        let mut tilts = vec![b.tilt; n];
        if let Some(load) = &load {
            let force = WIND_PRESSURE * load.drag;
            let (mut turn, mut moved) = (0.0f32, 0.0f32);
            let mut given = 0.0f32;
            for i in 0..segments as usize {
                let s = (i as f32 + 0.5) * step;
                let moment = force * (load.lever - s).max(0.0);
                let bent = p.wood.curvature(moment, (wood[i] + wood[i + 1]) * 0.5) * step;
                moved += (turn + bent * 0.5) * step;
                turn += bent;
                let along = (i + 1) as f32 * step;
                tilts[i + 1] = FURTHEST * ((b.tilt + turn) / FURTHEST).tanh();
                swing[i + 1] = swing[i] + (tilts[i] + tilts[i + 1]) * 0.5 * step;
                if along <= load.lever + step * 0.5 {
                    given = moved;
                }
            }
            if b.depth == 0 {
                // A stem does not swing: the whole plant leans with it.
                let stiffness = force / given.max(1e-9);
                let hz = (stiffness / load.mass.max(1e-6)).sqrt() / TAU;
                self.stems.push((swing[segments as usize], hz));
                swing.fill(0.0);
                tilts.fill(0.0);
            }
        }
        for (point, metres) in path.iter_mut().zip(&mut swing) {
            // What lies on the ground is held by it: a joint swings no further than it
            // is high. A creeping stem otherwise swept its runners metres over the
            // ground, and what grows on them parted from them.
            *metres = metres.min(point.pos.y.max(0.0) * GROUND_HOLD);
            self.swing = self.swing.max(*metres);
            *metres = metres.min(self.known.swing);
            point.sway = self.sway(*metres);
        }
        Limb::fill(&mut path, b.limb);
        let rough = add_bark(&p.wood, &mut path, self.height);
        let mut weight = Weight::default();
        let mut drag = Weight::default();
        for pair in path.windows(2) {
            let (a, c) = (pair[0], pair[1]);
            let stretch = (c.pos - a.pos).length();
            let volume = std::f32::consts::FRAC_PI_3
                * stretch
                * (a.radius * a.radius + a.radius * c.radius + c.radius * c.radius);
            weight.add(volume * p.wood.density, (a.pos + c.pos) * 0.5);
            drag.add(
                stretch * (a.radius + c.radius) * WOOD_DRAG,
                (a.pos + c.pos) * 0.5,
            );
        }
        path[0].radius = path[0].radius.min(b.collar);
        let shape = Organs {
            flesh: rule.flesh,
            // Only a stem has roots to spread over the ground.
            strands: Strands {
                roots: if b.depth == 0 {
                    rule.strands.roots
                } else {
                    0.0
                },
                ..rule.strands
            },
            ..Organs::default()
        };
        let drawn = organs::wood(&shape, &mut dice.wood, true, true, &path, &rough);
        // A stem goes on into the ground if the wood says so.
        let sink = if b.depth == 0 { p.wood.sink } else { 0.0 };
        let seed = self.seed;
        let skin = || bark_material(rule.bark, rule.color, seed);
        let around = (foot / stem_radius * 3.0).round().clamp(1.0, 3.0);
        match &drawn {
            None => {
                self.out.part("bark", skin).tube_sunk(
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
                weight.add(drawn.flesh * rule.flesh.density, drawn.centre);
                drag.add(drawn.area * WOOD_DRAG, drawn.centre);
                let mesh = self.out.part("bark", skin);
                let before = mesh.volume;
                for (i, (tube, rough)) in drawn.tubes.iter().enumerate() {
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
                mesh.volume = before
                    + drawn.plain
                    + drawn.flesh * rule.flesh.density / p.wood.density.max(1.0);
            }
        }

        // Where the axis is at `t`, where it points, how thick its wood is, how far it
        // swings there, metres, and its limbs down to the ground. `joint` takes the
        // nearest joint.
        let at = |t: f32, joint: bool| -> (Vec3, Vec3, f32, f32, f32, Limb) {
            let f = t.clamp(0.0, 1.0) * segments as f32;
            let f = if joint { f.round() } else { f };
            let i = (f as usize).min(segments as usize - 1);
            let k = f - i as f32;
            (
                path[i].pos.lerp(path[i + 1].pos, k),
                dirs[i].lerp(dirs[i + 1], k).normalize_or(b.dir),
                wood[i] + (wood[i + 1] - wood[i]) * k,
                swing[i] + (swing[i + 1] - swing[i]) * k,
                tilts[i] + (tilts[i + 1] - tilts[i]) * k,
                path[i].limb.lerp(path[i + 1].limb, k),
            )
        };
        // How thick the axis is drawn at `t`: its wood, bark and flesh.
        let outer = |t: f32, joint: bool| -> f32 {
            let f = t.clamp(0.0, 1.0) * segments as f32;
            let f = if joint { f.round() } else { f };
            let i = (f as usize).min(segments as usize - 1);
            let k = f - i as f32;
            let (a, c) = match &drawn {
                Some(drawn) => (drawn.outline[i], drawn.outline[i + 1]),
                None => (path[i].radius, path[i + 1].radius),
            };
            a + (c - a) * k
        };
        // How far the wood goes on past `t`, with the cap that closes it.
        let ahead = |t: f32, joint: bool| -> f32 {
            let t = if joint {
                (t.clamp(0.0, 1.0) * segments as f32).round() / segments as f32
            } else {
                t.clamp(0.0, 1.0)
            };
            (1.0 - t) * length + outer(1.0, true) * 0.5
        };
        let this_wood = Rc::new(Around {
            rings: (0..=segments as usize)
                .map(|i| (path[i].pos, outer(i as f32 / segments as f32, true)))
                .collect(),
            end: dirs[segments as usize],
            inside: (PI / sides as f32).cos() * 0.995,
        });
        let scale = self.known.swing;
        let socket = |t: f32, joint: bool, dir: Option<Vec3>| -> organs::Socket {
            let (pos, along, _, swing, _, limb) = at(t, joint);
            organs::Socket {
                pos,
                dir: dir.unwrap_or(along),
                radius: outer(t, joint),
                step,
                swing,
                scale,
                limb,
                phase: b.phase,
            }
        };

        // On its skin.
        let along_axis = |t: f32| socket(t, false, None);
        let mut carried = Vec::with_capacity(3);
        let fringe = Fringe {
            density: self.skin(rule.fringe.density, length, HAIR_COST),
            ..rule.fringe.clone()
        };
        let thorns = Thorns {
            density: self.skin(rule.thorns.density, length, THORN_COST),
            ..rule.thorns.clone()
        };
        let beard = Beard {
            density: self.skin(rule.beard.density, length, BEARD_COST),
            ..rule.beard.clone()
        };
        if fringe.density > 0.0 {
            carried.push(organs::fringe(
                &fringe,
                self.detail,
                &mut dice.fringe,
                self.out,
                length,
                &along_axis,
            ));
        }
        if thorns.density > 0.0 {
            carried.push(organs::thorns(
                &thorns,
                self.detail,
                &mut dice.thorns,
                self.out,
                length,
                &along_axis,
                seed,
                p.wood.density,
            ));
        }
        if beard.density > 0.0 {
            carried.push(organs::beards(
                &beard,
                self.detail,
                &mut dice.beards,
                self.out,
                length,
                &along_axis,
                floor,
                seed,
                p.wood.density,
            ));
        }
        for carried in carried {
            self.carry(&mut weight, &mut drag, carried);
        }

        // What grows on it. Each rule draws from a generator of its own, so changing
        // one leaves what the others grow as it was.
        let crown = Vec3::Y * self.height * 0.5;
        for attach in attachments {
            let mut ar = r.fork();
            let spin = ar.f32() * TAU;
            for (t, around, out_along) in members(attach, spin, &mut ar) {
                let mut cr = ar.fork();
                let grows = cr.chance(attach.share.clamp(0.0, 1.0));
                let angle = attach.angle.clamp(0.0, 180.0).to_radians() * cr.range(0.85, 1.15);
                let around = around + cr.signed() * 0.2;
                let size = (attach.scale.clamp(0.0, 4.0)
                    * (1.0 - attach.shrink.clamp(0.0, 1.0) * out_along))
                    .max(0.0);
                let joint = !matches!(attach.grows, Grows::Axis(_));
                let (pos, axis_dir, wood_radius, sway_m, tilt, limb) = at(t, joint);
                let hinge = Quat::from_axis_angle(axis_dir, around) * perpendicular(axis_dir);
                let out_dir =
                    (Quat::from_axis_angle(hinge, angle) * axis_dir).normalize_or(axis_dir);
                match attach.grows {
                    Grows::Axis(child) => {
                        let phase = cr.f32();
                        let v_start = cr.f32();
                        if !grows
                            || child >= rules.len()
                            || b.depth + 1 > DEEPEST
                            || self.loads.len() >= MOST_AXES
                            || self.spent >= MOST_COST
                            || size < 0.02
                        {
                            continue;
                        }
                        let collar =
                            outer(t, false) * drawn.as_ref().map_or(1.0, |drawn| drawn.collar);
                        let axis = Axis {
                            start: pos,
                            dir: out_dir,
                            rule: child,
                            scale: b.scale * size,
                            max_radius: wood_radius * 0.9,
                            depth: b.depth + 1,
                            sway: sway_m,
                            tilt,
                            limb,
                            // An axis gets a rhythm of its own only where it leaves one
                            // that doesn't swing (a stem).
                            phase: if b.depth == 0 { phase } else { b.phase },
                            v_start,
                            collar,
                            from: Some(this_wood.clone()),
                        };
                        // A lower level of detail leaves out some of the axes that
                        // carry no further ones, with all that grows on them.
                        let child_rule = &rules[child];
                        let twig = !child_rule
                            .grows
                            .iter()
                            .any(|a| matches!(a.grows, Grows::Axis(_)));
                        let bare = !child_rule
                            .grows
                            .iter()
                            .any(|a| !matches!(a.grows, Grows::Axis(_)));
                        let muted = twig && !self.out.keeps_twig(bare);
                        if muted {
                            self.muted += 1;
                            self.out.mute(true);
                        }
                        let (w, d) = self.grow(&axis, &mut cr);
                        if muted {
                            self.muted -= 1;
                            if self.muted == 0 {
                                self.out.mute(false);
                            }
                        }
                        weight.merge(w);
                        drag.merge(d);
                    }
                    Grows::Leaf(leaf) => {
                        let long = leaf.size.clamp(0.0, 4.0) * size * cr.range(0.8, 1.15);
                        let bend = -leaf.droop * cr.range(0.4, 1.0);
                        let facing_jitter = cr.unit_vec3();
                        let dir = (out_dir - Vec3::Y * leaf.droop * 0.6).normalize_or(out_dir);
                        if !grows
                            || long < 0.003
                            || !shows(
                                pos,
                                axis_dir,
                                pos + dir * long,
                                outer(t, joint),
                                ahead(t, joint),
                            )
                            || !self.afford(LEAF_COST)
                        {
                            continue;
                        }
                        let aspect = leaf_card_aspect(leaf.shape, leaf.spray);
                        let centre = pos + dir * long * 0.5;
                        let area = long * long * aspect;
                        weight.add(area * LEAF_KG_PER_M2, centre);
                        drag.add(area * LEAF_COVER * LEAF_DRAG, centre);
                        let reach = sway_m + LEAF_SWING * long;
                        self.swing = self.swing.max(reach);
                        let sway = self.sway(sway_m);
                        let outward = (pos - crown).normalize_or(Vec3::Y);
                        let facing = (Vec3::Y * 0.8 + outward * 0.6 + facing_jitter * 0.35)
                            .normalize_or(Vec3::Y);
                        let tip_sway = self.sway(reach);
                        self.out
                            .part("leaves", || {
                                leaf_material(leaf.shape, leaf.color, leaf.accent, leaf.spray)
                            })
                            .leaf(&Leaf {
                                base: pos,
                                dir,
                                normal: facing,
                                length: long,
                                width: long * aspect,
                                bend,
                                fold: 0.0,
                                segments: detailed(2.0, self.detail, 1),
                                wind: Wind::new(sway, 0.8, b.phase).with_limb(limb),
                                sway_gain: tip_sway - sway,
                                puff: Some((crown, 0.65)),
                                floor: Some(0.02),
                                ..Leaf::default()
                            });
                    }
                    Grows::Organ(organ) => {
                        // Its far end, at the least size it is grown at.
                        let least = organ.size * size * 0.85;
                        let end = match organ.kind {
                            OrganKind::Blossom => pos + out_dir * least * 0.63,
                            // A hanging one stops short of the ground.
                            _ if organ.hang > 0.0 => {
                                let below = (organ.hang * 0.6 + least).min(pos.y - 0.02);
                                pos - Vec3::Y * below.max(0.0)
                            }
                            _ => pos + out_dir * least,
                        };
                        if !grows
                            || size < 0.02
                            || !shows(pos, axis_dir, end, outer(t, joint), ahead(t, joint))
                            || !self.afford(organ_cost(&organ))
                        {
                            continue;
                        }
                        let organ = TipOrgan {
                            share: 1.0,
                            size: organ.size * size,
                            ..organ
                        };
                        let place = socket(t, true, Some(out_dir));
                        let carried = organs::tip(
                            &organ,
                            self.detail,
                            &mut cr,
                            self.out,
                            &place,
                            &skin,
                            self.bark_v,
                            p.wood.density,
                        );
                        self.carry(&mut weight, &mut drag, carried);
                    }
                }
            }
        }
        if sealed {
            self.muted -= 1;
            if self.muted == 0 {
                self.out.mute(false);
            }
        }
        self.loads[index] = load_of(weight, drag, b.start);
        (weight, drag)
    }

    fn spend(&mut self, cost: u32) {
        self.spent = self.spent.saturating_add(cost);
    }

    /// Spends `cost` if there is that much left.
    fn afford(&mut self, cost: u32) -> bool {
        if self.spent.saturating_add(cost) > MOST_COST {
            return false;
        }
        self.spend(cost);
        true
    }

    /// How densely something costing `each` a piece may grow along `length` of wood
    /// with what is left, and spends it. Counted at full detail, so every level of
    /// detail (and every pass) spends the same.
    fn skin(&mut self, density: f32, length: f32, each: f32) -> f32 {
        if density <= 0.0 {
            return 0.0;
        }
        let left = MOST_COST.saturating_sub(self.spent) as f32;
        let density = density.min(left / (each * length.max(1e-3)));
        self.spend((density * length * each).ceil() as u32);
        density
    }

    fn carry(&mut self, weight: &mut Weight, drag: &mut Weight, carried: organs::Carried) {
        weight.0 += carried.mass;
        weight.1 += carried.moment;
        drag.0 += carried.drag;
        drag.1 += carried.drag_moment;
        self.swing = self.swing.max(carried.swing);
    }
}

// ---------------------------------------------------------------------------------------
// Random recipes, within the ranges of the panel
// ---------------------------------------------------------------------------------------

fn color(r: &mut Rng) -> Rgb {
    [r.f32(), r.f32(), r.f32()]
}

impl RecipeParams {
    /// A recipe drawn at random from the ranges the panel offers. Nobody tried it, so
    /// it is what tests feed the generator to find what a recipe can break.
    pub fn random(r: &mut Rng) -> Self {
        let count = 1 + r.below(4) as usize;
        let mut rules = Vec::with_capacity(count);
        for i in 0..count {
            let mut rule = AxisRule {
                length: if i == 0 {
                    r.range(0.1, 4.0)
                } else {
                    r.range(0.05, 2.0)
                },
                vary: r.range(0.0, 0.9),
                radius: if i == 0 {
                    r.range(0.003, 0.25)
                } else {
                    r.range(0.001, 0.08)
                },
                tip: r.range(0.02, 1.5),
                segments: 2 + r.below(23),
                upward: r.range(-3.0, 3.0),
                curve: r.range(-6.0, 6.0),
                twist: r.range(-3.0, 3.0),
                wander: r.range(0.0, 2.0),
                // The skins there were when random recipes came: a skin added later
                // would change what every random recipe draws.
                bark: BarkStyle::ALL[r.below(RANDOM_SKINS) as usize],
                color: color(r),
                ..AxisRule::default()
            };
            if r.chance(0.3) {
                rule.flesh = Flesh {
                    base: r.range(0.0, 2.0),
                    belly: r.range(0.0, 2.0),
                    belly_at: r.range(0.05, 0.9),
                    club: r.range(0.0, 3.0),
                    density: r.range(50.0, 1200.0),
                };
            }
            if r.chance(0.2) {
                rule.strands = Strands {
                    count: r.below(10),
                    twist: r.range(0.0, 2.0),
                    roots: r.range(0.0, 1.5),
                };
            }
            if r.chance(0.25) {
                rule.thorns = Thorns {
                    density: r.range(0.0, 40.0),
                    length: r.range(0.01, 0.4),
                    width: r.range(0.003, 0.08),
                    levels: 0,
                    color: color(r),
                };
            }
            if r.chance(0.2) {
                rule.fringe = Fringe {
                    density: r.range(0.0, 400.0),
                    length: r.range(0.01, 0.6),
                    width: r.range(0.002, 0.06),
                    levels: 0,
                    base: color(r),
                    tip: color(r),
                };
            }
            if r.chance(0.15) {
                rule.beard = Beard {
                    density: r.range(0.0, 6.0),
                    length: r.range(0.1, 4.0),
                    thickness: r.range(0.001, 0.03),
                    beads: r.below(13),
                    fuzz: r.below(13),
                    ..Beard::default()
                };
            }
            for _ in 0..r.below(4) {
                let grows = match r.below(3) {
                    0 => Grows::Axis(r.below(count as u32) as usize),
                    1 => Grows::Organ(TipOrgan {
                        kind: OrganKind::ALL[1 + r.below(OrganKind::ALL.len() as u32 - 1) as usize],
                        size: r.range(0.03, 1.5),
                        width: r.range(0.1, 2.0),
                        ribs: r.below(15),
                        rib_depth: r.range(0.0, 0.6),
                        bend: r.range(0.0, 1.0),
                        hang: if r.chance(0.3) {
                            r.range(0.0, 1.5)
                        } else {
                            0.0
                        },
                        turns: r.range(0.5, 4.0),
                        petals: 3 + r.below(14),
                        petal_layers: 1 + r.below(5),
                        cup: r.f32(),
                        color: color(r),
                        blush: color(r),
                        centre: color(r),
                        share: 1.0,
                    }),
                    _ => Grows::Leaf(LeafRule {
                        shape: LeafShape::BROAD[r.below(LeafShape::BROAD.len() as u32) as usize],
                        spray: 1 + r.below(3),
                        size: r.range(0.02, 1.5),
                        color: color(r),
                        accent: color(r),
                        droop: r.range(-1.0, 1.5),
                    }),
                };
                rule.grows.push(Attach {
                    grows,
                    place: Place::ALL[r.below(4) as usize],
                    count: r.below(33),
                    per_ring: 1 + r.below(12),
                    from: r.f32(),
                    to: r.f32(),
                    angle: r.range(0.0, 180.0),
                    scale: r.range(0.1, 1.5),
                    shrink: r.f32(),
                    share: r.f32(),
                });
            }
            rules.push(rule);
        }
        Self {
            stems: 1 + r.below(16),
            patch: r.range(0.0, 1.5),
            spread: r.range(0.0, 60.0),
            wood: Wood {
                density: r.range(100.0, 1200.0),
                flexibility: r.range(0.2, 6.0),
                strength: r.range(5.0, 120.0),
                ..green_wood()
            },
            rules,
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------------------

fn lit(color: Rgb, strength: f32) -> Glow {
    Glow {
        pattern: GlowPattern::Whole,
        color,
        strength,
        ..Glow::default()
    }
}

fn organ(kind: OrganKind, size: f32, width: f32, color: Rgb, blush: Rgb) -> TipOrgan {
    TipOrgan {
        kind,
        size,
        width,
        color,
        blush,
        ..TipOrgan::default()
    }
}

fn at_tip(grows: Grows) -> Attach {
    Attach {
        grows,
        place: Place::Tip,
        count: 1,
        angle: 0.0,
        ..Attach::default()
    }
}

fn along(grows: Grows, count: u32, from: f32, to: f32, angle: f32) -> Attach {
    Attach {
        grows,
        place: Place::Along,
        count,
        from,
        to,
        angle,
        ..Attach::default()
    }
}

impl RecipeParams {
    pub(crate) fn preset(i: usize) -> Self {
        match i {
            // Orb stalks: thin curving stalks, each ending in a lit ball, with a few
            // narrow leaves low down.
            1 => Self {
                stems: 9,
                patch: 0.22,
                spread: 28.0,
                rules: vec![AxisRule {
                    length: 1.1,
                    vary: 0.35,
                    radius: 0.012,
                    tip: 0.55,
                    segments: 10,
                    curve: 0.5,
                    wander: 0.25,
                    color: [0.2, 0.3, 0.32],
                    grows: vec![
                        at_tip(Grows::Organ(organ(
                            OrganKind::Orb,
                            0.11,
                            1.0,
                            [0.55, 0.95, 1.0],
                            [0.25, 0.6, 0.8],
                        ))),
                        along(
                            Grows::Leaf(LeafRule {
                                shape: LeafShape::Lanceolate,
                                size: 0.2,
                                color: [0.12, 0.25, 0.3],
                                accent: [0.2, 0.45, 0.5],
                                droop: 0.4,
                                ..LeafRule::default()
                            }),
                            3,
                            0.08,
                            0.4,
                            55.0,
                        ),
                    ],
                    ..AxisRule::default()
                }],
                glow: PlantGlow {
                    fruits: lit([0.5, 0.95, 1.0], 3.5),
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Pod plant: an upright stem with stalks that hang heavy pods.
            2 => Self {
                rules: vec![
                    AxisRule {
                        length: 1.3,
                        radius: 0.035,
                        tip: 0.35,
                        segments: 10,
                        wander: 0.15,
                        color: [0.3, 0.38, 0.18],
                        bark: BarkStyle::Striped,
                        grows: vec![
                            Attach {
                                shrink: 0.4,
                                ..along(Grows::Axis(1), 7, 0.35, 0.95, 62.0)
                            },
                            along(
                                Grows::Leaf(LeafRule {
                                    shape: LeafShape::Ovate,
                                    size: 0.35,
                                    color: [0.16, 0.36, 0.1],
                                    accent: [0.4, 0.5, 0.12],
                                    droop: 0.5,
                                    ..LeafRule::default()
                                }),
                                6,
                                0.05,
                                0.35,
                                70.0,
                            ),
                        ],
                        ..AxisRule::default()
                    },
                    AxisRule {
                        length: 0.45,
                        radius: 0.012,
                        tip: 0.5,
                        segments: 6,
                        upward: -0.8,
                        wander: 0.2,
                        color: [0.3, 0.38, 0.18],
                        grows: vec![at_tip(Grows::Organ(TipOrgan {
                            hang: 0.06,
                            ribs: 5,
                            rib_depth: 0.2,
                            ..organ(
                                OrganKind::Pod,
                                0.22,
                                0.45,
                                [0.65, 0.2, 0.45],
                                [0.4, 0.55, 0.2],
                            )
                        }))],
                        ..AxisRule::default()
                    },
                ],
                ..Self::default()
            },
            // Tendril berry: wandering stems with curling tendrils and hanging berries.
            3 => Self {
                stems: 4,
                patch: 0.1,
                spread: 18.0,
                rules: vec![
                    AxisRule {
                        length: 1.4,
                        vary: 0.25,
                        radius: 0.014,
                        tip: 0.4,
                        segments: 12,
                        wander: 0.45,
                        color: [0.28, 0.32, 0.16],
                        grows: vec![
                            along(Grows::Axis(1), 6, 0.3, 1.0, 70.0),
                            along(Grows::Axis(2), 5, 0.4, 0.95, 55.0),
                            along(
                                Grows::Leaf(LeafRule {
                                    shape: LeafShape::Round,
                                    size: 0.12,
                                    color: [0.2, 0.42, 0.14],
                                    accent: [0.4, 0.55, 0.15],
                                    ..LeafRule::default()
                                }),
                                10,
                                0.1,
                                1.0,
                                65.0,
                            ),
                        ],
                        ..AxisRule::default()
                    },
                    AxisRule {
                        length: 0.25,
                        radius: 0.003,
                        tip: 0.6,
                        segments: 4,
                        curve: 1.0,
                        wander: 0.3,
                        color: [0.4, 0.5, 0.2],
                        grows: vec![at_tip(Grows::Organ(TipOrgan {
                            turns: 2.5,
                            ..organ(OrganKind::Curl, 0.06, 0.5, [0.4, 0.5, 0.2], [0.4, 0.5, 0.2])
                        }))],
                        ..AxisRule::default()
                    },
                    AxisRule {
                        length: 0.12,
                        radius: 0.004,
                        tip: 0.6,
                        segments: 3,
                        upward: -2.0,
                        color: [0.35, 0.3, 0.15],
                        grows: vec![Attach {
                            count: 4,
                            angle: 40.0,
                            ..at_tip(Grows::Organ(TipOrgan {
                                hang: 0.04,
                                ..organ(
                                    OrganKind::Orb,
                                    0.045,
                                    1.0,
                                    [0.75, 0.05, 0.25],
                                    [0.45, 0.05, 0.2],
                                )
                            }))
                        }],
                        ..AxisRule::default()
                    },
                ],
                look: PlantLook::default(),
                seasons: Seasons::default(),
                ..Self::default()
            },
            // Giant rose trunk: a thick thorny trunk with a few limbs, each ending in a
            // huge rose.
            4 => Self {
                wood: Wood {
                    density: 850.0,
                    flexibility: 0.9,
                    strength: 50.0,
                    bark_base: 0.02,
                    bark_top: 0.002,
                    bark_falloff: 1.5,
                    reaction: 2.0,
                    sink: 0.0,
                    ..Wood::default()
                },
                rules: vec![
                    AxisRule {
                        length: 2.6,
                        vary: 0.05,
                        radius: 0.16,
                        tip: 0.35,
                        segments: 10,
                        wander: 0.35,
                        bark: BarkStyle::Furrowed,
                        color: [0.3, 0.24, 0.17],
                        flesh: Flesh {
                            base: 0.8,
                            belly: 0.25,
                            belly_at: 0.35,
                            ..Flesh::default()
                        },
                        thorns: Thorns {
                            density: 14.0,
                            length: 0.12,
                            width: 0.05,
                            ..Thorns::default()
                        },
                        grows: vec![
                            Attach {
                                shrink: 0.3,
                                ..along(Grows::Axis(1), 4, 0.55, 0.95, 50.0)
                            },
                            at_tip(Grows::Organ(TipOrgan {
                                petals: 9,
                                petal_layers: 5,
                                cup: 0.6,
                                centre: [0.6, 0.1, 0.12],
                                ..organ(
                                    OrganKind::Blossom,
                                    0.75,
                                    0.7,
                                    [0.78, 0.06, 0.16],
                                    [0.45, 0.02, 0.08],
                                )
                            })),
                        ],
                        ..AxisRule::default()
                    },
                    AxisRule {
                        length: 1.1,
                        radius: 0.05,
                        tip: 0.4,
                        segments: 8,
                        upward: 0.5,
                        wander: 0.3,
                        bark: BarkStyle::Smooth,
                        color: [0.25, 0.3, 0.15],
                        thorns: Thorns {
                            density: 10.0,
                            length: 0.06,
                            width: 0.025,
                            ..Thorns::default()
                        },
                        grows: vec![
                            at_tip(Grows::Organ(TipOrgan {
                                petals: 8,
                                petal_layers: 4,
                                cup: 0.55,
                                centre: [0.6, 0.1, 0.12],
                                ..organ(
                                    OrganKind::Blossom,
                                    0.45,
                                    0.7,
                                    [0.78, 0.06, 0.16],
                                    [0.45, 0.02, 0.08],
                                )
                            })),
                            along(
                                Grows::Leaf(LeafRule {
                                    shape: LeafShape::Ovate,
                                    spray: 3,
                                    size: 0.3,
                                    color: [0.13, 0.3, 0.1],
                                    accent: [0.3, 0.4, 0.1],
                                    droop: 0.3,
                                }),
                                6,
                                0.2,
                                0.9,
                                60.0,
                            ),
                        ],
                        ..AxisRule::default()
                    },
                ],
                ..Self::default()
            },
            // Flame bush: many thin stems twisting up, with upright leaves that glow
            // like embers.
            5 => Self {
                stems: 14,
                patch: 0.15,
                spread: 35.0,
                rules: vec![AxisRule {
                    length: 0.95,
                    vary: 0.3,
                    radius: 0.01,
                    tip: 0.4,
                    segments: 10,
                    curve: 0.8,
                    twist: 0.6,
                    wander: 0.3,
                    color: [0.25, 0.1, 0.06],
                    grows: vec![
                        along(
                            Grows::Leaf(LeafRule {
                                shape: LeafShape::Lanceolate,
                                size: 0.22,
                                color: [0.95, 0.35, 0.05],
                                accent: [1.0, 0.8, 0.2],
                                droop: -0.6,
                                ..LeafRule::default()
                            }),
                            10,
                            0.15,
                            1.0,
                            30.0,
                        ),
                        at_tip(Grows::Leaf(LeafRule {
                            shape: LeafShape::Lanceolate,
                            size: 0.3,
                            color: [1.0, 0.55, 0.1],
                            accent: [1.0, 0.9, 0.4],
                            droop: -0.3,
                            ..LeafRule::default()
                        })),
                    ],
                    ..AxisRule::default()
                }],
                glow: PlantGlow {
                    leaves: Glow {
                        place: GlowPlace::Tips,
                        ..lit([1.0, 0.5, 0.1], 2.5)
                    },
                    pulse: Pulse {
                        rate: 0.6,
                        depth: 0.35,
                        ..Pulse::default()
                    },
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Feather plume: arching stems feathered with long soft hairs.
            6 => Self {
                stems: 7,
                patch: 0.08,
                spread: 22.0,
                rules: vec![AxisRule {
                    length: 1.5,
                    vary: 0.2,
                    radius: 0.008,
                    tip: 0.3,
                    segments: 12,
                    curve: -0.7,
                    upward: 0.4,
                    wander: 0.15,
                    color: [0.75, 0.7, 0.6],
                    fringe: Fringe {
                        density: 320.0,
                        length: 0.2,
                        width: 0.02,
                        levels: 0,
                        base: [0.85, 0.8, 0.7],
                        tip: [1.0, 0.97, 0.92],
                    },
                    ..AxisRule::default()
                }],
                ..Self::default()
            },
            // Tipped stalks: a tuft of straight stalks with swollen, lit ends.
            7 => Self {
                stems: 16,
                patch: 0.3,
                spread: 18.0,
                rules: vec![AxisRule {
                    length: 0.75,
                    vary: 0.4,
                    radius: 0.012,
                    tip: 0.6,
                    segments: 6,
                    wander: 0.1,
                    color: [0.2, 0.15, 0.25],
                    grows: vec![at_tip(Grows::Organ(TipOrgan {
                        ribs: 6,
                        rib_depth: 0.15,
                        ..organ(
                            OrganKind::Club,
                            0.09,
                            0.7,
                            [0.95, 0.3, 0.8],
                            [0.3, 0.15, 0.35],
                        )
                    }))],
                    ..AxisRule::default()
                }],
                glow: PlantGlow {
                    fruits: lit([1.0, 0.35, 0.85], 3.0),
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Glowcap mushrooms: a cluster of pale stalks under lit caps.
            _ => Self {
                stems: 6,
                patch: 0.14,
                spread: 22.0,
                rules: vec![AxisRule {
                    length: 0.32,
                    vary: 0.4,
                    radius: 0.022,
                    tip: 0.75,
                    segments: 6,
                    curve: 0.3,
                    wander: 0.2,
                    color: [0.85, 0.82, 0.74],
                    flesh: Flesh {
                        base: 0.6,
                        ..Flesh::default()
                    },
                    grows: vec![at_tip(Grows::Organ(TipOrgan {
                        ribs: 0,
                        ..organ(
                            OrganKind::Cap,
                            0.09,
                            2.2,
                            [0.2, 0.85, 0.75],
                            [0.85, 0.95, 0.9],
                        )
                    }))],
                    ..AxisRule::default()
                }],
                glow: PlantGlow {
                    fruits: lit([0.3, 1.0, 0.85], 3.0),
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
        }
    }
}
