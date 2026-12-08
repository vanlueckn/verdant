//! Conifers: a straight trunk with rings of branches that shorten towards the top,
//! each carrying sprigs of needles and, if enabled, cones. An old pine is built apart
//! (`pine`): a few crooked limbs that fork into shoots ending in tufts.

use std::f32::consts::{PI, TAU};

use bevy::math::{Vec2, Vec3};

use crate::texture::{LeafShape, NEEDLE_SHADES, mix3, needle_shade_u};

use super::{
    Builder, CONE_KG_PER_M3, ConeShape, ConiferHabit, ConiferParams, GRAVITY, Glow, Look,
    MaterialSpec, NEEDLE_KG_PER_M2, Taper, WindResponse, add_bark, bark_material, detailed,
    leaf_material, voxels,
    woody::{WEATHERED, dieback},
};
use crate::{
    meshdata::{Leaf, Limb, TubePoint, Wind},
    rng::Rng,
    texture::{BarkStyle, TextureSpec},
};

/// The share of the trunk's cross-section that is left for the leader at the very top.
const LEADER_SHARE: f32 = 0.01;
/// The share of a branch's cross-section that is left at its tip.
const TWIG_TIP_SHARE: f32 = 0.03;
/// A branch this long, as a share of the tree's height, swings by the tree's whole sway
/// at its tip. A shorter one swings by less in proportion, so that all turn through the
/// same angle: the short branches near the top, or those of a cypress, would otherwise
/// be thrown about by several times their length and through the trunk.
const FULL_SWAY_LENGTH: f32 = 0.26;
/// Seeds the numbers drawn only for the options added after the first conifers (gaps,
/// stubs). They come from their own generator so that a tree without them draws
/// exactly what it always did.
const RAGGED_SEED: u64 = 0x5241_4747_4544;

/// Dead branches and withered sprigs of an old conifer are decided by generators of
/// their own, seeded by these, the seed and where the branch is, so a tree without
/// them draws exactly what it did and every level and pass agrees.
const DEAD_SEED: u64 = 0x4445_4144_434f;
const WITHERED_SEED: u64 = 0x5749_5448_434f;
/// What withered needles turn to, `RUST_SHARE` of the way from their green: the
/// rusty brown of a dying spruce's sprigs.
const RUST: [f32; 3] = [0.56, 0.31, 0.11];
const RUST_EDGE: [f32; 3] = [0.66, 0.45, 0.17];
const RUST_SHARE: f32 = 0.8;

/// How often a conifer branch at `tn` (0 the foot of the crown, 1 its top) dies
/// against the crown's mean. An old conifer's branches die from the foot of its crown
/// up, shaded by the ones above: an old spruce holds grey dead branches under its
/// green, and its living crown climbs the trunk. `dieback` turned upside down.
fn conifer_dieback(tn: f32) -> f32 {
    dieback(1.0 - tn)
}

/// A number in 0..1 of its own for the branch (or shoot) `a`, `b` of a tree.
fn fate(seed: u32, salt: u64, a: u32, b: u32) -> f32 {
    Rng::new(
        (u64::from(seed) << 32)
            ^ u64::from(a).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ u64::from(b).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ salt,
    )
    .f32()
}

/// Xored with the seed for the generator of a pine's single needles.
const NEEDLE_SEED: u64 = 0x4e45_4544_4c45;

/// The bark of a pine's shoots when it has single needles: grey-brown and scaly with
/// the scars of fallen needles, where the limbs and trunk are orange.
const TWIG_COLOR: [f32; 3] = [0.62, 0.58, 0.51];

/// The joints of a shoot with single needles between one year's growth and the next:
/// it kinks there, and forks.
const YEAR_JOINTS: [usize; 2] = [3, 6];

pub(crate) fn build(
    p: &ConiferParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
) -> WindResponse {
    if p.habit == ConiferHabit::Pine {
        return pine(p, detail, seed, rng, out);
    }
    let bark = || bark_material(p.bark, p.bark_color, seed);
    let needles = || leaf_material(p.needle_shape, p.needle_color, p.needle_accent, 1);
    let (grey, dry) = old_age(p, seed);
    let aspect = p.needle_shape.aspect();
    let bark_v = 1.0 / (TAU * p.trunk_radius).max(0.05);
    let mut ragged = Rng::new(u64::from(seed) ^ RAGGED_SEED);

    // Where the rings of branches leave the trunk, and how far each reaches: a branch
    // takes a share of the trunk's cross-section in proportion to its reach.
    let whorls = p.whorls.max(1);
    let per_whorl = detailed(p.branches_per_whorl as f32, detail.clamp(0.6, 1.2), 3);
    let rings: Vec<(f32, f32)> = (0..whorls)
        .map(|w| {
            let tn = w as f32 / whorls as f32;
            (
                p.crown_start + (1.0 - p.crown_start) * (tn + 0.3 / whorls as f32) * 0.97,
                p.height * p.branch_length * (1.0 - tn).powf(p.crown_shape.max(0.05)).max(0.06),
            )
        })
        .collect();
    let taper = Taper::forked(&rings, LEADER_SHARE).unwrap_or(Taper::even(0.0, LEADER_SHARE));
    let twig = Taper::even(0.0, TWIG_TIP_SHARE);

    // Trunk.
    let segments = detailed(10.0, detail, 4);
    let lean = rng.unit_vec3() * 0.01;
    let mut trunk: Vec<TubePoint> = (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            TubePoint {
                pos: Vec3::Y * p.height * t + lean * p.height * t * t,
                radius: p.trunk_radius * (taper.radius(t) + 0.5 * (-t * 16.0).exp()),
                sway: 0.0,
                limb: Limb::ZERO,
            }
        })
        .collect();
    let rough = add_bark(&p.wood, &mut trunk, p.height);
    let (drawn, drawn_rough) = shown_trunk(out, &trunk, &rough, p.height);
    out.part("bark", bark).tube_sunk(
        &drawn,
        &drawn_rough,
        detailed(9.0, detail, 5),
        Vec2::new(2.0, bark_v),
        0.0,
        0.0,
        p.wood.sink,
    );
    let trunk_at = |t: f32| -> (Vec3, f32) {
        let f = t.clamp(0.0, 1.0) * segments as f32;
        let i = (f as usize).min(segments as usize - 1);
        let k = f - i as f32;
        (
            trunk[i].pos.lerp(trunk[i + 1].pos, k),
            trunk[i].radius + (trunk[i + 1].radius - trunk[i].radius) * k,
        )
    };
    // The trunk where a ring leaves it: what the ring's cards are fixed to.
    let ring_joint = |t: f32| -> TubePoint {
        let f = t.clamp(0.0, 1.0) * segments as f32;
        let i = (f as usize).min(segments as usize - 1);
        let k = f - i as f32;
        TubePoint {
            pos: trunk[i].pos.lerp(trunk[i + 1].pos, k),
            radius: trunk[i].radius + (trunk[i + 1].radius - trunk[i].radius) * k,
            sway: trunk[i].sway + (trunk[i + 1].sway - trunk[i].sway) * k,
            limb: trunk[i].limb,
        }
    };

    let droop = p.droop.to_radians();
    let crown = crown_centre(p);
    let mut spin = rng.f32() * TAU;
    for w in 0..whorls {
        let tn = w as f32 / whorls as f32;
        let (t, reach) = rings[w as usize];
        let (origin, trunk_r) = trunk_at(t);
        // Leonardo's rule: the branches of the ring share what the trunk loses here.
        let pipe = p.trunk_radius * taper.child(w as usize) / (per_whorl as f32).sqrt();
        spin += 0.7 + rng.f32();
        // Further away the whole ring is one cluster, its cards fixed to the trunk.
        let ring = ringed(out);
        out.mute(false);
        let ring_carded = ring && out.begin_cluster(&[ring_joint(t)], ring_phase(w), crown);
        for b in 0..per_whorl {
            let mut r = rng.fork();
            // A lower level of detail leaves out some branches with all they carry,
            // unless voxels draw them.
            let kept = out.keeps_twig(false);
            let muted = ring_carded || (!kept && !voxelled(out));
            out.mute(muted);
            let a = spin + (b as f32 + r.signed() * 0.25) / per_whorl as f32 * TAU;
            let outward = Vec3::new(a.cos(), 0.0, a.sin());
            let mut length = reach * r.range(0.8, 1.1);
            // Lost and dead branches, most of them low down in the shade. A lost one is
            // still grown, unseen, so the numbers stay in step.
            let (lost, dead) = if p.gaps > 0.0 {
                let shade = (1.0 - tn).powi(2);
                let roll = ragged.f32();
                let lose = p.gaps * (0.2 + 0.4 * shade);
                length *= 1.0 - 0.45 * p.gaps * ragged.f32();
                (roll < lose, roll < lose + p.gaps * 0.8 * shade)
            } else {
                (false, false)
            };
            if lost {
                out.mute(true);
            }
            if dead {
                length *= 0.7;
            }
            // An old crown's lowest branches die, shaded by those above.
            let dies = p.dead > 0.0
                && !(lost || dead)
                && fate(seed, DEAD_SEED, w, b) < p.dead.min(1.0) * conifer_dieback(tn);
            let phase = r.f32();
            // Hanging branches lift again at the tip; upswept ones stay close to the trunk.
            let angle = -droop * r.range(0.8, 1.2);
            let pairs = ((length * p.sprig_density * detail.clamp(0.5, 1.5)).round() as u32).max(1);
            // Sprigs and cones sit at the joints of their branch: wind bends a branch
            // joint by joint, and anything fixed between two joints would come off it.
            let steps = detailed(4.0, detail, 2).max(pairs);
            let step = length / steps as f32;
            let swing = 0.55 * (length / (p.height * FULL_SWAY_LENGTH).max(1e-3)).min(1.0);

            // What the branch carries: its sprigs of needles, its cones (as many as it
            // has on average) and its own wood.
            let sprig = p.sprig_size * (0.6 + 0.4 * (1.0 - tn));
            let mut foliage = (2 * pairs + 1) as f32 * sprig * sprig * aspect * NEEDLE_KG_PER_M2;
            if p.cones {
                foliage += pairs as f32
                    * 0.6
                    * p.cone_density.clamp(0.0, 1.0)
                    * (4.0 / 3.0 * std::f32::consts::PI * 0.3 * 0.5 * 0.3 * p.cone_size.powi(3))
                    * CONE_KG_PER_M3;
            }
            let thinnest = pipe.max(0.003);
            // Strength: the branch is at least as thick as its load needs, and never
            // thicker than the trunk it grows from. Written out here, not through
            // `strong`: the call rounds differently and would change every old conifer.
            let level_part = angle.cos().abs();
            let load = |radius: f32| {
                // Its cross-section shrinks evenly towards the tip, to half on average.
                let wood = std::f32::consts::PI * length * radius * radius * 0.5;
                foliage + wood * p.wood.density
            };
            let thickest = (trunk_r * 0.7).max(thinnest);
            let mut radius = thinnest;
            for _ in 0..3 {
                let moment = GRAVITY * load(radius) * 0.5 * length * level_part;
                radius = p.wood.radius_for(moment).clamp(thinnest, thickest);
            }
            let mass = load(radius);

            let mut dir = outward * angle.cos() + Vec3::Y * angle.sin();
            let mut pos = origin + outward * trunk_r * 0.6;
            let mut path = Vec::with_capacity(steps as usize + 1);
            let mut dirs = Vec::with_capacity(steps as usize + 1);
            for i in 0..=steps {
                let s = i as f32 / steps as f32;
                path.push(TubePoint {
                    pos,
                    radius: radius * twig.radius(s),
                    sway: swing * s,
                    limb: Limb::ZERO,
                });
                dirs.push(dir);
                dir = (dir + Vec3::Y * 0.5 * droop.max(0.0) / steps as f32 + r.unit_vec3() * 0.05)
                    .normalize();
                // Sag: the weight further out bends the branch down.
                let moment = GRAVITY
                    * mass
                    * 0.5
                    * length
                    * Vec2::new(dir.x, dir.z).length()
                    * (1.0 - s).powi(3);
                dir = p.wood.sag(dir, moment, radius * twig.radius(s), step);
                // A branch that reaches the ground lies on it.
                let floor = p.sprig_size * 0.3;
                if dir.y < 0.0 && pos.y + dir.y * step < floor {
                    dir.y = ((floor - pos.y) / step).clamp(dir.y, 0.0);
                    dir = dir.normalize_or(outward);
                }
                pos += dir * step;
            }
            // Each branch is a cluster, its wood and all it carries: a far level
            // draws it as voxels, or as cards on a stick of its wood that holds them
            // to the trunk. What they stand for is grown muted, so that the rest stays
            // as it was.
            let cluster = clustered(out) && !ring;
            let carded = cluster && out.begin_cluster(&path, phase, crown);
            let (wood, sides) = if carded {
                (coarse(&path, &out.cluster_anchors()), 3)
            } else {
                (path.clone(), detailed(4.0, detail, 3))
            };
            let (wood_part, wood_material): (_, &dyn Fn() -> MaterialSpec) = if dies {
                ("dead wood", &grey)
            } else {
                ("bark", &bark)
            };
            out.part(wood_part, wood_material).tube(
                &wood,
                sides,
                Vec2::new(1.0, bark_v),
                phase,
                r.f32(),
            );
            if carded {
                out.mute(true);
            }

            // Sprigs: pairs to either side of the branch, and one at the tip. A dead
            // branch keeps its wood and loses its needles and cones.
            if dead || dies {
                out.mute(true);
            }
            for k in 0..=pairs {
                let tip = k == pairs;
                let s = if tip {
                    1.0
                } else {
                    (k as f32 + 0.35 + 0.3 * r.f32()) / pairs as f32
                };
                let joint = ((s * steps as f32).round() as usize).clamp(1, steps as usize);
                let base = path[joint].pos;
                let along = dirs[joint];
                let sway = path[joint].sway;
                let across = along.cross(Vec3::Y).normalize_or(Vec3::X);
                let sides: &[f32] = if tip { &[0.0] } else { &[-1.0, 1.0] };
                for &side in sides {
                    let mut size = p.sprig_size * r.range(0.75, 1.15) * (0.6 + 0.4 * (1.0 - tn));
                    let mut dir = (along * 0.75 + across * side * 0.8
                        - Vec3::Y * 0.25 * droop.max(0.0)
                        + r.unit_vec3() * 0.15)
                        .normalize();
                    let mut normal = (Vec3::Y + r.unit_vec3() * 0.3).normalize();
                    // Hanging combs: the side shoots of a Norway spruce fall from the
                    // branch in a curtain that faces sideways, more of them lower down.
                    // Some shoots stay level along the top of the branch.
                    let hang = if tip || p.hang <= 0.0 {
                        0.0
                    } else {
                        p.hang * (1.0 - 0.6 * tn) * (r.f32() * 1.6 - 0.3).clamp(0.0, 1.0)
                    };
                    if hang > 0.0 {
                        dir = dir.lerp(Vec3::NEG_Y + along * 0.2, hang.min(1.0) * 0.85);
                        dir = dir.normalize();
                        let facing = dir.cross(along).normalize_or(across);
                        normal = normal.lerp(facing, hang.min(1.0)).normalize_or(facing);
                        size *= 1.0 + 0.35 * hang;
                    }
                    // Withered sprigs, more of them high in an old crown.
                    let withers = p.withered > 0.0
                        && fate(
                            seed,
                            WITHERED_SEED,
                            w * 256 + b,
                            k * 2 + u32::from(side > 0.0),
                        ) < p.withered.min(1.0) * dieback(tn);
                    let (part, material): (_, &dyn Fn() -> MaterialSpec) = if withers {
                        ("dead needles", &dry)
                    } else {
                        ("needles", &needles)
                    };
                    out.part(part, material).leaf(&Leaf {
                        base,
                        dir,
                        normal,
                        length: size,
                        width: size * aspect,
                        bend: -0.35 * r.range(0.5, 1.5) * droop.signum().max(0.0) - 0.1,
                        fold: 0.0,
                        segments: detailed(2.0, detail, 1),
                        wind: Wind::new(sway, 0.5, phase),
                        sway_gain: 0.1,
                        puff: Some((origin, 0.4)),
                        floor: (hang > 0.0).then_some(0.02),
                        ..Leaf::default()
                    });
                }
                if p.cones && !tip && s > 0.4 && r.chance(p.cone_density) {
                    let size = p.cone_size * r.range(0.8, 1.15);
                    let axis = (Vec3::Y + r.unit_vec3() * 0.2).normalize();
                    cone(
                        out,
                        p,
                        base,
                        axis,
                        size,
                        detail,
                        Wind::new(sway, 0.0, phase),
                    );
                }
            }
            if dead || lost || carded || dies {
                out.mute(muted);
            }
            if cluster {
                out.end_cluster();
            }
        }
        if ring {
            out.end_cluster();
        }
    }

    out.mute(false);

    // The leader: a few sprigs standing on the very top. It is a cluster of its own on
    // the top of the trunk, so that the far levels draw it as they draw the branches:
    // left as it is, it is a dark spike standing out of the cards or voxels.
    let cluster = clustered(out);
    let carded = cluster && out.begin_cluster(&trunk[segments as usize - 1..], 0.0, crown);
    out.mute(carded);
    let (top, _) = trunk_at(1.0);
    for k in 0..4 {
        let a = k as f32 / 4.0 * TAU + rng.f32();
        let dir = (Vec3::Y + Vec3::new(a.cos(), 0.0, a.sin()) * 0.35).normalize();
        let size = p.sprig_size * 0.7;
        out.part("needles", needles).leaf(&Leaf {
            base: top - Vec3::Y * size * 0.5,
            dir,
            normal: Vec3::new(a.cos(), 0.0, a.sin()),
            length: size,
            width: size * aspect,
            segments: 1,
            wind: Wind::new(0.0, 0.5, rng.f32()),
            ..Leaf::default()
        });
    }
    out.mute(false);
    if cluster {
        out.end_cluster();
    }
    // Dead stubs are a pixel or two where the branches are cards or voxels.
    out.mute(clustered(out));
    stubs(p, detail, &mut ragged, &trunk_at, out, bark);
    out.mute(false);
    wind(p)
}

fn wind(p: &ConiferParams) -> WindResponse {
    let give = p.wood.wind_scale();
    WindResponse {
        bend: 0.03 * give,
        sway: 0.03 * give,
        flutter: 0.008,
        rate: 1.0,
        limbs: false,
    }
}

/// How thick a branch of `length` carrying `foliage` kilograms has to be, and what it
/// then weighs. `level_part` is how much of it reaches out sideways. It is at least as
/// thick as its load needs, and never thicker than `thickest`.
fn strong(
    p: &ConiferParams,
    length: f32,
    foliage: f32,
    level_part: f32,
    thinnest: f32,
    thickest: f32,
) -> (f32, f32) {
    let load = |radius: f32| {
        // Its cross-section shrinks evenly towards the tip, to half on average.
        let wood = std::f32::consts::PI * length * radius * radius * 0.5;
        foliage + wood * p.wood.density
    };
    let mut radius = thinnest;
    for _ in 0..3 {
        let moment = GRAVITY * load(radius) * 0.5 * length * level_part;
        radius = p.wood.radius_for(moment).clamp(thinnest, thickest);
    }
    (radius, load(radius))
}

/// Whether the branches off the trunk are drawn as cards or voxels at this level (or
/// noted for them): a conifer's only order of branches is its cluster.
fn clustered(out: &Builder) -> bool {
    out.cluster_level(2) == Some(1)
}

/// Whether each ring of branches is one cluster at this level (or noted as one): two
/// orders of cards, as a tree draws bigger branches as cards further away. Its cards
/// are fixed to the trunk, so nothing of its branches is drawn.
fn ringed(out: &Builder) -> bool {
    clustered(out) && out.ring_level()
}

/// The wind phase of a ring's cards: the rings sway out of step.
fn ring_phase(ring: u32) -> f32 {
    (ring as f32 * 0.618_034).fract()
}

/// What a far level keeps of a branch's wood under its cards: a stick from its foot
/// through the joints its cards are fixed to, which holds every card to the trunk. The
/// cards show the rest; with no cards (voxels) there is no stick.
fn coarse(path: &[TubePoint], anchors: &[Vec3]) -> Vec<TubePoint> {
    path.iter()
        .enumerate()
        .filter(|&(i, joint)| {
            i == 0
                || anchors
                    .iter()
                    .any(|a| a.distance_squared(joint.pos) < 1e-10)
        })
        .map(|(_, joint)| *joint)
        .collect()
}

/// The trunk as this level draws it. Where voxels draw the branches it stops a cell
/// and a half below the top, inside the voxels of the leader: drawn to the top it
/// stands out of them as a spike, and its thin top costs as much as the rest.
fn shown_trunk(
    out: &Builder,
    trunk: &[TubePoint],
    rough: &[f32],
    height: f32,
) -> (Vec<TubePoint>, Vec<f32>) {
    if !voxelled(out) {
        return (trunk.to_vec(), rough.to_vec());
    }
    let stop = height * (1.0 - 1.5 / voxels::CELLS);
    let (mut path, mut bumps) = (Vec::new(), Vec::new());
    for (i, pair) in trunk.windows(2).enumerate() {
        path.push(pair[0]);
        bumps.push(rough[i]);
        if pair[1].pos.y >= stop {
            let k = ((stop - pair[0].pos.y) / (pair[1].pos.y - pair[0].pos.y).max(1e-6))
                .clamp(0.0, 1.0);
            path.push(TubePoint {
                pos: pair[0].pos.lerp(pair[1].pos, k),
                radius: pair[0].radius + (pair[1].radius - pair[0].radius) * k,
                sway: pair[0].sway + (pair[1].sway - pair[0].sway) * k,
                limb: pair[0].limb,
            });
            bumps.push(rough[i] + (rough[i + 1] - rough[i]) * k);
            return (path, bumps);
        }
    }
    (trunk.to_vec(), rough.to_vec())
}

/// Whether voxels draw the branches off the trunk at this level. Voxels are made from
/// every branch of the full plant, so none may be thinned out: its voxels would float.
fn voxelled(out: &Builder) -> bool {
    clustered(out) && out.voxel_level()
}

/// The middle of the crown, which cards face away from.
fn crown_centre(p: &ConiferParams) -> Vec3 {
    Vec3::Y * p.height * (p.crown_start + 1.0) * 0.5
}

/// Dead branch stubs on the bare trunk below the crown, short and bare, pointing out
/// and a little down. The trunk does not sway, so neither do they.
fn stubs(
    p: &ConiferParams,
    detail: f32,
    r: &mut Rng,
    trunk_at: &dyn Fn(f32) -> (Vec3, f32),
    out: &mut Builder,
    bark: impl Fn() -> MaterialSpec + Copy,
) {
    let bark_v = 1.0 / (TAU * p.trunk_radius).max(0.05);
    for _ in 0..p.stubs {
        let t = r.range(0.12, 1.0) * p.crown_start.max(0.05);
        let a = r.f32() * TAU;
        let outward = Vec3::new(a.cos(), 0.0, a.sin());
        let (origin, trunk_r) = trunk_at(t);
        let length = trunk_r + p.height * r.range(0.012, 0.04);
        let dir = (outward - Vec3::Y * r.range(0.0, 0.35) + r.unit_vec3() * 0.1).normalize();
        let radius = (trunk_r * r.range(0.1, 0.2)).max(0.006);
        let path: Vec<TubePoint> = (0..=2)
            .map(|i| {
                let s = i as f32 / 2.0;
                TubePoint {
                    pos: origin + dir * length * s,
                    radius: radius * (1.0 - 0.6 * s),
                    sway: 0.0,
                    limb: Limb::ZERO,
                }
            })
            .collect();
        out.part("bark", bark).tube(
            &path,
            detailed(4.0, detail, 3),
            Vec2::new(1.0, bark_v),
            0.0,
            r.f32(),
        );
    }
}

/// An old pine: a long, slightly crooked bare trunk and a crown of few limbs. The limbs
/// leave in loose rings, many of them lost, rise and then spread, and fork into shoots
/// that turn up at their ends. Needles grow only on the outer parts, in tufts at the
/// shoot ends, so the crown is clumped, with sky between the clumps.
fn pine(
    p: &ConiferParams,
    detail: f32,
    seed: u32,
    rng: &mut Rng,
    out: &mut Builder,
) -> WindResponse {
    let bark = || bark_material(p.bark, p.bark_color, seed);
    let needles = || leaf_material(p.needle_shape, p.needle_color, p.needle_accent, 1);
    let (grey, dry) = old_age(p, seed);
    let aspect = p.needle_shape.aspect();
    let bark_v = 1.0 / (TAU * p.trunk_radius).max(0.05);
    let mut ragged = Rng::new(u64::from(seed) ^ RAGGED_SEED);
    // Single needles: drawn on the full level only, in place of the tufts, from a
    // generator of their own so the levels without them draw what they did.
    let real = p.real_needles && out.is_full();
    let single = || leaf_material(LeafShape::Needle, p.needle_color, p.needle_accent, 1);
    let shoot_part = if p.real_needles { "twigs" } else { "bark" };
    let shoot_bark = || {
        if p.real_needles {
            bark_material(BarkStyle::Scaly, TWIG_COLOR, seed)
        } else {
            bark()
        }
    };
    let mut nr = Rng::new(u64::from(seed) ^ NEEDLE_SEED);
    let brush = Brush {
        length: p.sprig_size * 0.56,
        count: detailed(20.0, detail, 6),
        withered: false,
    };
    // A withered shoot's single needles take the yellowing and dead shades.
    let dry_brush = Brush {
        withered: true,
        ..brush
    };
    // Shoots with single needles get more joints to hang them on, at every level, so
    // the levels stay one plant.
    let joints: usize = if p.real_needles { 9 } else { 3 };
    let last = joints - 1;
    let step_share = 2.0 / last as f32;
    // Twigs that carry single needles are seen up close, and show their thickness.
    let twig_floor = if p.real_needles { 0.006 } else { 0.004 };

    // The limbs: middle ones reach furthest, the top ones least.
    let whorls = p.whorls.max(1);
    let per_whorl = p.branches_per_whorl.max(1);
    let rings: Vec<(f32, f32)> = (0..whorls)
        .map(|w| {
            let tn = (w as f32 + 0.5 * rng.f32()) / whorls as f32;
            let shape =
                (1.0 - tn).powf(p.crown_shape.max(0.05)) * (0.75 + 0.25 * (tn * 3.0).min(1.0));
            (
                p.crown_start + (1.0 - p.crown_start) * tn * 0.95,
                p.height * p.branch_length * shape.max(0.08),
            )
        })
        .collect();
    let taper = Taper::forked(&rings, LEADER_SHARE).unwrap_or(Taper::even(0.0, LEADER_SHARE));
    let twig = Taper::even(0.0, TWIG_TIP_SHARE);

    // The trunk wanders a little, more towards the top.
    let segments = detailed(14.0, detail, 6);
    let lean = rng.unit_vec3() * 0.015;
    let wander: Vec<(f32, f32, f32)> = (0..2)
        .map(|_| {
            (
                rng.range(1.5, 4.0),
                rng.f32() * TAU,
                rng.range(0.006, 0.014),
            )
        })
        .collect();
    let mut trunk: Vec<TubePoint> = (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            let bend = Vec3::new(
                wander[0].2 * (t * wander[0].0 + wander[0].1).sin(),
                0.0,
                wander[1].2 * (t * wander[1].0 + wander[1].1).sin(),
            ) * t;
            TubePoint {
                pos: Vec3::Y * p.height * t + (lean * t * t + bend) * p.height,
                radius: p.trunk_radius * (taper.radius(t) + 0.5 * (-t * 16.0).exp()),
                sway: 0.0,
                limb: Limb::ZERO,
            }
        })
        .collect();
    let rough = add_bark(&p.wood, &mut trunk, p.height);
    let (drawn, drawn_rough) = shown_trunk(out, &trunk, &rough, p.height);
    out.part("bark", bark).tube_sunk(
        &drawn,
        &drawn_rough,
        detailed(9.0, detail, 5),
        Vec2::new(2.0, bark_v),
        0.0,
        0.0,
        p.wood.sink,
    );
    let trunk_at = |t: f32| -> (Vec3, f32) {
        let f = t.clamp(0.0, 1.0) * segments as f32;
        let i = (f as usize).min(segments as usize - 1);
        let k = f - i as f32;
        (
            trunk[i].pos.lerp(trunk[i + 1].pos, k),
            trunk[i].radius + (trunk[i + 1].radius - trunk[i].radius) * k,
        )
    };
    // The trunk where a ring leaves it: what the ring's cards are fixed to.
    let ring_joint = |t: f32| -> TubePoint {
        let f = t.clamp(0.0, 1.0) * segments as f32;
        let i = (f as usize).min(segments as usize - 1);
        let k = f - i as f32;
        TubePoint {
            pos: trunk[i].pos.lerp(trunk[i + 1].pos, k),
            radius: trunk[i].radius + (trunk[i + 1].radius - trunk[i].radius) * k,
            sway: trunk[i].sway + (trunk[i + 1].sway - trunk[i].sway) * k,
            limb: trunk[i].limb,
        }
    };

    let rise = (-p.droop).to_radians();
    let tufts = detailed(6.0, detail, 3);
    let crown = crown_centre(p);
    let mut spin = rng.f32() * TAU;
    for w in 0..whorls {
        let tn = w as f32 / whorls as f32;
        let (t, reach) = rings[w as usize];
        let (origin, trunk_r) = trunk_at(t);
        let pipe = p.trunk_radius * taper.child(w as usize) / (per_whorl as f32).sqrt();
        spin += 2.4 + rng.signed() * 0.5;
        // Further away the whole ring is one cluster, as a spruce's is.
        let ring = ringed(out);
        out.mute(false);
        let ring_carded = ring && out.begin_cluster(&[ring_joint(t)], ring_phase(w), crown);
        for b in 0..per_whorl {
            let mut r = rng.fork();
            // Thinned out at a lower level of detail, unless voxels draw it.
            let kept = out.keeps_twig(false);
            let muted = ring_carded || (!kept && !voxelled(out));
            // Lost limbs, most of them low down: grown unseen to keep the numbers.
            let lost = r.chance(p.gaps * (0.4 + 0.6 * (1.0 - tn)));
            // An old crown's lowest limbs die, shaded by those above: the limb keeps
            // its wood and shoots, grey and bare.
            let dies = p.dead > 0.0
                && !lost
                && fate(seed, DEAD_SEED, w, b) < p.dead.min(1.0) * conifer_dieback(tn);
            out.mute(muted || lost);
            let a = spin + (b as f32 + r.signed() * 0.35) / per_whorl as f32 * TAU;
            let outward = Vec3::new(a.cos(), 0.0, a.sin());
            let length = reach * r.range(0.75, 1.15);
            let phase = r.f32();
            // Low limbs grow out level, high ones rise steeply.
            let angle = rise * (0.3 + 0.7 * tn) * r.range(0.7, 1.2);
            let steps = detailed(7.0, detail, 4);
            let step = length / steps as f32;
            let swing = 0.55 * (length / (p.height * FULL_SWAY_LENGTH).max(1e-3)).min(1.0);
            let shoots =
                ((length * p.sprig_density * detail.clamp(0.5, 1.5)).round() as u32).max(1);

            let tuft_kg = tufts as f32 * p.sprig_size * p.sprig_size * aspect * NEEDLE_KG_PER_M2;
            let foliage = (2 * shoots + 2) as f32 * tuft_kg;
            let thinnest = pipe.max(0.008);
            let (radius, mass) = strong(
                p,
                length,
                foliage,
                angle.cos().abs(),
                thinnest,
                (trunk_r * 0.6).max(thinnest),
            );

            let mut dir = outward * angle.cos() + Vec3::Y * angle.sin();
            let mut pos = origin + outward * trunk_r * 0.5;
            let mut path = Vec::with_capacity(steps as usize + 1);
            let mut dirs = Vec::with_capacity(steps as usize + 1);
            for i in 0..=steps {
                let s = i as f32 / steps as f32;
                path.push(TubePoint {
                    pos,
                    radius: radius * twig.radius(s * 0.8),
                    sway: swing * s,
                    limb: Limb::ZERO,
                });
                dirs.push(dir);
                // Out, crooked, and up again at the end, as a pine limb reaches for light.
                let lift = if s > 0.6 { 0.5 } else { -0.1 };
                dir = (dir
                    + outward * 0.35 / steps as f32
                    + Vec3::Y * lift / steps as f32
                    + r.unit_vec3() * 0.18)
                    .normalize();
                let moment = GRAVITY
                    * mass
                    * 0.5
                    * length
                    * Vec2::new(dir.x, dir.z).length()
                    * (1.0 - s).powi(3);
                dir = p.wood.sag(dir, moment, radius * twig.radius(s), step);
                let floor = p.sprig_size * 0.3;
                if dir.y < 0.0 && pos.y + dir.y * step < floor {
                    dir.y = ((floor - pos.y) / step).clamp(dir.y, 0.0);
                    dir = dir.normalize_or(outward);
                }
                pos += dir * step;
            }
            // Each limb is a cluster, as a spruce's branch is.
            let cluster = clustered(out) && !ring;
            let carded = cluster && out.begin_cluster(&path, phase, crown);
            let (wood, sides) = if carded {
                (coarse(&path, &out.cluster_anchors()), 3)
            } else {
                (path.clone(), detailed(5.0, detail, 3))
            };
            let (wood_part, wood_material): (_, &dyn Fn() -> MaterialSpec) = if dies {
                ("dead wood", &grey)
            } else {
                ("bark", &bark)
            };
            out.part(wood_part, wood_material).tube(
                &wood,
                sides,
                Vec2::new(1.0, bark_v),
                phase,
                r.f32(),
            );
            // Unseen: thinned out, lost, or drawn by cards or voxels. Bare: that, or
            // dead.
            let unseen = muted || lost || carded;
            let bare = unseen || dies;
            out.mute(unseen);

            // Shoots fork off the outer part of the limb, to alternate sides.
            for k in 0..shoots {
                let s = 0.35 + 0.6 * (k as f32 + r.f32()) / shoots as f32;
                let joint = ((s * steps as f32).round() as usize).clamp(1, steps as usize - 1);
                let base = path[joint];
                let along = dirs[joint];
                let across = along.cross(Vec3::Y).normalize_or(Vec3::X);
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let mut sdir =
                    (along * 0.55 + across * side * 0.75 + Vec3::Y * 0.35 + r.unit_vec3() * 0.25)
                        .normalize();
                let slen = length * r.range(0.16, 0.3) * (1.25 - 0.5 * s);
                let sway_gain = swing * 0.4 * slen / length.max(1e-3);
                let mut spos = base.pos;
                let mut shoot = Vec::with_capacity(joints);
                let mut shoot_dirs = Vec::with_capacity(joints);
                for i in 0..joints {
                    let u = i as f32 / last as f32;
                    shoot.push(TubePoint {
                        pos: spos,
                        radius: (base.radius * 0.6).max(twig_floor) * twig.radius(u),
                        sway: base.sway + sway_gain * u,
                        limb: Limb::ZERO,
                    });
                    shoot_dirs.push(sdir);
                    spos += sdir * slen / last as f32;
                    // Each year's growth sets off a little askew from the last.
                    let kink = if p.real_needles && YEAR_JOINTS.contains(&(i + 1)) {
                        0.3
                    } else {
                        0.0
                    };
                    sdir = (sdir
                        + Vec3::Y * (0.35 * step_share)
                        + r.unit_vec3() * (0.15 * step_share.sqrt() + kink))
                        .normalize();
                }
                // A dead limb's needles were muted after the last shoot; its shoots show.
                out.mute(unseen);
                let (twig_part, twig_material): (_, &dyn Fn() -> MaterialSpec) = if dies {
                    ("dead wood", &grey)
                } else {
                    (shoot_part, &shoot_bark)
                };
                out.part(twig_part, twig_material).tube(
                    &shoot,
                    detailed(3.0, detail, 3),
                    Vec2::new(1.0, bark_v),
                    phase,
                    r.f32(),
                );
                let size = p.sprig_size * r.range(0.8, 1.15);
                let mid = last / 2;
                // Withered shoots, more of them high in an old crown.
                let withers = p.withered > 0.0
                    && fate(seed, WITHERED_SEED, w * 256 + b, k)
                        < p.withered.min(1.0) * dieback(tn);
                let (tufted, tuft_material): (_, &dyn Fn() -> MaterialSpec) = if withers {
                    ("dead needles", &dry)
                } else {
                    ("needles", &needles)
                };
                let shoot_brush = if withers { &dry_brush } else { &brush };
                if real || dies {
                    out.mute(true);
                }
                tuft(
                    out,
                    (tufted, tuft_material),
                    aspect,
                    &shoot[last],
                    shoot_dirs[last],
                    size,
                    tufts,
                    phase,
                    &mut r,
                );
                tuft(
                    out,
                    (tufted, tuft_material),
                    aspect,
                    &shoot[mid],
                    shoot_dirs[mid],
                    size * 0.8,
                    tufts - 1,
                    phase,
                    &mut r,
                );
                if real || dies {
                    out.mute(bare);
                }
                if real {
                    if !(muted || lost) {
                        // The last years' growth forks, a candelabra of twigs.
                        for (y, &j) in YEAR_JOINTS.iter().enumerate() {
                            let forks = if y == 0 {
                                u32::from(nr.chance(0.35))
                            } else {
                                2
                            };
                            for f in 0..forks {
                                fork(
                                    out,
                                    (shoot_part, shoot_bark),
                                    single,
                                    shoot_brush,
                                    &Fork {
                                        at: shoot[j],
                                        heading: shoot_dirs[j],
                                        // Out from the shoot, on either side.
                                        turn: (f as f32 + nr.f32() * 0.5) * PI
                                            + if y == 0 { nr.f32() * TAU } else { 0.0 },
                                        length: slen * (last - j) as f32 / last as f32
                                            * nr.range(0.7, 1.0),
                                        sway_gain: sway_gain / last as f32,
                                        amount: 0.5 * size / p.sprig_size.max(1e-3),
                                        bark_v,
                                        phase,
                                    },
                                    &mut nr,
                                );
                            }
                        }
                        // A bottle brush over the last two years of the shoot, bare
                        // below, longest in the middle, drawn to a point at the tip.
                        let first = YEAR_JOINTS[0];
                        for j in first..=last {
                            let along = (j - first) as f32 / (last - first) as f32;
                            shoot_brush.whorl(
                                out,
                                single,
                                &shoot[j],
                                shoot_dirs[j],
                                along,
                                size / p.sprig_size.max(1e-3),
                                phase,
                                &mut nr,
                            );
                        }
                    }
                }
                if p.cones && r.chance(p.cone_density) {
                    let size = p.cone_size * r.range(0.8, 1.15);
                    let axis = (Vec3::Y + r.unit_vec3() * 0.3).normalize();
                    cone(
                        out,
                        p,
                        shoot[mid].pos,
                        axis,
                        size,
                        detail,
                        Wind::new(shoot[mid].sway, 0.0, phase),
                    );
                }
            }
            // The limb's own end carries the largest tufts, and the joint before it one more.
            let end = steps as usize;
            let size = p.sprig_size * r.range(0.95, 1.25);
            let withers = p.withered > 0.0
                && fate(seed, WITHERED_SEED, w * 256 + b, shoots)
                    < p.withered.min(1.0) * dieback(tn);
            let (tufted, tuft_material): (_, &dyn Fn() -> MaterialSpec) = if withers {
                ("dead needles", &dry)
            } else {
                ("needles", &needles)
            };
            let end_brush = if withers { &dry_brush } else { &brush };
            if real || dies {
                out.mute(true);
            }
            tuft(
                out,
                (tufted, tuft_material),
                aspect,
                &path[end],
                dirs[end],
                size,
                tufts + 1,
                phase,
                &mut r,
            );
            tuft(
                out,
                (tufted, tuft_material),
                aspect,
                &path[end - 1],
                dirs[end - 1],
                size * 0.85,
                tufts,
                phase,
                &mut r,
            );
            if real || dies {
                out.mute(bare);
            }
            if real {
                if !(muted || lost) {
                    for (j, along) in [(end - 1, 0.6), (end, 1.0)] {
                        end_brush.whorl(
                            out,
                            single,
                            &path[j],
                            dirs[j],
                            along,
                            1.6 * size / p.sprig_size.max(1e-3),
                            phase,
                            &mut nr,
                        );
                    }
                }
            }
            if cluster {
                out.end_cluster();
            }
        }
        if ring {
            out.end_cluster();
        }
    }
    out.mute(false);

    // The leader ends in a clump of its own, a cluster on the top of the trunk as the
    // spruce's leader is.
    let top = trunk[segments as usize];
    let size = p.sprig_size * 1.1;
    let phase = rng.f32();
    let cluster = clustered(out);
    let carded = cluster && out.begin_cluster(&trunk[segments as usize - 1..], 0.0, crown);
    out.mute(real || carded);
    tuft(
        out,
        ("needles", needles),
        aspect,
        &top,
        Vec3::Y,
        size,
        tufts + 1,
        phase,
        rng,
    );
    out.mute(carded);
    if real {
        brush.whorl(out, single, &top, Vec3::Y, 1.0, 2.5, phase, &mut nr);
    }
    out.mute(false);
    if cluster {
        out.end_cluster();
    }

    // Dead stubs are a pixel or two where the branches are cards or voxels.
    out.mute(clustered(out));
    stubs(p, detail, &mut ragged, &trunk_at, out, bark);
    out.mute(false);
    wind(p)
}

/// Single needles round the joints of a shoot.
struct Brush {
    /// The longest needle, in metres.
    length: f32,
    /// Needles round one joint of a shoot.
    count: u32,
    /// The needles of a withered shoot: yellowing and dead, whatever their age.
    withered: bool,
}

impl Brush {
    /// One whorl of needles round the joint `at` of a shoot heading `heading`. `along`
    /// runs from 0 at the first joint that has needles to 1 at the tip, where they
    /// lean in closer; `amount` scales how many there are.
    #[allow(clippy::too_many_arguments)]
    fn whorl(
        &self,
        out: &mut Builder,
        needles: impl Fn() -> MaterialSpec + Copy,
        at: &TubePoint,
        heading: Vec3,
        along: f32,
        amount: f32,
        phase: f32,
        r: &mut Rng,
    ) {
        let axis = heading.normalize_or(Vec3::Y);
        let side = axis.any_orthonormal_vector();
        let other = axis.cross(side);
        let count = ((self.count as f32 * amount).round() as u32).max(1);
        let spin = r.f32() * TAU;
        // Longest a little short of the tip, short ones at the very end.
        let reach = self.length * (0.75 + 0.5 * along - 0.45 * along.powi(6));
        let lean = 0.78 - 0.4 * along.powi(3);
        for i in 0..count {
            // The golden angle, so needles of one joint fill the gaps of the last.
            let a = spin + i as f32 * 2.399_963 + r.signed() * 0.25;
            let radial = side * a.cos() + other * a.sin();
            let tilt = lean * r.range(0.75, 1.2);
            let dir =
                (axis * tilt.cos() + radial * tilt.sin() + Vec3::Y * 0.15 + r.unit_vec3() * 0.08)
                    .normalize();
            let normal = (radial - dir * radial.dot(dir)).normalize_or(Vec3::Y);
            let length = reach * r.range(0.75, 1.1);
            let roll = r.f32();
            let shade = if self.withered {
                if roll < 0.35 { 4 } else { 5 }
            } else {
                needle_shade(along, roll)
            };
            out.part("needles", needles).leaf(&Leaf {
                base: at.pos,
                dir,
                normal,
                length,
                width: length * LeafShape::Needle.aspect(),
                // Curving up and out, as the needles of a shoot do.
                bend: r.range(0.05, 0.2),
                fold: 0.0,
                segments: 3,
                wind: Wind::new(at.sway, 0.5, phase),
                sway_gain: 0.04,
                puff: Some((at.pos, 0.35)),
                u_range: needle_shade_u(shade),
                ..Leaf::default()
            });
        }
    }
}

/// A twig forking off a shoot with single needles, see [`fork`].
struct Fork {
    /// The joint of the shoot it forks from, and the shoot's heading there.
    at: TubePoint,
    heading: Vec3,
    /// Its angle around the shoot.
    turn: f32,
    length: f32,
    /// How much further it sways than the joint, per metre.
    sway_gain: f32,
    /// The needles of each of its joints, as a share of [`Brush::count`].
    amount: f32,
    bark_v: f32,
    phase: f32,
}

/// Grows the twig `f` with a bottle brush of single needles over all but its foot.
fn fork(
    out: &mut Builder,
    (part, bark): (&'static str, impl Fn() -> MaterialSpec + Copy),
    needles: impl Fn() -> MaterialSpec + Copy,
    brush: &Brush,
    f: &Fork,
    r: &mut Rng,
) {
    const JOINTS: usize = 4;
    let axis = f.heading.normalize_or(Vec3::Y);
    let side = axis.any_orthonormal_vector();
    let radial = side * f.turn.cos() + axis.cross(side) * f.turn.sin();
    let mut dir = (axis * 0.75 + radial * 0.65 + Vec3::Y * 0.1).normalize();
    let mut pos = f.at.pos;
    let mut twig = Vec::with_capacity(JOINTS);
    let mut dirs = Vec::with_capacity(JOINTS);
    for i in 0..JOINTS {
        let u = i as f32 / (JOINTS - 1) as f32;
        twig.push(TubePoint {
            pos,
            radius: f.at.radius * (0.75 - 0.45 * u),
            sway: f.at.sway + f.sway_gain * f.length * u,
            limb: f.at.limb,
        });
        dirs.push(dir);
        pos += dir * f.length / (JOINTS - 1) as f32;
        // Bending back towards the way the shoot grows, and up.
        dir = (dir + axis * 0.25 + Vec3::Y * 0.15 + r.unit_vec3() * 0.12).normalize();
    }
    out.part(part, bark)
        .tube(&twig, 3, Vec2::new(1.0, f.bark_v), f.phase, r.f32());
    for j in 1..JOINTS {
        let along = j as f32 / (JOINTS - 1) as f32;
        brush.whorl(out, needles, &twig[j], dirs[j], along, f.amount, f.phase, r);
    }
}

/// The share of a shoot, at its end, whose needles are this year's.
const NEEDLE_NEW: f32 = 0.4;

/// Which of the shades of [`NEEDLE_SHADES`] a needle `along` its shoot (0 at the
/// oldest joint) takes, for a draw `roll` in 0..1. This year's needles at the end of
/// the shoot are mostly fresh, a brighter green, and never yellowing or dead: those
/// grow on the older part of the shoot only, most of them on the oldest wood.
fn needle_shade(along: f32, roll: f32) -> u32 {
    let along = along.clamp(0.0, 1.0);
    let old = 1.0 - along;
    // 1 at the oldest joint, 0 over the newest NEEDLE_NEW of the shoot.
    let worn = (1.0 - along / (1.0 - NEEDLE_NEW)).max(0.0);
    // Fresh, silvery, pale, dark, yellowing, dead.
    let weights = [
        0.06 + 0.6 * along * along,
        0.24,
        0.16,
        0.08 + 0.22 * old,
        0.1 * worn,
        0.08 * worn * worn,
    ];
    let mut left = roll * weights.iter().sum::<f32>();
    for (i, w) in weights.iter().enumerate() {
        if left < *w {
            return i as u32;
        }
        left -= w;
    }
    NEEDLE_SHADES - 1
}

/// The materials of an old conifer's dead wood (its bark worn smooth and weathered
/// grey) and withered needles (rusty brown).
fn old_age(
    p: &ConiferParams,
    seed: u32,
) -> (
    impl Fn() -> MaterialSpec + Copy + '_,
    impl Fn() -> MaterialSpec + Copy + '_,
) {
    (
        move || bark_material(BarkStyle::Smooth, mix3(p.bark_color, WEATHERED, 0.85), seed),
        move || {
            leaf_material(
                p.needle_shape,
                mix3(p.needle_color, RUST, RUST_SHARE),
                mix3(p.needle_accent, RUST_EDGE, RUST_SHARE),
                1,
            )
        },
    )
}

/// A tuft of `count` needle cards fanning up and out from the joint `at` of a shoot
/// heading `heading`, shaded as a ball so the clump reads as one mass.
#[allow(clippy::too_many_arguments)]
fn tuft(
    out: &mut Builder,
    (part, needles): (&'static str, impl Fn() -> MaterialSpec + Copy),
    aspect: f32,
    at: &TubePoint,
    heading: Vec3,
    size: f32,
    count: u32,
    phase: f32,
    r: &mut Rng,
) {
    let axis = (heading.normalize_or(Vec3::Y) + Vec3::Y * 0.7).normalize();
    let side = axis.any_orthonormal_vector();
    let other = axis.cross(side);
    let spin = r.f32() * TAU;
    for i in 0..count.max(1) {
        let a = spin + (i as f32 + r.signed() * 0.3) / count.max(1) as f32 * TAU;
        let radial = side * a.cos() + other * a.sin();
        let dir = (axis * 0.75 + radial * 0.7 + r.unit_vec3() * 0.15).normalize();
        let normal = radial.cross(dir).normalize_or(Vec3::Y).lerp(Vec3::Y, 0.25);
        let length = size * r.range(0.8, 1.1);
        out.part(part, needles).leaf(&Leaf {
            base: at.pos,
            dir,
            normal: normal.normalize_or(Vec3::Y),
            length,
            width: length * aspect,
            bend: r.range(0.05, 0.3),
            fold: 0.0,
            segments: 2,
            wind: Wind::new(at.sway, 0.5, phase),
            sway_gain: 0.08,
            puff: Some((at.pos - axis * size * 0.3, 0.55)),
            ..Leaf::default()
        });
    }
}

/// A cone of `size` hanging from the joint at `top`, along `axis`: a woody cone of
/// scales whose top reaches into the branch, or a round berry sitting on the joint.
fn cone(
    out: &mut Builder,
    p: &ConiferParams,
    top: Vec3,
    axis: Vec3,
    size: f32,
    detail: f32,
    wind: Wind,
) {
    match p.cone_shape {
        ConeShape::Cone => {
            out.part("cones", || bark_material(BarkStyle::Scaly, p.cone_color, 7))
                .ellipsoid(
                    // The top of the cone reaches into the branch it hangs from.
                    top - axis * size * 0.42,
                    Vec3::new(size * 0.3, size * 0.5, size * 0.3),
                    axis,
                    detailed(4.0, detail, 3),
                    detailed(6.0, detail, 4),
                    wind,
                );
        }
        ConeShape::Berry => {
            out.part("cones", || MaterialSpec {
                texture: TextureSpec::Fruit {
                    color: p.cone_color,
                    // A juniper berry's waxy bloom, pale blue over its dark skin.
                    blush: mix3(p.cone_color, BERRY_BLOOM, 0.55),
                },
                roughness: 0.55,
                thin: false,
                glow: Glow::default(),
                look: Look::default(),
            })
            .ellipsoid(
                // The berry's top reaches over the joint it sits on.
                top - Vec3::Y * size * 0.38,
                Vec3::splat(size * 0.5),
                Vec3::Y,
                detailed(2.0, detail, 2),
                detailed(5.0, detail, 4),
                wind,
            );
        }
    }
}

/// The bloom on a juniper berry.
const BERRY_BLOOM: [f32; 3] = [0.62, 0.68, 0.8];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_needles_are_never_yellow_or_brown() {
        for a in 0..=100 {
            let along = a as f32 / 100.0;
            for r in 0..1000 {
                let shade = needle_shade(along, r as f32 / 1000.0);
                assert!(
                    along < 1.0 - NEEDLE_NEW || shade < 4,
                    "shade {shade} at {along}"
                );
            }
        }
        // The old wood still yellows.
        assert!((0..1000).any(|r| needle_shade(0.0, r as f32 / 1000.0) >= 4));
    }
}
