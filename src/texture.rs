//! Procedural textures: bark, leaves, grass blades, petals, blossoms and fruit skins,
//! each with a matching normal map. Pure CPU, no engine types, so the exporter and the
//! viewer share them.

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    plant::{CardAtlas, VoxelPalette},
    rng::{fbm, noise},
};

/// Colour as sRGB components in `[0, 1]`.
pub type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeafShape {
    Ovate,
    Lanceolate,
    Round,
    Oak,
    Maple,
    /// A sprig of conifer needles.
    Needles,
    /// A feather-shaped palm frond with long narrow leaflets.
    PalmFrond,
    /// A fern frond: wide at the base, tapering to the tip.
    FernFrond,
    /// A spruce or fir shoot: many short, fine needles close along a thin twig.
    Shoot,
    /// A pine tuft: long needles fanning out from the end of a shoot like a brush.
    Tuft,
    /// One needle: a narrow strip with a pale line down its middle, for needles drawn
    /// one by one.
    Needle,
    /// Pinnate: pairs of pointed, finely toothed leaflets along a stalk and one at its
    /// end (ash).
    Pinnate,
    /// Pinnate with more, narrower leaflets, toothed towards their ends (rowan).
    PinnateNarrow,
    /// Pinnate with oval leaflets, rounded at their ends and not toothed (robinia).
    PinnateRound,
    /// Palmate: seven toothed leaflets spreading like fingers from the end of a long
    /// stalk, the middle one longest (horse chestnut).
    Palmate,
    /// Heart-shaped at the foot, drawn out to a long point, coarsely saw-toothed, with
    /// sunken veins and stinging hairs (nettle).
    Nettle,
}

impl LeafShape {
    pub const BROAD: [LeafShape; 5] = [
        LeafShape::Ovate,
        LeafShape::Lanceolate,
        LeafShape::Round,
        LeafShape::Oak,
        LeafShape::Maple,
    ];

    /// Leaves made of leaflets, each drawn whole: one to a card, or with `spray` above
    /// 1 several on a twig end.
    pub const COMPOUND: [LeafShape; 4] = [
        LeafShape::Pinnate,
        LeafShape::PinnateNarrow,
        LeafShape::PinnateRound,
        LeafShape::Palmate,
    ];

    /// Every leaf a broad-leaved plant can carry, for the panel's lists. Random recipes
    /// still pick from [`LeafShape::BROAD`] only, so they draw what they did.
    pub const LEAVES: [LeafShape; 10] = [
        LeafShape::Ovate,
        LeafShape::Lanceolate,
        LeafShape::Round,
        LeafShape::Oak,
        LeafShape::Maple,
        LeafShape::Pinnate,
        LeafShape::PinnateNarrow,
        LeafShape::PinnateRound,
        LeafShape::Palmate,
        LeafShape::Nettle,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LeafShape::Ovate => "Ovate",
            LeafShape::Lanceolate => "Lanceolate",
            LeafShape::Round => "Round",
            LeafShape::Oak => "Oak (lobed)",
            LeafShape::Maple => "Maple",
            LeafShape::Needles => "Needles",
            LeafShape::PalmFrond => "Palm frond",
            LeafShape::FernFrond => "Fern frond",
            LeafShape::Shoot => "Fine shoot",
            LeafShape::Tuft => "Needle tuft",
            LeafShape::Needle => "Single needle",
            LeafShape::Pinnate => "Pinnate (ash)",
            LeafShape::PinnateNarrow => "Pinnate, narrow (rowan)",
            LeafShape::PinnateRound => "Pinnate, rounded (robinia)",
            LeafShape::Palmate => "Palmate (horse chestnut)",
            LeafShape::Nettle => "Toothed, heart-shaped (nettle)",
        }
    }

    /// Width of the leaf card divided by its length.
    pub fn aspect(self) -> f32 {
        match self {
            LeafShape::Ovate => 0.62,
            LeafShape::Lanceolate => 0.3,
            LeafShape::Round => 0.95,
            LeafShape::Oak => 0.62,
            LeafShape::Maple => 1.0,
            LeafShape::Needles => 0.55,
            LeafShape::PalmFrond => 0.42,
            LeafShape::FernFrond => 0.42,
            LeafShape::Shoot => 0.5,
            LeafShape::Tuft => 0.9,
            LeafShape::Needle => 0.045,
            LeafShape::Pinnate => 0.52,
            LeafShape::PinnateNarrow => 0.5,
            LeafShape::PinnateRound => 0.46,
            LeafShape::Palmate => 1.0,
            LeafShape::Nettle => 0.62,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarkStyle {
    /// Deep vertical furrows (oak, most broadleaf trees).
    Furrowed,
    /// Smooth, slightly mottled (young stems, bushes, flower stalks).
    Smooth,
    /// Pale with dark horizontal marks.
    Birch,
    /// Horizontal leaf-scar rings (palms).
    Ringed,
    /// Flaky plates (pines).
    Scaly,
    /// Overlapping scales in rows, like a reptile's skin or a pine cone.
    Scales,
    /// Stripes running the length of the stem.
    Striped,
    /// Flat facets with seams between them.
    Crystal,
    /// Ridges winding around the stem.
    Spiral,
    /// Smooth grey skin over broad, rounded ridges that wander and twist up the stem
    /// like sinews (hornbeam).
    Fluted,
}

impl BarkStyle {
    pub const ALL: [BarkStyle; 10] = [
        BarkStyle::Furrowed,
        BarkStyle::Smooth,
        BarkStyle::Birch,
        BarkStyle::Ringed,
        BarkStyle::Scaly,
        BarkStyle::Scales,
        BarkStyle::Striped,
        BarkStyle::Crystal,
        BarkStyle::Spiral,
        BarkStyle::Fluted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BarkStyle::Furrowed => "Furrowed",
            BarkStyle::Smooth => "Smooth",
            BarkStyle::Birch => "Birch",
            BarkStyle::Ringed => "Ringed",
            BarkStyle::Scaly => "Scaly",
            BarkStyle::Scales => "Scales",
            BarkStyle::Striped => "Striped",
            BarkStyle::Crystal => "Crystal",
            BarkStyle::Spiral => "Spiral ridges",
            BarkStyle::Fluted => "Fluted",
        }
    }

    /// How rough the surface is, 0 (a mirror) to 1: bark is dull, crystal shines.
    pub fn roughness(self) -> f32 {
        match self {
            BarkStyle::Crystal => 0.28,
            BarkStyle::Scales => 0.6,
            BarkStyle::Striped => 0.75,
            _ => 0.92,
        }
    }
}

/// Everything needed to draw one texture. Two equal specs give identical images, which
/// is what the viewer's texture cache relies on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TextureSpec {
    Bark {
        style: BarkStyle,
        color: Rgb,
        seed: u32,
    },
    /// `spray` > 1 draws that many leaves on a twig instead of a single leaf.
    Leaf {
        shape: LeafShape,
        color: Rgb,
        accent: Rgb,
        spray: u32,
    },
    /// Left half: a fresh blade; right half: a dry one.
    Blade {
        base: Rgb,
        tip: Rgb,
        dry: Rgb,
    },
    Petal {
        color: Rgb,
        inner: Rgb,
        pointed: f32,
    },
    Blossom {
        color: Rgb,
        centre: Rgb,
        petals: u32,
    },
    Fruit {
        color: Rgb,
        blush: Rgb,
    },
    Centre {
        color: Rgb,
    },
    /// The face where a trunk or limb was cut or broke: the growth rings of `wood`,
    /// cracks running out from the middle, and a rim of `bark`. The middle of the face is
    /// at the middle of the picture, the bark at its edge.
    /// `years` after the cut, the face greys, cracks open further, and from about two
    /// years on rots from the middle out and grows moss.
    EndGrain {
        wood: Rgb,
        bark: Rgb,
        seed: u32,
        #[serde(default)]
        years: f32,
    },
    /// The bark of wood dead `years` years: greyed, peeled off in patches down to the
    /// bare wood, mossy and, from about six years on, rotting.
    Deadwood {
        style: BarkStyle,
        color: Rgb,
        seed: u32,
        years: f32,
    },
    /// The picture on the cards of a lower level of detail, drawn from the full plant:
    /// see [`CardAtlas`]. It is made while the plant grows and never stored.
    #[serde(skip)]
    Cards(CardAtlas),
    /// The colours of the voxels of a far level of detail: see [`VoxelPalette`]. Made
    /// while the plant grows and never stored.
    #[serde(skip)]
    Voxels(VoxelPalette),
}

impl TextureSpec {
    /// Whether the alpha channel cuts out a silhouette.
    pub fn masked(&self) -> bool {
        matches!(
            self,
            TextureSpec::Leaf { .. }
                | TextureSpec::Petal { .. }
                | TextureSpec::Blossom { .. }
                | TextureSpec::Cards(_)
        )
    }

    /// The colour of the part before any detail is drawn on it.
    pub fn main_color(&self) -> Rgb {
        match *self {
            TextureSpec::Bark { color, .. }
            | TextureSpec::Leaf { color, .. }
            | TextureSpec::Petal { color, .. }
            | TextureSpec::Blossom { color, .. }
            | TextureSpec::Fruit { color, .. }
            | TextureSpec::Centre { color } => color,
            TextureSpec::EndGrain { wood, .. } => wood,
            TextureSpec::Deadwood { color, years, .. } => weathered(color, years),
            TextureSpec::Blade { base, tip, .. } => mix3(base, tip, 0.5),
            TextureSpec::Cards(ref atlas) => atlas.main_color(),
            TextureSpec::Voxels(ref palette) => palette.main_color(),
        }
    }

    /// Whether the image repeats seamlessly.
    pub fn tiles(&self) -> bool {
        matches!(
            self,
            TextureSpec::Bark { .. } | TextureSpec::Deadwood { .. } | TextureSpec::Fruit { .. }
        )
    }

    pub fn name(&self) -> &'static str {
        match self {
            TextureSpec::Bark { .. } => "bark",
            TextureSpec::Leaf { .. } => "leaf",
            TextureSpec::Blade { .. } => "blade",
            TextureSpec::Petal { .. } => "petal",
            TextureSpec::Blossom { .. } => "blossom",
            TextureSpec::Fruit { .. } => "fruit",
            TextureSpec::Centre { .. } => "centre",
            TextureSpec::EndGrain { .. } => "end-grain",
            TextureSpec::Deadwood { .. } => "deadwood",
            TextureSpec::Cards(_) => "cards",
            TextureSpec::Voxels(_) => "voxels",
        }
    }
}

/// What the look of a part adds to its picture, over what the [`TextureSpec`] draws.
/// The default adds nothing: the picture is then exactly the one [`render`] gives,
/// which is what keeps plants from before this existed as they were.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// The colour the part turns to towards its far end: the tip of a leaf, blade or
    /// petal, the rim of a blossom or flower centre, the far end of a fruit. Bark has
    /// no far end in its picture; it changes colour along the plant instead.
    pub tint: Rgb,
    /// How much of `tint` the far end takes, 0 to 1.
    pub amount: f32,
    /// The share of the part the change runs over, counted back from the far end.
    pub reach: f32,
    /// Cells between the veins of a leaf, about this many along its length; 0 draws
    /// none.
    pub cells: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            tint: [1.0, 1.0, 1.0],
            amount: 0.0,
            reach: 0.7,
            cells: 0.0,
        }
    }
}

impl Paint {
    /// Whether it leaves the picture as the spec draws it.
    pub fn is_plain(&self) -> bool {
        self.amount <= 0.0 && self.cells <= 0.0
    }
}

/// A rendered texture: sRGB colour with alpha, and a tangent-space normal map
/// (OpenGL / glTF convention, green up).
#[derive(Clone, Debug)]
pub struct TextureData {
    pub size: u32,
    pub rgba: Vec<u8>,
    pub normal: Vec<u8>,
    pub masked: bool,
    pub tiles: bool,
}

struct Texel {
    color: Rgb,
    alpha: f32,
    height: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn mix3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

fn scale3(a: Rgb, s: f32) -> Rgb {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from `p` to the segment `a b`, and how far along it the closest point is.
fn segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    ((p - (a + ab * t)).length(), t)
}

pub fn render(spec: &TextureSpec, size: u32) -> TextureData {
    render_with(spec, &Paint::default(), size)
}

/// The texture of `spec` with `paint` over it.
pub fn render_with(spec: &TextureSpec, paint: &Paint, size: u32) -> TextureData {
    // An atlas holds many pictures, so it is drawn larger than a single one.
    if let TextureSpec::Cards(atlas) = spec {
        return atlas.render((size.min(512) * 4).max(512));
    }
    // A palette is a square of each colour, as large as they need.
    if let TextureSpec::Voxels(palette) = spec {
        return palette.render();
    }
    let size = size.clamp(16, 2048);
    let n = (size * size) as usize;
    let mut rgba = vec![0u8; n * 4];
    let mut heights = vec![0f32; n];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        for x in 0..size {
            let uv = Vec2::new((x as f32 + 0.5) * inv, (y as f32 + 0.5) * inv);
            let texel = shade(spec, paint, uv, inv);
            let i = (y * size + x) as usize;
            for c in 0..3 {
                rgba[i * 4 + c] = (texel.color[c].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
            rgba[i * 4 + 3] = (texel.alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            heights[i] = texel.height;
        }
    }
    let tiles = spec.tiles();
    let strength = match spec {
        TextureSpec::Bark { .. } | TextureSpec::Deadwood { .. } => 5.0,
        TextureSpec::Centre { .. } => 3.0,
        _ => 1.6,
    };
    let normal = normal_map(&heights, size, tiles, strength);
    TextureData {
        size,
        rgba,
        normal,
        masked: spec.masked(),
        tiles,
    }
}

fn normal_map(heights: &[f32], size: u32, wrap: bool, strength: f32) -> Vec<u8> {
    let s = size as i32;
    let at = |x: i32, y: i32| -> f32 {
        let (x, y) = if wrap {
            (x.rem_euclid(s), y.rem_euclid(s))
        } else {
            (x.clamp(0, s - 1), y.clamp(0, s - 1))
        };
        heights[(y * s + x) as usize]
    };
    // Slopes are measured per texture, not per texel, so the result looks the same at
    // every resolution.
    let scale = strength * size as f32 / 256.0;
    let mut out = vec![0u8; heights.len() * 4];
    for y in 0..s {
        for x in 0..s {
            let dx = (at(x + 1, y) - at(x - 1, y)) * scale;
            let dy = (at(x, y + 1) - at(x, y - 1)) * scale;
            let len = (dx * dx + dy * dy + 1.0).sqrt();
            let n = [-dx / len, dy / len, 1.0 / len];
            let i = ((y * s + x) * 4) as usize;
            for c in 0..3 {
                out[i + c] = ((n[c] * 0.5 + 0.5) * 255.0 + 0.5) as u8;
            }
            out[i + 3] = 255;
        }
    }
    out
}

fn shade(spec: &TextureSpec, paint: &Paint, uv: Vec2, texel: f32) -> Texel {
    let mut out = shade_plain(spec, paint.cells, uv, texel);
    if paint.amount > 0.0
        && let Some((along, plain)) = far_end(spec, uv)
    {
        let reach = paint.reach.clamp(0.05, 1.0);
        let k = paint.amount.min(1.0) * smoothstep(1.0 - reach, 1.0, along);
        // The new colour keeps the light and dark of what it covers: veins, streaks
        // and mottling stay readable.
        let light = (luma(out.color) / luma(plain).max(0.02)).clamp(0.55, 1.5);
        out.color = mix3(out.color, scale3(paint.tint, light), k);
    }
    out
}

fn luma(c: Rgb) -> f32 {
    0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]
}

/// How far `uv` is towards the far end of the part `spec` draws, 0 to 1, and the
/// colour the spec gives that place before any detail. `None` for bark, which tiles.
fn far_end(spec: &TextureSpec, uv: Vec2) -> Option<(f32, Rgb)> {
    let rim = |reach: f32| ((uv - Vec2::splat(0.5)).length() / reach).min(1.0);
    match *spec {
        // The cards' picture has its gradients drawn in already.
        TextureSpec::Bark { .. }
        | TextureSpec::Deadwood { .. }
        | TextureSpec::EndGrain { .. }
        | TextureSpec::Cards(_)
        | TextureSpec::Voxels(_) => None,
        TextureSpec::Leaf { color, .. } => Some((1.0 - uv.y, color)),
        TextureSpec::Blade { base, tip, .. } => {
            let t = 1.0 - uv.y;
            Some((t, mix3(base, tip, smoothstep(0.0, 1.0, t))))
        }
        TextureSpec::Petal { color, .. } => Some((1.0 - uv.y, color)),
        TextureSpec::Blossom { color, .. } => Some((rim(0.47), color)),
        TextureSpec::Fruit { color, .. } => Some((uv.y, color)),
        TextureSpec::Centre { color } => Some((rim(0.5), color)),
    }
}

fn shade_plain(spec: &TextureSpec, cells: f32, uv: Vec2, texel: f32) -> Texel {
    match *spec {
        TextureSpec::Bark { style, color, seed } => bark(style, color, seed, uv),
        TextureSpec::EndGrain {
            wood,
            bark,
            seed,
            years,
        } => end_grain(wood, bark, seed, years, uv),
        TextureSpec::Deadwood {
            style,
            color,
            seed,
            years,
        } => deadwood(style, color, seed, years, uv),
        TextureSpec::Leaf {
            shape,
            color,
            accent,
            spray,
        } if shape == LeafShape::Needle && spray <= 1 => needle(color, accent, cells, uv, texel),
        TextureSpec::Leaf {
            shape,
            color,
            accent,
            spray,
        } if shape == LeafShape::Tuft && spray <= 1 => tuft_texel(color, accent, cells, uv, texel),
        TextureSpec::Leaf {
            shape,
            color,
            accent,
            spray,
        } => leaf(shape, color, accent, spray, cells, uv, texel),
        TextureSpec::Blade { base, tip, dry } => blade(base, tip, dry, uv),
        TextureSpec::Petal {
            color,
            inner,
            pointed,
        } => petal(color, inner, pointed, uv, texel),
        TextureSpec::Blossom {
            color,
            centre,
            petals,
        } => blossom(color, centre, petals, uv, texel),
        TextureSpec::Fruit { color, blush } => fruit(color, blush, uv),
        TextureSpec::Centre { color } => centre(color, uv),
        // Drawn by `CardAtlas::render`; this is only its colour.
        TextureSpec::Cards(ref atlas) => Texel {
            color: atlas.main_color(),
            alpha: 1.0,
            height: 0.5,
        },
        TextureSpec::Voxels(ref palette) => Texel {
            color: palette.main_color(),
            alpha: 1.0,
            height: 0.5,
        },
    }
}

/// How much wood dead `years` years has greyed in sun and rain, 0 to 1: most of the
/// way within the first year.
fn greyed(years: f32) -> f32 {
    1.0 - (-years.max(0.0) / 0.8).exp()
}

/// How far wood dead `years` years has rotted, 0 to 1: it starts after two years and
/// is far gone after twelve.
fn rotted(years: f32) -> f32 {
    smoothstep(2.0, 12.0, years)
}

/// The colour `color` turns to as wood weathers for `years` years: towards silver
/// grey, keeping a little of what it was.
fn weathered(color: Rgb, years: f32) -> Rgb {
    let silver = scale3([0.6, 0.58, 0.54], 0.55 + 0.9 * luma(color));
    mix3(color, silver, greyed(years) * 0.75)
}

/// Moss on wood: its colour at `fine`, a noise from 0 to 1.
fn moss(fine: f32) -> Rgb {
    mix3([0.2, 0.3, 0.08], [0.42, 0.52, 0.16], fine)
}

/// Rotten wood: its colour at `fine`, a noise from 0 to 1.
fn rot(fine: f32) -> Rgb {
    mix3([0.16, 0.11, 0.07], [0.36, 0.25, 0.15], fine)
}

/// The cut face of a trunk, see [`TextureSpec::EndGrain`].
fn end_grain(wood: Rgb, bark_color: Rgb, seed: u32, years: f32, uv: Vec2) -> Texel {
    let from = (uv - Vec2::splat(0.5)) * 2.0;
    let angle = from.y.atan2(from.x) / std::f32::consts::TAU + 0.5;
    // Rings are not quite round: they wander a little around the face.
    let wobble = noise(Vec2::new(angle, 0.0), (7, 1), seed) - 0.5;
    let r = from.length() * (1.0 + 0.06 * wobble);
    let (grey, rotten) = (greyed(years), rotted(years));
    let mossy = smoothstep(2.0, 8.0, years) * smoothstep(0.55, 0.7, fbm(uv, (6, 6), 3, seed + 61));
    let fine = fbm(Vec2::new(angle, r), (48, 3), 3, seed + 5);
    if r > 0.88 {
        // The bark, rough, and the pale cambium just inside it.
        let edge = smoothstep(0.88, 0.92, r);
        let h = 0.6 + 0.4 * fine * edge;
        let color = mix3(
            mix3(wood, [1.0, 0.95, 0.85], 0.25),
            scale3(bark_color, 0.55 + 0.6 * fine),
            edge,
        );
        let color = mix3(weathered(color, years), moss(fine), mossy);
        return Texel {
            color,
            alpha: 1.0,
            height: h + 0.2 * mossy,
        };
    }
    // Wider rings near the middle, where the tree grew fastest.
    const RINGS: f32 = 22.0;
    let year = (1.0 - (1.0 - r / 0.88).powf(1.3)) * RINGS;
    let late = smoothstep(0.7, 0.95, year.fract());
    // The heartwood is darker than the sapwood around it.
    let heart = 1.0 - smoothstep(0.5, 0.62, r);
    let mut color = mix3(wood, scale3(wood, 0.78), heart * 0.8);
    color = mix3(color, scale3(color, 0.62), late * 0.8);
    let fibre = fbm(uv, (64, 64), 2, seed + 11);
    color = scale3(color, 0.92 + 0.16 * fibre);
    color = weathered(color, years);
    // A few checks run out from the middle, as the wood dried: more, wider and longer
    // the longer it lies.
    let checks = 4 + (years.max(0.0) * 1.5).min(6.0) as usize;
    let mut crack = 0.0f32;
    for k in 0..checks {
        let at = noise(Vec2::new(k as f32 * 0.1, 0.5), (10, 1), seed + 17);
        let reach =
            0.35 + 0.5 * noise(Vec2::new(k as f32 * 0.1, 0.25), (10, 1), seed + 23) + 0.3 * grey;
        let off = ((angle - at + 0.5).rem_euclid(1.0) - 0.5).abs() * std::f32::consts::TAU * r;
        let width = 0.012 * (1.0 + 1.5 * grey) * (1.0 - r / reach).max(0.0);
        crack = crack.max(1.0 - smoothstep(width * 0.3, width, off));
    }
    color = mix3(color, scale3(color, 0.3), crack);
    let mut height = 0.5 - 0.15 * late - 0.4 * crack + 0.05 * fibre;
    // The heart rots first, soft and dark, its edge ragged.
    let ragged = fbm(uv, (9, 9), 3, seed + 67);
    let soft = 1.0 - smoothstep(-0.05, 0.05, r - (0.1 + 0.6 * rotten) * (0.7 + 0.6 * ragged));
    let soft = soft * smoothstep(0.0, 0.15, rotten);
    color = mix3(color, rot(fibre), soft);
    height -= 0.35 * soft;
    color = mix3(
        color,
        moss(fine),
        mossy * smoothstep(0.5, 0.8, r + 0.4 * soft),
    );
    Texel {
        color,
        alpha: 1.0,
        height,
    }
}

/// Bark dead `years` years, see [`TextureSpec::Deadwood`].
fn deadwood(style: BarkStyle, color: Rgb, seed: u32, years: f32, uv: Vec2) -> Texel {
    let living = bark(style, color, seed, uv);
    let mut color = weathered(living.color, years);
    let mut height = living.height;
    // The bark comes away in patches, more of them every year, down to grey wood
    // streaked along its grain.
    let peeled = smoothstep(0.8, 8.0, years);
    let patches = fbm(uv, (3, 5), 3, seed + 41);
    let bare = smoothstep(0.78 - 0.45 * peeled, 0.82 - 0.45 * peeled, patches)
        * smoothstep(0.0, 0.1, peeled);
    let grain = fbm(uv, (40, 2), 2, seed + 43);
    let wood = weathered(scale3([0.62, 0.52, 0.4], 0.8 + 0.35 * grain), years);
    color = mix3(color, wood, bare);
    height = mix(height, 0.15 + 0.15 * grain, bare);
    // Moss on what holds water.
    let fine = fbm(uv, (20, 20), 2, seed + 47);
    let mossy = smoothstep(2.0, 10.0, years)
        * smoothstep(
            0.52,
            0.68,
            fbm(uv, (4, 4), 3, seed + 59) + 0.15 * (1.0 - height),
        );
    color = mix3(color, moss(fine), mossy);
    height = mix(height, 0.7 + 0.2 * fine, mossy);
    // Rot darkens it in soft patches.
    let soft = smoothstep(6.0, 20.0, years) * smoothstep(0.55, 0.75, fbm(uv, (5, 3), 3, seed + 71));
    color = mix3(color, rot(fine), soft * 0.8);
    Texel {
        color,
        alpha: 1.0,
        height: height - 0.2 * soft,
    }
}

fn bark(style: BarkStyle, color: Rgb, seed: u32, uv: Vec2) -> Texel {
    let fine = fbm(uv, (24, 24), 3, seed + 7);
    let (height, shade) = match style {
        BarkStyle::Furrowed => {
            let n = fbm(uv, (7, 2), 4, seed);
            let ridge = 1.0 - (2.0 * n - 1.0).abs();
            let h = ridge.powf(1.6) * 0.85 + fine * 0.15;
            (h, 0.35 + 0.9 * h)
        }
        BarkStyle::Smooth => {
            let n = fbm(uv, (5, 3), 3, seed);
            (n * 0.3 + fine * 0.1, 0.8 + 0.35 * n)
        }
        BarkStyle::Birch => {
            let marks = smoothstep(0.6, 0.68, fbm(uv, (3, 22), 3, seed));
            let patches = smoothstep(0.66, 0.74, fbm(uv, (2, 3), 3, seed + 31));
            let dark = (marks + patches).min(1.0);
            (
                1.0 - dark * 0.8 + fine * 0.1,
                mix(0.9 + 0.2 * fine, 0.16, dark),
            )
        }
        BarkStyle::Ringed => {
            let wobble = 0.04 * (noise(Vec2::new(uv.x * 6.0, 0.0), (6, 1), seed) - 0.5);
            let ring = ((uv.y + wobble) * 6.0).rem_euclid(1.0);
            let fibre = fbm(uv, (40, 3), 2, seed + 3);
            let h = ring.powf(0.6) * 0.8 + fibre * 0.2;
            (h, 0.5 + 0.6 * h)
        }
        BarkStyle::Scaly => {
            let n = fbm(uv, (5, 9), 3, seed);
            let plate = smoothstep(0.0, 0.22, (2.0 * n - 1.0).abs());
            let h = plate * 0.8 + fine * 0.2;
            (h, 0.35 + 0.8 * h)
        }
        BarkStyle::Scales => {
            // Rows of scales, every other row half a scale along, each lying over the
            // top of the row after it like tiles on a roof.
            const COLUMNS: i32 = 5;
            const ROWS: i32 = 8;
            let p = Vec2::new(uv.x * COLUMNS as f32, uv.y * ROWS as f32);
            let row = p.y.floor();
            let mut found = (0.0f32, 0.5f32);
            for above in [1.0f32, 0.0] {
                let r = row - above;
                let shift = if (r as i32).rem_euclid(2) == 1 {
                    0.5
                } else {
                    0.0
                };
                let column = (p.x - shift).floor();
                let dx = p.x - shift - column - 0.5;
                let dy = p.y - r;
                let e = (dx / 0.58).powi(2) + (dy / 2.1).powi(2);
                if e < 1.0 {
                    // Thickest towards its free end, with a keel down the middle.
                    let body = (0.3 + 0.7 * dy / 2.1) * (1.0 - smoothstep(0.55, 1.0, e));
                    let keel = 0.12 * (1.0 - smoothstep(0.0, 0.12, dx.abs()));
                    let own = noise(Vec2::new(column, r), (COLUMNS, ROWS), seed + 5);
                    found = (body + keel, own);
                    break;
                }
            }
            let h = found.0.min(1.0) * 0.88 + fine * 0.12;
            (h, (0.32 + 0.8 * h) * (0.85 + 0.3 * found.1))
        }
        BarkStyle::Striped => {
            let wobble = 0.22 * (fbm(uv, (2, 3), 3, seed) - 0.5);
            // Dark stripes a third as wide as the light ones between them.
            let band = smoothstep(
                -0.25,
                0.25,
                (std::f32::consts::TAU * (uv.x * 5.0 + wobble)).sin() + 0.5,
            );
            let fibre = fbm(uv, (36, 3), 2, seed + 3);
            (
                band * 0.6 + fibre * 0.25 + fine * 0.15,
                mix(0.38, 1.08, band) * (0.9 + 0.2 * fibre),
            )
        }
        BarkStyle::Crystal => {
            // Flat facets, each tilted its own way, with a groove where two meet.
            let (edge, cell, offset) = facets(uv, (4, 6), seed);
            let own = |k: u32| noise(cell, (4, 6), seed + 11 + k);
            let tilt = Vec2::new(own(0) - 0.5, own(1) - 0.5);
            let flat = (0.62 + 0.24 * (own(2) - 0.5) + offset.dot(tilt) * 0.6).clamp(0.45, 1.0);
            let seam = smoothstep(0.0, 0.07, edge);
            let h = (flat * seam).clamp(0.0, 1.0);
            (h, (0.55 + 0.7 * own(3)) * (0.45 + 0.55 * seam))
        }
        BarkStyle::Spiral => {
            let wobble = 0.12 * (fbm(uv, (3, 3), 2, seed) - 0.5);
            let ridge =
                0.5 + 0.5 * (std::f32::consts::TAU * (uv.x * 3.0 + uv.y * 2.0 + wobble)).cos();
            let h = ridge.powf(1.4) * 0.85 + fine * 0.15;
            (h, 0.38 + 0.82 * h)
        }
        BarkStyle::Fluted => {
            // A few broad ridges that wander and turn slowly round the stem, rounded
            // like sinews under a thin, smooth skin. One turn of the twist per tile
            // along the stem, so the picture still tiles.
            let wander = 0.3 * (fbm(uv, (2, 2), 3, seed) - 0.5);
            let across = uv.x * 4.0 + uv.y + wander;
            let ridge = (0.5 + 0.5 * (std::f32::consts::TAU * across).cos()).powf(0.7);
            let mottle = fbm(uv, (5, 3), 3, seed + 13);
            let streak = fbm(uv, (16, 3), 2, seed + 17);
            let h = ridge * 0.72 + mottle * 0.14 + fine * 0.14;
            (
                h,
                (0.6 + 0.5 * ridge) * (0.86 + 0.28 * mottle) * (0.94 + 0.12 * streak),
            )
        }
    };
    // A touch of colour variation keeps large trunks from looking flat.
    let tint = fbm(uv, (3, 3), 2, seed + 91) - 0.5;
    let c = [
        color[0] * shade * (1.0 + tint * 0.16),
        color[1] * shade,
        color[2] * shade * (1.0 - tint * 0.16),
    ];
    Texel {
        color: c,
        alpha: 1.0,
        height,
    }
}

/// Cells of about equal size, `cells.0` × `cells.1` of them over the unit square, which
/// tile: the distance from `uv` to the nearest wall between two cells (in cells), the
/// cell `uv` is in, and where in it (from its seed point).
fn facets(uv: Vec2, cells: (i32, i32), seed: u32) -> (f32, Vec2, Vec2) {
    let p = Vec2::new(uv.x * cells.0 as f32, uv.y * cells.1 as f32);
    let home = p.floor();
    let point = |c: Vec2| {
        c + Vec2::new(
            0.15 + 0.7 * noise(c, cells, seed + 1),
            0.15 + 0.7 * noise(c, cells, seed + 2),
        )
    };
    let mut nearest = (f32::MAX, home, Vec2::ZERO);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = home + Vec2::new(dx as f32, dy as f32);
            let to = point(c) - p;
            if to.length_squared() < nearest.0 {
                nearest = (to.length_squared(), c, to);
            }
        }
    }
    let (_, cell, to) = nearest;
    let mut edge = f32::MAX;
    for dy in -2..=2 {
        for dx in -2..=2 {
            let c = cell + Vec2::new(dx as f32, dy as f32);
            if c == cell {
                continue;
            }
            let other = point(c) - p;
            let across = other - to;
            edge = edge.min((to + other).dot(across.normalize_or_zero()) * 0.5);
        }
    }
    (edge.max(0.0), cell, -to)
}

/// The cell walls of a membrane leaf with about `cells` cells along it: the distance
/// to the nearest wall in leaf lengths, and a value of its own for the cell. `q` is
/// the place on the leaf with equal scale on both axes.
fn membrane(q: Vec2, cells: f32) -> (f32, f32) {
    let n = cells.clamp(2.0, 64.0);
    // Far more cells than a leaf has: the pattern never repeats on it.
    let (edge, cell, _) = facets((q + Vec2::new(1.0, 0.0)) * n / 256.0, (256, 256), 61);
    (edge / n, noise(cell, (256, 256), 67))
}

/// Signed distance-like measure (positive inside, in leaf lengths) and the distance to
/// the nearest vein for the leaf outline `shape`. `p.x` runs across the leaf from -1 to 1,
/// `p.y` from the base (0) to the tip (1).
fn leaf_outline(shape: LeafShape, p: Vec2) -> (f32, f32) {
    let aspect = shape.aspect();
    // The same point with equal scale on both axes.
    let q = Vec2::new(p.x * aspect * 0.5, p.y);
    let stalk = 0.07;
    let petiole = segment(q, Vec2::ZERO, Vec2::new(0.0, stalk + 0.03)).0;
    let s = ((p.y - stalk) / (1.0 - stalk)).clamp(0.0, 1.0);
    let side_veins = |count: f32, slant: f32| -> f32 {
        let k = (s - p.x.abs() * slant) * count;
        (k - k.round()).abs() / count
    };
    let profile = |half_width: f32, veins: f32| -> (f32, f32) {
        let d = (half_width - p.x.abs()) * aspect * 0.5;
        let d = if p.y < stalk { -1.0 } else { d };
        (d.max(0.012 - petiole), veins.min(q.x.abs()))
    };
    match shape {
        LeafShape::Ovate => {
            let hw = 0.92
                * (std::f32::consts::PI * s.powf(0.68))
                    .sin()
                    .max(0.0)
                    .powf(0.85);
            profile(hw, side_veins(8.0, 0.32))
        }
        LeafShape::Lanceolate => {
            let hw = 0.9
                * (std::f32::consts::PI * s.powf(0.8))
                    .sin()
                    .max(0.0)
                    .powf(0.9);
            profile(hw, side_veins(11.0, 0.12))
        }
        LeafShape::Round => {
            let hw = 0.95 * (1.0 - (2.0 * s - 1.0).powi(2)).max(0.0).powf(0.45);
            profile(hw, side_veins(6.0, 0.45))
        }
        LeafShape::Oak => {
            let lobes = 0.74 + 0.26 * (s * std::f32::consts::TAU * 4.0 + 2.4).cos();
            let hw = 0.95
                * (std::f32::consts::PI * s.powf(0.85))
                    .sin()
                    .max(0.0)
                    .powf(0.6)
                * lobes;
            profile(hw, side_veins(4.0, 0.3))
        }
        LeafShape::Maple => {
            let c = Vec2::new(0.0, 0.42);
            let r = (q - c).length();
            let theta = q.x.atan2(q.y - c.y);
            let lobe = (theta * 2.5).cos().abs();
            let radius = 0.5 * (0.4 + 0.6 * lobe.powf(0.75)) * (1.0 - 0.12 * (theta.abs() / 3.2));
            let ray = (theta * 2.5 / std::f32::consts::PI).round() * std::f32::consts::PI / 2.5;
            let vein = (r * (theta - ray).sin()).abs();
            ((radius - r).max(0.012 - petiole), vein)
        }
        LeafShape::Needles => pinnate(q, aspect, 24.0, 0.035, 0.16, 0.012, |t| {
            0.75 + 0.25 * (t * 9.0).sin()
        }),
        LeafShape::PalmFrond => pinnate(q, aspect, 22.0, 0.02, 0.2, 0.019, |t| {
            (std::f32::consts::PI * (0.12 + 0.86 * t)).sin().powf(0.5)
        }),
        LeafShape::FernFrond => pinnate(q, aspect, 15.0, 0.02, 0.07, 0.027, |t| {
            (1.0 - t).powf(0.75) * smoothstep(0.0, 0.12, t) + 0.05
        }),
        LeafShape::Shoot => shoot(q, aspect),
        LeafShape::Tuft => tuft(q, aspect),
        // The whole strip, rounded at the base and drawn to a point over the last fifth.
        LeafShape::Needle => {
            let tip = ((1.0 - p.y) / 0.2).clamp(0.0, 1.0).sqrt();
            let base = (p.y / 0.03).clamp(0.0, 1.0).sqrt();
            let hw = 0.9 * tip.min(base);
            ((hw - p.x.abs()) * aspect * 0.5, q.x.abs())
        }
        LeafShape::Pinnate => compound(q, aspect, &ASH),
        LeafShape::PinnateNarrow => compound(q, aspect, &ROWAN),
        LeafShape::PinnateRound => compound(q, aspect, &ROBINIA),
        LeafShape::Palmate => palmate(q, aspect),
        LeafShape::Nettle => {
            // Widest a quarter of the way up, drawn out to a long point.
            let body = (std::f32::consts::PI * s.powf(0.5))
                .sin()
                .max(0.0)
                .powf(0.75);
            // Coarse teeth leaning towards the tip, none at the foot or the point.
            let toothed = smoothstep(0.04, 0.12, s) * (1.0 - smoothstep(0.86, 0.97, s));
            let saw = (s * 11.0).fract();
            let hw = 0.97 * body * (1.0 - 0.2 * saw * toothed);
            // The heart: two rounded lobes either side of a notch where the stalk
            // meets the blade.
            let notch = 0.22 * (1.0 - s / 0.07).max(0.0);
            let d = (hw - p.x.abs()).min(p.x.abs() - notch) * aspect * 0.5;
            let d = if p.y < stalk { -1.0 } else { d };
            // The stalk runs into the blade past the notch.
            let stalk_line = segment(q, Vec2::ZERO, Vec2::new(0.0, stalk + 0.08)).0;
            // Three veins from the foot and side veins off the middle one.
            let fan = |slant: f32| {
                let dir = Vec2::new(slant, 1.0).normalize();
                let along = q.dot(dir).clamp(0.0, 0.55);
                (q - dir * along).length()
            };
            let main = fan(0.32).min(fan(-0.32));
            (
                d.max(0.012 - stalk_line),
                side_veins(7.0, 0.45).min(q.x.abs()).min(main),
            )
        }
    }
}

/// The outline of one leaflet of a compound leaf (see [`Leaflet`]).
#[derive(Clone, Copy)]
enum Blade {
    /// Widest below the middle, drawn out to a point.
    Pointed,
    /// Long and narrow with nearly parallel sides.
    Oblong,
    /// An ellipse, rounded at both ends.
    Oval,
    /// Widest beyond the middle, narrowing to a wedge at its foot.
    Obovate,
}

/// The outline of a leaflet and the teeth along its edges.
#[derive(Clone, Copy)]
struct Edge {
    blade: Blade,
    /// Teeth along each edge of a leaflet, and how deep they cut (of its half-width).
    teeth: f32,
    depth: f32,
}

/// How the leaflets of a pinnate leaf sit on its stalk.
struct Leaflets {
    /// Pairs of leaflets along the stalk; one more ends it.
    pairs: u32,
    /// Where the lowest and the highest pair sit along the leaf, 0 base to 1 tip.
    first: f32,
    last: f32,
    /// Angle between a leaflet and the stalk ahead of it, in degrees.
    angle: f32,
    /// Length of a side leaflet and of the one at the end, in leaf lengths.
    length: f32,
    end: f32,
    /// Width of a leaflet over its length.
    width: f32,
    /// How much shorter the lowest pair is than the highest, 0 to 1.
    smaller_below: f32,
    edge: Edge,
}

/// An ash leaf: four pairs and one, pointed and finely toothed.
const ASH: Leaflets = Leaflets {
    pairs: 4,
    first: 0.2,
    last: 0.66,
    angle: 58.0,
    length: 0.27,
    end: 0.3,
    width: 0.34,
    smaller_below: 0.2,
    edge: Edge {
        blade: Blade::Pointed,
        teeth: 16.0,
        depth: 0.12,
    },
};

/// A rowan leaf: six pairs and one, narrow, toothed towards their ends.
const ROWAN: Leaflets = Leaflets {
    pairs: 6,
    first: 0.16,
    last: 0.74,
    angle: 68.0,
    length: 0.24,
    end: 0.22,
    width: 0.3,
    smaller_below: 0.12,
    edge: Edge {
        blade: Blade::Oblong,
        teeth: 14.0,
        depth: 0.2,
    },
};

/// A robinia leaf: five pairs and one, oval and smooth-edged.
const ROBINIA: Leaflets = Leaflets {
    pairs: 5,
    first: 0.16,
    last: 0.78,
    angle: 76.0,
    length: 0.18,
    end: 0.18,
    width: 0.52,
    smaller_below: 0.1,
    edge: Edge {
        blade: Blade::Oval,
        teeth: 0.0,
        depth: 0.0,
    },
};

/// One leaflet from `base` along the unit `dir`, `length` long and `width` of it wide:
/// how far inside it `q` is (in leaf lengths, as [`leaf_outline`]) and how far from
/// its midrib and side veins.
fn leaflet(q: Vec2, base: Vec2, dir: Vec2, length: f32, width: f32, edge: Edge) -> (f32, f32) {
    let Edge {
        blade,
        teeth,
        depth,
    } = edge;
    let rel = q - base;
    let along = rel.dot(dir);
    let across = rel.perp_dot(dir).abs();
    let a = (along / length).clamp(0.0, 1.0);
    let shape = match blade {
        Blade::Pointed => (std::f32::consts::PI * a.powf(0.72))
            .sin()
            .max(0.0)
            .powf(0.8),
        Blade::Oblong => (std::f32::consts::PI * a.powf(0.85))
            .sin()
            .max(0.0)
            .powf(0.45),
        Blade::Oval => (1.0 - (2.0 * a - 1.0).powi(2)).max(0.0).sqrt(),
        Blade::Obovate => (std::f32::consts::PI * a.powf(1.9))
            .sin()
            .max(0.0)
            .powf(0.5),
    };
    // Teeth lean towards the leaflet's end; the foot of a leaflet has none, and a
    // rowan's only its outer part.
    let toothed = match blade {
        Blade::Oblong => smoothstep(0.25, 0.45, a),
        _ => smoothstep(0.08, 0.2, a),
    } * (1.0 - smoothstep(0.9, 1.0, a));
    let saw = (a * teeth).fract();
    let half = width * 0.5 * length * shape * (1.0 - depth * saw * toothed);
    let beyond = (-along).max(along - length).max(0.0);
    let inside = half - across - beyond;
    // A midrib, and side veins running out and forward from it.
    let count = 7.0;
    let k = (a - across / length * 0.9) * count;
    let side = (k - k.round()).abs() / count * length;
    (inside, across.min(side))
}

/// A pinnate leaf: a stalk, pairs of leaflets along it and one at its end.
fn compound(q: Vec2, aspect: f32, l: &Leaflets) -> (f32, f32) {
    let reach = aspect * 0.5 * 0.97;
    let top = l.last + 0.015;
    // The stalk, thinning towards the end leaflet.
    let (d, t) = segment(q, Vec2::ZERO, Vec2::new(0.0, top));
    let mut best = 0.0075 * (1.0 - 0.45 * t) - d;
    let mut vein = d;
    // The leaflet `q` lies deepest in, and its veins: only one leaflet's veins show
    // where two overlap.
    let mut leaf = (f32::MIN, f32::MAX);
    let x = Vec2::new(q.x.abs(), q.y);
    // A pair lies on both sides, so one side of the leaf is enough.
    let turn = l.angle.to_radians();
    let dir = Vec2::new(turn.sin(), turn.cos());
    for i in 0..l.pairs {
        let f = if l.pairs > 1 {
            i as f32 / (l.pairs - 1) as f32
        } else {
            1.0
        };
        let y = l.first + (l.last - l.first) * f;
        let length = l.length * (1.0 - l.smaller_below * (1.0 - f));
        // No leaflet reaches past the card's edge.
        let length = length.min((reach - 0.5 * l.width * length) / dir.x.max(0.1));
        // A short stalk of its own.
        let foot = Vec2::new(0.0, y) + dir * 0.012;
        let (dd, vv) = leaflet(x, foot, dir, length, l.width, l.edge);
        let stalk = segment(x, Vec2::new(0.0, y), foot).0;
        best = best.max(0.004 - stalk);
        vein = vein.min(stalk);
        if dd > leaf.0 {
            leaf = (dd, vv);
        }
    }
    let end = l.end.min(0.985 - top);
    let (dd, vv) = leaflet(q, Vec2::new(0.0, top), Vec2::Y, end, l.width, l.edge);
    if dd > leaf.0 {
        leaf = (dd, vv);
    }
    (best.max(leaf.0), vein.min(leaf.1))
}

/// Leaflets of a palmate leaf, spreading from the end of its stalk.
const FINGERS: u32 = 7;

/// The leaflets of a palmate leaf: widest towards their ends, toothed.
const PALMATE_EDGE: Edge = Edge {
    blade: Blade::Obovate,
    teeth: 22.0,
    depth: 0.1,
};

/// Where the leaflets of a palmate leaf spread from, up its card.
const PALM_HUB: f32 = 0.3;

/// A palmate leaf: a long stalk, and seven leaflets spreading from its end, the
/// middle one the longest and those at the sides the shortest.
fn palmate(q: Vec2, aspect: f32) -> (f32, f32) {
    let hub = Vec2::new(0.0, PALM_HUB);
    let (d, t) = segment(q, Vec2::ZERO, hub);
    let best = 0.01 * (1.0 - 0.3 * t) - d;
    let reach = aspect * 0.5 * 0.97;
    let x = Vec2::new(q.x.abs(), q.y);
    let width = 0.3;
    let mut leaf = (f32::MIN, f32::MAX);
    for i in 0..=FINGERS / 2 {
        // 0 is the middle leaflet, 3 the lowest at the side.
        let f = i as f32 / (FINGERS / 2) as f32;
        let turn = (96.0 * f).to_radians();
        let dir = Vec2::new(turn.sin(), turn.cos());
        let length = (0.985 - PALM_HUB) * (1.0 - 0.55 * f.powf(1.2));
        let length = if dir.x > 0.1 {
            length.min((reach - 0.4 * width * length) / dir.x)
        } else {
            length
        };
        // Each leaflet sits a little out from the hub on a stalk too short to see.
        let foot = hub + dir * 0.01;
        let (dd, vv) = leaflet(x, foot, dir, length, width, PALMATE_EDGE);
        if dd > leaf.0 {
            leaf = (dd, vv);
        }
    }
    (best.max(leaf.0), d.min(leaf.1))
}

/// A spruce shoot: a twig with short side twigs, every one of them bristling with short
/// stiff needles leaning towards its tip, like a bottle brush seen from the side.
fn shoot(q: Vec2, aspect: f32) -> (f32, f32) {
    const PAIRS: u32 = 6;
    let half = aspect * 0.5;
    let mut best = -1.0f32;
    let mut vein = f32::MAX;
    let mut twig = |a: Vec2, b: Vec2, needle: f32, key: f32| {
        let (d, t) = segment(q, a, b);
        let ab = b - a;
        let len = ab.length().max(1e-6);
        let across = ((q - a).perp_dot(ab) / len).abs();
        // The twig itself.
        best = best.max(0.006 * (1.0 - 0.6 * t) - d);
        vein = vein.min(d);
        let reach = needle * (1.0 - 0.45 * t);
        let ahead = (q - a).dot(ab) / (len * len);
        if across > reach || !(0.0..1.0).contains(&ahead) {
            return;
        }
        // Needles every `gap` along the twig, leaning forward: shift by how far out
        // the point is, then measure to the nearest needle.
        let gap = 0.011;
        let along = t * len - across * 0.65;
        let k = (along / gap).round();
        let hash = ((k + key) * 12.9898).sin() * 43_758.547;
        let hash = hash - hash.floor();
        if across > reach * (0.7 + 0.3 * hash) {
            return;
        }
        let off = (along - k * gap).abs() * 0.84;
        best = best.max(0.0032 * (1.0 - across / reach * 0.8) - off);
    };
    twig(Vec2::ZERO, Vec2::new(0.0, 0.97), 0.05, 0.0);
    for i in 0..PAIRS * 2 {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let k = (i / 2) as f32;
        let y = 0.1 + 0.72 * (k + 0.5 * (i % 2) as f32) / PAIRS as f32;
        let wobble = ((i as f32 + 1.0) * 78.233).sin() * 0.5 + 0.5;
        let length = (half - 0.05) * (0.45 + 0.4 * (1.0 - y).powf(0.6) + 0.15 * wobble);
        let a = Vec2::new(0.0, y);
        let b = a + Vec2::new(side * length * (0.7 + 0.2 * wobble), length * 0.65);
        twig(a, b, 0.042, 31.0 * (i + 1) as f32);
    }
    (best, vein)
}

/// Long needles fanning out from a point near the base, of uneven length and spread,
/// over a short stub of shoot.
fn tuft(q: Vec2, aspect: f32) -> (f32, f32) {
    let root = TUFT_ROOT;
    let shoot = segment(q, Vec2::ZERO, root + Vec2::new(0.0, 0.06)).0;
    let mut best = 0.016 * (1.0 - q.y * 2.0).max(0.4) - shoot;
    let mut vein = shoot;
    for i in 0..TUFT_NEEDLES {
        let (tip, _) = tuft_needle(i, aspect);
        let (d, along) = segment(q, root, tip);
        let w = 0.0055 * (1.0 - along * 0.85);
        best = best.max(w - d);
        vein = vein.min(d);
    }
    (best, vein)
}

/// Needles in a tuft, and where they fan out from.
const TUFT_NEEDLES: u32 = 34;
const TUFT_ROOT: Vec2 = Vec2::new(0.0, 0.1);

/// The tip of needle `i` of a tuft, and how old it is: 0 for this year's in the
/// middle of the fan, pointing on along the shoot, to 1 for the oldest at its sides.
fn tuft_needle(i: u32, aspect: f32) -> (Vec2, f32) {
    let half = aspect * 0.5 * 0.97;
    let k = i as f32;
    // A fixed scatter: every tuft is the same picture, the plant turns them.
    let jitter = (k * 12.9898).sin() * 43_758.547;
    let jitter = jitter - jitter.floor();
    let spread = (k + 0.5) / TUFT_NEEDLES as f32 * 2.0 - 1.0 + (jitter - 0.5) * 0.06;
    let length = 0.62 + 0.3 * jitter;
    let dir = Vec2::new(spread * half / length.max(0.1), 1.0).normalize();
    let tip = TUFT_ROOT + dir * length * (1.0 - 0.1 * spread.abs());
    let age = (spread.abs() + (jitter - 0.5) * 0.3).clamp(0.0, 1.0);
    (tip, age)
}

/// A tuft of needles, each its own shade by its age (see [`tuft_needle`]): the young
/// ones in the middle brighter and, on a green tuft, a more vivid green; the old ones
/// at the sides darker, the very oldest yellowing a little. A tuft that is not green
/// (a withered one) only gets lighter and darker.
fn tuft_texel(color: Rgb, accent: Rgb, cells: f32, uv: Vec2, texel: f32) -> Texel {
    let aspect = LeafShape::Tuft.aspect();
    let p = Vec2::new(uv.x * 2.0 - 1.0, 1.0 - uv.y);
    let q = Vec2::new(p.x * aspect * 0.5, p.y);
    let mut nearest = (f32::MAX, 0.5);
    for i in 0..TUFT_NEEDLES {
        let (tip, age) = tuft_needle(i, aspect);
        let d = segment(q, TUFT_ROOT, tip).0;
        if d < nearest.0 {
            nearest = (d, age);
        }
    }
    let age = nearest.1;
    let green = ((color[1] - color[0].max(color[2])) * 8.0).clamp(0.0, 1.0);
    let young = smoothstep(0.4, 0.1, age);
    let fresh = mix3(
        scale3(color, 1.15),
        scale3(mix3(color, YOUNG_NEEDLE, 0.5), 1.1),
        green,
    );
    let fresh_tip = mix3(
        scale3(accent, 1.1),
        mix3(accent, YOUNG_NEEDLE_TIP, 0.5),
        green,
    );
    let mut c = mix3(color, fresh, young);
    let mut a = mix3(accent, fresh_tip, young);
    let old = smoothstep(0.6, 1.0, age);
    c = scale3(c, 1.0 - 0.25 * old);
    a = scale3(a, 1.0 - 0.15 * old);
    let yellowing = smoothstep(0.9, 1.0, age) * green * 0.4;
    c = mix3(c, [0.5, 0.46, 0.2], yellowing);
    leaf(LeafShape::Tuft, c, a, 1, cells, uv, texel)
}

/// A central rib with `count` leaflets on each side. `forward` is how far each leaflet
/// tip leans towards the frond tip, `width` the leaflet half-width, `length` the leaflet
/// length profile along the frond (0 base, 1 tip).
fn pinnate(
    q: Vec2,
    aspect: f32,
    count: f32,
    rib: f32,
    forward: f32,
    width: f32,
    length: impl Fn(f32) -> f32,
) -> (f32, f32) {
    let reach = aspect * 0.5 * 0.96;
    let rib_d = segment(q, Vec2::ZERO, Vec2::new(0.0, 0.97)).0;
    let mut best = rib * 0.5 * (1.0 - q.y * 0.7) - rib_d;
    let mut vein = rib_d;
    let x = q.x.abs();
    // Only the leaflets near this height can cover the point.
    let centre = (q.y * count).floor();
    let span = (forward * count).ceil() + 1.0;
    let mut i = (centre - span).max(1.0);
    while i <= (centre + 1.0).min(count) {
        let t = i / (count + 1.0);
        let len = reach * length(t);
        let a = Vec2::new(0.0, t * 0.95);
        let b = Vec2::new(len, t * 0.95 + forward * (0.6 + 0.4 * length(t)));
        let (d, along) = segment(Vec2::new(x, q.y), a, b);
        let w = width
            * (std::f32::consts::PI * (0.08 + 0.92 * along))
                .sin()
                .max(0.0)
                .powf(0.6);
        best = best.max(w - d);
        vein = vein.min(d);
        i += 1.0;
    }
    (best, vein)
}

/// Width over length of a leaf card with `spray` leaves of `shape` on it.
pub fn leaf_card_aspect(shape: LeafShape, spray: u32) -> f32 {
    if spray > 1 {
        SPRAY_ASPECT
    } else {
        shape.aspect()
    }
}

const SPRAY_ASPECT: f32 = 0.9;

/// Several leaves on a twig: pairs up the stalk and one at the tip.
fn spray_outline(shape: LeafShape, count: u32, p: Vec2) -> (f32, f32) {
    let q = Vec2::new(p.x * SPRAY_ASPECT * 0.5, p.y);
    let twig_top = 0.6;
    let twig = segment(q, Vec2::ZERO, Vec2::new(0.0, twig_top)).0;
    let mut best = 0.011 - twig;
    let mut vein = f32::MAX;
    let aspect = shape.aspect();
    let side_count = count.saturating_sub(1).max(1);
    for i in 0..count {
        let (base, dir, len) = if i == 0 {
            (Vec2::new(0.0, twig_top), Vec2::Y, 0.4)
        } else {
            let k = (i - 1) as f32;
            let t = 0.12 + 0.48 * (k / side_count as f32);
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let lean = 0.95 - 0.25 * (k / side_count as f32);
            (
                Vec2::new(0.0, t),
                Vec2::new(sign * lean.sin(), lean.cos()),
                0.4 - 0.05 * (k % 3.0),
            )
        };
        let rel = q - base;
        let along = rel.dot(dir) / len;
        let across = (rel.x * dir.y - rel.y * dir.x) / len;
        let local = Vec2::new(across / (aspect * 0.5), along);
        if !(0.0..=1.0).contains(&local.y) || local.x.abs() > 1.0 {
            continue;
        }
        let (d, v) = leaf_outline(shape, local);
        if d * len > best {
            best = d * len;
            vein = v * len;
        }
    }
    (best, vein.min(twig + 0.004))
}

/// The outline and veins of a leaf texture at `uv`, see [`leaf_outline`], and with
/// `cells` the walls of its cells among the veins: the value of the cell is the third.
fn leaf_lines(shape: LeafShape, spray: u32, cells: f32, uv: Vec2) -> (f32, f32, Option<f32>) {
    let p = Vec2::new(uv.x * 2.0 - 1.0, 1.0 - uv.y);
    let (d, vein) = if spray > 1 {
        spray_outline(shape, spray.min(9), p)
    } else {
        leaf_outline(shape, p)
    };
    if cells <= 0.0 {
        return (d, vein, None);
    }
    let aspect = leaf_card_aspect(shape, spray);
    let (wall, own) = membrane(Vec2::new(p.x * aspect * 0.5, p.y), cells);
    // A wall is a finer line than a vein.
    (d, vein.min(wall * 2.2 + 0.001), Some(own))
}

fn leaf(
    shape: LeafShape,
    color: Rgb,
    accent: Rgb,
    spray: u32,
    cells: f32,
    uv: Vec2,
    texel: f32,
) -> Texel {
    let (d, vein, cell) = leaf_lines(shape, spray, cells, uv);
    let alpha = smoothstep(-texel, texel, d);
    let vein_line = 1.0 - smoothstep(0.002, 0.012, vein);
    let mottle = fbm(uv, (9, 9), 3, 17);
    let edge = 1.0 - smoothstep(0.0, 0.07, d);
    let mut c = scale3(color, 0.82 + 0.36 * mottle);
    if let Some(own) = cell {
        // Every cell is a pane of its own: a little lighter or darker, some of them
        // towards the accent.
        c = mix3(c, accent, smoothstep(0.55, 1.0, own) * 0.35);
        c = scale3(c, 0.88 + 0.24 * own);
    }
    c = mix3(
        c,
        accent,
        (edge * 0.55 + (mottle - 0.5) * 0.5).clamp(0.0, 1.0) * 0.6,
    );
    // Stinging hairs: short pale bristles scattered over the blade, thicker on the
    // veins.
    let mut hairs = 0.0;
    if shape == LeafShape::Nettle {
        hairs = stinging_hairs(uv) * alpha;
        c = mix3(c, [0.85, 0.9, 0.78], hairs * 0.75);
    }
    // Veins are paler than the blade.
    c = mix3(
        c,
        [c[0] * 1.5 + 0.06, c[1] * 1.4 + 0.08, c[2] * 1.3 + 0.03],
        vein_line * 0.55,
    );
    // Pixels outside the outline keep the leaf colour so that filtering does not darken
    // the edge.
    if alpha < 0.02 {
        c = color;
    }
    let mut height = vein_line * 0.6 + mottle * 0.25 + (1.0 - edge) * 0.3;
    if shape == LeafShape::Nettle {
        height += hairs * 0.4;
    }
    Texel {
        color: c,
        alpha,
        height,
    }
}

/// Short bristles, each a small streak pointing to the leaf's tip, about one in three
/// of 48 × 48 cells; tiles.
fn stinging_hairs(uv: Vec2) -> f32 {
    let cells = 48;
    let p = uv * cells as f32;
    let cell = p.floor();
    let mut best = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = cell + Vec2::new(dx as f32, dy as f32);
            let h = |k: u32| noise(c, (cells, cells), 211 + k);
            if h(0) < 0.66 {
                continue;
            }
            let foot = c + Vec2::new(h(1), h(2));
            // Towards the tip, which is at v = 0.
            let tip = foot + Vec2::new(0.4 * (h(3) - 0.5), -0.9);
            let (d, _) = segment(p, foot, tip);
            best = best.max(1.0 - smoothstep(0.05, 0.16, d));
        }
    }
    best
}

/// How many needles of different shades sit side by side in a single-needle texture:
/// a needle picks its own with [`needle_shade_u`].
pub const NEEDLE_SHADES: u32 = 6;

/// The `u` range of shade `shade` (wrapped) in a single-needle texture.
pub fn needle_shade_u(shade: u32) -> (f32, f32) {
    let w = 1.0 / NEEDLE_SHADES as f32;
    let c = (shade % NEEDLE_SHADES) as f32;
    (c * w, (c + 1.0) * w)
}

/// The green of the needles a shoot grew this year, and of their tips.
const YOUNG_NEEDLE: Rgb = [0.27, 0.56, 0.17];
const YOUNG_NEEDLE_TIP: Rgb = [0.38, 0.68, 0.24];

/// A single-needle texture: [`NEEDLE_SHADES`] needles side by side, from fresh
/// through silvery, pale and dark to yellowing and dead, so that no two neighbours
/// on a shoot need be the same green.
fn needle(color: Rgb, accent: Rgb, cells: f32, uv: Vec2, texel: f32) -> Texel {
    let n = NEEDLE_SHADES as f32;
    let column = (uv.x * n).floor().clamp(0.0, n - 1.0);
    let local = Vec2::new(uv.x * n - column, uv.y);
    let grey = [0.5, 0.55, 0.52];
    let (c, a) = match column as u32 {
        // Fresh: this year's needles at the end of a shoot, a brighter, more vivid
        // green than the rest, with no yellow in it.
        0 => (
            scale3(mix3(color, YOUNG_NEEDLE, 0.5), 1.1),
            mix3(accent, YOUNG_NEEDLE_TIP, 0.5),
        ),
        // Silvery: the waxy bloom of a pine's needles.
        1 => (
            mix3(mix3(color, accent, 0.55), grey, 0.3),
            mix3(accent, grey, 0.4),
        ),
        // Pale sage.
        2 => (scale3(mix3(color, accent, 0.3), 1.12), accent),
        // Dark, in shade.
        3 => (scale3(color, 0.68), scale3(accent, 0.8)),
        // Yellowing.
        4 => (
            mix3(color, [0.5, 0.46, 0.2], 0.5),
            mix3(accent, [0.62, 0.55, 0.3], 0.5),
        ),
        // Dead and brown.
        _ => (mix3(color, [0.45, 0.3, 0.15], 0.8), [0.55, 0.42, 0.25]),
    };
    let mut out = leaf(LeafShape::Needle, c, a, 1, cells, local, texel * n);
    // A needle is paler at its sheath and greener at its tip.
    out.color = mix3(
        out.color,
        scale3(a, 1.05),
        smoothstep(0.75, 1.0, uv.y) * 0.35,
    );
    out
}

fn blade(base: Rgb, tip: Rgb, dry: Rgb, uv: Vec2) -> Texel {
    let t = 1.0 - uv.y;
    let is_dry = uv.x >= 0.5;
    let u = (uv.x * 2.0).fract();
    let streak = noise(Vec2::new(uv.x * 28.0, uv.y * 2.0), (28, 2), 5);
    let rib = 1.0 - smoothstep(0.0, 0.12, (u - 0.5).abs());
    let mut c = mix3(base, tip, smoothstep(0.0, 1.0, t));
    if is_dry {
        c = mix3(c, dry, smoothstep(0.0, 0.35, t));
    }
    c = scale3(c, 0.86 + 0.24 * streak + 0.12 * rib);
    Texel {
        color: c,
        alpha: 1.0,
        height: rib * 0.7 + streak * 0.3,
    }
}

fn petal(color: Rgb, inner: Rgb, pointed: f32, uv: Vec2, texel: f32) -> Texel {
    let x = uv.x * 2.0 - 1.0;
    let s = 1.0 - uv.y;
    let tip_power = mix(0.28, 1.1, pointed.clamp(0.0, 1.0));
    let raw = s.powf(0.5) * (1.0 - s).powf(tip_power);
    // Normalise so the widest point reaches the card edge.
    let peak_s = 0.5 / (0.5 + tip_power);
    let peak = peak_s.powf(0.5) * (1.0 - peak_s).powf(tip_power);
    // The foot of the petal keeps some width, so that it visibly joins the flower.
    let hw = (0.96 * raw / peak.max(1e-4)).max(0.2 * (1.0 - s));
    let d = (hw - x.abs()) * 0.5;
    let alpha = smoothstep(-texel, texel, d);
    let streak = noise(
        Vec2::new(x / hw.max(0.15) * 7.0 + 20.0, s * 2.0),
        (64, 4),
        3,
    );
    let mut c = mix3(inner, color, smoothstep(0.02, 0.45, s));
    c = scale3(c, 0.86 + 0.26 * streak);
    if alpha < 0.02 {
        c = color;
    }
    Texel {
        color: c,
        alpha,
        height: streak * 0.5 + (1.0 - x.abs() / hw.max(0.05)).clamp(0.0, 1.0) * 0.5,
    }
}

fn blossom(color: Rgb, centre_color: Rgb, petals: u32, uv: Vec2, texel: f32) -> Texel {
    let p = uv - Vec2::splat(0.5);
    let r = p.length();
    let theta = p.y.atan2(p.x);
    let n = petals.clamp(3, 12) as f32;
    let lobe = (theta * n * 0.5).cos().abs();
    let radius = 0.47 * (0.3 + 0.7 * lobe.powf(0.45));
    let d = radius - r;
    let alpha = smoothstep(-texel, texel, d);
    let heart = 1.0 - smoothstep(0.07, 0.1, r);
    let fade = smoothstep(0.08, 0.34, r);
    let mut c = mix3(scale3(color, 0.78), color, fade);
    // The seam between neighbouring petals is a little darker.
    c = scale3(c, 0.82 + 0.18 * smoothstep(0.0, 0.35, lobe));
    let dots = noise(uv * 48.0, (48, 48), 9);
    c = mix3(c, scale3(centre_color, 0.75 + 0.5 * dots), heart);
    if alpha < 0.02 {
        c = color;
    }
    Texel {
        color: c,
        alpha,
        height: heart * 0.6 + lobe * 0.4,
    }
}

fn fruit(color: Rgb, blush: Rgb, uv: Vec2) -> Texel {
    let mottle = fbm(uv, (4, 4), 3, 23);
    let speck = smoothstep(0.78, 0.9, noise(uv * 40.0, (40, 40), 41));
    // `v` runs from the stalk end (0) to the far end (1).
    let ripen = smoothstep(0.25, 0.95, uv.y * 0.6 + mottle * 0.6);
    let mut c = mix3(blush, color, ripen);
    c = scale3(c, 0.88 + 0.24 * mottle);
    c = mix3(c, [c[0] + 0.25, c[1] + 0.22, c[2] + 0.15], speck * 0.45);
    Texel {
        color: c,
        alpha: 1.0,
        height: mottle * 0.3 + speck * 0.2,
    }
}

fn centre(color: Rgb, uv: Vec2) -> Texel {
    let p = uv - Vec2::splat(0.5);
    let r = p.length() * 2.0;
    let theta = p.y.atan2(p.x);
    // Seeds packed in crossing spirals.
    let a = ((theta * 8.0 + r * 18.0).sin() * (theta * 13.0 - r * 18.0).sin()).abs();
    let bump = a.powf(0.6);
    let c = scale3(
        color,
        mix(0.55, 1.0, smoothstep(0.1, 0.9, r)) * (0.75 + 0.4 * bump),
    );
    Texel {
        color: c,
        alpha: 1.0,
        height: bump,
    }
}

/// Where on a surface its glow sits. Each kind of texture draws the patterns it has a
/// shape for and falls back to the nearest one for the rest: bark has no outline, so
/// its edges are its cracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlowPattern {
    /// No glow.
    #[default]
    Off,
    /// The whole surface, evenly.
    Whole,
    /// Leaf veins, the rib of a blade, lines along a petal, the furrows of bark.
    Veins,
    /// The outline of a leaf or petal.
    Edges,
    /// Scattered dots.
    Spots,
    /// The low places of bark: furrows, marks, the gaps between plates and rings.
    Cracks,
    /// Fading in towards the tip of a leaf, blade or petal.
    Tip,
}

impl GlowPattern {
    pub const ALL: [GlowPattern; 7] = [
        GlowPattern::Off,
        GlowPattern::Whole,
        GlowPattern::Veins,
        GlowPattern::Edges,
        GlowPattern::Spots,
        GlowPattern::Cracks,
        GlowPattern::Tip,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GlowPattern::Off => "Off",
            GlowPattern::Whole => "Whole",
            GlowPattern::Veins => "Veins",
            GlowPattern::Edges => "Edges",
            GlowPattern::Spots => "Spots",
            GlowPattern::Cracks => "Cracks",
            GlowPattern::Tip => "Tip",
        }
    }

    /// Whether the pattern needs a picture; the others are one value everywhere.
    pub fn has_map(self) -> bool {
        !matches!(self, GlowPattern::Off | GlowPattern::Whole)
    }
}

/// The glow map of a texture: how much of the material's glow each texel gives off, as a
/// grey sRGB image the size of the colour texture. `None` for the patterns that are the
/// same everywhere.
///
/// It is drawn apart from [`render`] so that a plant without glow costs nothing and
/// renders exactly what it did before glow existed.
pub fn render_glow(
    spec: &TextureSpec,
    paint: &Paint,
    pattern: GlowPattern,
    size: u32,
) -> Option<Vec<u8>> {
    if !pattern.has_map() {
        return None;
    }
    let size = size.clamp(16, 2048);
    let inv = 1.0 / size as f32;
    let mut out = vec![255u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let uv = Vec2::new((x as f32 + 0.5) * inv, (y as f32 + 0.5) * inv);
            let glow = glow_at(spec, paint.cells, pattern, uv, inv).clamp(0.0, 1.0);
            // Stored in sRGB, as glTF reads emission textures.
            let encoded = |glow: f32| {
                let glow = glow.clamp(0.0, 1.0);
                let encoded = if glow <= 0.003_130_8 {
                    glow * 12.92
                } else {
                    1.055 * glow.powf(1.0 / 2.4) - 0.055
                };
                (encoded * 255.0 + 0.5) as u8
            };
            let i = ((y * size + x) * 4) as usize;
            match glass(spec, paint, pattern, uv, inv) {
                // Light through the cells takes their colour; the veins stay white.
                Some(cells) => {
                    for (k, cell) in cells.into_iter().enumerate() {
                        out[i + k] = encoded(glow.max(cell));
                    }
                }
                None => out[i..i + 3].fill(encoded(glow)),
            }
        }
    }
    Some(out)
}

/// The light that comes through the cells of a membrane leaf with lit veins: each cell in
/// its own colour, some brighter than others, like stained glass. `None` for every other
/// texture, whose glow has no colour of its own.
fn glass(
    spec: &TextureSpec,
    paint: &Paint,
    pattern: GlowPattern,
    uv: Vec2,
    texel: f32,
) -> Option<Rgb> {
    let TextureSpec::Leaf { shape, spray, .. } = *spec else {
        return None;
    };
    if paint.cells <= 0.0 || !matches!(pattern, GlowPattern::Veins | GlowPattern::Cracks) {
        return None;
    }
    let (d, _, own) = leaf_lines(shape, spray, paint.cells, uv);
    let inside = smoothstep(-texel, texel, d);
    // Deeper than the leaf's own colour, as glass is with light behind it.
    let color = shade(spec, paint, uv, texel)
        .color
        .map(|c| c.max(0.0).powf(1.5));
    let peak = color[0].max(color[1]).max(color[2]).max(0.02);
    let light = inside * (0.1 + 0.3 * own.unwrap_or(0.5));
    Some(scale3(color, light / peak))
}

/// Round dots of several sizes, about half of `cells` × `cells` of them; tiles.
fn dots(uv: Vec2, cells: i32, seed: u32) -> f32 {
    let p = uv * cells as f32;
    let cell = p.floor();
    let mut best = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = cell + Vec2::new(dx as f32, dy as f32);
            let h = |k: u32| noise(c, (cells, cells), seed + k);
            if h(0) < 0.45 {
                continue;
            }
            let centre = c + Vec2::new(0.3 + 0.4 * h(1), 0.3 + 0.4 * h(2));
            let radius = 0.14 + 0.2 * h(3);
            let d = (p - centre).length();
            best = best.max(1.0 - smoothstep(radius * 0.35, radius, d));
        }
    }
    best
}

fn glow_at(spec: &TextureSpec, cells: f32, pattern: GlowPattern, uv: Vec2, texel: f32) -> f32 {
    use GlowPattern::*;
    match *spec {
        // Cards and cut faces don't glow.
        TextureSpec::Cards(_)
        | TextureSpec::Voxels(_)
        | TextureSpec::EndGrain { .. }
        | TextureSpec::Deadwood { .. } => 0.0,
        TextureSpec::Bark { style, color, seed } => match pattern {
            Spots => dots(uv, 7, seed + 53),
            _ => {
                // The lowest seventh or so of each style's heights: its furrows.
                let (low, high) = match style {
                    BarkStyle::Furrowed => (0.36, 0.5),
                    BarkStyle::Smooth => (0.175, 0.205),
                    BarkStyle::Birch => (0.3, 0.7),
                    BarkStyle::Ringed => (0.2, 0.42),
                    BarkStyle::Scaly => (0.1, 0.4),
                    BarkStyle::Scales => (0.12, 0.42),
                    BarkStyle::Striped => (0.2, 0.45),
                    BarkStyle::Crystal => (0.1, 0.4),
                    BarkStyle::Spiral => (0.04, 0.2),
                    BarkStyle::Fluted => (0.12, 0.3),
                };
                1.0 - smoothstep(low, high, bark(style, color, seed, uv).height)
            }
        },
        TextureSpec::Leaf { shape, spray, .. } => {
            let p = Vec2::new(uv.x * 2.0 - 1.0, 1.0 - uv.y);
            let (d, vein, _) = leaf_lines(shape, spray, cells, uv);
            let inside = smoothstep(-texel, texel, d);
            inside
                * match pattern {
                    // Wider than the drawn vein, with a faint light in the blade between.
                    Veins | Cracks => 0.04 + 0.96 * (1.0 - smoothstep(0.002, 0.009, vein)),
                    Edges => 1.0 - smoothstep(0.0, 0.035, d),
                    Spots => dots(uv, 9, 71),
                    _ => smoothstep(0.3, 0.95, p.y),
                }
        }
        TextureSpec::Blade { .. } => {
            let u = (uv.x * 2.0).fract();
            let across = (u - 0.5).abs();
            match pattern {
                Veins | Cracks => 1.0 - smoothstep(0.02, 0.14, across),
                Edges => smoothstep(0.3, 0.48, across),
                Spots => dots(Vec2::new(uv.x * 2.0, uv.y), 8, 83),
                _ => smoothstep(0.35, 1.0, 1.0 - uv.y),
            }
        }
        TextureSpec::Petal { pointed, .. } => {
            let x = uv.x * 2.0 - 1.0;
            let s = 1.0 - uv.y;
            let tip_power = mix(0.28, 1.1, pointed.clamp(0.0, 1.0));
            let raw = s.powf(0.5) * (1.0 - s).powf(tip_power);
            let peak_s = 0.5 / (0.5 + tip_power);
            let peak = peak_s.powf(0.5) * (1.0 - peak_s).powf(tip_power);
            let hw = (0.96 * raw / peak.max(1e-4)).max(0.2 * (1.0 - s));
            let d = (hw - x.abs()) * 0.5;
            let inside = smoothstep(-texel, texel, d);
            inside
                * match pattern {
                    Veins | Cracks => {
                        // Lines that fan out from the foot and follow the outline.
                        let k = x / hw.max(0.08) * 3.5;
                        let line = (k - k.round()).abs() * hw.max(0.08) / 3.5;
                        0.05 + 0.95 * (1.0 - smoothstep(0.006, 0.03, line))
                    }
                    Edges => 1.0 - smoothstep(0.0, 0.04, d),
                    Spots => dots(uv, 7, 97),
                    _ => smoothstep(0.3, 0.95, s),
                }
        }
        TextureSpec::Blossom { petals, .. } => {
            let p = uv - Vec2::splat(0.5);
            let r = p.length();
            let theta = p.y.atan2(p.x);
            let n = petals.clamp(3, 12) as f32;
            let lobe = (theta * n * 0.5).cos().abs();
            let d = 0.47 * (0.3 + 0.7 * lobe.powf(0.45)) - r;
            let inside = smoothstep(-texel, texel, d);
            inside
                * match pattern {
                    Veins | Cracks => {
                        // The middle of every petal, and the heart they meet in.
                        let step = std::f32::consts::TAU / n;
                        let middle = (theta / step).round() * step;
                        let line = (r * (theta - middle).sin()).abs();
                        let heart = 1.0 - smoothstep(0.05, 0.09, r);
                        (1.0 - smoothstep(0.004, 0.02, line)).max(heart)
                    }
                    Edges => 1.0 - smoothstep(0.0, 0.035, d),
                    Spots => dots(uv, 8, 103),
                    _ => smoothstep(0.1, 0.42, r),
                }
        }
        TextureSpec::Fruit { .. } => match pattern {
            Spots | Veins | Cracks => dots(uv, 6, 109),
            // A fruit has no outline; its far end glows instead.
            _ => smoothstep(0.25, 0.95, uv.y),
        },
        TextureSpec::Centre { .. } => {
            let p = uv - Vec2::splat(0.5);
            let r = p.length() * 2.0;
            let theta = p.y.atan2(p.x);
            match pattern {
                Edges => smoothstep(0.6, 0.95, r),
                Tip => 1.0 - smoothstep(0.1, 0.9, r),
                _ => ((theta * 8.0 + r * 18.0).sin() * (theta * 13.0 - r * 18.0).sin())
                    .abs()
                    .powf(1.5),
            }
        }
    }
}

/// All mip levels of a square RGBA image, largest first, concatenated. Alpha is nudged
/// up on the smaller levels so cut-out foliage keeps its density in the distance.
pub fn mip_chain(rgba: &[u8], size: u32, masked: bool) -> (Vec<u8>, u32) {
    let mut out = rgba.to_vec();
    let mut level = rgba.to_vec();
    let mut s = size;
    let mut count = 1;
    while s > 1 {
        let half = s / 2;
        let mut next = vec![0u8; (half * half * 4) as usize];
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |dx: u32, dy: u32| {
                        level[(((y * 2 + dy) * s + x * 2 + dx) * 4 + c) as usize] as u32
                    };
                    let mut v = (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4;
                    if masked && c == 3 {
                        v = (v + v / 6).min(255);
                    }
                    next[((y * half + x) * 4 + c) as usize] = v as u8;
                }
            }
        }
        out.extend_from_slice(&next);
        level = next;
        s = half;
        count += 1;
    }
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of a tuft texel halfway along needle `i`.
    fn on_needle(i: u32, color: Rgb, accent: Rgb) -> Rgb {
        let aspect = LeafShape::Tuft.aspect();
        let (tip, _) = tuft_needle(i, aspect);
        let q = TUFT_ROOT.lerp(tip, 0.5);
        let uv = Vec2::new((q.x / (aspect * 0.5) + 1.0) * 0.5, 1.0 - q.y);
        tuft_texel(color, accent, 0.0, uv, 0.001).color
    }

    #[test]
    fn a_tufts_young_needles_are_greener_and_withered_ones_stay_brown() {
        let age = |i: u32| tuft_needle(i, LeafShape::Tuft.aspect()).1;
        let by_age = |a: &u32, b: &u32| age(*a).total_cmp(&age(*b));
        let middle = (0..TUFT_NEEDLES).min_by(by_age).unwrap();
        let side = (0..TUFT_NEEDLES).max_by(by_age).unwrap();
        assert!(age(middle) < 0.1 && age(side) > 0.9);
        // A green tuft: the young needles are brighter and greener.
        let (green, accent) = ([0.2, 0.33, 0.27], [0.3, 0.42, 0.33]);
        let (young, old) = (
            on_needle(middle, green, accent),
            on_needle(side, green, accent),
        );
        let vivid = |c: Rgb| c[1] - c[0].max(c[2]);
        assert!(
            vivid(young) > vivid(old) + 0.03,
            "{young:?} against {old:?}"
        );
        assert!(young[1] > old[1]);
        // A withered tuft gets no green in it.
        let (rust, edge) = ([0.48, 0.3, 0.14], [0.56, 0.4, 0.18]);
        for i in [middle, side] {
            let c = on_needle(i, rust, edge);
            assert!(c[0] > c[1] && c[1] > c[2], "needle {i}: {c:?}");
        }
    }
}
