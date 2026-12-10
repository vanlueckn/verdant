//! Plant descriptions and the generators that turn them into meshes.
//!
//! A [`PlantSpec`] (kind, parameters, seed) is all it takes to rebuild a plant, so it is
//! what presets store and what the exporter writes next to each asset.

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::{
    meshdata::{Anchor, LeafForm, MeshData, Thinning, TubePoint},
    rng::Rng,
    texture::{BarkStyle, GlowPattern, LeafShape, Paint, Rgb, TextureSpec},
};

pub mod age;
pub(crate) mod cards;
pub mod collision;
mod conifer;
mod flower;
mod frond;
mod grass;
mod hedge;
pub mod impostor;
mod light;
mod organs;
pub mod recipe;
mod remains;
pub mod season;
pub(crate) mod voxels;
mod woody;

pub use age::{AgeRange, Growth};
pub use cards::CardAtlas;
pub use collision::{Capsule, Collision, CollisionOptions, Sphere};
pub use hedge::{Clip, ClipShape};
pub use organs::{Beard, Flesh, Fringe, OrganKind, Organs, Strands, Thorns, TipOrgan};
pub use recipe::{Attach, AxisRule, Grows, LeafRule, Place, RecipeParams};
pub use season::{LeafHabit, Season, Seasons};
pub use voxels::{Brick, BrickLevel, Bricks, VoxelPalette};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlantKind {
    Grass,
    Flower,
    Bush,
    Tree,
    Conifer,
    Palm,
    Fern,
    /// A plant described by a recipe of axis rules; see [`RecipeParams`].
    Recipe,
}

impl PlantKind {
    pub const ALL: [PlantKind; 8] = [
        PlantKind::Grass,
        PlantKind::Flower,
        PlantKind::Bush,
        PlantKind::Tree,
        PlantKind::Conifer,
        PlantKind::Palm,
        PlantKind::Fern,
        PlantKind::Recipe,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlantKind::Grass => "Grass",
            PlantKind::Flower => "Flower",
            PlantKind::Bush => "Bush",
            PlantKind::Tree => "Tree",
            PlantKind::Conifer => "Conifer",
            PlantKind::Palm => "Palm",
            PlantKind::Fern => "Fern",
            PlantKind::Recipe => "Recipe",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            PlantKind::Grass => "grass",
            PlantKind::Flower => "flower",
            PlantKind::Bush => "bush",
            PlantKind::Tree => "tree",
            PlantKind::Conifer => "conifer",
            PlantKind::Palm => "palm",
            PlantKind::Fern => "fern",
            PlantKind::Recipe => "recipe",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.slug().eq_ignore_ascii_case(s))
    }

    /// Names of the built-in presets of this kind.
    pub fn presets(self) -> &'static [&'static str] {
        match self {
            PlantKind::Grass => &[
                "Meadow grass",
                "Tall dry grass",
                "Lawn tuft",
                "Reeds",
                "Wheat",
                "Wild oats",
                "Pampas grass",
                "Flowering meadow",
                "Clover lawn",
                "Bluebell grass",
                "Glow grass",
                "Aurora grass",
            ],
            PlantKind::Flower => &[
                "Daisy",
                "Tulip",
                "Poppy",
                "Sunflower",
                "Bluebell cluster",
                "Neon orchid",
                "Opal lily",
                "Stinging nettle",
            ],
            PlantKind::Bush => &[
                "Round shrub",
                "Berry bush",
                "Flowering bush",
                "Rose bush",
                "Bare thicket",
                "Lantern-berry bush",
                "Scarab bush",
                "Hazel",
                "Elder",
                "Hawthorn",
                "Blackthorn",
                "Dog rose",
                "Privet",
                "Red dogwood",
                "Box",
                "Holly",
                "Redcurrant",
                "Bramble",
                "Broom",
                "Bilberry",
                "Spindle",
                "Privet hedge",
                "Hornbeam hedge",
                "Alder buckthorn",
                "Guelder rose",
                "Sea buckthorn",
                "Periwinkle",
            ],
            PlantKind::Tree => &[
                "Oak",
                "Birch",
                "Apple tree",
                "Cherry blossom",
                "Maple (autumn)",
                "Willow",
                "Moon willow",
                "Glassleaf tree",
                "Lantern tree",
                "Finger tree",
                "Thorn-moss tree",
                "Beech",
                "Hornbeam",
                "Linden",
                "Alder",
                "Lombardy poplar",
                "Elm",
                "Ash",
                "Rowan",
                "Black locust",
                "Horse chestnut",
                "Aspen",
                "White willow",
                "Goat willow",
            ],
            PlantKind::Conifer => &[
                "Spruce",
                "Pine",
                "Cypress",
                "Crystal spruce",
                "Scots pine",
                "Norway spruce",
                "Silver fir",
                "European larch",
                "Douglas fir",
                "Common juniper",
            ],
            PlantKind::Palm => &["Coconut palm", "Date palm", "Young palm", "Sunset palm"],
            PlantKind::Fern => &["Forest fern", "Bracken", "Ember fern", "Flame fern"],
            PlantKind::Recipe => &[
                "Glowcap mushrooms",
                "Orb stalks",
                "Pod plant",
                "Tendril berry",
                "Giant rose trunk",
                "Flame bush",
                "Feather plume",
                "Tipped stalks",
            ],
        }
    }

    /// Whether far levels of this kind can draw its small branches as cards or voxels
    /// (see [`Lod::cards`]): trees, bushes and conifers.
    pub fn has_cards(self) -> bool {
        matches!(self, PlantKind::Bush | PlantKind::Tree | PlantKind::Conifer)
    }

    /// The parameters of preset `index` (wraps around).
    pub fn preset(self, index: usize) -> PlantParams {
        let i = index % self.presets().len();
        let mut params = match self {
            PlantKind::Grass => PlantParams::Grass(GrassParams::preset(i)),
            PlantKind::Flower => PlantParams::Flower(FlowerParams::preset(i)),
            PlantKind::Bush => PlantParams::Bush(WoodyParams::bush_preset(i)),
            PlantKind::Tree => PlantParams::Tree(WoodyParams::tree_preset(i)),
            PlantKind::Conifer => PlantParams::Conifer(ConiferParams::preset(i)),
            PlantKind::Palm => PlantParams::Palm(PalmParams::preset(i)),
            PlantKind::Fern => PlantParams::Fern(FernParams::preset(i)),
            PlantKind::Recipe => PlantParams::Recipe(RecipeParams::preset(i)),
        };
        age::give_presets_growth(self, i, &mut params);
        season::give_presets_seasons(self, i, &mut params);
        params
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlantParams {
    Grass(GrassParams),
    Flower(FlowerParams),
    Bush(WoodyParams),
    Tree(WoodyParams),
    Conifer(ConiferParams),
    Palm(PalmParams),
    Fern(FernParams),
    Recipe(RecipeParams),
}

impl PlantParams {
    pub fn kind(&self) -> PlantKind {
        match self {
            PlantParams::Grass(_) => PlantKind::Grass,
            PlantParams::Flower(_) => PlantKind::Flower,
            PlantParams::Bush(_) => PlantKind::Bush,
            PlantParams::Tree(_) => PlantKind::Tree,
            PlantParams::Conifer(_) => PlantKind::Conifer,
            PlantParams::Palm(_) => PlantKind::Palm,
            PlantParams::Fern(_) => PlantKind::Fern,
            PlantParams::Recipe(_) => PlantKind::Recipe,
        }
    }

    /// The light the plant gives off.
    pub fn glow(&self) -> &PlantGlow {
        match self {
            PlantParams::Grass(p) => &p.glow,
            PlantParams::Flower(p) => &p.glow,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &p.glow,
            PlantParams::Conifer(p) => &p.glow,
            PlantParams::Palm(p) => &p.glow,
            PlantParams::Fern(p) => &p.glow,
            PlantParams::Recipe(p) => &p.glow,
        }
    }

    pub fn glow_mut(&mut self) -> &mut PlantGlow {
        match self {
            PlantParams::Grass(p) => &mut p.glow,
            PlantParams::Flower(p) => &mut p.glow,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &mut p.glow,
            PlantParams::Conifer(p) => &mut p.glow,
            PlantParams::Palm(p) => &mut p.glow,
            PlantParams::Fern(p) => &mut p.glow,
            PlantParams::Recipe(p) => &mut p.glow,
        }
    }

    /// The wood the plant is built from; `None` for plants without any.
    pub fn wood(&self) -> Option<&Wood> {
        match self {
            PlantParams::Bush(p) | PlantParams::Tree(p) => Some(&p.wood),
            PlantParams::Conifer(p) => Some(&p.wood),
            PlantParams::Palm(p) => Some(&p.wood),
            PlantParams::Recipe(p) => Some(&p.wood),
            _ => None,
        }
    }

    /// What is left of the plant, see [`Wood::remains`]: standing for plants without
    /// wood.
    pub fn remains(&self) -> Remains {
        self.wood().map_or(Remains::Standing, |w| w.remains)
    }

    /// Colour gradients, iridescence, translucency and leaf shaping.
    pub fn look(&self) -> &PlantLook {
        match self {
            PlantParams::Grass(p) => &p.look,
            PlantParams::Flower(p) => &p.look,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &p.look,
            PlantParams::Conifer(p) => &p.look,
            PlantParams::Palm(p) => &p.look,
            PlantParams::Fern(p) => &p.look,
            PlantParams::Recipe(p) => &p.look,
        }
    }

    /// The season it is shown in; a season changes colours and takes parts off,
    /// never the shape of what stays.
    pub fn seasons(&self) -> &Seasons {
        match self {
            PlantParams::Grass(p) => &p.seasons,
            PlantParams::Flower(p) => &p.seasons,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &p.seasons,
            PlantParams::Conifer(p) => &p.seasons,
            PlantParams::Palm(p) => &p.seasons,
            PlantParams::Fern(p) => &p.seasons,
            PlantParams::Recipe(p) => &p.seasons,
        }
    }

    pub fn seasons_mut(&mut self) -> &mut Seasons {
        match self {
            PlantParams::Grass(p) => &mut p.seasons,
            PlantParams::Flower(p) => &mut p.seasons,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &mut p.seasons,
            PlantParams::Conifer(p) => &mut p.seasons,
            PlantParams::Palm(p) => &mut p.seasons,
            PlantParams::Fern(p) => &mut p.seasons,
            PlantParams::Recipe(p) => &mut p.seasons,
        }
    }

    pub fn look_mut(&mut self) -> &mut PlantLook {
        match self {
            PlantParams::Grass(p) => &mut p.look,
            PlantParams::Flower(p) => &mut p.look,
            PlantParams::Bush(p) | PlantParams::Tree(p) => &mut p.look,
            PlantParams::Conifer(p) => &mut p.look,
            PlantParams::Palm(p) => &mut p.look,
            PlantParams::Fern(p) => &mut p.look,
            PlantParams::Recipe(p) => &mut p.look,
        }
    }
}

fn one() -> f32 {
    1.0
}

/// A complete, reproducible description of one plant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlantSpec {
    #[serde(default)]
    pub seed: u32,
    /// Mesh detail: 1 is the default; lower values give a coarser plant of a somewhat
    /// different shape. For levels of detail of the same plant see [`Lod`].
    #[serde(default = "one")]
    pub detail: f32,
    pub params: PlantParams,
}

impl PlantSpec {
    /// The spec as the text of a parameter file (JSON).
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a plant spec is plain data")
    }

    /// Reads the text of a parameter file. Parameters the file leaves out keep their
    /// default values, so files written by older versions still load. A parameter the
    /// file names and the plant does not have is an error: left alone it would be
    /// dropped, and a misspelt name would give the default plant without a word.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        let spec: Self = serde_json::from_str(text)?;
        let given: serde_json::Value = serde_json::from_str(text)?;
        let known = serde_json::to_value(&spec).expect("a plant spec is plain data");
        let mut unknown = Vec::new();
        unknown_keys(&given, &known, "", &mut unknown);
        if unknown.is_empty() {
            spec.params
                .check_growth()
                .map_err(serde::de::Error::custom)?;
            Ok(spec)
        } else {
            Err(serde::de::Error::custom(format!(
                "unknown parameter{} {}",
                if unknown.len() > 1 { "s" } else { "" },
                unknown.join(", ")
            )))
        }
    }

    /// Writes the spec to a parameter file, creating the folder if needed.
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_json() + "\n")
    }

    /// Reads a parameter file written by [`PlantSpec::save`].
    pub fn load(path: &std::path::Path) -> std::io::Result<Self> {
        Self::from_json(&std::fs::read_to_string(path)?)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn preset(kind: PlantKind, preset: usize, seed: u32) -> Self {
        Self {
            seed,
            detail: 1.0,
            params: kind.preset(preset),
        }
    }

    pub fn kind(&self) -> PlantKind {
        self.params.kind()
    }
}

/// The keys of `given` that `known`, the same spec written out again, does not have,
/// each with its path and the nearest name that exists.
fn unknown_keys(
    given: &serde_json::Value,
    known: &serde_json::Value,
    path: &str,
    out: &mut Vec<String>,
) {
    use serde_json::Value;
    match (given, known) {
        (Value::Object(given), Value::Object(known)) => {
            for (key, value) in given {
                let here = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match known.get(key) {
                    Some(known) => unknown_keys(value, known, &here, out),
                    None => {
                        let near = known
                            .keys()
                            .map(|k| (edit_distance(key, k), k))
                            .filter(|(d, k)| *d <= (k.len().max(key.len()) / 3).max(1))
                            .min();
                        out.push(match near {
                            Some((_, near)) => format!("'{here}' (did you mean '{near}'?)"),
                            None => format!("'{here}'"),
                        });
                    }
                }
            }
        }
        (Value::Array(given), Value::Array(known)) => {
            for (i, (given, known)) in given.iter().zip(known).enumerate() {
                unknown_keys(given, known, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// How many letters must be added, dropped or changed to make one word of the other.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let swap = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = swap.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

// ---------------------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------------------

/// The shape of the seed heads of grass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeedHead {
    /// One dense, smooth spike (timothy, plantain).
    #[default]
    Spike,
    /// A nodding ear with long bristles (wheat, barley, foxtail).
    Bearded,
    /// An open spray of fine branches with a spikelet on each (meadow grasses).
    Panicle,
    /// A few large spikelets hanging from arching stalks (oats, brome).
    Oat,
    /// A thick, velvety cylinder with the stalk poking out above it (cattail).
    Cattail,
    /// A big, soft, feathery plume (pampas grass, common reed).
    Plume,
}

impl SeedHead {
    pub const ALL: [SeedHead; 6] = [
        SeedHead::Spike,
        SeedHead::Bearded,
        SeedHead::Panicle,
        SeedHead::Oat,
        SeedHead::Cattail,
        SeedHead::Plume,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SeedHead::Spike => "Spike",
            SeedHead::Bearded => "Bearded ear",
            SeedHead::Panicle => "Panicle",
            SeedHead::Oat => "Oat",
            SeedHead::Cattail => "Cattail",
            SeedHead::Plume => "Plume",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            SeedHead::Spike => "spike",
            SeedHead::Bearded => "bearded",
            SeedHead::Panicle => "panicle",
            SeedHead::Oat => "oat",
            SeedHead::Cattail => "cattail",
            SeedHead::Plume => "plume",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.slug().eq_ignore_ascii_case(s))
    }
}

/// The kind of flower that grows among the blades of grass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrassFlower {
    /// A flat ring of narrow petals around a round centre.
    #[default]
    Daisy,
    /// Five broad petals in a shallow cup.
    Buttercup,
    /// A hanging bell on a stalk that nods over.
    Bell,
    /// A round head of many small petals (clover, thrift).
    Clover,
}

impl GrassFlower {
    pub const ALL: [GrassFlower; 4] = [
        GrassFlower::Daisy,
        GrassFlower::Buttercup,
        GrassFlower::Bell,
        GrassFlower::Clover,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GrassFlower::Daisy => "Daisy",
            GrassFlower::Buttercup => "Buttercup",
            GrassFlower::Bell => "Bell",
            GrassFlower::Clover => "Clover",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            GrassFlower::Daisy => "daisy",
            GrassFlower::Buttercup => "buttercup",
            GrassFlower::Bell => "bell",
            GrassFlower::Clover => "clover",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.slug().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrassParams {
    pub blades: u32,
    /// Metres.
    pub height: f32,
    pub height_variation: f32,
    /// Blade width at the base, metres.
    pub width: f32,
    /// How much blades curl over, radians over their length.
    pub curl: f32,
    /// Radius of the tuft, metres.
    pub spread: f32,
    /// How far the outer blades lean outwards, radians.
    pub lean: f32,
    pub base_color: Rgb,
    pub tip_color: Rgb,
    /// Fraction of dry blades.
    pub dry: f32,
    pub dry_color: Rgb,
    /// Fraction of blades that carry a seed head.
    pub seed_heads: f32,
    pub seed_head: SeedHead,
    /// Size of the seed heads next to what is usual for their type.
    pub seed_size: f32,
    pub seed_color: Rgb,
    /// Fraction of blades that are a flower on a stalk instead.
    pub flowers: f32,
    pub flower: GrassFlower,
    /// Width of an open flower, metres.
    pub flower_size: f32,
    pub flower_color: Rgb,
    pub flower_centre: Rgb,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
}

impl Default for GrassParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            blades: 60,
            height: 0.45,
            height_variation: 0.45,
            width: 0.022,
            curl: 0.9,
            spread: 0.16,
            lean: 0.55,
            base_color: [0.10, 0.26, 0.05],
            tip_color: [0.42, 0.62, 0.16],
            dry: 0.1,
            dry_color: [0.72, 0.62, 0.32],
            seed_heads: 0.0,
            seed_head: SeedHead::Spike,
            seed_size: 1.0,
            seed_color: [0.78, 0.66, 0.38],
            flowers: 0.0,
            flower: GrassFlower::Daisy,
            flower_size: 0.035,
            flower_color: [0.96, 0.95, 0.9],
            flower_centre: [0.95, 0.74, 0.1],
        }
    }
}

impl GrassParams {
    fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                blades: 70,
                height: 0.9,
                height_variation: 0.35,
                width: 0.016,
                curl: 0.7,
                spread: 0.2,
                lean: 0.4,
                base_color: [0.36, 0.36, 0.14],
                tip_color: [0.78, 0.68, 0.36],
                dry: 0.6,
                seed_heads: 0.3,
                seed_head: SeedHead::Panicle,
                ..Self::default()
            },
            2 => Self {
                blades: 90,
                height: 0.14,
                height_variation: 0.3,
                width: 0.012,
                curl: 0.5,
                spread: 0.12,
                lean: 0.5,
                dry: 0.03,
                ..Self::default()
            },
            3 => Self {
                blades: 36,
                height: 1.7,
                height_variation: 0.2,
                width: 0.035,
                curl: 0.35,
                spread: 0.22,
                lean: 0.18,
                base_color: [0.13, 0.27, 0.07],
                tip_color: [0.36, 0.52, 0.18],
                dry: 0.2,
                seed_heads: 0.35,
                seed_head: SeedHead::Cattail,
                seed_color: [0.34, 0.2, 0.1],
                ..Self::default()
            },
            4 => Self {
                blades: 50,
                height: 0.85,
                height_variation: 0.2,
                width: 0.018,
                curl: 0.6,
                spread: 0.2,
                lean: 0.25,
                base_color: [0.46, 0.42, 0.16],
                tip_color: [0.84, 0.72, 0.36],
                dry: 0.7,
                seed_heads: 0.6,
                seed_head: SeedHead::Bearded,
                seed_color: [0.86, 0.7, 0.34],
                ..Self::default()
            },
            5 => Self {
                blades: 60,
                height: 0.8,
                height_variation: 0.35,
                width: 0.015,
                curl: 0.8,
                spread: 0.2,
                lean: 0.4,
                base_color: [0.2, 0.34, 0.1],
                tip_color: [0.56, 0.66, 0.26],
                dry: 0.3,
                seed_heads: 0.35,
                seed_head: SeedHead::Oat,
                seed_color: [0.74, 0.7, 0.4],
                ..Self::default()
            },
            6 => Self {
                blades: 110,
                height: 1.5,
                height_variation: 0.3,
                width: 0.02,
                curl: 1.5,
                spread: 0.35,
                lean: 0.6,
                base_color: [0.16, 0.3, 0.1],
                tip_color: [0.5, 0.62, 0.3],
                dry: 0.25,
                seed_heads: 0.16,
                seed_head: SeedHead::Plume,
                seed_size: 1.2,
                seed_color: [0.93, 0.88, 0.76],
                ..Self::default()
            },
            7 => Self {
                blades: 80,
                spread: 0.22,
                seed_heads: 0.1,
                seed_head: SeedHead::Panicle,
                seed_color: [0.66, 0.6, 0.36],
                flowers: 0.14,
                flower: GrassFlower::Daisy,
                ..Self::default()
            },
            8 => Self {
                blades: 90,
                height: 0.16,
                height_variation: 0.3,
                width: 0.012,
                curl: 0.5,
                spread: 0.14,
                lean: 0.5,
                dry: 0.03,
                flowers: 0.12,
                flower: GrassFlower::Clover,
                flower_size: 0.024,
                flower_color: [0.93, 0.86, 0.92],
                flower_centre: [0.8, 0.5, 0.66],
                ..Self::default()
            },
            9 => Self {
                blades: 70,
                height: 0.36,
                spread: 0.18,
                base_color: [0.08, 0.24, 0.07],
                tip_color: [0.3, 0.52, 0.16],
                dry: 0.03,
                flowers: 0.16,
                flower: GrassFlower::Bell,
                flower_size: 0.03,
                flower_color: [0.36, 0.4, 0.9],
                flower_centre: [0.9, 0.9, 0.6],
                ..Self::default()
            },
            // Glow grass: dark blades whose upper halves give off light
            10 => Self {
                blades: 70,
                height: 0.5,
                curl: 1.0,
                base_color: [0.03, 0.09, 0.08],
                tip_color: [0.08, 0.3, 0.24],
                dry: 0.0,
                glow: PlantGlow {
                    leaves: Glow {
                        pattern: GlowPattern::Tip,
                        color: [0.3, 1.0, 0.62],
                        strength: 4.0,
                        place: GlowPlace::Tips,
                        reach: 0.8,
                    },
                    pulse: Pulse {
                        rate: 0.3,
                        depth: 0.35,
                        travel: 0.0,
                        scatter: 1.0,
                    },
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Aurora grass: twisted ribbons, teal at the foot and violet at the tip, with
            // a sheen that turns with the view
            11 => Self {
                blades: 70,
                height: 0.55,
                width: 0.03,
                curl: 1.1,
                base_color: [0.03, 0.14, 0.2],
                tip_color: [0.08, 0.5, 0.48],
                dry: 0.0,
                look: PlantLook {
                    leaves: Look {
                        gradient: Gradient {
                            color: [0.8, 0.28, 0.95],
                            amount: 0.9,
                            along: Along::Each,
                            reach: 0.55,
                        },
                        iridescence: 0.5,
                        film: 320.0,
                        form: LeafForm {
                            twist: 1.6,
                            ..LeafForm::default()
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlowerParams {
    pub stems: u32,
    pub height: f32,
    pub height_variation: f32,
    pub stem_radius: f32,
    /// How much stems wander from straight.
    pub stem_curve: f32,
    /// Radius the stems grow from, metres.
    pub spread: f32,
    pub stem_color: Rgb,
    /// Leaves along each stem.
    pub leaves: u32,
    /// How far up the stem its leaves reach, as a share of its length above the
    /// lowest leaf: 0.55 leaves the top third bare for the flowers, a nettle's go on
    /// nearly to the top.
    pub leaf_span: f32,
    /// Leaves in the rosette at the ground.
    pub basal_leaves: u32,
    pub leaf_size: f32,
    pub leaf_shape: LeafShape,
    pub leaf_color: Rgb,
    /// Flower heads per stem (more than one makes a spike of flowers).
    pub heads: u32,
    pub petals: u32,
    pub petal_layers: u32,
    pub petal_length: f32,
    pub petal_width: f32,
    /// 0: petals lie flat (daisy); 1: petals stand up into a cup (tulip); negative hangs.
    pub cup: f32,
    /// Curl of each petal, radians; positive curls inwards.
    pub curl: f32,
    /// 0: round petal tips; 1: pointed.
    pub pointed: f32,
    pub petal_color: Rgb,
    pub petal_inner: Rgb,
    pub centre_size: f32,
    pub centre_color: Rgb,
    /// How far the heads nod over, radians.
    pub nod: f32,
    /// Hanging strands of tiny flowers from the stem's upper leaves, this long, metres
    /// (a nettle's). 0: none.
    pub tassels: f32,
    pub tassel_color: Rgb,
    /// Stinging hairs around the stem at each of its joints. 0: a bare stem.
    pub hairs: u32,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
}

impl Default for FlowerParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            stems: 5,
            height: 0.42,
            height_variation: 0.3,
            stem_radius: 0.004,
            stem_curve: 0.35,
            spread: 0.08,
            stem_color: [0.22, 0.42, 0.12],
            leaves: 3,
            leaf_span: 0.55,
            basal_leaves: 7,
            leaf_size: 0.09,
            leaf_shape: LeafShape::Lanceolate,
            leaf_color: [0.16, 0.36, 0.09],
            heads: 1,
            petals: 18,
            petal_layers: 1,
            petal_length: 0.045,
            petal_width: 0.013,
            cup: 0.08,
            curl: -0.25,
            pointed: 0.15,
            petal_color: [0.96, 0.96, 0.93],
            petal_inner: [0.98, 0.95, 0.7],
            centre_size: 0.016,
            centre_color: [0.95, 0.72, 0.08],
            nod: 0.25,
            tassels: 0.0,
            tassel_color: [0.5, 0.56, 0.28],
            hairs: 0,
        }
    }
}

impl FlowerParams {
    fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                stems: 3,
                height: 0.4,
                height_variation: 0.15,
                stem_radius: 0.006,
                stem_curve: 0.12,
                spread: 0.06,
                leaves: 0,
                basal_leaves: 9,
                leaf_size: 0.26,
                petals: 6,
                petal_layers: 1,
                petal_length: 0.075,
                petal_width: 0.05,
                cup: 0.86,
                curl: 0.5,
                pointed: 0.45,
                petal_color: [0.9, 0.12, 0.16],
                petal_inner: [0.98, 0.78, 0.2],
                centre_size: 0.008,
                centre_color: [0.2, 0.16, 0.05],
                nod: 0.05,
                ..Self::default()
            },
            2 => Self {
                stems: 4,
                height: 0.55,
                stem_radius: 0.003,
                stem_curve: 0.6,
                leaves: 2,
                basal_leaves: 6,
                leaf_size: 0.12,
                leaf_shape: LeafShape::Oak,
                petals: 5,
                petal_layers: 1,
                petal_length: 0.055,
                petal_width: 0.062,
                cup: 0.38,
                curl: 0.25,
                pointed: 0.0,
                petal_color: [0.92, 0.1, 0.06],
                petal_inner: [0.1, 0.04, 0.05],
                centre_size: 0.011,
                centre_color: [0.22, 0.3, 0.12],
                nod: 0.35,
                ..Self::default()
            },
            3 => Self {
                stems: 1,
                height: 1.8,
                height_variation: 0.1,
                stem_radius: 0.018,
                stem_curve: 0.15,
                spread: 0.0,
                leaves: 10,
                basal_leaves: 0,
                leaf_size: 0.3,
                leaf_shape: LeafShape::Ovate,
                petals: 26,
                petal_layers: 2,
                petal_length: 0.12,
                petal_width: 0.04,
                cup: 0.05,
                curl: -0.3,
                pointed: 0.7,
                petal_color: [0.98, 0.78, 0.06],
                petal_inner: [0.95, 0.55, 0.05],
                centre_size: 0.1,
                centre_color: [0.3, 0.17, 0.06],
                nod: 0.9,
                ..Self::default()
            },
            4 => Self {
                stems: 6,
                height: 0.34,
                stem_radius: 0.003,
                stem_curve: 0.7,
                spread: 0.07,
                leaves: 0,
                basal_leaves: 10,
                leaf_size: 0.22,
                heads: 6,
                petals: 6,
                petal_length: 0.022,
                petal_width: 0.012,
                cup: 0.75,
                curl: -0.9,
                pointed: 0.5,
                petal_color: [0.33, 0.36, 0.86],
                petal_inner: [0.5, 0.52, 0.95],
                centre_size: 0.003,
                centre_color: [0.9, 0.9, 0.7],
                nod: 1.9,
                ..Self::default()
            },
            // Neon orchid: dark petals with lit veins, leaves with lit edges
            5 => Self {
                stems: 3,
                height: 0.5,
                height_variation: 0.2,
                stem_radius: 0.005,
                stem_curve: 0.5,
                spread: 0.07,
                stem_color: [0.05, 0.1, 0.12],
                leaves: 2,
                basal_leaves: 6,
                leaf_size: 0.2,
                leaf_color: [0.03, 0.08, 0.1],
                heads: 3,
                petals: 5,
                petal_layers: 2,
                petal_length: 0.06,
                petal_width: 0.036,
                cup: 0.3,
                curl: -0.5,
                pointed: 0.55,
                petal_color: [0.07, 0.02, 0.12],
                petal_inner: [0.2, 0.03, 0.22],
                centre_size: 0.007,
                centre_color: [0.9, 0.8, 0.3],
                nod: 0.7,
                glow: PlantGlow {
                    leaves: Glow {
                        pattern: GlowPattern::Edges,
                        color: [0.1, 0.85, 1.0],
                        strength: 3.0,
                        ..Glow::default()
                    },
                    flowers: Glow {
                        pattern: GlowPattern::Veins,
                        color: [1.0, 0.15, 0.8],
                        strength: 7.0,
                        ..Glow::default()
                    },
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Opal lily: pale petals with a film of colour, rolled back at their tips
            6 => Self {
                stems: 3,
                height: 0.55,
                height_variation: 0.2,
                stem_radius: 0.006,
                stem_curve: 0.3,
                spread: 0.07,
                stem_color: [0.12, 0.3, 0.22],
                leaves: 3,
                basal_leaves: 6,
                leaf_size: 0.2,
                leaf_color: [0.08, 0.28, 0.22],
                heads: 1,
                petals: 6,
                petal_layers: 2,
                petal_length: 0.09,
                petal_width: 0.04,
                cup: 0.45,
                curl: -0.3,
                pointed: 0.6,
                petal_color: [0.9, 0.9, 0.95],
                petal_inner: [0.75, 0.85, 0.95],
                centre_size: 0.008,
                centre_color: [0.95, 0.8, 0.3],
                nod: 0.5,
                look: PlantLook {
                    flowers: Look {
                        gradient: Gradient {
                            color: [0.95, 0.4, 0.75],
                            amount: 0.7,
                            along: Along::Each,
                            reach: 0.6,
                        },
                        iridescence: 0.9,
                        film: 400.0,
                        translucency: 0.6,
                        form: LeafForm {
                            roll: -1.6,
                            wave: 0.12,
                            waves: 1.5,
                            columns: 4,
                            ..LeafForm::default()
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            // Stinging nettle: a clump of tall, upright stems with coarsely toothed,
            // heart-shaped leaves up to the top, green tassels of tiny flowers hanging
            // from the upper leaves, stinging hairs on stems and leaves.
            7 => Self {
                stems: 9,
                height: 0.8,
                height_variation: 0.25,
                stem_radius: 0.004,
                stem_curve: 0.15,
                spread: 0.16,
                stem_color: [0.24, 0.34, 0.14],
                leaves: 16,
                leaf_span: 0.82,
                basal_leaves: 0,
                leaf_size: 0.1,
                leaf_shape: LeafShape::Nettle,
                leaf_color: [0.15, 0.34, 0.09],
                heads: 1,
                petals: 5,
                petal_layers: 1,
                petal_length: 0.008,
                petal_width: 0.003,
                cup: 0.6,
                curl: 0.0,
                pointed: 0.6,
                petal_color: [0.36, 0.44, 0.2],
                petal_inner: [0.44, 0.5, 0.24],
                centre_size: 0.002,
                centre_color: [0.5, 0.52, 0.3],
                nod: 0.2,
                tassels: 0.07,
                tassel_color: [0.58, 0.62, 0.34],
                hairs: 5,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

/// Phyllotaxis: how the branches and leaves of a plant are set around the shoot they
/// grow from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phyllotaxis {
    /// One at a time, each turned by the golden angle (137.5°) from the one before:
    /// oak, birch, apple, cherry, willow. The most common arrangement.
    #[default]
    Spiral,
    /// In pairs facing each other, each pair turned by 90° from the one before
    /// (decussate): maple, ash, lilac.
    Opposite,
    /// One at a time on alternating sides (distichous), which makes flat sprays: elm,
    /// beech, lime.
    TwoRanked,
}

impl Phyllotaxis {
    pub const ALL: [Phyllotaxis; 3] = [
        Phyllotaxis::Spiral,
        Phyllotaxis::Opposite,
        Phyllotaxis::TwoRanked,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Phyllotaxis::Spiral => "Spiral (oak, birch)",
            Phyllotaxis::Opposite => "Opposite pairs (maple, ash)",
            Phyllotaxis::TwoRanked => "Two rows (elm, beech)",
        }
    }

    /// Where shoot number `k` of a row sits: its place in the row (shoots of a pair
    /// share one), the angle it is turned around the parent, and whether that angle is
    /// measured from the level plane rather than from anywhere. `upright` parents have
    /// no level plane to make rows in.
    pub(crate) fn place(self, k: u32, upright: bool) -> (u32, f32, bool) {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            Phyllotaxis::Opposite => (
                k / 2 * 2,
                (k / 2) as f32 * FRAC_PI_2 + (k % 2) as f32 * PI,
                false,
            ),
            Phyllotaxis::TwoRanked if !upright => (k, k as f32 * PI, true),
            _ => (k, k as f32 * 2.399_963, false),
        }
    }
}

/// Trees and bushes: one or more stems that branch recursively and carry leaves, and
/// optionally blossoms and fruits or berries, on their last twigs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WoodyParams {
    pub height: f32,
    pub trunk_radius: f32,
    /// Stems rising from the ground: 1 for a tree, several for a bush.
    pub stems: u32,
    /// How far the stems of a bush lean apart, degrees.
    pub stem_spread: f32,
    /// Levels of branching above the trunk.
    pub levels: u32,
    /// Branches leaving the trunk; each further level has fewer.
    pub branches: u32,
    /// How many side branches every limb carries, against the preset's: 1.5 is half as
    /// many again. The limbs leaving the trunk keep their number and places.
    pub ramify: f32,
    /// Fraction of the trunk that stays bare.
    pub branch_start: f32,
    /// Angle between a branch and its parent, degrees.
    pub branch_angle: f32,
    /// How branches and leaves are set around what they grow from.
    pub arrangement: Phyllotaxis,
    /// Length of a branch relative to its parent.
    pub branch_length: f32,
    /// How crooked the wood grows.
    pub gnarl: f32,
    /// Positive: branches turn up towards the light. Negative: they weep.
    pub upward: f32,
    /// How strongly the branches compete for light: those in the shade of the rest of
    /// the crown stay shorter than their siblings and turn towards where it is
    /// brighter. 0 grows every branch alike.
    #[serde(default)]
    pub light: f32,
    /// Twigs that get less than this share of the open sky's light are shed, and with
    /// them the branches that have nothing else left. 0 keeps every twig.
    #[serde(default)]
    pub shed: f32,
    /// Chance that a limb has broken off: a short stub is left, hanging a little,
    /// with nothing growing from it. Twigs and stems don't break. 0 breaks nothing.
    pub broken: f32,
    /// Chance that a limb has died: it keeps its wood, weathered grey, and bears no
    /// leaves, blossoms or fruits, nor does anything that grows from it. Twigs and
    /// stems don't die. 0 kills nothing.
    pub dead: f32,
    /// Share of the leaves that are dying on the twig: yellowing, then curled and
    /// brown. 0 keeps every leaf green.
    pub withered: f32,
    /// 0: a round crown; 1: a conical one, widest at the bottom.
    pub crown_taper: f32,
    pub bark: BarkStyle,
    pub bark_color: Rgb,

    pub leaves: bool,
    pub leaf_shape: LeafShape,
    /// Leaves drawn on each leaf card: 1 for single leaves, more for sprays on a twig.
    pub leaf_spray: u32,
    /// Length of a leaf card, metres.
    pub leaf_size: f32,
    /// Leaf cards per metre of twig.
    pub leaf_density: f32,
    pub leaf_color: Rgb,
    /// Colour the leaves turn towards at their edges.
    pub leaf_accent: Rgb,
    /// How much leaves hang, radians.
    pub leaf_droop: f32,
    /// How hard the leaves tremble in the wind, against most leaves: an aspen's, on
    /// long flattened stalks, shiver in the faintest breeze.
    pub leaf_flutter: f32,

    pub flowers: bool,
    /// Chance of a blossom at each leaf.
    pub flower_density: f32,
    pub flower_size: f32,
    pub flower_petals: u32,
    /// Blossoms in a flower head: 1 for single blossoms, more for a flat-topped head of
    /// small florets on stalks (an umbel, as on elder). `flower_size` is then the width
    /// of the whole head.
    pub flower_head: u32,
    /// A head with a rim (a guelder rose's): its outer ring of florets is sterile,
    /// larger by this share and in the petal colour, the florets inside small and in
    /// the centre colour. 0: every floret alike.
    pub flower_rim: f32,
    pub flower_color: Rgb,
    pub flower_centre: Rgb,

    pub fruits: bool,
    /// Chance of a fruit (or a cluster of berries) at each leaf.
    pub fruit_density: f32,
    pub fruit_size: f32,
    /// Fruits per cluster.
    pub fruit_cluster: u32,
    /// How far fruits hang below the twig, metres.
    pub fruit_hang: f32,
    pub fruit_color: Rgb,
    pub fruit_blush: Rgb,

    pub wood: Wood,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
    /// Pods, curls, thorns, bristles, hanging strings, swollen wood and strand trunks;
    /// none unless set.
    #[serde(default)]
    pub organs: Organs,
    /// Clipped into a hedge: the shoots are cut back to one body every year and
    /// sprout densely below the cuts. Not clipped unless set.
    pub clip: Clip,
    /// How far the last order of branches has grown, 0 to 1: a young plant's newest
    /// shoots are still short. 1 (the default) grows them to full length.
    pub shoots: f32,
    /// How the plant changes with age, from a sapling to a very old plant.
    pub growth: Growth,
}

impl Default for WoodyParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            organs: Organs::default(),
            clip: Clip::default(),
            shoots: 1.0,
            growth: Growth::default(),
            wood: Wood::default(),
            height: 6.5,
            trunk_radius: 0.24,
            stems: 1,
            stem_spread: 0.0,
            levels: 3,
            branches: 8,
            ramify: 1.0,
            branch_start: 0.3,
            branch_angle: 52.0,
            arrangement: Phyllotaxis::Spiral,
            branch_length: 0.62,
            gnarl: 0.55,
            upward: 0.45,
            light: 0.7,
            shed: 0.12,
            broken: 0.0,
            dead: 0.0,
            withered: 0.0,
            crown_taper: 0.15,
            bark: BarkStyle::Furrowed,
            bark_color: [0.36, 0.27, 0.2],
            leaves: true,
            leaf_shape: LeafShape::Oak,
            leaf_spray: 5,
            leaf_size: 0.5,
            leaf_density: 6.0,
            leaf_color: [0.15, 0.36, 0.08],
            leaf_accent: [0.3, 0.46, 0.1],
            leaf_droop: 0.3,
            leaf_flutter: 1.0,
            flowers: false,
            flower_density: 0.3,
            flower_size: 0.12,
            flower_petals: 5,
            flower_head: 1,
            flower_rim: 0.0,
            flower_color: [0.98, 0.9, 0.92],
            flower_centre: [0.95, 0.8, 0.2],
            fruits: false,
            fruit_density: 0.12,
            fruit_size: 0.04,
            fruit_cluster: 1,
            fruit_hang: 0.06,
            fruit_color: [0.8, 0.1, 0.08],
            fruit_blush: [0.75, 0.75, 0.2],
        }
    }
}

impl WoodyParams {
    fn tree_preset(i: usize) -> Self {
        match i {
            // Birch
            1 => Self {
                wood: Wood {
                    density: 900.0,
                    flexibility: 1.2,
                    strength: 50.0,
                    bark_base: 0.012,
                    bark_top: 0.001,
                    bark_falloff: 2.5,
                    ..Wood::default()
                },
                height: 8.0,
                trunk_radius: 0.13,
                levels: 3,
                branches: 10,
                branch_start: 0.35,
                branch_angle: 38.0,
                branch_length: 0.42,
                gnarl: 0.35,
                upward: 0.1,
                crown_taper: 0.35,
                bark: BarkStyle::Birch,
                bark_color: [0.9, 0.89, 0.84],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.36,
                leaf_density: 7.0,
                leaf_color: [0.3, 0.5, 0.1],
                leaf_accent: [0.55, 0.62, 0.14],
                leaf_droop: 0.7,
                ..Self::default()
            },
            // Apple
            2 => Self {
                wood: Wood {
                    density: 950.0,
                    flexibility: 0.9,
                    strength: 55.0,
                    bark_base: 0.012,
                    bark_top: 0.001,
                    bark_falloff: 1.0,
                    ..Wood::default()
                },
                height: 4.2,
                trunk_radius: 0.16,
                levels: 3,
                branches: 7,
                branch_start: 0.3,
                branch_angle: 58.0,
                branch_length: 0.7,
                gnarl: 0.8,
                upward: 0.3,
                crown_taper: 0.0,
                bark: BarkStyle::Scaly,
                bark_color: [0.34, 0.28, 0.24],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.34,
                leaf_density: 7.0,
                leaf_color: [0.17, 0.38, 0.09],
                fruits: true,
                fruit_density: 0.16,
                fruit_size: 0.085,
                fruit_hang: 0.07,
                fruit_color: [0.82, 0.1, 0.08],
                fruit_blush: [0.7, 0.78, 0.22],
                ..Self::default()
            },
            // Cherry blossom
            3 => Self {
                wood: Wood {
                    density: 900.0,
                    flexibility: 1.0,
                    strength: 55.0,
                    bark_base: 0.01,
                    bark_top: 0.001,
                    bark_falloff: 1.0,
                    ..Wood::default()
                },
                height: 5.0,
                trunk_radius: 0.17,
                levels: 3,
                branches: 7,
                branch_start: 0.28,
                branch_angle: 55.0,
                branch_length: 0.72,
                gnarl: 0.7,
                upward: 0.25,
                bark: BarkStyle::Smooth,
                bark_color: [0.27, 0.19, 0.17],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.26,
                leaf_density: 3.0,
                leaf_color: [0.3, 0.42, 0.14],
                flowers: true,
                flower_density: 2.6,
                flower_size: 0.16,
                flower_color: [0.99, 0.74, 0.82],
                flower_centre: [0.85, 0.3, 0.42],
                ..Self::default()
            },
            // Maple in autumn
            4 => Self {
                arrangement: Phyllotaxis::Opposite,
                wood: Wood {
                    density: 950.0,
                    flexibility: 0.8,
                    strength: 60.0,
                    bark_base: 0.02,
                    bark_top: 0.002,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 7.0,
                trunk_radius: 0.22,
                branches: 8,
                branch_angle: 48.0,
                branch_length: 0.64,
                leaf_shape: LeafShape::Maple,
                leaf_spray: 4,
                leaf_size: 0.5,
                leaf_color: [0.86, 0.34, 0.06],
                leaf_accent: [0.72, 0.1, 0.05],
                bark_color: [0.3, 0.25, 0.21],
                ..Self::default()
            },
            // Willow
            5 => Self {
                wood: Wood {
                    density: 800.0,
                    flexibility: 2.5,
                    strength: 35.0,
                    bark_base: 0.035,
                    bark_top: 0.001,
                    bark_falloff: 2.0,
                    reaction: 0.0,
                    sink: 0.0,
                    ..Wood::default()
                },
                height: 6.0,
                trunk_radius: 0.26,
                levels: 3,
                branches: 8,
                branch_start: 0.3,
                branch_angle: 60.0,
                branch_length: 0.8,
                gnarl: 0.45,
                upward: -1.0,
                crown_taper: 0.0,
                bark_color: [0.33, 0.29, 0.22],
                leaf_shape: LeafShape::Lanceolate,
                leaf_spray: 7,
                leaf_size: 0.6,
                leaf_density: 7.0,
                leaf_color: [0.34, 0.5, 0.14],
                leaf_accent: [0.52, 0.6, 0.2],
                leaf_droop: 1.5,
                ..Self::default()
            },
            // Moon willow: a willow with light in its leaf veins and in the bark near the
            // ground
            6 => Self {
                bark_color: [0.13, 0.13, 0.18],
                leaf_color: [0.04, 0.13, 0.16],
                leaf_accent: [0.06, 0.2, 0.26],
                glow: PlantGlow {
                    wood: Glow {
                        pattern: GlowPattern::Cracks,
                        color: [0.45, 0.8, 1.0],
                        strength: 5.0,
                        place: GlowPlace::Base,
                        reach: 0.5,
                    },
                    leaves: Glow {
                        pattern: GlowPattern::Veins,
                        color: [0.25, 0.9, 1.0],
                        strength: 3.5,
                        ..Glow::default()
                    },
                    pulse: Pulse {
                        rate: 0.2,
                        depth: 0.3,
                        travel: 1.5,
                        scatter: 0.3,
                    },
                    ..PlantGlow::default()
                },
                ..Self::tree_preset(5)
            },
            // Glassleaf tree: a few leaves as wide as a table, cells of colour between lit
            // veins like stained glass, on wood with spiral ridges
            7 => Self {
                height: 5.5,
                trunk_radius: 0.26,
                levels: 2,
                branches: 6,
                branch_start: 0.4,
                branch_angle: 58.0,
                branch_length: 0.7,
                gnarl: 0.8,
                upward: 0.3,
                shed: 0.0,
                bark: BarkStyle::Spiral,
                bark_color: [0.16, 0.13, 0.2],
                leaf_shape: LeafShape::Round,
                leaf_spray: 1,
                leaf_size: 1.0,
                leaf_density: 2.4,
                leaf_color: [0.04, 0.3, 0.34],
                leaf_accent: [0.1, 0.55, 0.4],
                leaf_droop: 0.5,
                glow: PlantGlow {
                    wood: Glow {
                        pattern: GlowPattern::Cracks,
                        color: [0.3, 0.9, 1.0],
                        strength: 4.0,
                        place: GlowPlace::Base,
                        reach: 0.6,
                    },
                    leaves: Glow {
                        pattern: GlowPattern::Veins,
                        color: [0.8, 1.0, 0.95],
                        strength: 2.5,
                        ..Glow::default()
                    },
                    ..PlantGlow::default()
                },
                look: PlantLook {
                    leaves: Look {
                        gradient: Gradient {
                            color: [0.9, 0.25, 0.7],
                            amount: 0.85,
                            along: Along::Each,
                            reach: 0.75,
                        },
                        translucency: 0.85,
                        cells: 9.0,
                        form: LeafForm {
                            roll: 0.5,
                            wave: 0.14,
                            waves: 1.5,
                            columns: 6,
                            ..LeafForm::default()
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            // Lantern tree: a trunk of strands with light in the gaps between them, glass
            // leaves, and strings of lit beads and ribbed lanterns under the branches
            8 => Self {
                height: 6.5,
                trunk_radius: 0.32,
                branch_start: 0.45,
                branch_angle: 64.0,
                bark: BarkStyle::Furrowed,
                bark_color: [0.1, 0.09, 0.13],
                leaf_size: 0.8,
                leaf_color: [0.05, 0.22, 0.3],
                leaf_accent: [0.12, 0.5, 0.45],
                glow: PlantGlow {
                    wood: Glow {
                        pattern: GlowPattern::Cracks,
                        color: [1.0, 0.62, 0.22],
                        strength: 5.0,
                        place: GlowPlace::Base,
                        reach: 0.75,
                    },
                    leaves: Glow {
                        pattern: GlowPattern::Veins,
                        color: [0.6, 1.0, 0.9],
                        strength: 2.0,
                        ..Glow::default()
                    },
                    fruits: Glow {
                        pattern: GlowPattern::Whole,
                        color: [1.0, 0.72, 0.3],
                        strength: 4.0,
                        ..Glow::default()
                    },
                    pulse: Pulse {
                        rate: 0.15,
                        depth: 0.25,
                        travel: 0.0,
                        scatter: 0.5,
                    },
                    ..PlantGlow::default()
                },
                organs: Organs {
                    strands: Strands {
                        count: 5,
                        twist: 0.55,
                        roots: 0.8,
                    },
                    beard: Beard {
                        density: 1.8,
                        length: 1.4,
                        thickness: 0.004,
                        color: [0.16, 0.14, 0.2],
                        beads: 4,
                        bead_size: 0.055,
                        bead_color: [1.0, 0.8, 0.45],
                        ..Beard::default()
                    },
                    tip: TipOrgan {
                        kind: OrganKind::Bulb,
                        share: 0.3,
                        size: 0.34,
                        width: 0.75,
                        ribs: 7,
                        rib_depth: 0.22,
                        hang: 0.4,
                        color: [1.0, 0.6, 0.25],
                        blush: [1.0, 0.9, 0.6],
                        ..TipOrgan::default()
                    },
                    ..Organs::default()
                },
                ..Self::tree_preset(7)
            },
            // Finger tree: a few bare limbs that end in clubs, paling to lit white ends,
            // on a twisted trunk with bristles
            9 => Self {
                height: 4.2,
                trunk_radius: 0.26,
                levels: 2,
                branches: 4,
                branch_start: 0.34,
                branch_angle: 36.0,
                branch_length: 0.6,
                gnarl: 0.9,
                upward: 0.8,
                shed: 0.0,
                leaves: false,
                bark: BarkStyle::Spiral,
                bark_color: [0.3, 0.22, 0.34],
                glow: PlantGlow {
                    // The far ends of the clubs.
                    fruits: Glow {
                        pattern: GlowPattern::Edges,
                        color: [0.85, 0.95, 1.0],
                        strength: 2.5,
                        ..Glow::default()
                    },
                    wood: Glow {
                        pattern: GlowPattern::Spots,
                        color: [0.7, 0.9, 1.0],
                        strength: 3.0,
                        ..Glow::default()
                    },
                    ..PlantGlow::default()
                },
                organs: Organs {
                    tip: TipOrgan {
                        kind: OrganKind::Club,
                        size: 0.7,
                        width: 0.26,
                        color: [0.97, 0.96, 1.0],
                        blush: [0.3, 0.22, 0.34],
                        ..TipOrgan::default()
                    },
                    flesh: Flesh {
                        base: 0.35,
                        ..Flesh::default()
                    },
                    fringe: Fringe {
                        density: 150.0,
                        length: 0.16,
                        width: 0.018,
                        levels: 0,
                        base: [0.3, 0.2, 0.36],
                        tip: [0.9, 0.85, 1.0],
                    },
                    ..Organs::default()
                },
                ..Self::default()
            },
            // Thorn-moss tree: a bare, crooked tree on a bottle trunk, thorns along its
            // wood, moss hanging from its limbs, twigs ending in curls
            10 => Self {
                height: 5.2,
                trunk_radius: 0.2,
                levels: 3,
                branches: 5,
                branch_start: 0.42,
                branch_angle: 58.0,
                branch_length: 0.66,
                gnarl: 1.2,
                upward: 0.15,
                shed: 0.0,
                leaves: false,
                bark: BarkStyle::Striped,
                bark_color: [0.2, 0.24, 0.26],
                organs: Organs {
                    flesh: Flesh {
                        base: 0.7,
                        belly: 0.9,
                        belly_at: 0.3,
                        ..Flesh::default()
                    },
                    thorns: Thorns {
                        density: 14.0,
                        length: 0.17,
                        width: 0.034,
                        levels: 2,
                        color: [0.62, 0.22, 0.14],
                    },
                    beard: Beard {
                        density: 2.0,
                        length: 1.1,
                        thickness: 0.003,
                        color: [0.3, 0.36, 0.22],
                        fuzz: 5,
                        fuzz_size: 0.085,
                        fuzz_color: [0.5, 0.62, 0.36],
                        ..Beard::default()
                    },
                    tip: TipOrgan {
                        kind: OrganKind::Curl,
                        share: 0.7,
                        size: 0.17,
                        width: 0.9,
                        turns: 1.6,
                        ..TipOrgan::default()
                    },
                    ..Organs::default()
                },
                ..Self::default()
            },
            // Beech: a tall, smooth grey trunk under a dense dome; leaves in flat sprays
            // on two sides of the twigs, and a shade-tolerant crown that sheds little.
            11 => Self {
                arrangement: Phyllotaxis::TwoRanked,
                wood: Wood {
                    density: 1000.0,
                    flexibility: 0.7,
                    strength: 60.0,
                    bark_base: 0.006,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 9.0,
                trunk_radius: 0.25,
                levels: 3,
                branches: 11,
                branch_start: 0.3,
                branch_angle: 62.0,
                branch_length: 0.72,
                gnarl: 0.4,
                upward: 0.12,
                light: 0.6,
                shed: 0.03,
                crown_taper: 0.0,
                bark: BarkStyle::Smooth,
                bark_color: [0.45, 0.45, 0.42],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.48,
                leaf_density: 16.0,
                leaf_color: [0.16, 0.36, 0.08],
                leaf_accent: [0.3, 0.46, 0.12],
                leaf_droop: 0.5,
                ..Self::default()
            },
            // Hornbeam: a smaller, crooked tree on a grey trunk of twisting sinews with small
            // leaves in two rows.
            12 => Self {
                arrangement: Phyllotaxis::TwoRanked,
                wood: Wood {
                    density: 1000.0,
                    flexibility: 0.7,
                    strength: 65.0,
                    bark_base: 0.005,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 7.0,
                trunk_radius: 0.2,
                levels: 3,
                branches: 11,
                branch_start: 0.22,
                branch_angle: 50.0,
                branch_length: 0.62,
                gnarl: 0.65,
                upward: 0.25,
                shed: 0.04,
                crown_taper: 0.1,
                bark: BarkStyle::Fluted,
                bark_color: [0.6, 0.61, 0.58],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.36,
                leaf_density: 13.0,
                leaf_color: [0.18, 0.4, 0.1],
                leaf_accent: [0.32, 0.48, 0.14],
                leaf_droop: 0.3,
                ramify: 1.4,
                ..Self::default()
            },
            // Linden (small-leaved lime): a broad, tall dome of heart-shaped leaves in two
            // rows, with small heads of pale yellow blossoms in summer.
            13 => Self {
                arrangement: Phyllotaxis::TwoRanked,
                wood: Wood {
                    density: 850.0,
                    flexibility: 0.9,
                    strength: 50.0,
                    bark_base: 0.025,
                    bark_top: 0.002,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 9.5,
                trunk_radius: 0.27,
                levels: 3,
                branches: 12,
                branch_start: 0.22,
                branch_angle: 55.0,
                branch_length: 0.66,
                gnarl: 0.4,
                upward: 0.3,
                crown_taper: 0.25,
                bark: BarkStyle::Furrowed,
                bark_color: [0.4, 0.35, 0.3],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.46,
                leaf_density: 13.0,
                leaf_color: [0.17, 0.38, 0.09],
                leaf_accent: [0.34, 0.5, 0.14],
                leaf_droop: 0.35,
                flowers: true,
                flower_density: 0.25,
                flower_size: 0.09,
                flower_petals: 5,
                flower_color: [0.93, 0.9, 0.6],
                flower_centre: [0.85, 0.8, 0.35],
                flower_head: 5,
                ramify: 1.5,
                shed: 0.04,
                ..Self::default()
            },
            // Alder: a narrow cone on one straight leader, level limbs that shorten to the
            // top, dark round leaves on a dark trunk, and small woody cones on the twigs.
            14 => Self {
                wood: Wood {
                    density: 800.0,
                    flexibility: 1.0,
                    strength: 45.0,
                    bark_base: 0.015,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 8.5,
                trunk_radius: 0.21,
                levels: 3,
                branches: 14,
                branch_start: 0.1,
                branch_angle: 80.0,
                branch_length: 0.42,
                gnarl: 0.2,
                upward: -0.15,
                crown_taper: 1.0,
                bark: BarkStyle::Furrowed,
                bark_color: [0.28, 0.25, 0.22],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.3,
                leaf_density: 13.0,
                leaf_color: [0.12, 0.31, 0.08],
                leaf_accent: [0.22, 0.38, 0.11],
                leaf_droop: 0.3,
                fruits: true,
                fruit_density: 0.12,
                fruit_size: 0.016,
                fruit_cluster: 3,
                fruit_hang: 0.03,
                fruit_color: [0.24, 0.16, 0.1],
                fruit_blush: [0.3, 0.22, 0.12],
                ramify: 1.4,
                shed: 0.05,
                ..Self::default()
            },
            // Lombardy poplar: a tall, narrow column of steep branches from near the
            // ground, its round leaves hanging loose on long stalks.
            15 => Self {
                wood: Wood {
                    density: 700.0,
                    flexibility: 1.4,
                    strength: 40.0,
                    bark_base: 0.025,
                    bark_top: 0.001,
                    bark_falloff: 2.0,
                    ..Wood::default()
                },
                height: 14.0,
                trunk_radius: 0.28,
                levels: 3,
                branches: 14,
                branch_start: 0.03,
                branch_angle: 18.0,
                branch_length: 0.4,
                gnarl: 0.3,
                upward: 1.0,
                crown_taper: 0.4,
                bark: BarkStyle::Furrowed,
                bark_color: [0.44, 0.4, 0.34],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.36,
                leaf_density: 14.0,
                leaf_color: [0.2, 0.4, 0.1],
                leaf_accent: [0.36, 0.48, 0.14],
                leaf_droop: 0.6,
                ramify: 1.5,
                shed: 0.0,
                light: 0.3,
                ..Self::default()
            },
            // Elm: a vase of long limbs rising steeply from the trunk and arching out,
            // their twigs carrying leaves in two rows.
            16 => Self {
                arrangement: Phyllotaxis::TwoRanked,
                wood: Wood {
                    density: 900.0,
                    flexibility: 0.9,
                    strength: 55.0,
                    bark_base: 0.03,
                    bark_top: 0.002,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 10.0,
                trunk_radius: 0.27,
                levels: 3,
                branches: 7,
                branch_start: 0.35,
                branch_angle: 32.0,
                branch_length: 0.7,
                gnarl: 0.5,
                upward: 0.15,
                crown_taper: 0.0,
                bark: BarkStyle::Furrowed,
                bark_color: [0.38, 0.31, 0.25],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.5,
                leaf_density: 16.0,
                leaf_color: [0.14, 0.34, 0.08],
                leaf_accent: [0.28, 0.42, 0.1],
                leaf_droop: 0.45,
                ramify: 1.4,
                shed: 0.05,
                ..Self::default()
            },
            // Ash: a tall, open crown on steep limbs in opposite pairs, its pinnate
            // leaves letting the light through.
            17 => Self {
                arrangement: Phyllotaxis::Opposite,
                wood: Wood {
                    density: 950.0,
                    flexibility: 1.0,
                    strength: 60.0,
                    bark_base: 0.02,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 11.0,
                trunk_radius: 0.28,
                levels: 3,
                branches: 8,
                branch_start: 0.35,
                branch_angle: 46.0,
                branch_length: 0.6,
                gnarl: 0.4,
                upward: 0.28,
                crown_taper: 0.2,
                bark: BarkStyle::Furrowed,
                bark_color: [0.47, 0.46, 0.42],
                leaf_shape: LeafShape::Pinnate,
                leaf_spray: 3,
                leaf_size: 0.8,
                leaf_density: 8.0,
                leaf_color: [0.16, 0.36, 0.08],
                leaf_accent: [0.3, 0.46, 0.12],
                leaf_droop: 0.35,
                ..Self::default()
            },
            // Rowan: a small, light tree on smooth grey bark, its narrow pinnate leaves
            // over clusters of red berries.
            18 => Self {
                wood: Wood {
                    density: 750.0,
                    flexibility: 1.2,
                    strength: 50.0,
                    bark_base: 0.006,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 6.5,
                trunk_radius: 0.14,
                levels: 3,
                branches: 8,
                branch_start: 0.3,
                branch_angle: 40.0,
                branch_length: 0.55,
                gnarl: 0.45,
                upward: 0.4,
                crown_taper: 0.15,
                bark: BarkStyle::Smooth,
                bark_color: [0.42, 0.39, 0.34],
                leaf_shape: LeafShape::PinnateNarrow,
                leaf_spray: 3,
                leaf_size: 0.6,
                leaf_density: 9.0,
                leaf_color: [0.18, 0.4, 0.1],
                leaf_accent: [0.32, 0.48, 0.14],
                leaf_droop: 0.4,
                fruits: true,
                fruit_density: 0.14,
                fruit_size: 0.011,
                fruit_cluster: 12,
                fruit_hang: 0.05,
                fruit_color: [0.86, 0.22, 0.06],
                fruit_blush: [0.95, 0.42, 0.1],
                ..Self::default()
            },
            // Black locust (robinia): a crooked, open tree on deeply furrowed bark, its
            // pale, rounded pinnate leaves hanging loose, white blossoms in heads.
            19 => Self {
                wood: Wood {
                    density: 1050.0,
                    flexibility: 0.9,
                    strength: 70.0,
                    bark_base: 0.035,
                    bark_top: 0.002,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 10.0,
                trunk_radius: 0.24,
                levels: 3,
                branches: 7,
                branch_start: 0.32,
                branch_angle: 50.0,
                branch_length: 0.66,
                gnarl: 0.8,
                upward: 0.2,
                crown_taper: 0.1,
                bark: BarkStyle::Furrowed,
                bark_color: [0.38, 0.32, 0.26],
                leaf_shape: LeafShape::PinnateRound,
                leaf_spray: 3,
                leaf_size: 0.7,
                leaf_density: 10.0,
                leaf_color: [0.24, 0.44, 0.1],
                leaf_accent: [0.38, 0.52, 0.16],
                leaf_droop: 0.5,
                flowers: true,
                flower_density: 0.3,
                flower_size: 0.12,
                flower_petals: 5,
                flower_head: 9,
                flower_color: [0.97, 0.96, 0.9],
                flower_centre: [0.9, 0.85, 0.55],
                ..Self::default()
            },
            // Horse chestnut: a broad, dense dome on limbs in opposite pairs, its large
            // palmate leaves under heads of white blossoms.
            20 => Self {
                arrangement: Phyllotaxis::Opposite,
                wood: Wood {
                    density: 800.0,
                    flexibility: 0.9,
                    strength: 45.0,
                    bark_base: 0.02,
                    bark_top: 0.001,
                    bark_falloff: 1.5,
                    ..Wood::default()
                },
                height: 10.0,
                trunk_radius: 0.32,
                levels: 3,
                branches: 9,
                branch_start: 0.25,
                branch_angle: 64.0,
                branch_length: 0.76,
                gnarl: 0.5,
                upward: 0.2,
                crown_taper: 0.0,
                bark: BarkStyle::Scaly,
                bark_color: [0.4, 0.34, 0.29],
                leaf_shape: LeafShape::Palmate,
                leaf_spray: 3,
                leaf_size: 0.7,
                leaf_density: 8.0,
                leaf_color: [0.12, 0.32, 0.07],
                leaf_accent: [0.24, 0.4, 0.1],
                leaf_droop: 0.45,
                flowers: true,
                flower_density: 0.45,
                flower_size: 0.18,
                flower_petals: 5,
                flower_head: 12,
                flower_color: [0.97, 0.94, 0.9],
                flower_centre: [0.92, 0.55, 0.3],
                ..Self::default()
            },
            // Aspen: a slender tree on smooth, pale grey-green bark, its round leaves on
            // long flattened stalks that tremble in the faintest breeze.
            21 => Self {
                wood: Wood {
                    density: 450.0,
                    flexibility: 1.3,
                    strength: 35.0,
                    bark_base: 0.012,
                    bark_top: 0.001,
                    bark_falloff: 3.0,
                    ..Wood::default()
                },
                height: 12.0,
                trunk_radius: 0.2,
                levels: 3,
                branches: 12,
                branch_start: 0.4,
                branch_angle: 42.0,
                branch_length: 0.5,
                gnarl: 0.4,
                upward: 0.35,
                crown_taper: 0.3,
                bark: BarkStyle::Smooth,
                bark_color: [0.6, 0.62, 0.54],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.3,
                leaf_density: 10.0,
                leaf_color: [0.2, 0.42, 0.12],
                leaf_accent: [0.4, 0.52, 0.2],
                leaf_droop: 0.65,
                leaf_flutter: 2.5,
                ..Self::default()
            },
            // White willow: a big, broad tree by the water on a stout, furrowed trunk,
            // its limbs rising steeply, its narrow leaves silvery grey-green.
            22 => Self {
                wood: Wood {
                    density: 550.0,
                    flexibility: 1.6,
                    strength: 35.0,
                    bark_base: 0.035,
                    bark_top: 0.001,
                    bark_falloff: 2.0,
                    ..Wood::default()
                },
                height: 12.0,
                trunk_radius: 0.36,
                levels: 3,
                branches: 11,
                branch_start: 0.2,
                branch_angle: 48.0,
                branch_length: 0.78,
                gnarl: 0.5,
                upward: 0.25,
                crown_taper: 0.05,
                bark: BarkStyle::Furrowed,
                bark_color: [0.42, 0.39, 0.34],
                leaf_shape: LeafShape::Lanceolate,
                leaf_spray: 5,
                leaf_size: 0.5,
                leaf_density: 14.0,
                leaf_color: [0.34, 0.44, 0.3],
                leaf_accent: [0.58, 0.64, 0.54],
                leaf_droop: 0.8,
                ..Self::default()
            },
            // Goat willow: a small, crooked tree branching low into a broad, round
            // crown, its oval leaves grey-green.
            23 => Self {
                wood: Wood {
                    density: 550.0,
                    flexibility: 1.4,
                    strength: 35.0,
                    bark_base: 0.02,
                    bark_top: 0.001,
                    bark_falloff: 2.0,
                    ..Wood::default()
                },
                height: 7.0,
                trunk_radius: 0.18,
                levels: 3,
                branches: 10,
                branch_start: 0.18,
                branch_angle: 48.0,
                branch_length: 0.72,
                gnarl: 0.7,
                upward: 0.4,
                crown_taper: 0.0,
                bark: BarkStyle::Furrowed,
                bark_color: [0.45, 0.43, 0.38],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.42,
                leaf_density: 15.0,
                leaf_color: [0.2, 0.37, 0.12],
                leaf_accent: [0.44, 0.5, 0.36],
                leaf_droop: 0.35,
                leaf_spray: 3,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    fn bush_preset(i: usize) -> Self {
        let base = Self {
            wood: Wood {
                density: 800.0,
                flexibility: 1.5,
                strength: 45.0,
                bark_base: 0.003,
                bark_top: 0.0005,
                bark_falloff: 1.0,
                ..Wood::default()
            },
            height: 1.3,
            trunk_radius: 0.022,
            stems: 7,
            stem_spread: 34.0,
            levels: 2,
            branches: 5,
            branch_start: 0.22,
            branch_angle: 42.0,
            branch_length: 0.6,
            gnarl: 0.6,
            upward: 0.35,
            crown_taper: 0.0,
            bark: BarkStyle::Smooth,
            bark_color: [0.3, 0.24, 0.17],
            leaf_shape: LeafShape::Ovate,
            leaf_spray: 5,
            leaf_size: 0.2,
            leaf_density: 14.0,
            leaf_color: [0.14, 0.34, 0.09],
            leaf_accent: [0.26, 0.44, 0.12],
            leaf_droop: 0.2,
            fruit_size: 0.011,
            fruit_cluster: 5,
            fruit_hang: 0.015,
            flower_size: 0.05,
            ..Self::default()
        };
        match i {
            // Berry bush
            1 => Self {
                leaf_shape: LeafShape::Round,
                fruits: true,
                fruit_density: 0.3,
                fruit_color: [0.12, 0.1, 0.42],
                fruit_blush: [0.45, 0.1, 0.4],
                ..base
            },
            // Flowering bush
            2 => Self {
                height: 1.5,
                flowers: true,
                flower_density: 0.8,
                flower_size: 0.07,
                flower_petals: 4,
                flower_color: [0.72, 0.5, 0.95],
                flower_centre: [0.98, 0.9, 0.5],
                ..base
            },
            // Rose bush: blossoms and hips
            3 => Self {
                height: 1.1,
                stems: 5,
                gnarl: 0.85,
                leaf_shape: LeafShape::Ovate,
                leaf_color: [0.11, 0.3, 0.1],
                flowers: true,
                flower_density: 0.35,
                flower_size: 0.09,
                flower_petals: 5,
                flower_color: [0.95, 0.3, 0.45],
                flower_centre: [0.98, 0.85, 0.2],
                fruits: true,
                fruit_density: 0.12,
                fruit_size: 0.016,
                fruit_cluster: 1,
                fruit_color: [0.85, 0.2, 0.05],
                fruit_blush: [0.9, 0.5, 0.1],
                ..base
            },
            // Bare thicket
            4 => Self {
                height: 1.0,
                stems: 9,
                levels: 3,
                branches: 5,
                gnarl: 1.0,
                leaves: false,
                bark_color: [0.34, 0.3, 0.26],
                ..base
            },
            // Lantern-berry bush: berries that shine like small lamps
            5 => Self {
                leaf_color: [0.05, 0.12, 0.08],
                leaf_accent: [0.08, 0.2, 0.1],
                fruit_size: 0.02,
                fruit_color: [0.95, 0.55, 0.12],
                fruit_blush: [1.0, 0.8, 0.35],
                glow: PlantGlow {
                    fruits: Glow {
                        pattern: GlowPattern::Whole,
                        color: [1.0, 0.62, 0.2],
                        strength: 6.0,
                        ..Glow::default()
                    },
                    pulse: Pulse {
                        rate: 0.25,
                        depth: 0.3,
                        travel: 0.0,
                        scatter: 1.0,
                    },
                    ..PlantGlow::default()
                },
                ..Self::bush_preset(1)
            },
            // Scarab bush: leaves with the sheen of a beetle's wing on striped stems
            6 => Self {
                bark: BarkStyle::Striped,
                bark_color: [0.42, 0.16, 0.5],
                leaf_shape: LeafShape::Ovate,
                leaf_color: [0.05, 0.22, 0.13],
                leaf_accent: [0.08, 0.32, 0.2],
                look: PlantLook {
                    leaves: Look {
                        iridescence: 0.85,
                        film: 260.0,
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..base
            },
            // Hazel: many straight stems from the ground, round leaves in two rows, nuts
            // in pairs.
            7 => Self {
                arrangement: Phyllotaxis::TwoRanked,
                height: 3.5,
                trunk_radius: 0.05,
                stems: 9,
                stem_spread: 26.0,
                branches: 6,
                gnarl: 0.4,
                upward: 0.5,
                bark_color: [0.42, 0.32, 0.24],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.32,
                leaf_density: 10.0,
                leaf_color: [0.18, 0.38, 0.1],
                leaf_accent: [0.32, 0.46, 0.14],
                fruits: true,
                fruit_density: 0.08,
                fruit_size: 0.018,
                fruit_cluster: 2,
                fruit_color: [0.55, 0.4, 0.2],
                fruit_blush: [0.45, 0.55, 0.2],
                ..base
            },
            // Elder: a few crooked stems with corky grey bark, leaves in opposite pairs,
            // flat heads of cream blossom.
            8 => Self {
                arrangement: Phyllotaxis::Opposite,
                wood: Wood {
                    bark_base: 0.004,
                    ..base.wood
                },
                height: 3.5,
                trunk_radius: 0.055,
                stems: 6,
                stem_spread: 30.0,
                upward: 0.2,
                gnarl: 0.7,
                bark: BarkStyle::Furrowed,
                bark_color: [0.45, 0.42, 0.36],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.4,
                leaf_density: 14.0,
                flowers: true,
                flower_density: 0.15,
                flower_size: 0.24,
                flower_petals: 5,
                flower_color: [0.96, 0.94, 0.82],
                flower_centre: [0.95, 0.9, 0.6],
                flower_head: 24,
                ..base
            },
            // Hawthorn: a dense, thorny, crooked shrub with lobed leaves and clusters of
            // red haws.
            9 => Self {
                height: 3.0,
                trunk_radius: 0.05,
                stems: 4,
                stem_spread: 22.0,
                branches: 8,
                gnarl: 0.9,
                upward: 0.25,
                bark: BarkStyle::Scaly,
                bark_color: [0.4, 0.36, 0.32],
                leaf_shape: LeafShape::Oak,
                leaf_size: 0.26,
                leaf_density: 22.0,
                leaf_color: [0.15, 0.36, 0.08],
                fruits: true,
                fruit_density: 0.2,
                fruit_size: 0.011,
                fruit_cluster: 6,
                fruit_color: [0.7, 0.08, 0.06],
                fruit_blush: [0.55, 0.1, 0.08],
                organs: Organs {
                    thorns: Thorns {
                        density: 6.0,
                        length: 0.02,
                        width: 0.004,
                        levels: 2,
                        color: [0.36, 0.3, 0.26],
                    },
                    ..Organs::default()
                },
                ..base
            },
            // Blackthorn: a dark, spiny thicket of many stems with blue-black sloes.
            10 => Self {
                height: 2.5,
                trunk_radius: 0.035,
                stems: 10,
                stem_spread: 30.0,
                branches: 6,
                branch_angle: 60.0,
                gnarl: 1.0,
                upward: 0.3,
                bark_color: [0.16, 0.14, 0.14],
                leaf_size: 0.22,
                leaf_density: 16.0,
                leaf_color: [0.13, 0.3, 0.1],
                fruits: true,
                fruit_density: 0.2,
                fruit_size: 0.012,
                fruit_cluster: 1,
                fruit_hang: 0.01,
                fruit_color: [0.12, 0.12, 0.25],
                fruit_blush: [0.35, 0.38, 0.5],
                organs: Organs {
                    thorns: Thorns {
                        density: 8.0,
                        length: 0.025,
                        width: 0.004,
                        levels: 2,
                        color: [0.2, 0.17, 0.16],
                    },
                    ..Organs::default()
                },
                ..base
            },
            // Dog rose: long arching canes with prickles, pale pink blossoms and hips.
            11 => Self {
                height: 2.5,
                trunk_radius: 0.026,
                stems: 8,
                stem_spread: 45.0,
                branch_length: 0.75,
                upward: -0.5,
                bark_color: [0.3, 0.34, 0.18],
                leaf_size: 0.24,
                leaf_density: 14.0,
                leaf_color: [0.14, 0.34, 0.1],
                flowers: true,
                flower_density: 0.4,
                flower_size: 0.08,
                flower_petals: 5,
                flower_color: [0.97, 0.62, 0.72],
                flower_centre: [0.98, 0.82, 0.2],
                fruits: true,
                fruit_density: 0.1,
                fruit_size: 0.016,
                fruit_cluster: 1,
                fruit_color: [0.85, 0.15, 0.05],
                fruit_blush: [0.9, 0.4, 0.1],
                organs: Organs {
                    thorns: Thorns {
                        density: 10.0,
                        length: 0.012,
                        width: 0.006,
                        levels: 2,
                        color: [0.55, 0.3, 0.2],
                    },
                    ..Organs::default()
                },
                wood: Wood {
                    flexibility: 1.0,
                    ..base.wood
                },
                ..base
            },
            // Privet: upright twiggy stems, narrow dark leaves in pairs, small white
            // blossoms.
            12 => Self {
                arrangement: Phyllotaxis::Opposite,
                height: 2.0,
                trunk_radius: 0.028,
                stems: 9,
                stem_spread: 22.0,
                branches: 6,
                upward: 0.6,
                bark_color: [0.4, 0.38, 0.34],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.22,
                leaf_density: 18.0,
                leaf_color: [0.08, 0.26, 0.07],
                leaf_accent: [0.14, 0.32, 0.1],
                flowers: true,
                flower_density: 0.3,
                flower_size: 0.08,
                flower_petals: 4,
                flower_color: [0.98, 0.98, 0.95],
                flower_centre: [0.9, 0.88, 0.7],
                wood: Wood {
                    flexibility: 1.1,
                    ..base.wood
                },
                flower_head: 8,
                ..base
            },
            // Red dogwood: a thicket of straight blood-red stems, leaves in pairs, small
            // black berries in clusters.
            13 => Self {
                arrangement: Phyllotaxis::Opposite,
                height: 2.5,
                trunk_radius: 0.03,
                stems: 11,
                stem_spread: 30.0,
                upward: 0.55,
                gnarl: 0.4,
                bark_color: [0.55, 0.14, 0.1],
                leaf_size: 0.24,
                leaf_density: 10.0,
                leaf_color: [0.16, 0.36, 0.1],
                fruits: true,
                fruit_density: 0.1,
                fruit_size: 0.009,
                fruit_cluster: 8,
                fruit_color: [0.06, 0.06, 0.1],
                fruit_blush: [0.2, 0.2, 0.3],
                ..base
            },
            // Box: a low, dense mound of tiny glossy leaves in pairs.
            14 => Self {
                arrangement: Phyllotaxis::Opposite,
                height: 1.0,
                trunk_radius: 0.016,
                stems: 10,
                stem_spread: 30.0,
                levels: 3,
                branches: 8,
                gnarl: 0.7,
                upward: 0.3,
                shed: 0.02,
                bark_color: [0.5, 0.44, 0.36],
                leaf_shape: LeafShape::Round,
                leaf_size: 0.1,
                leaf_density: 24.0,
                leaf_color: [0.08, 0.24, 0.07],
                leaf_accent: [0.2, 0.34, 0.1],
                ramify: 1.3,
                leaf_spray: 7,
                light: 0.4,
                ..base
            },
            // Holly: a small evergreen tree on one stem, a dense dark pyramid of lobed
            // leaves (the nearest shape to its spines) with red berries.
            15 => Self {
                height: 3.5,
                trunk_radius: 0.08,
                stems: 1,
                stem_spread: 14.0,
                branches: 14,
                upward: 0.15,
                bark_color: [0.42, 0.42, 0.38],
                leaf_size: 0.2,
                leaf_density: 24.0,
                leaf_color: [0.07, 0.24, 0.08],
                leaf_accent: [0.14, 0.32, 0.12],
                fruits: true,
                fruit_density: 0.2,
                fruit_size: 0.01,
                fruit_cluster: 4,
                fruit_hang: 0.01,
                fruit_color: [0.8, 0.05, 0.05],
                fruit_blush: [0.6, 0.04, 0.04],
                leaf_shape: LeafShape::Oak,
                levels: 3,
                ramify: 1.3,
                crown_taper: 1.0,
                branch_angle: 62.0,
                branch_length: 0.5,
                shed: 0.03,
                branch_start: 0.06,
                ..base
            },
            // Redcurrant: a low shrub of lobed leaves with strings of red berries hanging
            // below them.
            16 => Self {
                height: 1.3,
                trunk_radius: 0.02,
                stems: 8,
                stem_spread: 32.0,
                branches: 4,
                upward: 0.4,
                bark_color: [0.36, 0.28, 0.24],
                leaf_shape: LeafShape::Maple,
                leaf_size: 0.18,
                leaf_density: 14.0,
                leaf_color: [0.16, 0.38, 0.1],
                fruits: true,
                fruit_density: 0.25,
                fruit_size: 0.008,
                fruit_cluster: 10,
                fruit_hang: 0.05,
                fruit_color: [0.85, 0.05, 0.06],
                fruit_blush: [0.95, 0.25, 0.2],
                ramify: 1.3,
                ..base
            },
            // Bramble: thorny canes arching over to the ground, with blackberries.
            17 => Self {
                height: 1.3,
                trunk_radius: 0.016,
                stems: 9,
                stem_spread: 55.0,
                branches: 4,
                branch_length: 0.8,
                gnarl: 0.5,
                upward: -0.7,
                bark_color: [0.36, 0.18, 0.2],
                leaf_size: 0.2,
                leaf_density: 13.0,
                leaf_color: [0.1, 0.28, 0.08],
                fruits: true,
                fruit_density: 0.18,
                fruit_size: 0.014,
                fruit_cluster: 3,
                fruit_color: [0.06, 0.04, 0.08],
                fruit_blush: [0.45, 0.08, 0.12],
                organs: Organs {
                    thorns: Thorns {
                        density: 14.0,
                        length: 0.01,
                        width: 0.004,
                        levels: 2,
                        color: [0.5, 0.25, 0.25],
                    },
                    ..Organs::default()
                },
                ..base
            },
            // Broom: a broom of green, ridged switches, nearly leafless, covered in
            // yellow blossoms.
            18 => Self {
                height: 1.8,
                trunk_radius: 0.016,
                stems: 12,
                stem_spread: 22.0,
                branches: 6,
                branch_angle: 22.0,
                upward: 0.8,
                bark: BarkStyle::Striped,
                bark_color: [0.2, 0.36, 0.12],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.06,
                leaf_density: 6.0,
                leaf_color: [0.18, 0.34, 0.1],
                flowers: true,
                flower_density: 1.2,
                flower_size: 0.04,
                flower_petals: 5,
                flower_color: [0.98, 0.85, 0.1],
                flower_centre: [0.95, 0.6, 0.05],
                ..base
            },
            // Bilberry: a knee-high carpet of green twigs, small leaves and blue berries.
            19 => Self {
                height: 0.35,
                trunk_radius: 0.006,
                stems: 14,
                stem_spread: 40.0,
                branches: 6,
                upward: 0.6,
                bark: BarkStyle::Striped,
                bark_color: [0.22, 0.38, 0.14],
                leaf_size: 0.05,
                leaf_density: 24.0,
                leaf_color: [0.16, 0.4, 0.1],
                leaf_accent: [0.3, 0.48, 0.12],
                fruits: true,
                fruit_density: 0.15,
                fruit_size: 0.008,
                fruit_cluster: 1,
                fruit_hang: 0.006,
                fruit_color: [0.12, 0.14, 0.32],
                fruit_blush: [0.3, 0.35, 0.55],
                ..base
            },
            // Spindle: green, corky-ridged stems, leaves in pairs, pink capsules opening
            // on orange seeds.
            20 => Self {
                arrangement: Phyllotaxis::Opposite,
                height: 3.0,
                trunk_radius: 0.045,
                stems: 5,
                stem_spread: 20.0,
                branches: 6,
                upward: 0.35,
                bark: BarkStyle::Striped,
                bark_color: [0.36, 0.4, 0.3],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.28,
                leaf_density: 18.0,
                leaf_color: [0.16, 0.36, 0.1],
                fruits: true,
                fruit_density: 0.15,
                fruit_size: 0.014,
                fruit_cluster: 3,
                fruit_hang: 0.03,
                fruit_color: [0.9, 0.25, 0.5],
                fruit_blush: [0.95, 0.55, 0.15],
                ramify: 1.3,
                ..base
            },
            // Privet hedge: privet planted in a row, three plants to a metre, and
            // clipped to a box a little narrower at the top, its edges rounded.
            21 => Self {
                clip: Clip {
                    shape: ClipShape::Hedge,
                    length: 4.0,
                    width: 0.8,
                    batter: 0.15,
                    round: 0.25,
                },
                arrangement: Phyllotaxis::Opposite,
                height: 1.6,
                trunk_radius: 0.022,
                stems: 12,
                stem_spread: 20.0,
                levels: 3,
                branches: 6,
                ramify: 1.3,
                // Leafy to the foot, with limbs that leave low and spread wide.
                branch_start: 0.06,
                branch_angle: 65.0,
                branch_length: 0.8,
                // The lowest limbs are the longest and reach out level, so that the
                // sides are in leaf down to the ground.
                crown_taper: 1.0,
                upward: 0.15,
                // The sides get the light; the clipped skin shades the inside.
                light: 0.4,
                shed: 0.05,
                bark_color: [0.4, 0.38, 0.34],
                leaf_shape: LeafShape::Lanceolate,
                leaf_size: 0.2,
                leaf_density: 12.0,
                leaf_color: [0.08, 0.26, 0.07],
                leaf_accent: [0.14, 0.32, 0.1],
                // Cut every year, the shoots are short and the twigs of the skin hold
                // one another: a clipped hedge hardly moves in the wind.
                wood: Wood {
                    flexibility: 0.35,
                    ..base.wood
                },
                ..base
            },
            // Hornbeam hedge: a tall garden hedge cut with a steep batter, wide at the
            // foot so that its lower sides stay in leaf, the top nearly flat.
            22 => Self {
                clip: Clip {
                    shape: ClipShape::Hedge,
                    length: 5.0,
                    width: 1.0,
                    batter: 0.3,
                    round: 0.1,
                },
                height: 2.2,
                trunk_radius: 0.03,
                stems: 12,
                stem_spread: 20.0,
                levels: 3,
                branches: 6,
                ramify: 1.3,
                branch_start: 0.06,
                branch_angle: 65.0,
                branch_length: 0.8,
                crown_taper: 1.0,
                upward: 0.15,
                gnarl: 0.5,
                light: 0.4,
                shed: 0.05,
                bark_color: [0.5, 0.5, 0.46],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.24,
                leaf_density: 10.0,
                leaf_color: [0.16, 0.36, 0.08],
                leaf_accent: [0.28, 0.46, 0.12],
                wood: Wood {
                    flexibility: 0.35,
                    ..base.wood
                },
                ..base
            },
            // Alder buckthorn: a loose, thornless shrub of a few upright stems with
            // glossy oval leaves and berries ripening from red to black.
            23 => Self {
                wood: Wood {
                    flexibility: 1.1,
                    ..base.wood
                },
                height: 3.5,
                trunk_radius: 0.04,
                stems: 5,
                stem_spread: 22.0,
                branches: 6,
                branch_angle: 45.0,
                gnarl: 0.5,
                upward: 0.45,
                bark: BarkStyle::Smooth,
                bark_color: [0.3, 0.26, 0.22],
                leaf_shape: LeafShape::Ovate,
                leaf_size: 0.28,
                leaf_density: 11.0,
                leaf_color: [0.12, 0.32, 0.08],
                leaf_accent: [0.24, 0.4, 0.12],
                fruits: true,
                fruit_density: 0.35,
                fruit_size: 0.01,
                fruit_cluster: 3,
                fruit_hang: 0.02,
                fruit_color: [0.1, 0.05, 0.07],
                fruit_blush: [0.62, 0.08, 0.08],
                ..base
            },
            // Guelder rose: a shrub of leaves in pairs, three-lobed like a maple's, flat
            // white flower heads and clusters of glassy red berries.
            24 => Self {
                arrangement: Phyllotaxis::Opposite,
                height: 3.0,
                trunk_radius: 0.04,
                stems: 7,
                stem_spread: 28.0,
                branches: 5,
                upward: 0.4,
                gnarl: 0.5,
                bark_color: [0.4, 0.36, 0.3],
                leaf_shape: LeafShape::Maple,
                leaf_spray: 4,
                leaf_size: 0.26,
                leaf_density: 11.0,
                leaf_color: [0.14, 0.34, 0.08],
                leaf_accent: [0.26, 0.42, 0.12],
                flowers: true,
                flower_density: 0.3,
                flower_size: 0.14,
                flower_petals: 5,
                flower_head: 24,
                flower_color: [0.97, 0.97, 0.92],
                flower_centre: [0.9, 0.88, 0.64],
                fruits: true,
                fruit_density: 0.3,
                fruit_size: 0.011,
                fruit_cluster: 10,
                fruit_hang: 0.03,
                fruit_color: [0.86, 0.06, 0.05],
                fruit_blush: [0.96, 0.32, 0.22],
                flower_rim: 0.7,
                ..base
            },
            // Sea buckthorn: a spiny, crooked thicket with narrow silvery leaves and
            // orange berries crowded along the twigs.
            25 => Self {
                height: 2.6,
                trunk_radius: 0.035,
                stems: 9,
                stem_spread: 30.0,
                branches: 6,
                branch_angle: 50.0,
                gnarl: 0.85,
                upward: 0.35,
                bark: BarkStyle::Scaly,
                bark_color: [0.3, 0.26, 0.22],
                leaf_shape: LeafShape::Lanceolate,
                leaf_spray: 7,
                leaf_size: 0.14,
                leaf_density: 16.0,
                leaf_color: [0.42, 0.5, 0.4],
                leaf_accent: [0.62, 0.66, 0.58],
                fruits: true,
                fruit_density: 0.6,
                fruit_size: 0.01,
                fruit_cluster: 10,
                fruit_hang: 0.005,
                fruit_color: [0.95, 0.5, 0.05],
                fruit_blush: [0.98, 0.66, 0.12],
                organs: Organs {
                    thorns: Thorns {
                        density: 7.0,
                        length: 0.025,
                        width: 0.004,
                        levels: 2,
                        color: [0.32, 0.26, 0.2],
                    },
                    ..Organs::default()
                },
                ..base
            },
            // Periwinkle: an evergreen carpet of thin trailing stems, small glossy
            // leaves in pairs and blue-violet flowers.
            26 => Self {
                arrangement: Phyllotaxis::Opposite,
                wood: Wood {
                    bark_base: 0.0005,
                    bark_top: 0.0002,
                    ..base.wood
                },
                height: 0.2,
                trunk_radius: 0.004,
                stems: 20,
                stem_spread: 85.0,
                branches: 6,
                branch_angle: 65.0,
                branch_length: 0.9,
                gnarl: 0.5,
                upward: -1.3,
                bark: BarkStyle::Striped,
                bark_color: [0.16, 0.3, 0.12],
                leaf_shape: LeafShape::Ovate,
                leaf_spray: 4,
                leaf_size: 0.045,
                leaf_density: 24.0,
                leaf_color: [0.06, 0.24, 0.06],
                leaf_accent: [0.14, 0.32, 0.1],
                flowers: true,
                flower_density: 0.25,
                flower_size: 0.035,
                flower_petals: 5,
                flower_color: [0.42, 0.42, 0.86],
                flower_centre: [0.86, 0.86, 0.96],
                ..base
            },
            _ => base,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConiferParams {
    pub height: f32,
    pub trunk_radius: f32,
    /// Fraction of the trunk below the lowest branches.
    pub crown_start: f32,
    /// Rings of branches up the trunk.
    pub whorls: u32,
    pub branches_per_whorl: u32,
    /// Length of the lowest branches as a fraction of the height.
    pub branch_length: f32,
    /// Positive: branches hang (spruce). Negative: they reach up (cypress).
    pub droop: f32,
    /// How quickly branches shorten towards the top: 1 is a straight cone.
    pub crown_shape: f32,
    pub bark: BarkStyle,
    pub bark_color: Rgb,
    /// Length of a needle sprig, metres.
    pub sprig_size: f32,
    /// Sprigs per metre of branch.
    pub sprig_density: f32,
    pub needle_color: Rgb,
    pub needle_accent: Rgb,
    pub cones: bool,
    pub cone_density: f32,
    pub cone_size: f32,
    pub cone_color: Rgb,
    /// Woody scaled cones (the default), or the round, fleshy berries of a juniper.
    pub cone_shape: ConeShape,
    pub wood: Wood,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
    /// How the crown is built: rings of branches up a leader, or a pine's few long limbs.
    pub habit: ConiferHabit,
    /// The share of branches lost or dead, 0 (a whole crown, the default) to 1. Dead
    /// ones keep their bare wood; the lower crown, in the shade, loses most.
    pub gaps: f32,
    /// How far the sprigs hang below their branch, 0 (level, the default) to 1: the
    /// curtains of a Norway spruce.
    pub hang: f32,
    /// Dead branch stubs left on the bare trunk below the crown.
    pub stubs: u32,
    /// The picture on each sprig: `Needles` (the default), `Shoot` or `Tuft`.
    pub needle_shape: LeafShape,
    /// Pines only: the full level of detail draws every needle of the shoots as a
    /// blade of its own, as virtual geometry would; the other levels keep the tufts.
    pub real_needles: bool,
    /// Share of the branches that have died, most at the foot of the crown, shaded by
    /// those above: grey wood with no needles or cones. 0 (the default) kills none;
    /// `gaps` (an older setting) leaves gaps in the lower crown instead.
    pub dead: f32,
    /// Share of the sprigs and tufts whose needles have yellowed or browned on the
    /// branch, more of them high in the crown. 0 (the default) keeps every one green.
    pub withered: f32,
    /// How the plant changes with age, from a sapling to a very old plant.
    pub growth: Growth,
}

/// What a conifer bears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConeShape {
    /// A woody cone of scales, hanging from its branch: spruce, pine, fir, larch.
    #[default]
    Cone,
    /// A round, fleshy berry with a pale bloom, sitting on the shoot: juniper.
    Berry,
}

impl ConeShape {
    pub const ALL: [ConeShape; 2] = [ConeShape::Cone, ConeShape::Berry];

    pub fn label(self) -> &'static str {
        match self {
            ConeShape::Cone => "Woody cones",
            ConeShape::Berry => "Berries (juniper)",
        }
    }
}

/// How a conifer's crown is built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConiferHabit {
    /// Rings of branches up a straight leader, shortening towards the top: spruce, fir,
    /// cypress and young pines.
    #[default]
    Whorled,
    /// An old pine: a long bare trunk with a few crooked limbs that rise and spread,
    /// forking into shoots that end in tufts of long needles.
    Pine,
}

impl ConiferHabit {
    pub const ALL: [ConiferHabit; 2] = [ConiferHabit::Whorled, ConiferHabit::Pine];

    pub fn label(self) -> &'static str {
        match self {
            ConiferHabit::Whorled => "Rings of branches",
            ConiferHabit::Pine => "Pine limbs and tufts",
        }
    }
}

impl Default for ConiferParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            // Softwood: light, with scaly bark that stays fairly thick up the trunk.
            wood: Wood {
                density: 850.0,
                flexibility: 1.1,
                strength: 42.0,
                bark_base: 0.022,
                bark_top: 0.003,
                bark_falloff: 1.0,
                ..Wood::default()
            },
            height: 9.0,
            trunk_radius: 0.2,
            crown_start: 0.14,
            whorls: 16,
            branches_per_whorl: 6,
            branch_length: 0.26,
            droop: 18.0,
            crown_shape: 1.0,
            bark: BarkStyle::Scaly,
            bark_color: [0.3, 0.22, 0.17],
            sprig_size: 0.55,
            sprig_density: 3.2,
            needle_color: [0.07, 0.24, 0.12],
            needle_accent: [0.16, 0.36, 0.16],
            cones: false,
            cone_density: 0.25,
            cone_size: 0.09,
            cone_color: [0.42, 0.27, 0.14],
            cone_shape: ConeShape::Cone,
            habit: ConiferHabit::Whorled,
            gaps: 0.0,
            hang: 0.0,
            stubs: 0,
            needle_shape: LeafShape::Needles,
            real_needles: false,
            dead: 0.0,
            withered: 0.0,
            growth: Growth::default(),
        }
    }
}

impl ConiferParams {
    fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                height: 11.0,
                trunk_radius: 0.22,
                crown_start: 0.52,
                whorls: 8,
                branches_per_whorl: 5,
                branch_length: 0.24,
                droop: -22.0,
                crown_shape: 0.45,
                bark_color: [0.52, 0.3, 0.18],
                sprig_size: 0.75,
                sprig_density: 2.6,
                needle_color: [0.12, 0.3, 0.12],
                needle_accent: [0.26, 0.42, 0.16],
                cones: true,
                ..Self::default()
            },
            2 => Self {
                height: 8.0,
                trunk_radius: 0.16,
                crown_start: 0.06,
                whorls: 22,
                branches_per_whorl: 7,
                branch_length: 0.11,
                droop: -62.0,
                crown_shape: 0.6,
                bark: BarkStyle::Furrowed,
                bark_color: [0.36, 0.28, 0.22],
                sprig_size: 0.5,
                sprig_density: 4.0,
                needle_color: [0.06, 0.2, 0.11],
                needle_accent: [0.1, 0.28, 0.14],
                ..Self::default()
            },
            // Crystal spruce: faceted wood with a cold sheen, needles frosted at their ends
            3 => Self {
                bark: BarkStyle::Crystal,
                bark_color: [0.5, 0.66, 0.85],
                needle_color: [0.05, 0.22, 0.3],
                needle_accent: [0.12, 0.4, 0.5],
                look: PlantLook {
                    wood: Look {
                        iridescence: 0.7,
                        film: 250.0,
                        ..Look::default()
                    },
                    leaves: Look {
                        gradient: Gradient {
                            color: [0.85, 0.95, 1.0],
                            amount: 0.9,
                            along: Along::Each,
                            reach: 0.5,
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            // Scots pine: grey-brown below, the upper trunk and limbs turning orange.
            4 => Self {
                habit: ConiferHabit::Pine,
                height: 17.0,
                trunk_radius: 0.27,
                crown_start: 0.5,
                whorls: 11,
                branches_per_whorl: 3,
                branch_length: 0.3,
                droop: -34.0,
                crown_shape: 0.6,
                gaps: 0.3,
                stubs: 9,
                bark_color: [0.34, 0.27, 0.22],
                sprig_size: 0.95,
                sprig_density: 2.2,
                needle_shape: LeafShape::Tuft,
                real_needles: true,
                // Blue-green: a Scots pine's needles are lighter and greyer than a spruce's.
                needle_color: [0.22, 0.34, 0.25],
                needle_accent: [0.4, 0.48, 0.36],
                cones: true,
                cone_density: 0.15,
                cone_size: 0.06,
                look: PlantLook {
                    wood: Look {
                        gradient: Gradient {
                            color: [0.72, 0.4, 0.2],
                            amount: 0.85,
                            along: Along::Up,
                            reach: 0.55,
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            // Norway spruce: a tall, ragged spire with combs of shoots hanging from
            // its branches and dead twigs low down.
            5 => Self {
                height: 20.0,
                trunk_radius: 0.36,
                crown_start: 0.2,
                whorls: 26,
                branches_per_whorl: 5,
                branch_length: 0.2,
                droop: 12.0,
                crown_shape: 0.95,
                gaps: 0.3,
                hang: 0.7,
                stubs: 8,
                bark_color: [0.33, 0.26, 0.21],
                sprig_size: 0.75,
                sprig_density: 4.4,
                needle_shape: LeafShape::Shoot,
                needle_color: [0.07, 0.19, 0.09],
                needle_accent: [0.18, 0.29, 0.12],
                cones: true,
                cone_density: 0.12,
                cone_size: 0.12,
                ..Self::default()
            },
            // Silver fir: level branches of flat shoots of dark needles on a smooth grey
            // trunk. No cones: a fir's stand upright at the top and fall apart there, and
            // the generator hangs them from the branches.
            6 => Self {
                wood: Wood {
                    density: 800.0,
                    flexibility: 1.0,
                    strength: 40.0,
                    bark_base: 0.008,
                    bark_top: 0.002,
                    bark_falloff: 1.0,
                    ..Wood::default()
                },
                height: 18.0,
                trunk_radius: 0.34,
                crown_start: 0.25,
                whorls: 24,
                branches_per_whorl: 5,
                branch_length: 0.22,
                droop: 4.0,
                crown_shape: 0.6,
                bark: BarkStyle::Smooth,
                bark_color: [0.42, 0.42, 0.4],
                sprig_size: 0.8,
                sprig_density: 5.0,
                needle_shape: LeafShape::Shoot,
                needle_color: [0.06, 0.2, 0.1],
                needle_accent: [0.42, 0.52, 0.42],
                cones: false,
                cone_density: 0.08,
                cone_size: 0.13,
                cone_color: [0.45, 0.33, 0.2],
                ..Self::default()
            },
            // European larch: an airy, open cone of level branches with hanging twigs,
            // soft light-green needles in tufts on short shoots, small cones and thick
            // reddish bark.
            7 => Self {
                wood: Wood {
                    density: 900.0,
                    flexibility: 1.0,
                    strength: 50.0,
                    bark_base: 0.03,
                    bark_top: 0.003,
                    bark_falloff: 1.0,
                    ..Wood::default()
                },
                height: 16.0,
                trunk_radius: 0.3,
                crown_start: 0.25,
                whorls: 18,
                branches_per_whorl: 4,
                branch_length: 0.26,
                droop: 14.0,
                crown_shape: 0.8,
                hang: 0.7,
                bark: BarkStyle::Furrowed,
                bark_color: [0.4, 0.26, 0.2],
                sprig_size: 0.45,
                sprig_density: 4.0,
                needle_color: [0.3, 0.48, 0.14],
                needle_accent: [0.44, 0.58, 0.2],
                cones: true,
                cone_density: 0.2,
                cone_size: 0.04,
                cone_color: [0.45, 0.3, 0.2],
                needle_shape: LeafShape::Tuft,
                gaps: 0.2,
                ..Self::default()
            },
            // Douglas fir: a tall spire, its lower branches drooping with hanging shoots,
            // on deeply furrowed, thick bark.
            8 => Self {
                wood: Wood {
                    density: 850.0,
                    flexibility: 1.0,
                    strength: 50.0,
                    bark_base: 0.06,
                    bark_top: 0.004,
                    bark_falloff: 1.0,
                    ..Wood::default()
                },
                height: 24.0,
                trunk_radius: 0.45,
                crown_start: 0.3,
                whorls: 28,
                branches_per_whorl: 5,
                branch_length: 0.2,
                droop: 32.0,
                crown_shape: 0.8,
                gaps: 0.15,
                hang: 0.65,
                stubs: 6,
                bark: BarkStyle::Furrowed,
                bark_color: [0.36, 0.24, 0.18],
                sprig_size: 0.8,
                sprig_density: 4.2,
                needle_shape: LeafShape::Shoot,
                needle_color: [0.1, 0.28, 0.12],
                needle_accent: [0.22, 0.38, 0.18],
                cones: true,
                cone_density: 0.15,
                cone_size: 0.09,
                cone_color: [0.5, 0.34, 0.2],
                ..Self::default()
            },
            // Common juniper: a narrow column of upswept branches to the ground,
            // prickly grey-green needles, blue-black berries and shredding reddish bark.
            9 => Self {
                height: 4.0,
                trunk_radius: 0.07,
                crown_start: 0.0,
                whorls: 20,
                branches_per_whorl: 7,
                branch_length: 0.09,
                droop: -55.0,
                crown_shape: 0.55,
                bark: BarkStyle::Scaly,
                bark_color: [0.38, 0.26, 0.2],
                sprig_size: 0.35,
                sprig_density: 7.0,
                needle_color: [0.2, 0.3, 0.24],
                needle_accent: [0.46, 0.55, 0.48],
                cones: true,
                cone_density: 0.8,
                cone_size: 0.04,
                cone_color: [0.2, 0.25, 0.4],
                cone_shape: ConeShape::Berry,
                needle_shape: LeafShape::Shoot,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PalmParams {
    pub height: f32,
    pub trunk_radius: f32,
    /// How far the trunk leans and curves, as a fraction of its height.
    pub trunk_curve: f32,
    pub bark_color: Rgb,
    pub fronds: u32,
    pub frond_length: f32,
    /// How much the fronds arch over, radians.
    pub frond_droop: f32,
    pub frond_color: Rgb,
    pub frond_accent: Rgb,
    pub coconuts: u32,
    pub coconut_size: f32,
    pub coconut_color: Rgb,
    /// Dead fronds that stay hanging below the crown. Palms that shed their old leaves
    /// cleanly (coconut) have none; others keep a skirt of them.
    pub dead_fronds: u32,
    /// Share of the living fronds yellowing before they die, beyond the oldest tenth
    /// that always are. 0 (the default) adds none; an old palm has more.
    pub withered: f32,
    pub wood: Wood,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
    /// How the plant changes with age, from a sapling to a very old plant.
    pub growth: Growth,
}

impl Default for PalmParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            // Palm trunks are fibrous: they bend a long way, and have a thin, even rind.
            wood: Wood {
                density: 700.0,
                flexibility: 2.5,
                strength: 40.0,
                bark_base: 0.012,
                bark_top: 0.008,
                bark_falloff: 1.0,
                // Palms make no reaction wood: a frond is held up by its stalk alone.
                reaction: 0.0,
                sink: 0.0,
                ..Wood::default()
            },
            height: 7.5,
            trunk_radius: 0.17,
            trunk_curve: 0.22,
            bark_color: [0.5, 0.42, 0.32],
            fronds: 18,
            frond_length: 3.0,
            frond_droop: 1.5,
            frond_color: [0.16, 0.4, 0.1],
            frond_accent: [0.4, 0.5, 0.14],
            coconuts: 5,
            coconut_size: 0.13,
            coconut_color: [0.36, 0.25, 0.12],
            dead_fronds: 0,
            withered: 0.0,
            growth: Growth::default(),
        }
    }
}

impl PalmParams {
    fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                height: 4.5,
                trunk_radius: 0.3,
                trunk_curve: 0.04,
                bark_color: [0.4, 0.33, 0.25],
                fronds: 30,
                frond_length: 2.6,
                frond_droop: 1.2,
                frond_color: [0.2, 0.38, 0.16],
                coconuts: 14,
                coconut_size: 0.035,
                coconut_color: [0.75, 0.45, 0.1],
                // An unpruned date palm keeps its dead leaves for years.
                dead_fronds: 7,
                ..Self::default()
            },
            2 => Self {
                height: 0.5,
                trunk_radius: 0.12,
                trunk_curve: 0.0,
                fronds: 11,
                frond_length: 1.7,
                frond_droop: 1.1,
                coconuts: 0,
                ..Self::default()
            },
            // Sunset palm: fronds that run from violet to orange, a trunk that warms
            // towards the crown
            3 => Self {
                bark_color: [0.3, 0.2, 0.32],
                frond_color: [0.3, 0.08, 0.4],
                frond_accent: [0.6, 0.15, 0.4],
                coconuts: 0,
                look: PlantLook {
                    wood: Look {
                        gradient: Gradient {
                            color: [1.0, 0.5, 0.25],
                            amount: 0.9,
                            along: Along::Up,
                            reach: 0.8,
                        },
                        ..Look::default()
                    },
                    leaves: Look {
                        gradient: Gradient {
                            color: [1.0, 0.55, 0.1],
                            amount: 0.95,
                            along: Along::Each,
                            reach: 0.7,
                        },
                        translucency: 0.6,
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FernParams {
    pub fronds: u32,
    pub frond_length: f32,
    pub length_variation: f32,
    /// How upright the inner fronds stand, degrees from the ground.
    pub rise: f32,
    /// How much the fronds arch over, radians.
    pub droop: f32,
    pub frond_color: Rgb,
    pub frond_accent: Rgb,
    /// Light the plant gives off; off unless set.
    #[serde(default)]
    pub glow: PlantGlow,
    /// Colour gradients, iridescence, translucency and leaf shaping; plain unless set.
    #[serde(default)]
    pub look: PlantLook,
    /// The season it is shown in and how it goes through the year: summer, the
    /// plant as it grows, unless set.
    #[serde(default)]
    pub seasons: Seasons,
}

impl Default for FernParams {
    fn default() -> Self {
        Self {
            glow: PlantGlow::default(),
            look: PlantLook::default(),
            seasons: Seasons::default(),
            fronds: 14,
            frond_length: 0.75,
            length_variation: 0.3,
            rise: 72.0,
            droop: 1.15,
            frond_color: [0.13, 0.4, 0.1],
            frond_accent: [0.32, 0.52, 0.14],
        }
    }
}

impl FernParams {
    fn preset(i: usize) -> Self {
        match i {
            1 => Self {
                fronds: 9,
                frond_length: 1.2,
                rise: 66.0,
                droop: 0.85,
                frond_color: [0.26, 0.4, 0.1],
                frond_accent: [0.6, 0.48, 0.16],
                ..Self::default()
            },
            // Ember fern: charred fronds that smoulder towards their tips
            2 => Self {
                fronds: 12,
                frond_length: 0.85,
                droop: 1.0,
                frond_color: [0.07, 0.035, 0.03],
                frond_accent: [0.25, 0.06, 0.03],
                glow: PlantGlow {
                    leaves: Glow {
                        pattern: GlowPattern::Veins,
                        color: [1.0, 0.33, 0.05],
                        strength: 6.0,
                        place: GlowPlace::Tips,
                        reach: 0.85,
                    },
                    pulse: Pulse {
                        rate: 0.4,
                        depth: 0.5,
                        travel: 1.5,
                        scatter: 0.6,
                    },
                    ..PlantGlow::default()
                },
                ..Self::default()
            },
            // Flame fern: fronds that twist like flames, crimson at the foot and yellow at
            // the tip
            3 => Self {
                fronds: 11,
                frond_length: 0.9,
                rise: 72.0,
                droop: 0.45,
                frond_color: [0.5, 0.04, 0.2],
                frond_accent: [0.85, 0.2, 0.1],
                glow: PlantGlow {
                    leaves: Glow {
                        pattern: GlowPattern::Veins,
                        color: [1.0, 0.6, 0.1],
                        strength: 2.0,
                        place: GlowPlace::Tips,
                        reach: 0.7,
                    },
                    ..PlantGlow::default()
                },
                look: PlantLook {
                    leaves: Look {
                        gradient: Gradient {
                            color: [1.0, 0.8, 0.12],
                            amount: 0.95,
                            along: Along::Each,
                            reach: 0.8,
                        },
                        translucency: 0.6,
                        form: LeafForm {
                            twist: 1.3,
                            roll: -0.6,
                            wave: 0.18,
                            waves: 2.5,
                            columns: 4,
                        },
                        ..Look::default()
                    },
                    ..PlantLook::default()
                },
                ..Self::default()
            },
            _ => Self::default(),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Wood and weight
// ---------------------------------------------------------------------------------------

/// Weight of leaf cards, kg per m² of card (the cut-out leaves cover about half of it).
pub const LEAF_KG_PER_M2: f32 = 0.12;
/// Weight of the needle sprays of conifers, kg per m² of card: a card stands for a whole
/// twig dense with needles.
pub const NEEDLE_KG_PER_M2: f32 = 0.5;
/// Weight of palm fronds, kg per m² of card, with their thick midrib.
pub const FROND_KG_PER_M2: f32 = 0.6;
/// Weight of petals and blossom cards, kg per m² of card.
pub const FLOWER_KG_PER_M2: f32 = 0.06;
/// Density of fruits and berries, kg/m³.
pub const FRUIT_KG_PER_M3: f32 = 950.0;
/// Density of green stems that aren't wood, kg/m³.
pub const GREEN_KG_PER_M3: f32 = 850.0;
/// Density of the fluffy seed heads of grasses and reeds, kg/m³.
pub const SEED_HEAD_KG_PER_M3: f32 = 120.0;
/// Density of cones, kg/m³.
pub const CONE_KG_PER_M3: f32 = 450.0;

/// Acceleration of gravity, m/s².
pub(crate) const GRAVITY: f32 = 9.81;
/// How many times its load a branch can carry before it breaks.
pub(crate) const SAFETY: f32 = 4.0;

/// The material a woody plant is built from. The generator uses it to work out how far
/// branches sag under their own weight and that of their leaves and fruits, how thick
/// they have to be to carry it, and how much the plant gives in to wind.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wood {
    /// Density of the living wood, kg/m³.
    pub density: f32,
    /// How easily the wood bends: 1 is ordinary green timber (a stiffness of 9 GPa),
    /// 2 bends twice as far under the same load.
    pub flexibility: f32,
    /// Bending stress the wood withstands, MPa. Branches grow thick enough to carry
    /// their load with a safety margin.
    pub strength: f32,
    /// Bark thickness at ground level, metres.
    pub bark_base: f32,
    /// Bark thickness at the top of the plant, metres.
    pub bark_top: f32,
    /// Shape of the gradient between the two: 1 thins evenly with height, more keeps
    /// the thick bark near the ground, less carries it far up.
    pub bark_falloff: f32,
    /// Posture control: the bending stress, MPa, that a branch offsets by the wood it
    /// lays down as it grows (reaction wood). A branch sags only under what its load
    /// bends it with beyond that. 0 leaves every branch to hang as a dead beam would.
    #[serde(default)]
    pub reaction: f32,
    /// How far the trunk reaches on below the ground, metres, so that a plant set on a
    /// slope or on uneven ground stands in it rather than on it. 0 ends it at the ground.
    pub sink: f32,
    /// What is left of the plant: the whole of it standing, or what is left once it is
    /// cut down or has fallen. All of them are cut from the plant the seed grows, so a
    /// stump, the tree felled from it and the trunk that fell match one another.
    pub remains: Remains,
    /// How high above the ground the trunk is cut or broke, metres.
    pub cut: f32,
    /// The thinnest wood a fallen trunk keeps, as a share of the trunk's radius where it
    /// broke: thinner limbs have broken off or rotted away. More goes the longer it lies
    /// (see `years`), and a felled tree loses its thin wood the same way from its second
    /// year on.
    pub thinnest: f32,
    /// How the trunk parted from its stump: sawn through, or broken by wind or age.
    pub face: Face,
    /// How long ago the plant came down, years. Within a year the wood greys and the
    /// leaves wither and drop; after a few years the bark peels, moss grows and the
    /// heart of the wood rots, the thin wood is gone and what is left sinks into the
    /// ground.
    pub years: f32,
}

/// How a trunk parted from its stump, see [`Wood::face`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    /// Cut flat with a saw.
    #[default]
    Sawn,
    /// Snapped: splintered, higher on one side where the last wood tore.
    Broken,
}

impl Face {
    pub const ALL: [Face; 2] = [Face::Sawn, Face::Broken];

    pub fn label(self) -> &'static str {
        match self {
            Face::Sawn => "Sawn",
            Face::Broken => "Broken",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Face::Sawn => "sawn",
            Face::Broken => "broken",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.slug() == s)
    }
}

/// What is left of a plant, see [`Wood::remains`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remains {
    /// The whole plant, standing.
    #[default]
    Standing,
    /// The stump left in the ground, with the cut face on top.
    Stump,
    /// The stump, and the rest of the plant lying beside it where it fell.
    Felled,
    /// The trunk and its thick limbs lying on the ground, bare and broken.
    Fallen,
}

impl Remains {
    pub const ALL: [Remains; 4] = [
        Remains::Standing,
        Remains::Stump,
        Remains::Felled,
        Remains::Fallen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Remains::Standing => "Standing",
            Remains::Stump => "Stump",
            Remains::Felled => "Felled",
            Remains::Fallen => "Fallen trunk",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Remains::Standing => "standing",
            Remains::Stump => "stump",
            Remains::Felled => "felled",
            Remains::Fallen => "fallen",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.slug() == s)
    }
}

impl Default for Wood {
    fn default() -> Self {
        Self {
            density: 950.0,
            flexibility: 0.8,
            strength: 55.0,
            bark_base: 0.03,
            bark_top: 0.002,
            bark_falloff: 1.5,
            reaction: 2.0,
            sink: 0.0,
            remains: Remains::Standing,
            cut: 0.4,
            thinnest: 0.15,
            face: Face::Sawn,
            years: 0.0,
        }
    }
}

impl Wood {
    /// Bark thickness, metres, at `height` (0 at the ground, 1 at the top of the plant).
    pub fn bark_thickness(&self, height: f32) -> f32 {
        let fade = (1.0 - height.clamp(0.0, 1.0)).powf(self.bark_falloff.max(0.05));
        (self.bark_top + (self.bark_base - self.bark_top) * fade).max(0.0)
    }

    /// Modulus of elasticity, Pa.
    pub fn stiffness(&self) -> f32 {
        9.0e9 / self.flexibility.max(0.01)
    }

    /// The radius, metres, a round branch needs to carry the bending `moment` (N·m) at
    /// its foot: the stress there, 4M / (π r³), stays a safety margin below the strength.
    pub(crate) fn radius_for(&self, moment: f32) -> f32 {
        (4.0 * moment.max(0.0) * SAFETY / (std::f32::consts::PI * self.strength.max(1.0) * 1.0e6))
            .cbrt()
    }

    /// How sharply, in radians per metre, a round branch of `radius` curves under the
    /// bending `moment` (N·m): M / (E I), with I = π r⁴ / 4.
    pub(crate) fn curvature(&self, moment: f32, radius: f32) -> f32 {
        moment.max(0.0)
            / (self.stiffness() * std::f32::consts::FRAC_PI_4 * radius.powi(4)).max(1e-9)
    }

    /// The bending moment, N·m, that a round branch of `radius` offsets by its reaction
    /// wood: the moment that stresses its surface by `reaction`, π r³ σ / 4.
    pub(crate) fn righting_moment(&self, radius: f32) -> f32 {
        std::f32::consts::FRAC_PI_4 * radius.powi(3) * self.reaction.max(0.0) * 1.0e6
    }

    /// Turns `dir`, the direction a branch grows in, down by what the bending `moment`
    /// does to a stretch of it `step` metres long, as far as the branch does not hold
    /// against it. A branch that already hangs straight down is not bent any further.
    pub(crate) fn sag(&self, dir: Vec3, moment: f32, radius: f32, step: f32) -> Vec3 {
        let moment = moment - self.righting_moment(radius);
        let turn = (self.curvature(moment, radius) * step)
            .min(0.35)
            .min(dir.angle_between(Vec3::NEG_Y) * 0.8);
        match dir.cross(Vec3::NEG_Y).try_normalize() {
            Some(axis) => bevy::math::Quat::from_axis_angle(axis, turn) * dir,
            None => dir,
        }
    }

    /// The height, metres, at which a straight column of this wood and of `radius`
    /// buckles under its own weight (Greenhill): (7.8373 E I / (ρ g A))^⅓, with
    /// I / A = r² / 4 for a round one. Trees stay well below it.
    pub fn buckling_height(&self, radius: f32) -> f32 {
        (7.8373 * self.stiffness() * radius * radius / (4.0 * self.density.max(1.0) * GRAVITY))
            .cbrt()
    }

    /// How much further than ordinary wood the whole plant moves in wind.
    pub(crate) fn wind_scale(&self) -> f32 {
        self.flexibility.clamp(0.1, 10.0).sqrt()
    }
}

/// Leonardo's rule: where a branch forks, the cross-sections of what leaves the fork add
/// up to the cross-section that enters it, r₀ⁿ = Σ rᵢⁿ with n = 2. Measured trees give
/// exponents of roughly 1.8 to 2.3.
pub(crate) const LEONARDO: f32 = 2.0;

/// How a trunk or branch thins from its foot to its tip.
///
/// Up to the first fork it is a beam of even strength (Metzger): what it carries bends
/// it with a moment that grows towards the foot, and the bending stress 4M / (π r³)
/// stays the same if r³ grows in step with the distance to where that load pulls. Past
/// the first fork its cross-section shrinks by what each fork takes away (Leonardo's
/// rule), and each fork takes a share in proportion to the foliage it feeds (the pipe
/// model).
pub(crate) struct Taper {
    /// Where the first child branch (or leaf) leaves, 0 at the foot to 1 at the tip.
    first: f32,
    /// Where the foliage that is carried pulls, 0 to 1.
    centre: f32,
    /// Child branches: where each leaves, and its share of the foliage. Empty if the
    /// foliage leaves evenly from `first` to the tip.
    forks: Vec<(f32, f32)>,
    /// The share of the cross-section that is left at the very tip.
    tip: f32,
}

impl Taper {
    /// A branch whose children leave it at `forks`: where (0 to 1), and how much
    /// foliage each feeds, in any unit.
    pub fn forked(forks: &[(f32, f32)], tip: f32) -> Option<Self> {
        let total: f32 = forks.iter().map(|f| f.1).sum();
        if total <= 0.0 {
            return None;
        }
        let first = forks.iter().map(|f| f.0).fold(1.0, f32::min);
        let centre = forks.iter().map(|f| f.0 * f.1).sum::<f32>() / total;
        Some(Self {
            first,
            centre: centre.max(first + 0.1),
            forks: forks.iter().map(|f| (f.0, f.1 / total)).collect(),
            tip,
        })
    }

    /// A branch that loses its foliage evenly from `first` to the tip.
    pub fn even(first: f32, tip: f32) -> Self {
        Self {
            first,
            centre: (first + 1.0) * 0.5,
            forks: Vec::new(),
            tip,
        }
    }

    /// The radius of the beam of even strength at `t`, as a share of that at the foot.
    fn beam(&self, t: f32) -> f32 {
        ((self.centre - t.min(self.first)) / self.centre).cbrt()
    }

    /// The share of the foliage that is still fed past `t`.
    fn left(&self, t: f32) -> f32 {
        if self.forks.is_empty() {
            1.0 - ((t - self.first) / (1.0 - self.first).max(1e-3)).clamp(0.0, 1.0)
        } else {
            self.forks.iter().filter(|f| f.0 > t).map(|f| f.1).sum()
        }
    }

    /// The radius at `t`, as a share of the radius at the foot.
    pub fn radius(&self, t: f32) -> f32 {
        self.beam(t) * (self.tip + (1.0 - self.tip) * self.left(t)).powf(1.0 / LEONARDO)
    }

    /// The radius of child branch `k` at its foot, as a share of the parent's foot.
    pub fn child(&self, k: usize) -> f32 {
        let share = self.forks.get(k).map_or(0.0, |f| f.1);
        self.beam(1.0) * ((1.0 - self.tip) * share).powf(1.0 / LEONARDO)
    }
}

/// Wraps a trunk or branch in its bark: every radius of `path` grows by the bark
/// thickness at its height (`height` is that of the whole plant), and the result says
/// how far the bark's ridges stand out at each point, for
/// [`MeshData::tube_rough`](crate::meshdata::MeshData::tube_rough).
pub(crate) fn add_bark(wood: &Wood, path: &mut [TubePoint], height: f32) -> Vec<f32> {
    path.iter_mut()
        .map(|point| {
            // Bark never makes up more than a part of a thin twig.
            let bark = wood
                .bark_thickness(point.pos.y / height.max(1e-3))
                .min(point.radius * 0.4);
            point.radius += bark;
            bark * 0.35
        })
        .collect()
}

/// Estimated weight of a plant, kg.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mass {
    /// Trunk, branches and twigs with their bark (or the green stems of a soft plant).
    pub wood: f32,
    /// Leaves, needles, fronds and grass blades.
    pub leaves: f32,
    pub flowers: f32,
    /// Fruits, berries, cones and seed heads.
    pub fruits: f32,
}

impl Mass {
    pub fn total(&self) -> f32 {
        self.wood + self.leaves + self.flowers + self.fruits
    }
}

// ---------------------------------------------------------------------------------------
// Glow
// ---------------------------------------------------------------------------------------

/// Where along a part its glow is strongest. The pattern says where on the surface the
/// light sits; this says how it changes over the plant, which a tiling bark texture
/// cannot: "the trunk glows at the roots", "the twig ends glow".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlowPlace {
    /// The same everywhere.
    #[default]
    Even,
    /// Strongest at the ground, gone above `reach` of the plant's height.
    Base,
    /// Strongest at the top, gone below `1 - reach` of the plant's height.
    Top,
    /// Strongest at the ends that swing furthest in wind: twig tips, blade tips.
    Tips,
}

impl GlowPlace {
    pub const ALL: [GlowPlace; 4] = [
        GlowPlace::Even,
        GlowPlace::Base,
        GlowPlace::Top,
        GlowPlace::Tips,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GlowPlace::Even => "Even",
            GlowPlace::Base => "Towards the ground",
            GlowPlace::Top => "Towards the top",
            GlowPlace::Tips => "Towards the tips",
        }
    }
}

/// The light one group of parts gives off.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glow {
    pub pattern: GlowPattern,
    pub color: Rgb,
    /// How bright: 1 is as bright as a white surface in daylight, more blooms. Written
    /// to glTF as `KHR_materials_emissive_strength`.
    pub strength: f32,
    pub place: GlowPlace,
    /// The share of the plant the glow fades over, for a `place` other than even.
    pub reach: f32,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            pattern: GlowPattern::Off,
            color: [0.35, 1.0, 0.8],
            strength: 3.0,
            place: GlowPlace::Even,
            reach: 0.5,
        }
    }
}

impl Glow {
    pub fn is_on(&self) -> bool {
        self.pattern != GlowPattern::Off && self.strength > 0.0
    }

    /// How much of the glow every vertex of `mesh` gives off, 0 to 1, on a plant
    /// `height` tall; empty when it is the same everywhere.
    ///
    /// It is read off the finished vertices (their height and how far they swing), so
    /// it needs nothing from the builders and is the same function of the plant at
    /// every level of detail.
    pub fn along(&self, mesh: &MeshData, height: f32) -> Vec<f32> {
        self.along_to(mesh, height, furthest_sway(mesh))
    }

    /// [`Glow::along`], with the tips measured against `furthest`, the furthest the
    /// part swings on the plain level (see [`furthest_sway`]).
    pub fn along_to(&self, mesh: &MeshData, height: f32, furthest: f32) -> Vec<f32> {
        if !self.is_on() || self.place == GlowPlace::Even {
            return Vec::new();
        }
        let reach = self.reach.clamp(0.02, 1.0);
        let ramp = |from: f32, to: f32, x: f32| {
            let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        mesh.positions
            .iter()
            .zip(&mesh.wind)
            .map(|(p, wind)| {
                let up = p[1] / height;
                match self.place {
                    GlowPlace::Even => 1.0,
                    GlowPlace::Base => 1.0 - ramp(0.0, reach, up),
                    GlowPlace::Top => ramp(1.0 - reach, 1.0, up),
                    // A part that does not swing has no tips to tell; its top stands in.
                    GlowPlace::Tips if furthest <= 1e-4 => ramp(1.0 - reach, 1.0, up),
                    GlowPlace::Tips => ramp(1.0 - reach, 1.0, wind[1] / furthest),
                }
            })
            .collect()
    }
}

/// The glow breathing: it dims and returns, and the dimming can travel up the plant
/// and run out of step from limb to limb. Viewer and custom shaders only; a plain glTF
/// viewer shows the steady glow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pulse {
    /// Breaths per second.
    pub rate: f32,
    /// How far the glow dims at the low point: 0 is steady, 1 goes dark.
    pub depth: f32,
    /// Waves between the ground and the top: 0 pulses the whole plant at once, more
    /// sends bands of light up it.
    pub travel: f32,
    /// How far limbs are out of step with each other, in breaths; they take the wind
    /// phase their vertices already carry, so a limb pulses as one.
    pub scatter: f32,
}

impl Default for Pulse {
    fn default() -> Self {
        Self {
            rate: 0.25,
            depth: 0.0,
            travel: 0.0,
            scatter: 0.0,
        }
    }
}

/// The parts of a plant that share one glow setting and one [`Look`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlowGroup {
    Wood,
    Leaves,
    Flowers,
    Fruits,
}

impl GlowGroup {
    pub const ALL: [GlowGroup; 4] = [
        GlowGroup::Wood,
        GlowGroup::Leaves,
        GlowGroup::Flowers,
        GlowGroup::Fruits,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GlowGroup::Wood => "Wood and stems",
            GlowGroup::Leaves => "Leaves",
            GlowGroup::Flowers => "Flowers",
            GlowGroup::Fruits => "Fruits and seeds",
        }
    }

    /// The group of the part called `name`.
    pub fn of(name: &str) -> Option<GlowGroup> {
        match name {
            "bark" | "dead wood" | "stems" | "thorns" | "beards" | "twigs" => Some(GlowGroup::Wood),
            "leaves" | "yellowing leaves" | "dead leaves" | "blades" | "fronds" | "needles"
            | "dead needles" | "hairs" | "moss" => Some(GlowGroup::Leaves),
            "flowers" | "umbels" | "petals" | "centres" | "tassels" => Some(GlowGroup::Flowers),
            "fruits" | "seeds" | "cones" | "awns" | "pods" | "beads" => Some(GlowGroup::Fruits),
            _ => None,
        }
    }
}

/// The light a plant gives off, by group of parts. Everything is off by default, and a
/// plant with no glow is built and drawn exactly as before glow existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlantGlow {
    /// Bark and green stems.
    pub wood: Glow,
    /// Leaves, needles, fronds and grass blades.
    pub leaves: Glow,
    /// Petals, blossoms and flower centres.
    pub flowers: Glow,
    /// Fruits, berries, cones and seed heads.
    pub fruits: Glow,
    pub pulse: Pulse,
}

impl PlantGlow {
    /// The glow of the part called `name`.
    pub fn of(&self, name: &str) -> Glow {
        GlowGroup::of(name).map_or_else(Glow::default, |group| *self.group(group))
    }

    pub fn group(&self, group: GlowGroup) -> &Glow {
        match group {
            GlowGroup::Wood => &self.wood,
            GlowGroup::Leaves => &self.leaves,
            GlowGroup::Flowers => &self.flowers,
            GlowGroup::Fruits => &self.fruits,
        }
    }

    pub fn group_mut(&mut self, group: GlowGroup) -> &mut Glow {
        match group {
            GlowGroup::Wood => &mut self.wood,
            GlowGroup::Leaves => &mut self.leaves,
            GlowGroup::Flowers => &mut self.flowers,
            GlowGroup::Fruits => &mut self.fruits,
        }
    }

    pub fn is_on(&self) -> bool {
        [self.wood, self.leaves, self.flowers, self.fruits]
            .iter()
            .any(Glow::is_on)
    }
}

// ---------------------------------------------------------------------------------------
// Look
// ---------------------------------------------------------------------------------------

/// What a colour gradient runs along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Along {
    /// Every leaf, blade, petal and fruit from its own base to its own tip, painted
    /// into its texture. Wood has no picture of a whole part: it changes towards the
    /// ends that swing furthest instead.
    #[default]
    Each,
    /// Up the plant: the top takes the colour.
    Up,
    /// Down the plant: the ground takes the colour.
    Down,
    /// Towards the ends that swing furthest in wind: twig tips, blade tips.
    Tips,
}

impl Along {
    pub const ALL: [Along; 4] = [Along::Each, Along::Up, Along::Down, Along::Tips];

    pub fn label(self) -> &'static str {
        match self {
            Along::Each => "Each part, base to tip",
            Along::Up => "Towards the top",
            Along::Down => "Towards the ground",
            Along::Tips => "Towards the tips",
        }
    }
}

/// A second colour a group of parts turns to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gradient {
    pub color: Rgb,
    /// How much of `color` the far end takes, 0 (none, the default) to 1.
    pub amount: f32,
    pub along: Along,
    /// The share of the part, or of the plant, the change runs over.
    pub reach: f32,
}

impl Default for Gradient {
    fn default() -> Self {
        Self {
            color: [0.95, 0.35, 0.75],
            amount: 0.0,
            along: Along::Each,
            reach: 0.7,
        }
    }
}

impl Gradient {
    pub fn is_on(&self) -> bool {
        self.amount > 0.0
    }
}

/// How the surface of one group of parts differs from a plain plant's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub gradient: Gradient,
    /// A sheen that changes colour with the angle it is seen from, like a beetle's
    /// wing or oil on water: 0 (none) to 1. Written to glTF as
    /// `KHR_materials_iridescence`.
    pub iridescence: f32,
    /// Thickness of the film that makes the sheen, nanometres: it sets which colours
    /// show. About 250 is gold turning blue where the surface turns away, 320 violet
    /// turning pale green, 400 green turning gold and red.
    pub film: f32,
    /// How much light a thin part (leaf, petal, blade) lets through from behind: 0.3
    /// is an ordinary leaf, 0.8 a membrane. Solid parts let none through.
    pub translucency: f32,
    /// Cells drawn between the veins of a leaf, about this many along it; 0 draws
    /// none. With glowing veins the cell walls glow too.
    pub cells: f32,
    /// How leaves and petals are shaped.
    pub form: LeafForm,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            gradient: Gradient::default(),
            iridescence: 0.0,
            film: 400.0,
            translucency: Self::LEAF_TRANSLUCENCY,
            cells: 0.0,
            form: LeafForm::default(),
        }
    }
}

impl Look {
    /// What every thin part let through before it could be set.
    pub const LEAF_TRANSLUCENCY: f32 = 0.3;

    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// What it adds to the picture of a part with `texture`.
    pub fn paint(&self, texture: &TextureSpec) -> Paint {
        let bark = matches!(texture, TextureSpec::Bark { .. });
        let mut paint = Paint::default();
        if self.gradient.is_on() && self.gradient.along == Along::Each && !bark {
            paint.tint = self.gradient.color;
            paint.amount = self.gradient.amount.min(1.0);
            paint.reach = self.gradient.reach;
        }
        if matches!(texture, TextureSpec::Leaf { .. }) && self.cells > 0.0 {
            paint.cells = self.cells;
        }
        paint
    }

    /// How far every vertex of `mesh` has turned to the gradient's colour, 0 to 1, on
    /// a plant `height` tall; empty when no gradient runs along the plant (none at
    /// all, or one painted into the texture).
    ///
    /// Like [`Glow::along`] it is read off the finished vertices.
    pub fn tint(&self, mesh: &MeshData, height: f32, texture: &TextureSpec) -> Vec<f32> {
        self.tint_to(mesh, height, texture, furthest_sway(mesh))
    }

    /// [`Look::tint`], with the tips measured against `furthest`, the furthest the part
    /// swings on the plain level (see [`furthest_sway`]).
    pub fn tint_to(
        &self,
        mesh: &MeshData,
        height: f32,
        texture: &TextureSpec,
        furthest: f32,
    ) -> Vec<f32> {
        let bark = matches!(texture, TextureSpec::Bark { .. });
        let along = match self.gradient.along {
            _ if !self.gradient.is_on() => return Vec::new(),
            Along::Each if bark => Along::Tips,
            Along::Each => return Vec::new(),
            other => other,
        };
        let reach = self.gradient.reach.clamp(0.02, 1.0);
        let ramp = |from: f32, to: f32, x: f32| {
            let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        mesh.positions
            .iter()
            .zip(&mesh.wind)
            .map(|(p, wind)| {
                let up = p[1] / height;
                match along {
                    Along::Down => 1.0 - ramp(0.0, reach, up),
                    // A part that does not swing has no tips to tell; its top stands in.
                    Along::Tips if furthest > 1e-4 => ramp(1.0 - reach, 1.0, wind[1] / furthest),
                    _ => ramp(1.0 - reach, 1.0, up),
                }
            })
            .collect()
    }
}

/// The look of a plant, by group of parts. The default is plain, and a plain plant is
/// built and drawn exactly as before looks existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlantLook {
    /// Bark and green stems.
    pub wood: Look,
    /// Leaves, needles, fronds and grass blades.
    pub leaves: Look,
    /// Petals, blossoms and flower centres.
    pub flowers: Look,
    /// Fruits, berries, cones and seed heads.
    pub fruits: Look,
    /// How much the inside of the crown is darkened in the light from the sky, 0 to 1:
    /// each place takes the share of the sky that the leaves above and around it leave
    /// open, and ambient light is multiplied by it. 0 lights the inside as the outside.
    pub crown_shade: f32,
}

impl PlantLook {
    /// The look of the part called `name`.
    pub fn of(&self, name: &str) -> Look {
        let mut look = GlowGroup::of(name).map_or_else(Look::default, |group| *self.group(group));
        // A pine's twigs stay grey where its limbs and trunk turn orange.
        if name == "twigs" {
            look.gradient = Gradient::default();
        }
        look
    }

    pub fn group(&self, group: GlowGroup) -> &Look {
        match group {
            GlowGroup::Wood => &self.wood,
            GlowGroup::Leaves => &self.leaves,
            GlowGroup::Flowers => &self.flowers,
            GlowGroup::Fruits => &self.fruits,
        }
    }

    pub fn group_mut(&mut self, group: GlowGroup) -> &mut Look {
        match group {
            GlowGroup::Wood => &mut self.wood,
            GlowGroup::Leaves => &mut self.leaves,
            GlowGroup::Flowers => &mut self.flowers,
            GlowGroup::Fruits => &mut self.fruits,
        }
    }

    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

// ---------------------------------------------------------------------------------------
// Generated plants
// ---------------------------------------------------------------------------------------

/// How a part's surface is shaded.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialSpec {
    pub texture: TextureSpec,
    pub roughness: f32,
    /// Thin parts (leaves, petals, blades) are drawn on both sides and let light through.
    pub thin: bool,
    /// The light it gives off. Builders leave it off; `grow` sets it from the plant's
    /// [`PlantGlow`] by the part's name.
    pub glow: Glow,
    /// Its gradient, sheen and translucency, set by `grow` in the same way from the
    /// plant's [`PlantLook`].
    pub look: Look,
}

impl MaterialSpec {
    /// What its look paints over its texture.
    pub fn paint(&self) -> Paint {
        self.look.paint(&self.texture)
    }

    /// How much light it lets through from behind. Voxels stand for leaves, and let
    /// light through as they do.
    pub fn translucency(&self) -> f32 {
        if self.thin || matches!(self.texture, TextureSpec::Voxels(_)) {
            self.look.translucency.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// One mesh with one material: the bark, the leaves, the petals…
#[derive(Clone, Debug)]
pub struct Part {
    pub name: &'static str,
    pub mesh: MeshData,
    pub material: MaterialSpec,
}

/// How strongly a plant gives in to wind of strength 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindResponse {
    /// How far the top is pushed over, as a fraction of the plant's height.
    pub bend: f32,
    /// Amplitude of the swaying of branches, as a fraction of the plant's height.
    pub sway: f32,
    /// Amplitude of leaf flutter, metres.
    pub flutter: f32,
    /// How fast it sways, next to a plant that follows every rise and fall of the wind:
    /// 1 for most, less for one so slender or top-heavy that it swings at its own,
    /// slower pace.
    #[serde(default = "WindResponse::follows")]
    pub rate: f32,
    /// Whether its branches swing about the limbs they grow from (trees and bushes)
    /// instead of every part about the ground (grass, flowers, fronds).
    #[serde(default)]
    pub limbs: bool,
}

impl WindResponse {
    fn follows() -> f32 {
        1.0
    }
}

#[derive(Clone, Debug)]
pub struct Plant {
    pub spec: PlantSpec,
    pub parts: Vec<Part>,
    /// Metres from the ground to the top.
    pub height: f32,
    /// Largest horizontal distance from the root.
    pub radius: f32,
    pub wind: WindResponse,
    /// Estimated weight of the plant, by kind of part.
    pub mass: Mass,
    /// A voxel level's voxels as bricks, for a renderer that traces them; `None` on
    /// every other level.
    pub bricks: Option<std::sync::Arc<Bricks>>,
    /// The centre and radius of every ring of every limb of bark, limb by limb, for
    /// [`Plant::collision`].
    pub(crate) wood: Vec<Vec<(Vec3, f32)>>,
    /// Where a felled or fallen plant lies, for its levels of detail.
    pub(crate) pose: Option<remains::Pose>,
    /// The names of the parts the plant's season took off (see [`season`]); empty in
    /// summer.
    pub season_took: Vec<&'static str>,
    /// The light in the crown of the full plant in summer, which shades its lower
    /// levels in every season; kept only outside summer and with crown shade.
    pub(crate) summer_crown: Option<SummerCrown>,
}

/// [`Plant::summer_crown`].
#[derive(Clone)]
pub(crate) struct SummerCrown(std::sync::Arc<light::Canopy>);

impl std::fmt::Debug for SummerCrown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SummerCrown")
    }
}

impl Plant {
    /// This plant (which has to be the full one) at a lower level of detail. Its size,
    /// weight and bending in the wind stay those of the full plant, so levels can be
    /// swapped unnoticed.
    pub fn at_lod(&self, lod: &Lod) -> Plant {
        if lod.is_full() {
            return self.clone();
        }
        let mut level = Plant {
            height: self.height,
            radius: self.radius,
            mass: self.mass,
            ..grow(&self.spec, lod, Some(self.height), self.pose)
        };
        // Every level is shaded by the crown of the full plant: in winter too, so
        // that the shade on what stays is the summer's, as its shape is.
        match &self.summer_crown {
            Some(SummerCrown(canopy)) => level.shade_crown(canopy),
            None => {
                if let Some(canopy) = self.crown() {
                    level.shade_crown(&canopy);
                }
            }
        }
        level.lay_season();
        level
    }

    /// Lays the plant's season on its finished parts (see [`season`]): pictures in
    /// the season's colours, and what it takes off left out. Every part that stays
    /// keeps its mesh.
    fn lay_season(&mut self) {
        let seasons = self.spec.params.seasons();
        if seasons.is_summer() {
            return;
        }
        let kind = self.spec.kind();
        let mut took = Vec::new();
        self.parts.retain_mut(|part| {
            match seasons.change(kind, part.name, &part.material.texture) {
                season::Change::Keep => true,
                season::Change::Paint(texture) => {
                    part.material.texture = texture;
                    true
                }
                season::Change::Drop => {
                    took.push(part.name);
                    false
                }
            }
        });
        self.season_took = took;
    }

    /// The light in the crown, from the foliage of this plant; `None` when the plant
    /// has no crown shade or no foliage.
    fn crown(&self) -> Option<light::Canopy> {
        if self.spec.params.look().crown_shade <= 0.0 {
            return None;
        }
        let mut foliage = Vec::new();
        for part in self.parts.iter().filter(|p| p.material.thin) {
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
        (!foliage.is_empty()).then(|| light::Canopy::new(&foliage, |_| false))
    }

    /// Sets how much sky light reaches every vertex past `canopy`, see
    /// [`PlantLook::crown_shade`].
    fn shade_crown(&mut self, canopy: &light::Canopy) {
        let strength = self.spec.params.look().crown_shade.clamp(0.0, 1.0);
        for part in &mut self.parts {
            part.mesh.shade = part
                .mesh
                .positions
                .iter()
                .map(|p| 1.0 - strength * (1.0 - canopy.light_at(Vec3::from_array(*p))))
                .collect();
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    pub fn vertex_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.positions.len()).sum()
    }
}

/// Collects the parts of a plant while it is generated.
#[derive(Default)]
pub(crate) struct Builder {
    parts: Vec<Part>,
    lod: Lod,
    /// Fruits and stalks asked for so far, see [`Builder::keeps_whole`].
    wholes: u32,
    /// Twigs asked for so far, see [`Builder::keeps_twig`]; 0 for plants without any.
    twigs: u32,
    /// While set, what is built is thrown away, see [`Builder::mute`].
    muted: bool,
    scrap: MeshData,
    /// The plant's look, for the shaping of its leaves.
    look: PlantLook,
    /// The longest a leaf may be grown to at a lower level of detail, if there is a
    /// limit, see [`LONGEST_LEAF`].
    longest_leaf: Option<f32>,
    /// The cards that stand in for whole small branches at this level, see
    /// [`cards`].
    cards: Option<std::sync::Arc<cards::Plan>>,
    /// Whether voxels stand in for the same at this level, see [`voxels`]: the
    /// clusters are left out, and the voxels added once the plant is grown.
    voxels: bool,
    /// While set, the triangles of every cluster are noted for the cards.
    recording: Option<cards::Recording>,
    /// Clusters begun so far, see [`Builder::begin_cluster`].
    clusters: u32,
    /// Parts of one name with different materials are kept apart (a recipe's axes may
    /// each have a bark of their own). Off, a name has the material it was first given.
    split: bool,
}

/// The longest a leaf of a tree is grown to for a lower level of detail, as a share of
/// the full tree's height. However a leaf at the very top bends, it then ends no more
/// than this above the full plant, which is what
/// `levels_of_detail_are_the_same_plant_with_less` allows. Bushes have none: their
/// leaves are a large share of their height to begin with, and sit lower.
const LONGEST_LEAF: f32 = 0.25;

impl Builder {
    /// The mesh of the part called `name`, created with `material` on first use.
    pub fn part(
        &mut self,
        name: &'static str,
        material: impl FnOnce() -> MaterialSpec,
    ) -> &mut MeshData {
        if self.muted {
            return &mut self.scrap;
        }
        let found = if self.split {
            let wanted = material();
            match self
                .parts
                .iter()
                .position(|p| p.name == name && p.material == wanted)
            {
                Some(i) => i,
                None => self.new_part(name, wanted),
            }
        } else {
            match self.parts.iter().position(|p| p.name == name) {
                Some(i) => i,
                None => self.new_part(name, material()),
            }
        };
        &mut self.parts[found].mesh
    }

    fn new_part(&mut self, name: &'static str, material: MaterialSpec) -> usize {
        let mut thinning = self.lod.thinning(name, self.twigs > 0);
        if let Some(longest) = self.longest_leaf {
            thinning.longest = longest;
        }
        self.parts.push(Part {
            name,
            mesh: MeshData {
                thinning,
                form: self.look.of(name).form,
                ..MeshData::default()
            },
            material,
        });
        self.parts.len() - 1
    }

    /// Whether the next fruit or stalk of grass is built at this level of detail.
    /// These can't grow to make up for the missing ones, so fewer of them go than of
    /// the leaves.
    pub fn keeps_whole(&mut self) -> bool {
        let i = self.wholes;
        self.wholes += 1;
        self.lod.keep >= 1.0 || (i as f32 * 0.618_034 + 0.5).fract() < self.lod.keep.sqrt()
    }

    /// Whether the next twig (a branch of the last order, with the leaves on it) is
    /// built at this level of detail. A plant has to ask before it builds its first
    /// leaf. `bare` twigs carry nothing that could thin out in their place, so more of
    /// them go.
    pub fn keeps_twig(&mut self, bare: bool) -> bool {
        let i = self.twigs;
        self.twigs += 1;
        let share = if bare {
            self.lod.keep
        } else {
            self.lod.twig_share()
        };
        self.lod.keep >= 1.0 || (i as f32 * 0.618_034 + 0.25).fract() < share
    }

    /// Throws away what is built until it is called again with `false`. This is how a
    /// whole stalk with all that sits on it is left out of a level of detail: it is
    /// still grown, so the random numbers (and with them the rest of the plant) stay
    /// the same.
    /// Whether this is the full plant, the level nothing is left out of.
    pub fn is_full(&self) -> bool {
        self.lod.is_full()
    }

    pub fn mute(&mut self, muted: bool) {
        self.muted = muted;
        self.scrap = MeshData::default();
    }
}

/// The furthest any vertex of `mesh` swings: what glow and gradients towards the tips
/// measure against.
pub fn furthest_sway(mesh: &MeshData) -> f32 {
    mesh.wind.iter().map(|w| w[1]).fold(0.0f32, f32::max)
}

pub(crate) fn bark_material(style: BarkStyle, color: Rgb, seed: u32) -> MaterialSpec {
    MaterialSpec {
        texture: TextureSpec::Bark { style, color, seed },
        roughness: style.roughness(),
        thin: false,
        glow: Glow::default(),
        look: Look::default(),
    }
}

pub(crate) fn leaf_material(shape: LeafShape, color: Rgb, accent: Rgb, spray: u32) -> MaterialSpec {
    MaterialSpec {
        texture: TextureSpec::Leaf {
            shape,
            color,
            accent,
            spray,
        },
        roughness: 0.62,
        thin: true,
        glow: Glow::default(),
        look: Look::default(),
    }
}

/// Scales a count by the detail setting, never below `min`.
pub(crate) fn detailed(count: f32, detail: f32, min: u32) -> u32 {
    ((count * detail).round() as u32).max(min)
}

/// One level of detail of a plant, in the manner of SpeedTree: every level is the same
/// plant with the same branches, but a lower one has fewer faces around its branches and
/// only some of its leaves, each of them bigger so the crown stays as full.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lod {
    /// Multiplies the faces around branches, stems and fruits and the segments along
    /// leaves; 1 is the full mesh.
    pub mesh: f32,
    /// Share of the leaves, needles, blades and blossoms that are kept; 1 keeps all.
    pub keep: f32,
    /// The level is meant to be shown while the plant is at least this tall on screen,
    /// as a share of the screen's height; below it the next level takes over (or, for
    /// the last level, the plant is no longer drawn).
    pub screen_height: f32,
    /// How far the mesh simplifier may move the surface while it takes triangles out,
    /// as a share of the plant's height; 0 leaves the mesh as it was built.
    #[serde(default)]
    pub simplify: f32,
    /// How many orders of branches up from the twigs are drawn as cards: 0 draws the
    /// plant as built, 1 draws every branch that carries twigs as its wood with a card
    /// or two showing all it carries, 2 does so one order further down. Trees, bushes
    /// and conifers only (a conifer's branches off the trunk, whatever the depth).
    #[serde(default)]
    pub cards: u32,
    /// Draws what `cards` picks as solid voxels on a grid instead of cards.
    #[serde(default)]
    pub voxels: bool,
    /// A conifer with cards draws each ring of branches as one cluster, its cards fixed
    /// to the trunk, instead of each branch: a fifth of the triangles, for far away.
    /// Voxels stay with the branches. Off in every level [`Lod::levels_for`] makes.
    #[serde(default)]
    pub rings: bool,
}

impl Default for Lod {
    fn default() -> Self {
        Self::FULL
    }
}

/// Share of the screen's height the simplifier may move a surface by.
const SIMPLIFY_SCREEN_SHARE: f32 = 0.5 / 1080.0;

impl Lod {
    /// The plant as [`generate`] builds it.
    pub const FULL: Lod = Lod {
        mesh: 1.0,
        keep: 1.0,
        screen_height: 0.0,
        simplify: 0.0,
        cards: 0,
        voxels: false,
        rings: false,
    };

    /// `count` levels (1 to 6) from the full plant down to one with about an eighth of
    /// its leaves, evenly spaced in between.
    pub fn levels(count: usize) -> Vec<Lod> {
        let count = count.clamp(1, 6);
        (0..count)
            .map(|i| {
                let t = if count > 1 {
                    i as f32 / (count - 1) as f32
                } else {
                    0.0
                };
                Lod {
                    mesh: 1.0 - 0.65 * t,
                    keep: 0.12f32.powf(t),
                    screen_height: if i + 1 == count {
                        0.01
                    } else {
                        0.5 * 0.4f32.powi(i as i32)
                    },
                    // Half a pixel of a 1080 pixel screen at the largest the level is
                    // shown, which is where the level before it stops.
                    simplify: if i == 0 {
                        0.0
                    } else {
                        SIMPLIFY_SCREEN_SHARE / (0.5 * 0.4f32.powi(i as i32 - 1))
                    },
                    cards: 0,
                    voxels: false,
                    rings: false,
                }
            })
            .collect()
    }

    /// [`Lod::levels`], with the last two levels drawing the small branches of trees,
    /// bushes and conifers as cards when `cards` is set: the one before the last those that
    /// carry twigs, the last one bigger branches, as virtual geometry draws ever larger
    /// clusters further away. The first level is always the full plant, so with two
    /// levels only the last has cards, of the branches that carry twigs.
    pub fn levels_with(count: usize, cards: bool) -> Vec<Lod> {
        Self::levels_for(count, cards, false)
    }

    /// [`Lod::levels_with`], with the last level drawing the small branches of trees,
    /// bushes and conifers as voxels when `voxels` is set, as many orders up as cards
    /// would. With one level only, there is nothing to put voxels in.
    pub fn levels_for(count: usize, cards: bool, voxels: bool) -> Vec<Lod> {
        let mut levels = Self::levels(count);
        let count = levels.len();
        for (i, lod) in levels.iter_mut().enumerate().skip(1) {
            let depth = ((i + 3).saturating_sub(count)).min(2).min(i) as u32;
            if voxels && i + 1 == count {
                lod.cards = depth.max(1);
                lod.voxels = true;
            } else if cards {
                lod.cards = depth;
            }
        }
        levels
    }

    pub fn is_full(&self) -> bool {
        self.mesh >= 1.0 && self.keep >= 1.0 && self.simplify <= 0.0 && self.cards == 0
    }

    /// Share of the twigs that is kept: thinning a crown takes twigs and leaves alike.
    fn twig_share(&self) -> f32 {
        self.keep.clamp(0.0, 1.0).powf(0.4)
    }

    /// How the part called `name` is thinned out at this level. Where whole twigs are
    /// left out as well (`twigs`), more of the leaves stay on the others.
    fn thinning(&self, name: &str, twigs: bool) -> Thinning {
        if self.is_full() {
            return Thinning::default();
        }
        let keep = if twigs {
            self.keep / self.twig_share()
        } else {
            self.keep
        };
        match name {
            "leaves" | "yellowing leaves" | "dead leaves" | "needles" | "dead needles"
            | "flowers" => Thinning::fewer(self.mesh, keep, self.keep, false),
            // Bristles and moss are slivers like grass: fewer and wider.
            "blades" | "hairs" | "moss" => Thinning::fewer(self.mesh, keep, self.keep, true),
            // Petals, fronds and seed heads are few and each one shows: they only get
            // coarser.
            _ => Thinning::coarse(self.mesh),
        }
    }
}

/// Builds the plant described by `spec`.
pub fn generate(spec: &PlantSpec) -> Plant {
    // The plant at its age; every level of detail is grown from this.
    let aged;
    let spec = match spec.params.aged(spec.seed) {
        std::borrow::Cow::Borrowed(_) => spec,
        std::borrow::Cow::Owned(params) => {
            aged = PlantSpec {
                params,
                ..spec.clone()
            };
            &aged
        }
    };
    let mut plant = grow(spec, &Lod::FULL, None, None);
    // The crown shades the plant as it stands in summer, whatever the season.
    if let Some(canopy) = plant.crown() {
        plant.shade_crown(&canopy);
    }
    if !plant.spec.params.seasons().is_summer() {
        // Still the summer plant: its crown shades the lower levels.
        plant.summer_crown = plant.crown().map(|c| SummerCrown(std::sync::Arc::new(c)));
        plant.lay_season();
        // What the season took off weighs nothing now.
        plant.mass = weigh(&plant.spec, &plant.parts);
    }
    plant
}

/// Builds one level of detail of the plant described by `spec`, see [`Plant::at_lod`].
pub fn generate_lod(spec: &PlantSpec, lod: &Lod) -> Plant {
    generate(spec).at_lod(lod)
}

/// Every level of [`Lod::levels`], the full plant first.
pub fn generate_lods(spec: &PlantSpec, count: usize) -> Vec<(Lod, Plant)> {
    let full = generate(spec);
    Lod::levels(count)
        .into_iter()
        .map(|lod| (lod, full.at_lod(&lod)))
        .collect()
}

/// Grows the plant of `spec` into `builder`, and says how it gives in to the wind.
fn build(spec: &PlantSpec, rng: &mut Rng, builder: &mut Builder) -> WindResponse {
    let detail = spec.detail.clamp(0.2, 3.0);
    match &spec.params {
        PlantParams::Grass(p) => grass::build(p, detail, rng, builder),
        PlantParams::Flower(p) => flower::build(p, detail, rng, builder),
        PlantParams::Bush(p) | PlantParams::Tree(p) => {
            woody::build(p, detail, spec.seed, rng, builder)
        }
        PlantParams::Conifer(p) => conifer::build(p, detail, spec.seed, rng, builder),
        PlantParams::Palm(p) => frond::build_palm(p, detail, spec.seed, rng, builder),
        PlantParams::Fern(p) => frond::build_fern(p, detail, rng, builder),
        PlantParams::Recipe(p) => recipe::build(p, detail, spec.seed, rng, builder),
    }
}

/// One level of the plant of `spec`. A lower level gets the full plant's height and,
/// if it was felled or has fallen, where it lies.
fn grow(
    spec: &PlantSpec,
    lod: &Lod,
    full_height: Option<f32>,
    pose: Option<remains::Pose>,
) -> Plant {
    // Remains have no cards or voxels: those are drawn for a standing crown.
    if spec.params.remains() != Remains::Standing {
        let lod = Lod {
            cards: 0,
            voxels: false,
            ..*lod
        };
        return grow_with(spec, &lod, full_height, None, None, pose);
    }
    if !(spec.kind().has_cards() && lod.cards > 0) {
        return grow_with(spec, lod, full_height, None, None, None);
    }
    // The level as it would be without cards or voxels. What stays of the branches is
    // drawn as there, with its glow and gradient towards the tips measured against
    // the twigs the cards or voxels take the place of.
    let plain = grow_with(
        spec,
        &Lod {
            cards: 0,
            voxels: false,
            rings: false,
            ..*lod
        },
        full_height,
        None,
        None,
        None,
    );
    if !lod.voxels {
        return grow_with(spec, lod, full_height, None, Some(&plain), None);
    }
    // The voxels stand in for the clusters' branches and leaves, so they may take
    // most of the triangles those take at this level, and no more.
    let without = grow_with(spec, lod, full_height, Some(None), None, None);
    let budget = plain
        .triangle_count()
        .saturating_sub(without.triangle_count())
        * 3
        / 4;
    match voxels::plan(spec, lod.cards, budget, &without) {
        Some(plan) => grow_with(spec, lod, full_height, Some(Some(plan)), Some(&plain), None),
        None => plain,
    }
}

/// [`grow`]: with `voxels`, leaving out the clusters' branches and leaves, and
/// drawing the voxels given instead, if any; with `plain`, measuring glow and
/// gradients towards the tips against that level's parts; with `pose`, laying what
/// fell where the full plant's lies.
fn grow_with(
    spec: &PlantSpec,
    lod: &Lod,
    full_height: Option<f32>,
    voxels: Option<Option<std::sync::Arc<voxels::Plan>>>,
    plain: Option<&Plant>,
    pose_given: Option<remains::Pose>,
) -> Plant {
    let pose = pose_given;
    // Remains are grown standing first, as tall as the full plant stood.
    let remains = spec.params.remains();
    let full_height = match pose {
        Some(pose) => Some(pose.standing),
        None if remains != Remains::Standing => None,
        None => full_height,
    };
    let mut rng = Rng::new(spec.seed as u64 ^ ((spec.kind() as u64) << 40));
    let mut builder = Builder {
        lod: *lod,
        look: *spec.params.look(),
        longest_leaf: {
            let tree = match (&spec.params, full_height) {
                (PlantParams::Tree(_) | PlantParams::Recipe(_), Some(height)) => {
                    Some(height * LONGEST_LEAF)
                }
                _ => None,
            };
            // A clipped plant's leaves stay near its surface at every level.
            match &spec.params {
                PlantParams::Tree(p) | PlantParams::Bush(p) if p.clip.on() => {
                    let clipped = p.leaf_size * hedge::CLIPPED_LEAF_GROWTH;
                    Some(tree.map_or(clipped, |tree| tree.min(clipped)))
                }
                _ => tree,
            }
        },
        cards: (spec.kind().has_cards() && lod.cards > 0 && !lod.voxels)
            .then(|| cards::plan(spec, lod.cards, lod.rings))
            .flatten(),
        voxels: voxels.is_some(),
        split: matches!(spec.params, PlantParams::Recipe(_)),
        ..Builder::default()
    };
    let wind = build(spec, &mut rng, &mut builder);
    let bricks = match &voxels {
        Some(Some(plan)) => Some(std::sync::Arc::new(plan.bricks())),
        _ => None,
    };
    if let Some(Some(plan)) = voxels {
        let mut mesh = MeshData::default();
        plan.emit(&mut mesh);
        builder.parts.push(Part {
            name: voxels::PART,
            mesh,
            material: voxels::material(plan.palette.clone()),
        });
    }
    let mut parts: Vec<Part> = builder
        .parts
        .into_iter()
        .filter(|p| !p.mesh.is_empty())
        .collect();
    let mut height = 0.0f32;
    let mut radius = 0.0f32;
    for part in &parts {
        for p in &part.mesh.positions {
            let p = Vec3::from_array(*p);
            height = height.max(p.y);
            radius = radius.max(p.x.hypot(p.z));
        }
    }
    let mut height = full_height.unwrap_or(height).max(0.01);
    let mut wind = wind;
    if matches!(
        spec.params,
        PlantParams::Bush(_) | PlantParams::Tree(_) | PlantParams::Palm(_) | PlantParams::Recipe(_)
    ) {
        // Trees, bushes, palms and recipe plants work out in metres how far the wind moves them.
        wind.bend /= height;
        wind.sway /= height;
    }
    let anchors: Vec<Anchor> = if lod.simplify > 0.0 {
        parts
            .iter()
            .flat_map(|p| p.mesh.anchors().iter().copied())
            .collect()
    } else {
        Vec::new()
    };
    // The limbs, for collision shapes; optimizing the meshes forgets them.
    let mut wood: Vec<Vec<(Vec3, f32)>> = parts
        .iter()
        .filter(|p| matches!(p.material.texture, TextureSpec::Bark { .. }))
        .flat_map(|p| p.mesh.tube_paths().map(<[_]>::to_vec))
        .collect();
    for part in &mut parts {
        part.mesh.bake_bend(height);
        // A lower level loses the triangles that can't be told apart at its distance.
        // Leaves and petals are a few triangles under a picture each; taking any out
        // would change their outline.
        // Voxels are as coarse as they are meant to be already.
        if !part.material.thin && part.name != voxels::PART {
            part.mesh.simplify(lod.simplify * height, &anchors);
        }
        // Every level is reordered for the graphics card once its vertices are final.
        // Remains are cut first, which needs the tubes the reordering forgets.
        if remains == Remains::Standing {
            part.mesh.optimize();
        }
        let furthest = plain
            .and_then(|plain| plain.parts.iter().find(|p| p.name == part.name))
            .map_or_else(|| furthest_sway(&part.mesh), |p| furthest_sway(&p.mesh));
        part.material.glow = spec.params.glow().of(part.name);
        part.mesh.glow = part.material.glow.along_to(&part.mesh, height, furthest);
        part.material.look = spec.params.look().of(part.name);
        // Cards and voxels stand in for leaves, and let as much light through.
        if part.name == voxels::PART || part.name == cards::PART {
            part.material.look.translucency = spec.params.look().of("leaves").translucency;
        }
        part.mesh.tint =
            part.material
                .look
                .tint_to(&part.mesh, height, &part.material.texture, furthest);
    }
    let mut pose = None;
    if let Some(w) = spec.params.wood().filter(|_| remains != Remains::Standing) {
        let cut = remains::cut(parts, wood, w, spec.seed, height, pose_given);
        (parts, wood, pose) = (cut.parts, cut.wood, Some(cut.pose));
        for part in &mut parts {
            part.mesh.optimize();
        }
        // What is left lies or stands still in the wind.
        wind = WindResponse {
            bend: 0.0,
            sway: 0.0,
            flutter: 0.0,
            rate: 1.0,
            limbs: false,
        };
        // Its size is what it is now: lying, it is not as tall.
        (height, radius) = (0.0, 0.0);
        for part in &parts {
            for p in &part.mesh.positions {
                height = height.max(p[1]);
                radius = radius.max(p[0].hypot(p[2]));
            }
        }
        height = height.max(0.01);
    }
    let mass = weigh(spec, &parts);
    Plant {
        spec: spec.clone(),
        parts,
        height,
        radius,
        wind,
        mass,
        bricks,
        wood,
        pose,
        season_took: Vec::new(),
        summer_crown: None,
    }
}

/// What the parts of a plant of `spec` weigh, by kind of part.
fn weigh(spec: &PlantSpec, parts: &[Part]) -> Mass {
    let wood_density = match &spec.params {
        PlantParams::Bush(p) | PlantParams::Tree(p) => p.wood.density,
        PlantParams::Conifer(p) => p.wood.density,
        PlantParams::Palm(p) => p.wood.density,
        PlantParams::Recipe(p) => p.wood.density,
        _ => GREEN_KG_PER_M3,
    };
    let leaf_kg_per_m2 = match &spec.params {
        PlantParams::Conifer(_) => NEEDLE_KG_PER_M2,
        PlantParams::Palm(_) => FROND_KG_PER_M2,
        _ => LEAF_KG_PER_M2,
    };
    let mut mass = Mass::default();
    for part in parts {
        let volume = part.mesh.volume;
        let area = if part.material.thin {
            part.mesh.area()
        } else {
            0.0
        };
        match part.material.texture {
            _ if part.name == "cones" => mass.fruits += volume * CONE_KG_PER_M3,
            _ if part.name == "seeds" => mass.fruits += volume * SEED_HEAD_KG_PER_M3,
            // Bristles and plumes are part of the seed heads.
            _ if part.name == "awns" => mass.fruits += area * LEAF_KG_PER_M2 * 0.5,
            _ if part.name == "pods" => mass.fruits += volume * organs::POD_KG_PER_M3,
            TextureSpec::Bark { .. } | TextureSpec::Deadwood { .. } => {
                mass.wood += volume * wood_density
            }
            TextureSpec::Leaf { .. } | TextureSpec::Blade { .. } => {
                mass.leaves += area * leaf_kg_per_m2 + volume * GREEN_KG_PER_M3
            }
            TextureSpec::Petal { .. }
            | TextureSpec::Blossom { .. }
            | TextureSpec::Centre { .. } => {
                mass.flowers += area * FLOWER_KG_PER_M2 + volume * GREEN_KG_PER_M3 * 0.5
            }
            TextureSpec::Fruit { .. } => mass.fruits += volume * FRUIT_KG_PER_M3,
            // What cards show is weighed with the full plant, see `Plant::at_lod`.
            TextureSpec::Cards(_) | TextureSpec::Voxels(_) => {}
            // A cut face is the end of wood that is weighed already.
            TextureSpec::EndGrain { .. } => {}
        }
    }
    mass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_sections_add_up_at_every_fork() {
        let forks = [(0.3, 2.0), (0.5, 5.0), (0.5, 1.0), (0.8, 3.0)];
        let taper = Taper::forked(&forks, 0.03).unwrap();
        let area = |r: f32| r.powf(LEONARDO);
        // Each fork takes from the branch what its children get.
        for t in [0.3, 0.5, 0.8] {
            let children: f32 = (0..forks.len())
                .filter(|&k| forks[k].0 == t)
                .map(|k| area(taper.child(k)))
                .sum();
            let lost = area(taper.radius(t - 1e-4)) - area(taper.radius(t + 1e-4));
            assert!(
                (lost - children).abs() < 5e-4,
                "at {t}: {lost} vs {children}"
            );
        }
        // All children and the tip together are the branch below its first fork.
        let children: f32 = (0..forks.len()).map(|k| area(taper.child(k))).sum();
        let below = area(taper.radius(0.3 - 1e-6));
        let tip = area(taper.radius(1.0));
        assert!((children + tip - below).abs() < 5e-4);
        // The thicker child is the one that feeds more foliage.
        assert!(taper.child(1) > taper.child(3) && taper.child(3) > taper.child(2));
    }

    #[test]
    fn the_bare_part_of_a_branch_is_a_beam_of_even_strength() {
        let taper = Taper::forked(&[(0.4, 1.0), (0.8, 1.0)], 0.03).unwrap();
        // The load pulls at 0.6; r³ grows in step with the distance to there.
        let cube = |t: f32| taper.radius(t).powi(3);
        assert!((cube(0.0) - 1.0).abs() < 1e-5);
        assert!((cube(0.3) - 0.5).abs() < 1e-4);
        assert!((cube(0.15) - 0.75).abs() < 1e-4);
        // A twig thins all the way to its tip, and never to nothing.
        let twig = Taper::even(0.25, 0.03);
        let radii: Vec<f32> = (0..=20).map(|i| twig.radius(i as f32 / 20.0)).collect();
        assert!(radii.windows(2).all(|w| w[1] <= w[0]));
        assert!(radii[20] > 0.1 && radii[20] < 0.25);
    }

    #[test]
    fn shoots_are_arranged_by_their_phyllotaxis() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let turn = |a: Phyllotaxis, k| a.place(k, false);
        // Opposite: pairs share a place and face each other; pairs are 90° apart.
        assert_eq!(
            turn(Phyllotaxis::Opposite, 2).0,
            turn(Phyllotaxis::Opposite, 3).0
        );
        assert!(
            (turn(Phyllotaxis::Opposite, 3).1 - turn(Phyllotaxis::Opposite, 2).1 - PI).abs() < 1e-5
        );
        assert!(
            (turn(Phyllotaxis::Opposite, 2).1 - turn(Phyllotaxis::Opposite, 0).1 - FRAC_PI_2).abs()
                < 1e-5
        );
        // Two rows: alternating sides of the level plane, except on an upright stem.
        assert_eq!(turn(Phyllotaxis::TwoRanked, 3), (3, 3.0 * PI, true));
        assert!(!Phyllotaxis::TwoRanked.place(3, true).2);
        // Spiral: the golden angle, 137.5°.
        let golden = turn(Phyllotaxis::Spiral, 1).1.to_degrees();
        assert!((golden - 137.5).abs() < 0.05);
    }

    #[test]
    fn a_column_buckles_at_greenhills_height() {
        // (7.8373 · 9 GPa · r² / (4 · 900 kg/m³ · g))^⅓ with r = 0.25 m.
        let oak = Wood {
            density: 900.0,
            flexibility: 1.0,
            ..Wood::default()
        };
        let height = oak.buckling_height(0.25);
        assert!((height - 49.98).abs() < 0.2, "{height}");
        // Twice as thick stands 2^⅔ times as tall.
        let ratio = oak.buckling_height(0.5) / height;
        assert!((ratio - 2f32.powf(2.0 / 3.0)).abs() < 1e-3);
    }
}
