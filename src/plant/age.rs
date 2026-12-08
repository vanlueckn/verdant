//! Age: one plant from a sapling to an old tree.
//!
//! A plant's parameters describe it at one age, `mature`. Its [`Growth`] holds, for
//! every parameter that changes with age, its value for a sapling and for an old plant;
//! [`PlantParams::aged`] moves each one along that range to the plant's `age` before it
//! is grown. The grower does the rest: a sapling's slender trunk bends further under
//! its load and in the wind, its few branches shade one another less, and an old tree
//! sheds the branches its own crown shades. So a young tree comes out with a shape of
//! its own, not as a scaled-down old one.
//!
//! The ranges are data, stored with each preset and written into parameter files, so
//! every species can grow its own way and a file can be edited to change it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ConiferHabit, ConiferParams, PalmParams, PlantKind, PlantParams, WoodyParams};

/// How a plant changes with age.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Growth {
    /// How old the plant is: 0 a sapling, 1 a very old plant. At `mature` it is the plant
    /// its other parameters describe.
    pub age: f32,
    /// The age the plant's other parameters describe, between 0 and 1.
    pub mature: f32,
    /// The parameters that change with age, each with its value for a sapling and for
    /// an old plant. Between those and the plant's own value at `mature` it changes
    /// evenly with age.
    pub ranges: Vec<AgeRange>,
}

impl Default for Growth {
    fn default() -> Self {
        Self {
            age: MATURE,
            mature: MATURE,
            ranges: Vec::new(),
        }
    }
}

/// One parameter that changes with age.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgeRange {
    /// Where the number is in the plant's parameters, as `describe` writes it after
    /// the kind: `height`, `wood.bark_base`, `leaf_color[1]`. A whole number (a
    /// count) is rounded; a tree's or bush's `levels` keeps its fraction as `shoots`.
    pub path: String,
    /// Its value for a sapling (age 0).
    pub sapling: f32,
    /// Its value for an old plant (age 1).
    pub old: f32,
    /// How it moves from the sapling's value to the plant's own: 1 evenly with age,
    /// more stays near the sapling's value longer (a trunk thickens mostly after it
    /// has grown tall).
    pub curve: f32,
    /// How it moves from the plant's own value to the old one: 1 evenly with age;
    /// more (as a power) stays near its own value longer and changes most at the very
    /// end (dead limbs come with great age); less goes on at about the pace it had and
    /// slows down until it hardly changes (a tree grows taller ever more slowly).
    pub late: f32,
}

impl Default for AgeRange {
    fn default() -> Self {
        Self {
            path: String::new(),
            sapling: 0.0,
            old: 0.0,
            curve: 1.0,
            late: 1.0,
        }
    }
}

/// The age the presets describe: a tree is mature at about seven tenths of its life,
/// and grows on, ever more slowly, until it dies.
pub const MATURE: f32 = 0.7;

/// How a tree's height and crown grow on past maturity: at first at about the pace
/// they grew up at, then more and more slowly (see [`AgeRange::late`]).
const SLOWING: f32 = 0.5;
/// The crown's shape slows down more evenly than the height: its new order of
/// branches lengthens through the tree's old age.
const CROWN_SLOWING: f32 = 0.7;

/// The share of their full length that a new order of branches has when it comes
/// out: the shortest shoot the grower draws.
const FIRST_SHOOT: f32 = 0.1;

/// How much earlier or later than `mature` one seed's plant matures, at most.
const MATURITY_SPREAD: f32 = 0.04;
/// How far from `mature` the age must be before that spread has its full effect. At
/// `mature` itself the plant is the one its parameters describe, whatever the seed.
const SPREAD_FADE: f32 = 0.1;
/// Seeds the spread, so that it draws nothing from the plant's own generators.
const MATURITY_SEED: u64 = 0x4d41_5455_5245;

/// The curve of what a plant bears: a young one bears nothing for years, then
/// starts slowly.
const JUVENILE: f32 = 3.0;

/// Names for stretches of the age slider, for the panel.
pub fn stage(age: f32) -> &'static str {
    match age {
        a if a < 0.1 => "sapling",
        a if a < 0.45 => "young",
        a if a < 0.8 => "mature",
        a if a < 0.92 => "old",
        _ => "very old",
    }
}

impl Growth {
    /// Whether the plant is the one its parameters describe: no range, or at the age
    /// they describe.
    pub fn is_as_described(&self) -> bool {
        self.ranges.is_empty() || self.age == self.mature
    }

    /// The age at which the plant grown from `seed` is the plant its parameters
    /// describe: `mature`, a little earlier or later for each seed. The difference
    /// grows in over the first `SPREAD_FADE` away from `mature`, so the slider runs
    /// on without a step and the plant at `mature` is the one described.
    pub fn mature_for(&self, seed: u32) -> f32 {
        let away = ((self.age - self.mature).abs() / SPREAD_FADE).min(1.0);
        let spread = crate::rng::Rng::new(u64::from(seed) ^ MATURITY_SEED).signed();
        (self.mature + spread * MATURITY_SPREAD * away).clamp(0.05, 0.95)
    }

    /// The value of a parameter whose own value (at `mature`) is `own`, at this age.
    pub fn value(&self, range: &AgeRange, own: f32) -> f32 {
        self.value_for(range, own, self.mature)
    }

    /// [`Growth::value`] for a plant that is the one described at `mature`.
    fn value_for(&self, range: &AgeRange, own: f32, mature: f32) -> f32 {
        let age = self.age.clamp(0.0, 1.0);
        let mature = mature.clamp(0.01, 0.99);
        if age <= mature {
            lerp(
                range.sapling,
                own,
                (age / mature).powf(range.curve.max(0.1)),
            )
        } else {
            let t = ((age - mature) / (1.0 - mature)).clamp(0.0, 1.0);
            let late = range.late.max(0.1);
            let t = if late >= 1.0 {
                t.powf(late)
            } else {
                // Slowing down: as fast as `1 / late` times the even pace at first,
                // not at all at the end.
                1.0 - (1.0 - t).powf(1.0 / late)
            };
            lerp(own, range.old, t)
        }
    }

    /// An error naming the first range that does not point at a number of `params`
    /// (the kind's own object, as a parameter file holds it).
    pub fn check(&self, params: &Value) -> Result<(), String> {
        for range in &self.ranges {
            let name = &range.path;
            if name.starts_with("growth") {
                return Err(format!("growth range '{name}': age cannot change growth"));
            }
            match path(params, name) {
                Some(Value::Number(_)) => {}
                Some(_) => return Err(format!("growth range '{name}' is not a number")),
                None => {
                    return Err(format!(
                        "growth range '{name}': the plant has no such parameter"
                    ));
                }
            }
            if !range.sapling.is_finite()
                || !range.old.is_finite()
                || !range.curve.is_finite()
                || !range.late.is_finite()
            {
                return Err(format!("growth range '{name}' is not a finite number"));
            }
        }
        Ok(())
    }

    /// Moves every number of `params` that has a range to its value at this age, for
    /// the plant grown from `seed`.
    fn apply(&self, params: &mut Value, seed: u32) {
        let mature = self.mature_for(seed);
        let mut levels = None;
        for range in &self.ranges {
            let Some(here) = path_mut(params, &range.path) else {
                continue;
            };
            let Some(own) = here.as_f64() else {
                continue;
            };
            let value = self.value_for(range, own as f32, mature);
            if range.path == "levels" && params.get("shoots").is_some() {
                levels = Some(value);
                continue;
            }
            let here = path_mut(params, &range.path).expect("found above");
            *here = if here.is_u64() {
                Value::from(value.round().max(0.0) as u64)
            } else if here.is_i64() {
                Value::from(value.round() as i64)
            } else {
                Value::from(value)
            };
        }
        // A tree between two orders of branches: the last order is there, its shoots
        // still short. An order comes out once its shoots are as long as the shortest
        // the grower draws, not as a crowd of stubs the moment it begins.
        if let Some(levels) = levels {
            let whole = (levels.max(1.0) - FIRST_SHOOT).ceil().max(1.0);
            let grown = (levels.max(1.0) - (whole - 1.0)).clamp(0.0, 1.0);
            params["levels"] = Value::from(whole as u64);
            let shoots = params["shoots"].as_f64().unwrap_or(1.0) as f32;
            params["shoots"] = Value::from(shoots * grown);
        }
        params["growth"]["mature"] = Value::from(self.age);
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// The value at a path as `describe` writes it, `wood.density` or `rules[0].length`.
pub fn path<'a>(file: &'a Value, path: &str) -> Option<&'a Value> {
    let mut here = file;
    for step in path.split('.') {
        let mut parts = step.split('[');
        here = here.get(parts.next()?)?;
        for index in parts {
            here = here.get(index.strip_suffix(']')?.parse::<usize>().ok()?)?;
        }
    }
    Some(here)
}

/// [`path`], to change the value.
pub fn path_mut<'a>(file: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    let mut here = file;
    for step in path.split('.') {
        let mut parts = step.split('[');
        here = here.get_mut(parts.next()?)?;
        for index in parts {
            here = here.get_mut(index.strip_suffix(']')?.parse::<usize>().ok()?)?;
        }
    }
    Some(here)
}

impl PlantParams {
    /// How the plant changes with age; trees, bushes, conifers and palms only.
    pub fn growth(&self) -> Option<&Growth> {
        match self {
            PlantParams::Bush(p) | PlantParams::Tree(p) => Some(&p.growth),
            PlantParams::Conifer(p) => Some(&p.growth),
            PlantParams::Palm(p) => Some(&p.growth),
            _ => None,
        }
    }

    pub fn growth_mut(&mut self) -> Option<&mut Growth> {
        match self {
            PlantParams::Bush(p) | PlantParams::Tree(p) => Some(&mut p.growth),
            PlantParams::Conifer(p) => Some(&mut p.growth),
            PlantParams::Palm(p) => Some(&mut p.growth),
            _ => None,
        }
    }

    /// The plant grown from `seed` at the age its [`Growth`] gives, which is then the
    /// age its parameters describe (so aging it again changes nothing). A plant at the
    /// age its parameters describe is returned as it is.
    pub fn aged(&self, seed: u32) -> std::borrow::Cow<'_, PlantParams> {
        let growth = match self.growth() {
            Some(growth) if !growth.is_as_described() => growth,
            _ => return std::borrow::Cow::Borrowed(self),
        };
        let mut file = serde_json::to_value(self).expect("parameters are plain data");
        let Some(own) = file.as_object_mut().and_then(|o| o.values_mut().next()) else {
            return std::borrow::Cow::Borrowed(self);
        };
        growth.apply(own, seed);
        match serde_json::from_value(file) {
            Ok(aged) => std::borrow::Cow::Owned(aged),
            // A range that gives a value its field cannot hold (a negative count): the
            // plant as described.
            Err(_) => std::borrow::Cow::Borrowed(self),
        }
    }

    /// An error naming the first growth range that points at nothing.
    pub fn check_growth(&self) -> Result<(), String> {
        let Some(growth) = self.growth() else {
            return Ok(());
        };
        let file = serde_json::to_value(self).expect("parameters are plain data");
        match file.as_object().and_then(|o| o.values().next()) {
            Some(own) => growth.check(own),
            None => Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------------------
// The presets' ranges
// ---------------------------------------------------------------------------------------

/// Gives preset `index` of `kind` its ranges. Each kind has a way of growing up, worked
/// out from the preset's own values; some species then differ from it.
pub(super) fn give_presets_growth(kind: PlantKind, index: usize, params: &mut PlantParams) {
    let name = kind.presets()[index % kind.presets().len()];
    let ranges = match params {
        PlantParams::Tree(p) => tree(p, name),
        PlantParams::Bush(p) => bush(p, name),
        PlantParams::Conifer(p) => conifer(p, name),
        PlantParams::Palm(p) => palm(p, name),
        _ => return,
    };
    if let Some(growth) = params.growth_mut() {
        growth.ranges = ranges;
    }
}

fn range(path: &str, sapling: f32, old: f32) -> AgeRange {
    AgeRange {
        path: path.into(),
        sapling,
        old,
        curve: 1.0,
        late: 1.0,
    }
}

/// [`range`] that stays near the sapling's value for longer.
fn curved(path: &str, sapling: f32, old: f32, curve: f32) -> AgeRange {
    AgeRange {
        curve,
        ..range(path, sapling, old)
    }
}

/// [`range`] that keeps near the plant's own value for longer (`late` above 1) or
/// changes early and then little (below 1).
fn late(range: AgeRange, late: f32) -> AgeRange {
    AgeRange { late, ..range }
}

/// Puts `with` in place of the range of the same path, or adds it.
fn set(ranges: &mut Vec<AgeRange>, with: AgeRange) {
    match ranges.iter_mut().find(|r| r.path == with.path) {
        Some(r) => *r = with,
        None => ranges.push(with),
    }
}

/// The largest leaf card a sapling tree grows, in metres. The terminal card of a twig
/// hangs from the twig's pointed end by the middle of its foot, and the wind moves that
/// middle off the point by about the square of the card's width: the horse chestnut's
/// 0.24 m sapling card left its twig at age 0, wind 2.5. The older presets' sapling
/// cards are at most 0.156 m (the Lantern tree), so this changes none of them.
const SAPLING_CARD: f32 = 0.16;

/// The organs a tree or bush carries, scaled to a young plant: what a sapling grows
/// is `young` of their size, a twig end no longer than a fifth of the sapling (a lantern a third of a metre long on a sapling half a
/// metre tall read as a lamp with a twig on it). Twig ends that are the twig itself
/// (clubs, curls) are there from the first year; what is borne (orbs, bulbs, pods,
/// caps, bells, blossoms) and strings of beads come with age, as fruits do. An organ
/// that is off gets no ranges.
fn organs(p: &WoodyParams, young: f32, sapling_height: f32) -> Vec<AgeRange> {
    use super::organs::OrganKind;
    let o = &p.organs;
    let mut ranges = Vec::new();
    if o.tip.kind != OrganKind::None {
        // Like a leaf, no longer than a fifth of the sapling.
        let size = (o.tip.size * young).min(sapling_height * 0.2);
        ranges.push(range("organs.tip.size", size, o.tip.size));
        ranges.push(range("organs.tip.hang", o.tip.hang * young, o.tip.hang));
        if !matches!(o.tip.kind, OrganKind::Club | OrganKind::Curl) {
            ranges.push(curved("organs.tip.share", 0.0, o.tip.share, JUVENILE));
        }
    }
    if o.beard.density > 0.0 {
        ranges.push(curved("organs.beard.density", 0.0, o.beard.density, 2.0));
        ranges.push(range(
            "organs.beard.length",
            o.beard.length * young,
            o.beard.length,
        ));
        ranges.push(range(
            "organs.beard.bead_size",
            o.beard.bead_size * 0.5,
            o.beard.bead_size,
        ));
    }
    if o.thorns.density > 0.0 {
        let small = young.max(0.4);
        ranges.push(range(
            "organs.thorns.length",
            o.thorns.length * small,
            o.thorns.length,
        ));
        ranges.push(range(
            "organs.thorns.width",
            o.thorns.width * small,
            o.thorns.width,
        ));
    }
    if o.fringe.density > 0.0 {
        // Bristles: on the Finger tree's sapling half-length ones stood out like a
        // bottle brush.
        ranges.push(range(
            "organs.fringe.length",
            o.fringe.length * young,
            o.fringe.length,
        ));
        ranges.push(range(
            "organs.fringe.width",
            o.fringe.width * young.max(0.5),
            o.fringe.width,
        ));
    }
    ranges
}

/// A tree. A sapling is a slender whip, about sixty times as tall as it is thick,
/// leafy almost to the ground, with one order of short side shoots steeply up and a
/// conical outline; it bears nothing. An old tree is taller and much thicker, has
/// shed its lower limbs and lost some to storms, spreads wider and more crookedly,
/// and is covered in thick bark. A very old one (age 1) has stopped growing taller
/// but not thicker: its trunk and limbs are massive for their length, some limbs
/// have died and stand grey and bare, and some leaves wither on the twig.
fn tree(p: &WoodyParams, name: &str) -> Vec<AgeRange> {
    let h = p.height;
    let mut ranges = vec![
        // A tree never stops growing, but past maturity ever more slowly: it goes on
        // at about the pace it grew up at, and adds little in its last years.
        late(range("height", h * 0.12, h * 1.15), SLOWING),
        // Elastic similarity: a trunk's radius goes as its height to the power 3/2,
        // which with height growing evenly with age is about a square. Past that it
        // keeps thickening, a ring a year, long after it has stopped growing up.
        curved("trunk_radius", h * 0.12 / 120.0, p.trunk_radius * 2.4, 2.0),
        // An old tree has one more order of branches and more side branches on
        // every limb: its crown is many more twigs, not the same twigs with bigger
        // leaves. The limbs off the trunk stay where they are.
        // The crown fills out as the height does: on at its pace, then slowly.
        late(range("levels", 1.35, p.levels as f32 + 1.0), CROWN_SLOWING),
        late(range("ramify", p.ramify, p.ramify * 1.35), CROWN_SLOWING),
        late(
            range(
                "branch_length",
                p.branch_length * 0.9,
                (p.branch_length * 1.15).min(0.9),
            ),
            CROWN_SLOWING,
        ),
        late(
            range(
                "branch_start",
                (p.branch_start * 0.3).max(0.05),
                (p.branch_start + 0.12).min(0.7),
            ),
            CROWN_SLOWING,
        ),
        late(
            range(
                "branch_angle",
                p.branch_angle * 0.75,
                (p.branch_angle * 1.12).min(85.0),
            ),
            CROWN_SLOWING,
        ),
        late(
            range("crown_taper", p.crown_taper.max(0.85), p.crown_taper * 0.5),
            CROWN_SLOWING,
        ),
        late(
            range(
                "upward",
                (p.upward + 0.25).min(1.0),
                (p.upward - 0.15).max(-1.0),
            ),
            CROWN_SLOWING,
        ),
        range("gnarl", p.gnarl * 0.4, (p.gnarl * 1.8).min(1.5)),
        range("shed", p.shed * 0.5, (p.shed * 1.6).min(0.5)),
        late(range("broken", 0.0, p.broken.max(0.1)), 1.5),
        // Death comes with great age: hardly any before it, and then fast.
        late(range("dead", 0.0, p.dead.max(0.25)), 2.5),
        late(range("withered", 0.0, p.withered.max(0.25)), 3.0),
        // A sapling's leaves are smaller, and never longer than a fifth of it: the
        // Glassleaf's metre-long leaves hid a sapling under a heap of three. Nor is a
        // card larger than `SAPLING_CARD`.
        range(
            "leaf_size",
            (p.leaf_size * 0.3).min(h * 0.12 * 0.2).min(SAPLING_CARD),
            p.leaf_size,
        ),
        range("leaf_density", p.leaf_density * 0.8, p.leaf_density * 1.1),
        range(
            "wood.bark_base",
            p.wood.bark_base * 0.12,
            p.wood.bark_base * 2.2,
        ),
        range(
            "wood.flexibility",
            p.wood.flexibility * 1.4,
            p.wood.flexibility * 0.9,
        ),
    ];
    if p.flowers {
        ranges.push(curved("flower_density", 0.0, p.flower_density, JUVENILE));
    }
    if p.fruits {
        ranges.push(curved(
            "fruit_density",
            0.0,
            p.fruit_density * 1.1,
            JUVENILE,
        ));
    }
    ranges.extend(organs(p, 0.3, h * 0.12));
    match name {
        // Birch: a pioneer that grows fast and dies young; an old one is no giant.
        "Birch" => set(
            &mut ranges,
            late(range("height", h * 0.15, h * 1.1), SLOWING),
        ),
        // Willows weep more as their limbs lengthen; a young one barely does.
        "Willow" | "Moon willow" => set(
            &mut ranges,
            range("upward", (p.upward + 0.4).min(0.3), p.upward - 0.1),
        ),
        // A Lombardy poplar is a column all its life: its limbs stay steep and start
        // low, its crown narrow.
        "Lombardy poplar" => {
            for r in [
                range("branch_start", p.branch_start, p.branch_start),
                range("branch_angle", p.branch_angle, p.branch_angle),
                range("crown_taper", p.crown_taper, p.crown_taper),
                range("upward", p.upward, p.upward),
            ] {
                set(&mut ranges, r);
            }
        }
        // An old apple is low and broad, its limbs crooked and propped.
        "Apple tree" => {
            set(
                &mut ranges,
                late(range("height", h * 0.15, h * 1.1), SLOWING),
            );
            set(
                &mut ranges,
                range("branch_angle", p.branch_angle * 0.7, 75.0),
            );
        }
        _ => {}
    }
    ranges
}

/// A bush. A young one is a few thin stems, close together; an old one has more of
/// them, thicker and spread wider, and bears more. A very old one has dead stems
/// among the live ones and withered leaves.
fn bush(p: &WoodyParams, _name: &str) -> Vec<AgeRange> {
    let mut ranges = vec![
        late(range("height", p.height * 0.25, p.height * 1.15), SLOWING),
        range("ramify", p.ramify, p.ramify * 1.25),
        curved(
            "trunk_radius",
            p.trunk_radius * 0.3,
            p.trunk_radius * 1.6,
            1.5,
        ),
        range(
            "stems",
            (p.stems as f32 * 0.4).max(1.0),
            p.stems as f32 * 1.35,
        ),
        range("stem_spread", p.stem_spread * 0.6, p.stem_spread * 1.2),
        range("levels", 1.35, p.levels as f32),
        range("gnarl", p.gnarl * 0.5, (p.gnarl * 1.3).min(1.5)),
        range("shed", p.shed * 0.5, (p.shed * 1.5).min(0.5)),
        late(range("dead", 0.0, p.dead.max(0.25)), 2.0),
        late(range("withered", 0.0, p.withered.max(0.2)), 2.5),
        range("leaf_size", p.leaf_size * 0.5, p.leaf_size),
        range(
            "wood.bark_base",
            p.wood.bark_base * 0.2,
            p.wood.bark_base * 1.4,
        ),
    ];
    if p.flowers {
        ranges.push(curved("flower_density", 0.0, p.flower_density, JUVENILE));
    }
    if p.fruits {
        ranges.push(curved(
            "fruit_density",
            0.0,
            p.fruit_density * 1.1,
            JUVENILE,
        ));
    }
    ranges.extend(organs(p, 0.5, p.height * 0.25));
    if p.clip.on() {
        // A hedge is planted as a row of young plants all at once, kept low and narrow
        // while it thickens, then cut a little further out every year.
        for path in ["stems", "stem_spread"] {
            ranges.retain(|r| r.path != path);
        }
        set(
            &mut ranges,
            late(range("height", p.height * 0.35, p.height * 1.1), SLOWING),
        );
        ranges.push(range("clip.width", p.clip.width * 0.5, p.clip.width * 1.2));
    }
    ranges
}

/// A conifer. A young one is a dense cone of level branches down to the ground with
/// few rings; an old one has lost its lower branches, its crown has gaps and the
/// trunk below it is studded with dead stubs, and it carries cones.
fn conifer(p: &ConiferParams, name: &str) -> Vec<AgeRange> {
    let h = p.height;
    let mut ranges = vec![
        late(range("height", h * 0.1, h * 1.2), SLOWING),
        curved("trunk_radius", h * 0.1 / 90.0, p.trunk_radius * 2.2, 2.0),
        range(
            "whorls",
            (p.whorls as f32 * 0.35).max(4.0),
            p.whorls as f32 * 1.15,
        ),
        range("crown_start", 0.02, (p.crown_start + 0.25).min(0.75)),
        range(
            "branch_length",
            p.branch_length * 1.1,
            p.branch_length * 0.9,
        ),
        range("droop", p.droop * 0.4, p.droop * 1.3),
        range("sprig_size", p.sprig_size * 0.35, p.sprig_size),
        range("gaps", 0.0, (p.gaps + 0.3).min(0.8)),
        range("stubs", 0.0, p.stubs as f32 + 7.0),
        // As a broad-leaved tree does, a very old conifer dies back from the top:
        // grey branches, and sprigs gone rusty brown. Hardly any before great age.
        late(range("dead", 0.0, p.dead.max(0.15)), 2.5),
        late(range("withered", 0.0, p.withered.max(0.2)), 3.0),
        range(
            "wood.bark_base",
            p.wood.bark_base * 0.12,
            p.wood.bark_base * 2.2,
        ),
        range(
            "wood.flexibility",
            p.wood.flexibility * 1.4,
            p.wood.flexibility * 0.9,
        ),
    ];
    if p.cones {
        ranges.push(curved("cone_density", 0.0, p.cone_density * 1.2, JUVENILE));
    }
    match name {
        // An old pine stands on a tall bare trunk under a broad, flat-topped crown:
        // the top third or so of the tree, a few long limbs that rise and then spread
        // level, the upper ones as long as the lower, the needles in clumps at their
        // ends. A young one is a low, dense cone of short limbs reaching up.
        // Only a pine built as one (`ConiferHabit::Pine`): the ringed Pine preset
        // spread into a wheel of long bare spokes.
        "Scots pine" | "Pine" if p.habit == ConiferHabit::Pine => {
            set(
                &mut ranges,
                range("crown_start", 0.02, (p.crown_start + 0.12).min(0.7)),
            );
            set(
                &mut ranges,
                late(
                    range(
                        "branch_length",
                        p.branch_length * 1.1,
                        p.branch_length * 1.7,
                    ),
                    CROWN_SLOWING,
                ),
            );
            set(
                &mut ranges,
                range(
                    "whorls",
                    (p.whorls as f32 * 0.35).max(4.0),
                    p.whorls as f32 * 0.9,
                ),
            );
            set(&mut ranges, range("droop", p.droop * 1.2, p.droop * 0.85));
            set(
                &mut ranges,
                range("crown_shape", p.crown_shape * 1.4, p.crown_shape * 0.3),
            );
            set(
                &mut ranges,
                range(
                    "sprig_density",
                    p.sprig_density * 0.8,
                    p.sprig_density * 1.3,
                ),
            );
            set(&mut ranges, range("gaps", 0.0, (p.gaps + 0.15).min(0.8)));
        }
        // A cypress or a juniper keeps its branches to the ground all its life.
        "Cypress" | "Common juniper" => set(&mut ranges, range("crown_start", 0.0, p.crown_start)),
        _ => {}
    }
    ranges
}

/// A palm. A young one is a rosette of short fronds on the ground: a palm grows its
/// full trunk width first and only then grows up. An old one is tall, its trunk
/// curves further, and it bears.
fn palm(p: &PalmParams, _name: &str) -> Vec<AgeRange> {
    let mut ranges = vec![
        // A rosette on the ground, its trunk not yet out of it.
        range("height", p.height * 0.06, p.height * 1.35),
        range("trunk_radius", p.trunk_radius * 0.8, p.trunk_radius),
        range("trunk_curve", p.trunk_curve * 0.3, p.trunk_curve * 1.3),
        range(
            "fronds",
            (p.fronds as f32 * 0.45).max(4.0),
            p.fronds as f32 * 0.9,
        ),
        range("frond_length", p.frond_length * 0.45, p.frond_length),
        range("frond_droop", p.frond_droop * 0.6, p.frond_droop * 1.1),
        curved("coconuts", 0.0, p.coconuts as f32, JUVENILE),
        range("dead_fronds", 0.0, p.dead_fronds as f32 * 1.3),
        // A failing old palm yellows: more of its fronds turn before they die.
        late(range("withered", 0.0, p.withered.max(0.25)), 3.0),
    ];
    if p.coconuts == 0 {
        ranges.retain(|r| r.path != "coconuts");
    }
    if p.dead_fronds == 0 {
        ranges.retain(|r| r.path != "dead_fronds");
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plant_at_its_own_age_is_left_as_it_is() {
        for kind in PlantKind::ALL {
            for i in 0..kind.presets().len() {
                let params = kind.preset(i);
                assert!(matches!(params.aged(1), std::borrow::Cow::Borrowed(_)));
                params.check_growth().unwrap();
            }
        }
    }

    #[test]
    fn values_run_from_sapling_through_the_plant_to_old() {
        let mut growth = Growth {
            mature: 0.5,
            ranges: vec![range("height", 1.0, 30.0)],
            ..Growth::default()
        };
        let r = growth.ranges[0].clone();
        for (age, want) in [
            (0.0, 1.0),
            (0.25, 5.5),
            (0.5, 10.0),
            (0.75, 20.0),
            (1.0, 30.0),
        ] {
            growth.age = age;
            assert!((growth.value(&r, 10.0) - want).abs() < 1e-5, "{age}");
        }
    }

    #[test]
    fn aging_twice_is_aging_once() {
        let mut params = PlantKind::Tree.preset(0);
        params.growth_mut().unwrap().age = 0.36;
        for seed in 1..20 {
            let once = params.aged(seed).into_owned();
            let twice = once.aged(seed).into_owned();
            assert_eq!(once, twice);
            let PlantParams::Tree(p) = &once else {
                panic!()
            };
            // 1.35 + (3 - 1.35) * 0.36 / 0.74 = 2.15, or 2.25 for a tree mature at
            // 0.66: the third order has only just come out.
            assert_eq!(p.levels, 3);
            assert!((0.1..0.3).contains(&p.shoots), "{}", p.shoots);
            assert!(p.height < 4.2, "{}", p.height);
        }
    }

    #[test]
    fn height_grows_on_past_maturity_ever_more_slowly() {
        let mut growth = PlantKind::Tree.preset(0).growth().unwrap().clone();
        let r = growth
            .ranges
            .iter()
            .find(|r| r.path == "height")
            .unwrap()
            .clone();
        let mut at = |age: f32| {
            growth.age = age;
            growth.value(&r, 6.5)
        };
        let before = (at(0.7) - at(0.6)) / 0.1;
        let steps: Vec<f32> = [0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1.0]
            .windows(2)
            .map(|w| (at(w[1]) - at(w[0])) / 0.05)
            .collect();
        assert!(steps.iter().all(|&s| s > 0.0), "{steps:?}");
        assert!(steps.windows(2).all(|w| w[1] < w[0]), "{steps:?}");
        // On at about the pace it grew up at, and a fraction of it at the end.
        assert!(
            steps[0] < before * 1.2 && steps[0] > before * 0.6,
            "{before} {steps:?}"
        );
        assert!(steps[5] < steps[0] * 0.25, "{steps:?}");
    }

    #[test]
    fn seeds_mature_at_ages_of_their_own_but_not_at_the_preset() {
        let mut growth = PlantKind::Tree.preset(0).growth().unwrap().clone();
        assert_eq!(growth.age, MATURE);
        let at = |growth: &Growth| (1..200).map(|s| growth.mature_for(s)).collect::<Vec<_>>();
        assert!(at(&growth).iter().all(|&m| m == MATURE));
        growth.age = 0.95;
        let spread = at(&growth);
        let (lo, hi) = spread
            .iter()
            .fold((1.0f32, 0.0f32), |(a, b), &m| (a.min(m), b.max(m)));
        assert!(
            lo < 0.67 && hi > 0.73 && lo >= 0.66 && hi <= 0.74,
            "{lo} {hi}"
        );
    }

    #[test]
    fn a_range_that_points_at_nothing_is_named() {
        let mut params = PlantKind::Tree.preset(0);
        params
            .growth_mut()
            .unwrap()
            .ranges
            .push(range("heigth", 1.0, 2.0));
        let error = params.check_growth().unwrap_err();
        assert!(error.contains("heigth"), "{error}");
        params.growth_mut().unwrap().ranges = vec![range("leaf_shape", 1.0, 2.0)];
        assert!(params.check_growth().unwrap_err().contains("not a number"));
    }
}
