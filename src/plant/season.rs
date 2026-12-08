//! Seasons: the same plant in summer, autumn and winter.
//!
//! A season never changes how a plant grows. The plant is grown as in summer, with the
//! same random numbers, and the season is laid on the finished parts afterwards:
//!
//! - **Autumn** turns the colours of the leaves (and of grass, ferns and the stems of
//!   herbs), and the blossoms are over. Every part that stays keeps its mesh: a glTF
//!   file of the autumn plant draws the summer one's geometry, vertex for vertex.
//! - **Winter** takes the leaves, blossoms and most fruits off a plant that sheds them
//!   ([`LeafHabit::Deciduous`]): those parts are left out whole, and every other part
//!   keeps its mesh. Herbs, grass and ferns ([`LeafHabit::Withering`]) stand on dry and
//!   pale, with their flowers gone. Evergreens stay as they are.
//!
//! Cards and voxels show what the season leaves: a card keeps its place and shape and
//! its picture is drawn in the season's colours, without what the season took off.
//! Voxels keep their cubes, which stand for the twigs as well as the leaves; their
//! palette takes the season's colours, and a bare plant's the colour of its bark.
//!
//! So a summer, an autumn and a winter file can share one buffer of geometry
//! (`export --seasons`).

use serde::{Deserialize, Serialize};

use super::{GlowGroup, PlantKind, PlantParams, cards, voxels};
use crate::texture::{Rgb, TextureSpec};

/// The time of year a plant is shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Season {
    /// The plant as it grows: what every plant was before seasons existed.
    #[default]
    Summer,
    /// Leaves turned to their autumn colours, blossoms gone.
    Autumn,
    /// Deciduous plants bare, herbs withered; evergreens unchanged.
    Winter,
}

impl Season {
    pub const ALL: [Season; 3] = [Season::Summer, Season::Autumn, Season::Winter];

    pub fn label(self) -> &'static str {
        match self {
            Season::Summer => "Summer",
            Season::Autumn => "Autumn",
            Season::Winter => "Winter",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Winter => "winter",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.slug().eq_ignore_ascii_case(s))
    }
}

/// What a plant does with its leaves over the year.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeafHabit {
    /// What its kind usually does: trees, bushes and recipe plants are deciduous,
    /// conifers and palms evergreen, grass, flowers and ferns wither.
    #[default]
    Usual,
    /// Its blossoms go and its leaves turn in autumn; leaves and fruits fall in
    /// winter.
    Deciduous,
    /// It keeps its leaves, in their summer colour, all year.
    Evergreen,
    /// Leaves and stems turn in autumn and stand on dry in winter; flowers go in
    /// autumn.
    Withering,
}

impl LeafHabit {
    pub const ALL: [LeafHabit; 4] = [
        LeafHabit::Usual,
        LeafHabit::Deciduous,
        LeafHabit::Evergreen,
        LeafHabit::Withering,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LeafHabit::Usual => "As its kind",
            LeafHabit::Deciduous => "Deciduous",
            LeafHabit::Evergreen => "Evergreen",
            LeafHabit::Withering => "Withers, stands on dry",
        }
    }

    /// The habit of a plant of `kind`: [`LeafHabit::Usual`] made definite.
    pub fn of(self, kind: PlantKind) -> LeafHabit {
        match self {
            LeafHabit::Usual => match kind {
                PlantKind::Tree | PlantKind::Bush | PlantKind::Recipe => LeafHabit::Deciduous,
                PlantKind::Conifer | PlantKind::Palm => LeafHabit::Evergreen,
                PlantKind::Grass | PlantKind::Flower | PlantKind::Fern => LeafHabit::Withering,
            },
            other => other,
        }
    }
}

/// The season a plant is shown in, and how it goes through the year.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seasons {
    /// The season shown. Summer is the plant as it grows.
    pub season: Season,
    /// What the plant does with its leaves over the year.
    pub habit: LeafHabit,
    /// The colour the leaves turn to in autumn.
    pub autumn: Rgb,
    /// The colour the edges and tips of autumn leaves turn to.
    pub autumn_edge: Rgb,
    /// How far the leaves have turned, 0 (still green) to 1 (fully turned).
    pub turned: f32,
    /// The colour of what withers and stands on through winter: dry grass, dead
    /// fronds, the stalks of herbs.
    pub winter: Rgb,
    /// Whether its fruits stay on through winter (rowan, holly, rose hips), where the
    /// leaves fall.
    pub fruit_stays: bool,
}

impl Default for Seasons {
    fn default() -> Self {
        Self {
            season: Season::Summer,
            habit: LeafHabit::Usual,
            autumn: [0.86, 0.58, 0.16],
            autumn_edge: [0.78, 0.3, 0.1],
            turned: 1.0,
            winter: [0.46, 0.37, 0.24],
            fruit_stays: false,
        }
    }
}

/// What a season does to one part.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// The part stays as it is.
    Keep,
    /// The part is drawn with this picture instead.
    Paint(TextureSpec),
    /// The part is left out.
    Drop,
}

impl Seasons {
    /// Whether the season shown changes nothing.
    pub fn is_summer(&self) -> bool {
        self.season == Season::Summer
    }

    /// What the season does to the part called `name`, drawn with `texture`, of a
    /// plant of `kind`.
    pub fn change(&self, kind: PlantKind, name: &str, texture: &TextureSpec) -> Change {
        let habit = self.habit.of(kind);
        if self.season == Season::Summer || habit == LeafHabit::Evergreen {
            return Change::Keep;
        }
        // Cards and voxels draw the season in their pictures and palettes; their
        // shape is the summer's, and voxels stand for the twigs as well as the leaves
        // (a bare plant's voxels take the colour of its bark).
        if name == cards::PART || name == voxels::PART {
            return Change::Keep;
        }
        let winter = self.season == Season::Winter;
        match habit {
            // Blossoms are over by autumn, on trees and herbs alike.
            LeafHabit::Deciduous | LeafHabit::Withering
                if GlowGroup::of(name) == Some(GlowGroup::Flowers) =>
            {
                Change::Drop
            }
            LeafHabit::Deciduous => {
                if winter && self.falls(name) {
                    return Change::Drop;
                }
                if Self::turns(name) {
                    return self.paint(texture, self.autumn, self.autumn_edge, self.turned);
                }
                Change::Keep
            }
            LeafHabit::Withering => {
                // Herbs dry right through, stalks and all; seeds keep their own
                // colours.
                let dries = Self::turns(name)
                    || matches!(name, "stems" | "dead leaves" | "old fronds" | "dead fronds");
                if !dries {
                    return Change::Keep;
                }
                if winter {
                    let edge = self.winter.map(|c| (c * 1.15).min(1.0));
                    self.paint(texture, self.winter, edge, 1.0)
                } else {
                    // Stalks turn less than the leaves they carry.
                    let amount = if name == "stems" { 0.6 } else { 1.0 } * self.turned;
                    self.paint(texture, self.autumn, self.autumn_edge, amount)
                }
            }
            LeafHabit::Usual | LeafHabit::Evergreen => Change::Keep,
        }
    }

    /// Whether the part called `name` turns its colour in autumn.
    fn turns(name: &str) -> bool {
        matches!(
            name,
            "leaves" | "yellowing leaves" | "needles" | "blades" | "fronds"
        )
    }

    /// Whether a deciduous plant loses the part called `name` in winter.
    fn falls(&self, name: &str) -> bool {
        match name {
            "leaves" | "yellowing leaves" | "dead leaves" | "needles" | "dead needles"
            | "fronds" | "old fronds" | "dead fronds" => true,
            "flowers" | "umbels" | "petals" | "centres" | "tassels" => true,
            "fruits" => !self.fruit_stays,
            _ => false,
        }
    }

    /// `texture` turned `amount` of the way to `body` and, at the edges and tips,
    /// to `edge`.
    fn paint(&self, texture: &TextureSpec, body: Rgb, edge: Rgb, amount: f32) -> Change {
        let amount = amount.clamp(0.0, 1.0);
        let turn = |from: Rgb, to: Rgb| -> Rgb {
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount)
        };
        let painted = match texture {
            TextureSpec::Leaf {
                shape,
                color,
                accent,
                spray,
            } => TextureSpec::Leaf {
                shape: *shape,
                color: turn(*color, body),
                accent: turn(*accent, edge),
                spray: *spray,
            },
            TextureSpec::Blade { base, tip, dry } => TextureSpec::Blade {
                base: turn(*base, body),
                tip: turn(*tip, edge),
                dry: *dry,
            },
            TextureSpec::Bark { style, color, seed } => TextureSpec::Bark {
                style: *style,
                color: turn(*color, body),
                seed: *seed,
            },
            _ => return Change::Keep,
        };
        if painted == *texture {
            Change::Keep
        } else {
            Change::Paint(painted)
        }
    }
}

/// The autumn colours of the presets that have their own, by name: body, edges and
/// whether the fruits stay on through winter; and the evergreens among the trees and
/// bushes.
pub(super) fn give_presets_seasons(kind: PlantKind, index: usize, params: &mut PlantParams) {
    let name = kind.presets()[index % kind.presets().len()];
    let seasons = params.seasons_mut();
    const YELLOW: (Rgb, Rgb) = ([0.9, 0.72, 0.18], [0.82, 0.55, 0.12]);
    const GOLD: (Rgb, Rgb) = ([0.88, 0.6, 0.14], [0.76, 0.38, 0.1]);
    const ORANGE: (Rgb, Rgb) = ([0.86, 0.45, 0.12], [0.7, 0.22, 0.08]);
    const RED: (Rgb, Rgb) = ([0.78, 0.16, 0.08], [0.55, 0.08, 0.06]);
    const RUSSET: (Rgb, Rgb) = ([0.62, 0.38, 0.14], [0.48, 0.24, 0.1]);
    const COPPER: (Rgb, Rgb) = ([0.74, 0.4, 0.13], [0.56, 0.26, 0.1]);
    const PINK: (Rgb, Rgb) = ([0.84, 0.26, 0.36], [0.62, 0.12, 0.2]);
    const PURPLE: (Rgb, Rgb) = ([0.55, 0.16, 0.2], [0.4, 0.1, 0.16]);
    const DULL: (Rgb, Rgb) = ([0.5, 0.5, 0.18], [0.42, 0.34, 0.14]);
    const STRAW: (Rgb, Rgb) = ([0.78, 0.66, 0.36], [0.86, 0.76, 0.48]);
    const BRACKEN: (Rgb, Rgb) = ([0.66, 0.36, 0.14], [0.5, 0.26, 0.1]);
    let colours = match (kind, name) {
        (PlantKind::Tree, "Oak") => Some(RUSSET),
        (PlantKind::Tree, "Birch" | "Linden" | "Elm" | "Hornbeam" | "Lombardy poplar") => {
            Some(YELLOW)
        }
        (PlantKind::Tree, "Apple tree" | "Black locust" | "Willow") => Some(YELLOW),
        (PlantKind::Tree, "White willow" | "Goat willow") => Some(YELLOW),
        (PlantKind::Tree, "Aspen") => Some(GOLD),
        (PlantKind::Tree, "Cherry blossom" | "Rowan") => Some(ORANGE),
        (PlantKind::Tree, "Maple (autumn)") => Some(RED),
        (PlantKind::Tree, "Beech" | "Horse chestnut") => Some(COPPER),
        (PlantKind::Tree, "Alder" | "Ash") => Some(DULL),
        (PlantKind::Bush, "Hazel" | "Redcurrant" | "Blackthorn" | "Hornbeam hedge") => Some(YELLOW),
        (PlantKind::Bush, "Elder") => Some(DULL),
        (PlantKind::Bush, "Hawthorn" | "Dog rose" | "Berry bush") => Some(ORANGE),
        (PlantKind::Bush, "Red dogwood" | "Bramble") => Some(PURPLE),
        (PlantKind::Bush, "Bilberry" | "Rose bush") => Some(RED),
        (PlantKind::Bush, "Spindle") => Some(PINK),
        (PlantKind::Bush, "Alder buckthorn") => Some(YELLOW),
        (PlantKind::Bush, "Guelder rose") => Some(PURPLE),
        (PlantKind::Bush, "Sea buckthorn") => Some(DULL),
        (PlantKind::Conifer, "European larch") => Some(GOLD),
        (PlantKind::Grass, _) => Some(STRAW),
        (PlantKind::Fern, "Bracken" | "Forest fern") => Some(BRACKEN),
        _ => None,
    };
    if let Some((body, edge)) = colours {
        seasons.autumn = body;
        seasons.autumn_edge = edge;
    }
    match (kind, name) {
        // Box, holly, privet and periwinkle keep their leaves; broom is green twigs
        // all year.
        (PlantKind::Bush, "Box" | "Holly" | "Privet" | "Privet hedge" | "Broom" | "Periwinkle") => {
            seasons.habit = LeafHabit::Evergreen;
        }
        (PlantKind::Conifer, "European larch") => seasons.habit = LeafHabit::Deciduous,
        _ => {}
    }
    // Berries and hips that hang on into winter.
    if matches!(
        (kind, name),
        (PlantKind::Tree, "Rowan")
            | (
                PlantKind::Bush,
                "Hawthorn"
                    | "Dog rose"
                    | "Spindle"
                    | "Berry bush"
                    | "Rose bush"
                    | "Guelder rose"
                    | "Sea buckthorn"
            )
    ) {
        seasons.fruit_stays = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summer_and_evergreens_change_nothing() {
        let leaf = TextureSpec::Leaf {
            shape: crate::texture::LeafShape::Ovate,
            color: [0.2, 0.5, 0.2],
            accent: [0.3, 0.5, 0.2],
            spray: 1,
        };
        let summer = Seasons::default();
        assert_eq!(
            summer.change(PlantKind::Tree, "leaves", &leaf),
            Change::Keep
        );
        let winter = Seasons {
            season: Season::Winter,
            ..Seasons::default()
        };
        assert_eq!(
            winter.change(PlantKind::Conifer, "needles", &leaf),
            Change::Keep
        );
        assert_eq!(
            winter.change(PlantKind::Tree, "leaves", &leaf),
            Change::Drop
        );
        assert_eq!(winter.change(PlantKind::Tree, "bark", &leaf), Change::Keep);
        let autumn = Seasons {
            season: Season::Autumn,
            ..Seasons::default()
        };
        assert!(matches!(
            autumn.change(PlantKind::Tree, "leaves", &leaf),
            Change::Paint(TextureSpec::Leaf { color, .. }) if color == autumn.autumn
        ));
        // Nothing has turned yet: the picture is the summer one.
        let early = Seasons {
            turned: 0.0,
            ..autumn
        };
        assert_eq!(early.change(PlantKind::Tree, "leaves", &leaf), Change::Keep);
    }
}
