//! Clipped hedges: a row of shrubs whose shoots are cut back to one body every year.
//!
//! The plant grows as a bush does, with its stems set out along a row. Every branch is
//! walked as usual and then shortened until all its joints lie inside the clipped
//! body ([`Shears`]); what grows from it keeps the length it would have had, so it
//! reaches the surface and is cut there too. A cut shoot keeps every leaf its full
//! length carries, crowded onto what is left of it: buds below a cut break, and a
//! clipped hedge is a dense skin of short leafy shoots over bare wood. The cut draws
//! no random number (only a hedge's stems are set out in their own way), and a plant
//! that is not clipped grows what it did.

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

/// The shape a woody plant is clipped to; [`ClipShape::Off`] unless set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipShape {
    /// Not clipped: the plant grows as it likes.
    #[default]
    Off,
    /// A hedge: a row of stems along x, cut to a long body with straight sides that
    /// may lean in towards the top and edges rounded off.
    Hedge,
}

impl ClipShape {
    pub const ALL: [ClipShape; 2] = [ClipShape::Off, ClipShape::Hedge];

    pub fn label(self) -> &'static str {
        match self {
            ClipShape::Off => "Not clipped",
            ClipShape::Hedge => "Hedge",
        }
    }
}

/// How a woody plant is clipped. The body is as tall as the plant's `height`, centred
/// on its foot, its length along x.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    /// What it is clipped to.
    pub shape: ClipShape,
    /// Length of the hedge along its row, metres.
    pub length: f32,
    /// Width of the hedge at its foot, metres.
    pub width: f32,
    /// How much narrower the top is than the foot, 0 to 0.8: a hedge cut with a batter
    /// lets the light reach its lower sides, which then stay in leaf.
    pub batter: f32,
    /// How round the edges are cut, 0 (sharp) to 1 (the top a half round).
    pub round: f32,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            shape: ClipShape::Off,
            length: 4.0,
            width: 0.8,
            batter: 0.1,
            round: 0.2,
        }
    }
}

impl Clip {
    pub fn on(&self) -> bool {
        self.shape != ClipShape::Off
    }
}

/// What the stems of a hedge overshoot its height by before they are cut.
pub(super) const OVERSHOOT: f32 = 1.4;
/// How far inside the clipped body the wood ends, as a share of a leaf card: the
/// leaves on the cut shoots reach out to the surface.
const INSET: f32 = 0.35;
/// The shortest a cut shoot is left, metres: one that would be cut back to nothing
/// is a stub with its leaves on it.
pub(super) const SHORTEST_CUT: f32 = 0.015;
/// How far inside the body the wood ends on a plant without leaves, metres: its bark
/// reaches out to the surface.
const BARE_INSET: f32 = 0.02;
/// How far a leaf of a clipped plant may grow at a lower level of detail, against its
/// card size. The leaves a lower level keeps grow to cover for the rest; a bush's grow
/// up to threefold, which stood the lowest level of a hedge a metre out of its body.
pub(super) const CLIPPED_LEAF_GROWTH: f32 = 1.6;
/// How far inside the wood's reach a stem is planted, metres.
const STEM_ROOM: f32 = 0.15;

/// A clip worked out for one plant: the body and how far inside it the wood ends.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shears {
    pub(super) clip: Clip,
    pub(super) height: f32,
    pub(super) inset: f32,
}

impl Shears {
    pub(super) fn new(clip: &Clip, height: f32, leaf_size: f32, leaves: bool) -> Option<Self> {
        clip.on().then(|| Shears {
            clip: Clip {
                length: clip.length.max(0.05),
                width: clip.width.max(0.05),
                batter: clip.batter.clamp(0.0, 0.8),
                round: clip.round.clamp(0.0, 1.0),
                ..*clip
            },
            height: height.max(0.05),
            // Never so deep that the wood has no room left inside the top: at most
            // half of its half width. Without leaves the bark itself needs a little.
            inset: (if leaves {
                leaf_size * INSET
            } else {
                BARE_INSET
            })
            .min(clip.width.max(0.05) * 0.25 * (1.0 - clip.batter.clamp(0.0, 0.8))),
        })
    }

    /// Half the width across the row and half the length along it at height `y`.
    fn halves(&self, y: f32) -> (f32, f32) {
        let c = &self.clip;
        let t = (y / self.height).clamp(0.0, 1.0);
        let across = c.width * 0.5 * (1.0 - c.batter * t);
        // The ends lean in as the sides do.
        let along = (c.length * 0.5 - (c.width * 0.5 - across)).max(across);
        (across, along)
    }

    /// How far `p` lies outside the clipped body, metres; negative inside. Exact on
    /// the sides and edges of an upright body, near enough where it leans.
    pub(super) fn distance(&self, p: Vec3) -> f32 {
        let (across, along) = self.halves(p.y);
        let round = self.clip.round * across.min(self.height);
        // A box reaching down without end, its edges rounded: the ground cuts it.
        let q = Vec3::new(
            p.x.abs() - along + round,
            p.y - self.height + round,
            p.z.abs() - across + round,
        );
        q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
    }

    /// Whether wood may reach `p`.
    pub(super) fn holds(&self, p: Vec3) -> bool {
        self.holds_by(p, 0.0)
    }

    /// Whether wood may reach `p` and go on `margin` metres further.
    pub(super) fn holds_by(&self, p: Vec3, margin: f32) -> bool {
        self.distance(p) <= -self.inset - margin
    }

    /// How far inside the body a stem stands from its surface, metres, so that it
    /// is not cut back near the ground.
    pub(super) fn room(&self) -> f32 {
        (self.inset + STEM_ROOM).min(self.clip.length * 0.25)
    }

    /// Where the wood at `p` has to stay inside, pulled in from the body's surface:
    /// the nearest point of the body inset as the wood is, for a start that lies
    /// outside it.
    pub(super) fn keep_in(&self, p: Vec3) -> Vec3 {
        let mut p = p;
        for _ in 0..4 {
            let d = self.distance(p) + self.inset + 0.002;
            if d <= 0.0 {
                break;
            }
            p -= self.normal(p) * d;
        }
        p
    }

    /// The outward direction of the body's surface nearest `p`.
    pub(super) fn normal(&self, p: Vec3) -> Vec3 {
        let e = 0.005;
        let d = |o: Vec3| self.distance(p + o) - self.distance(p - o);
        Vec3::new(d(Vec3::X * e), d(Vec3::Y * e), d(Vec3::Z * e)).normalize_or(Vec3::Y)
    }

    /// The middle of the body behind `p`: leaves are shaded as if they faced away from
    /// it, so the sides, the top and the ends each read as one surface.
    pub(super) fn core(&self, p: Vec3) -> Vec3 {
        let (across, along) = self.halves(p.y);
        let reach = (along - across).max(0.0);
        Vec3::new(
            p.x.clamp(-reach, reach),
            p.y.clamp(0.0, (self.height - across).max(0.0)),
            0.0,
        )
    }

    pub(super) fn length(&self) -> f32 {
        self.clip.length
    }

    pub(super) fn width(&self) -> f32 {
        self.clip.width
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shears(batter: f32, round: f32) -> Shears {
        Shears::new(
            &Clip {
                shape: ClipShape::Hedge,
                length: 4.0,
                width: 1.0,
                batter,
                round,
            },
            2.0,
            0.2,
            true,
        )
        .unwrap()
    }

    #[test]
    fn the_body_is_where_it_should_be() {
        let s = shears(0.0, 0.0);
        assert!((s.distance(Vec3::new(0.0, 1.0, 0.5))).abs() < 1e-5);
        assert!((s.distance(Vec3::new(2.0, 1.0, 0.0))).abs() < 1e-5);
        assert!((s.distance(Vec3::new(0.0, 2.0, 0.0))).abs() < 1e-5);
        assert!(s.distance(Vec3::new(0.0, 1.0, 0.0)) < -0.4);
        assert!(s.distance(Vec3::new(0.0, 1.0, 0.7)) > 0.19);
        assert!(s.normal(Vec3::new(0.3, 1.0, 0.45)).dot(Vec3::Z) > 0.99);
        assert!(s.normal(Vec3::new(0.3, 1.95, 0.0)).dot(Vec3::Y) > 0.99);
        // A batter narrows the top, rounding takes the edges off.
        let leaning = shears(0.4, 0.0);
        assert!(leaning.distance(Vec3::new(0.0, 1.9, 0.45)) > 0.0);
        assert!(leaning.distance(Vec3::new(0.0, 0.1, 0.45)) < 0.0);
        let round = shears(0.0, 1.0);
        assert!(round.distance(Vec3::new(0.0, 1.98, 0.48)) > 0.0);
        assert!(round.distance(Vec3::new(0.0, 1.98, 0.0)) < 0.0);
        // Anything pulled in is inside.
        for p in [Vec3::new(3.0, 3.0, 1.0), Vec3::new(0.2, 1.0, 0.49)] {
            assert!(leaning.holds(leaning.keep_in(p)), "{p}");
        }
    }

    #[test]
    fn off_clips_nothing() {
        assert!(Shears::new(&Clip::default(), 2.0, 0.2, true).is_none());
    }
}
