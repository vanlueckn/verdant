//! Every preset of every kind must give a sound mesh and a glTF file that parses.

use verdant::{
    export::{ExportOptions, glb, write_glb},
    plant::{
        Face, Lod, Plant, PlantKind, PlantParams, PlantSpec, Remains, Wood, generate, generate_lods,
    },
};

/// The seeds every preset is tested at: 1, 7 and 23, or the range in `VERDANT_SEEDS`
/// (`VERDANT_SEEDS=1-200 cargo test --release`) for a longer sweep.
fn seeds() -> Vec<u32> {
    match std::env::var("VERDANT_SEEDS") {
        Ok(range) => {
            let (a, b) = range.split_once('-').unwrap_or((&range, &range));
            let parse = |s: &str| {
                s.trim()
                    .parse::<u32>()
                    .unwrap_or_else(|_| panic!("VERDANT_SEEDS: '{range}' is not a range"))
            };
            (parse(a)..=parse(b)).collect()
        }
        Err(_) => vec![1, 7, 23],
    }
}

/// How many levels of detail the level tests build: 4, or `VERDANT_LODS` (up to 6).
fn lod_count() -> usize {
    std::env::var("VERDANT_LODS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(4)
}

fn all_plants(detail: f32) -> Vec<(String, Plant)> {
    let mut out = Vec::new();
    // `VERDANT_PRESETS=lantern,finger` keeps the presets whose name holds one of the
    // words, for a long sweep over a few of them.
    let only = std::env::var("VERDANT_PRESETS").ok();
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            if let Some(only) = &only
                && !only
                    .split(',')
                    .any(|word| name.to_lowercase().contains(&word.trim().to_lowercase()))
            {
                continue;
            }
            for seed in seeds() {
                let mut spec = PlantSpec::preset(kind, i, seed);
                spec.detail = detail;
                out.push((
                    format!("{} / {name} / seed {seed}", kind.label()),
                    generate(&spec),
                ));
            }
        }
    }
    out
}

#[test]
fn meshes_are_sound() {
    for detail in [0.3, 1.0, 2.0] {
        for (name, plant) in all_plants(detail) {
            assert!(!plant.parts.is_empty(), "{name}: no parts");
            assert!(
                plant.height > 0.02 && plant.height < 40.0,
                "{name}: height {}",
                plant.height
            );
            for part in &plant.parts {
                let m = &part.mesh;
                let n = m.positions.len();
                assert!(n > 0, "{name}/{}: empty", part.name);
                assert_eq!(m.normals.len(), n, "{name}/{}", part.name);
                assert_eq!(m.uvs.len(), n, "{name}/{}", part.name);
                assert_eq!(m.wind.len(), n, "{name}/{}", part.name);
                assert_eq!(m.indices.len() % 3, 0, "{name}/{}", part.name);
                assert!(
                    m.indices.iter().all(|&i| (i as usize) < n),
                    "{name}/{}: index out of range",
                    part.name
                );
                assert!(
                    m.positions.iter().flatten().all(|v| v.is_finite()),
                    "{name}/{}: bad position",
                    part.name
                );
                for normal in &m.normals {
                    let len = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
                    assert!(
                        (len - 1.0).abs() < 1e-3,
                        "{name}/{}: normal length {len}",
                        part.name
                    );
                }
                for w in &m.wind {
                    assert!(
                        w.iter().all(|v| (0.0..=1.0).contains(v)),
                        "{name}/{}: wind weight {w:?}",
                        part.name
                    );
                }
            }
        }
    }
}

/// Solid parts are drawn with back faces culled, so their triangles must face outwards.
#[test]
fn solid_parts_face_outwards() {
    for (name, plant) in all_plants(1.0) {
        for part in plant.parts.iter().filter(|p| !p.material.thin) {
            let m = &part.mesh;
            let mut outward = 0usize;
            let mut total = 0usize;
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|i| bevy::math::Vec3::from_array(m.positions[t[i] as usize]));
                let face = (b - a).cross(c - a);
                if face.length_squared() < 1e-14 {
                    continue;
                }
                let normal = bevy::math::Vec3::from_array(m.normals[t[0] as usize]);
                total += 1;
                outward += (face.dot(normal) > 0.0) as usize;
            }
            assert!(
                outward as f32 >= total as f32 * 0.97,
                "{name}/{}: only {outward} of {total} triangles face outwards",
                part.name
            );
        }
    }
}

#[test]
fn the_ground_does_not_move() {
    for (name, plant) in all_plants(1.0) {
        for part in &plant.parts {
            for (p, w) in part.mesh.positions.iter().zip(&part.mesh.wind) {
                if p[1] <= 0.0 {
                    assert_eq!(w[0], 0.0, "{name}/{}: bend at the ground", part.name);
                }
            }
        }
    }
}

#[test]
fn same_seed_same_plant() {
    let spec = PlantSpec::preset(PlantKind::Tree, 0, 42);
    let (a, b) = (generate(&spec), generate(&spec));
    assert_eq!(a.parts[0].mesh.positions, b.parts[0].mesh.positions);
    let other = generate(&PlantSpec::preset(PlantKind::Tree, 0, 43));
    assert_ne!(a.parts[0].mesh.positions, other.parts[0].mesh.positions);
}

#[test]
fn glb_parses() {
    for (name, plant) in all_plants(0.5) {
        for wind_as_color in [false, true] {
            let bytes = glb(
                &plant,
                &ExportOptions {
                    texture_size: 64,
                    wind_as_color,
                    lods: 1,
                    ..ExportOptions::default()
                },
            )
            .unwrap();
            let (doc, buffers, images) =
                gltf::import_slice(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(buffers.len(), 1);
            let mesh = doc.meshes().next().unwrap();
            assert_eq!(mesh.primitives().count(), plant.parts.len(), "{name}");
            assert!(!images.is_empty(), "{name}");
            let triangles: usize = mesh
                .primitives()
                .map(|p| p.indices().unwrap().count() / 3)
                .sum();
            assert_eq!(triangles, plant.triangle_count(), "{name}");
            for primitive in mesh.primitives() {
                let wind = primitive.attributes().any(|(semantic, _)| match semantic {
                    gltf::Semantic::Colors(0) => wind_as_color,
                    gltf::Semantic::Extras(n) => !wind_as_color && n == "WIND",
                    _ => false,
                });
                assert!(wind, "{name}: no wind attribute");
                for limb in ["LIMB_DIAGONAL", "LIMB_ACROSS"] {
                    assert!(
                        primitive.attributes().any(
                            |(semantic, _)| matches!(semantic, gltf::Semantic::Extras(n) if n == limb)
                        ),
                        "{name}: no {limb} attribute"
                    );
                }
            }
            let extras = doc
                .nodes()
                .next()
                .unwrap()
                .extras()
                .as_ref()
                .expect("node extras")
                .get()
                .to_string();
            let extras: serde_json::Value = serde_json::from_str(&extras).unwrap();
            let spec: PlantSpec =
                serde_json::from_value(extras["verdant"]["spec"].clone()).unwrap();
            assert_eq!(
                spec, plant.spec,
                "{name}: the spec does not survive a round trip"
            );
        }
    }
}

#[test]
fn plants_stay_compact() {
    let mut failures = Vec::new();
    for (name, plant) in all_plants(1.0) {
        if plant.radius >= plant.height * 1.5 + 0.5 {
            failures.push(format!(
                "{name}: radius {} for height {}",
                plant.radius, plant.height
            ));
        }
        for part in &plant.parts {
            let lowest = part
                .mesh
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::MAX, f32::min);
            if lowest <= -0.05 - plant.height * 0.03 {
                failures.push(format!(
                    "{name}: {} reach {lowest} m below the ground",
                    part.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ---------------------------------------------------------------------------------------
// Nothing may float: every piece of a plant has to touch the rest of it, standing still
// and while the wind moves it.
// ---------------------------------------------------------------------------------------

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The same motion as `assets/shaders/wind.wesl`, for a plant at the origin.
fn wind_offset(
    plant: &Plant,
    position: V3,
    normal: V3,
    weights: [f32; 4],
    limb: [f32; 6],
    strength: f32,
    time: f32,
) -> V3 {
    const TAU: f32 = std::f32::consts::TAU;
    let dir = [1.0, 0.0, 0.0];
    let side = [0.0, 0.0, 1.0];
    let height = plant.height;
    let wave = 0.6 * (-time * 1.2).sin() + 0.4 * (-time * 1.2 * 0.67 + 1.7).sin();
    let gusty = strength * (1.0 + 0.5 * wave).max(0.0);
    let bend = weights[0] * weights[0];
    let rate = plant.wind.rate;
    let rock = 1.0 + 0.18 * (time * 1.3 * rate).sin();
    let mut offset = mul(dir, gusty * rock * plant.wind.bend * height * bend);
    let lean = offset;
    let phase = weights[3] * TAU;
    let swaying = if plant.wind.limbs && gusty > 1.0 {
        1.0 + 0.6 * ((gusty - 1.0) / 0.6).tanh()
    } else {
        gusty
    };
    let swing = add(
        add(
            mul(dir, 0.7 * (time * 1.9 * rate + phase).sin()),
            mul(side, 0.5 * (time * 1.4 * rate + phase * 1.7).sin()),
        ),
        [0.0, 0.3 * (time * 2.3 * rate + phase * 0.6).sin(), 0.0],
    );
    // The limb matrix `[xx, yy, zz, xy, xz, yz]` times the swing.
    let l = limb;
    let turned = [
        l[0] * swing[0] + l[3] * swing[1] + l[4] * swing[2],
        l[3] * swing[0] + l[1] * swing[1] + l[5] * swing[2],
        l[4] * swing[0] + l[5] * swing[1] + l[2] * swing[2],
    ];
    offset = add(
        offset,
        mul(
            sub(mul(swing, weights[1]), turned),
            plant.wind.sway * height * swaying,
        ),
    );
    let flutter = weights[2] * plant.wind.flutter * gusty.min(3.0);
    let jitter = dot(position, [9.0, 13.0, 7.0]);
    offset = add(
        offset,
        mul(normal, flutter * (time * 11.0 + phase * 3.0 + jitter).sin()),
    );
    offset = add(
        offset,
        mul(
            dir,
            flutter * 0.5 * (time * 8.3 + phase * 5.0 + jitter * 0.7).sin(),
        ),
    );
    let h = (weights[0] * height).max(0.0001);
    let over = if plant.wind.limbs { lean } else { offset };
    let u = over[0].hypot(over[2]) / h;
    if u > 1e-4 {
        const STEEPEST: f32 = 0.5;
        let v = u.min(STEEPEST);
        let past = u - v;
        let across = v.sin() * v.sin() + past * (2.0 * v).sin();
        let up = 0.5 * (2.0 * v).sin() + past * (2.0 * v).cos();
        let less = 1.0 - across / (u * u);
        offset[0] -= over[0] * less;
        offset[2] -= over[2] * less;
        offset[1] -= h * (1.0 - up / u);
    }
    offset
}

fn closest_on_triangle(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, mul(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * denom), mul(ac, vc * denom)))
}

/// Does the segment `p`–`q` pass through the triangle?
fn segment_hits(p: V3, q: V3, [a, b, c]: [V3; 3]) -> bool {
    let (e1, e2, d) = (sub(b, a), sub(c, a), sub(q, p));
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = sub(p, a);
    let u = dot(s, h) / det;
    let qv = cross(s, e1);
    let v = dot(d, qv) / det;
    let t = dot(e2, qv) / det;
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)
}

fn triangles_touch(s: [V3; 3], t: [V3; 3], tolerance: f32) -> bool {
    let near = |p: V3, tri: [V3; 3]| {
        let d = sub(p, closest_on_triangle(p, tri));
        dot(d, d) <= tolerance * tolerance
    };
    (0..3).any(|i| near(s[i], t) || near(t[i], s))
        || (0..3)
            .any(|i| segment_hits(s[i], s[(i + 1) % 3], t) || segment_hits(t[i], t[(i + 1) % 3], s))
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

/// Names of the parts with triangles that aren't joined to the ground through the rest
/// of the plant, with how many triangles of each float.
fn floating_parts(plant: &Plant, strength: f32, time: f32) -> Vec<(String, usize)> {
    use std::collections::HashMap;
    let mut floating: HashMap<usize, usize> = HashMap::new();
    for (part, _) in floating_triangles(plant, strength, time) {
        *floating.entry(part).or_default() += 1;
    }
    let mut out: Vec<(String, usize)> = floating
        .into_iter()
        .map(|(part, count)| (plant.parts[part].name.to_string(), count))
        .collect();
    out.sort();
    out
}

/// Whether `p` lies in wood: whichever way one looks from it, wood is in the way within
/// `reach`. Two of the fourteen ways may be open, the two along the stem it lies in.
fn buried(p: V3, wood: &[[V3; 3]], reach: f32) -> bool {
    let near: Vec<[V3; 3]> = wood
        .iter()
        .copied()
        .filter(|t| {
            (0..3).all(|k| {
                let lo = t.iter().map(|c| c[k]).fold(f32::MAX, f32::min);
                let hi = t.iter().map(|c| c[k]).fold(f32::MIN, f32::max);
                lo <= p[k] + reach && hi >= p[k] - reach
            })
        })
        .collect();
    let mut open = 0;
    for x in -1..=1i32 {
        for y in -1..=1i32 {
            for z in -1..=1i32 {
                // Along the axes and the diagonals of a cube.
                let length = x * x + y * y + z * z;
                if length == 1 || length == 3 {
                    let way = mul(
                        [x as f32, y as f32, z as f32],
                        reach / (length as f32).sqrt(),
                    );
                    if !near.iter().any(|&t| segment_hits(p, add(p, way), t)) {
                        open += 1;
                    }
                }
            }
        }
    }
    open <= 2
}

/// The triangles that aren't joined to the ground through the rest of the plant: the
/// index of the part and of the triangle in it. A piece that lies wholly in the wood of
/// the plant doesn't count: it can't be seen. A twig starts on the axis of its stem, and
/// a coarse level of detail can leave a short one sealed in there.
fn floating_triangles(plant: &Plant, strength: f32, time: f32) -> Vec<(usize, usize)> {
    use std::collections::HashMap;
    let tolerance = 0.0005 + plant.height * 0.0005;
    let mut triangles: Vec<[V3; 3]> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    let mut within: Vec<usize> = Vec::new();
    for (index, part) in plant.parts.iter().enumerate() {
        let m = &part.mesh;
        let first = within.len();
        let moved: Vec<V3> = (0..m.positions.len())
            .map(|i| {
                add(
                    m.positions[i],
                    wind_offset(
                        plant,
                        m.positions[i],
                        m.normals[i],
                        m.wind[i],
                        m.limb[i],
                        strength,
                        time,
                    ),
                )
            })
            .collect();
        for t in m.indices.chunks(3) {
            triangles.push([
                moved[t[0] as usize],
                moved[t[1] as usize],
                moved[t[2] as usize],
            ]);
            owner.push(index);
            within.push(within.len() - first);
        }
    }
    let n = triangles.len() as u32;
    // The last node is the ground.
    let mut parent: Vec<u32> = (0..=n).collect();
    let union = |parent: &mut Vec<u32>, a: u32, b: u32| {
        let (a, b) = (find(parent, a), find(parent, b));
        if a != b {
            parent[a as usize] = b;
        }
    };

    // Triangles that share a corner belong together.
    let mut corners: HashMap<[i64; 3], u32> = HashMap::new();
    for (i, t) in triangles.iter().enumerate() {
        for p in t {
            let key = p.map(|v| (v as f64 * 2e5).round() as i64);
            let first = *corners.entry(key).or_insert(i as u32);
            union(&mut parent, i as u32, first);
        }
        if t.iter().any(|p| p[1] < 0.01 + plant.height * 0.01) {
            union(&mut parent, i as u32, n);
        }
    }

    // The rest have to touch or pass through one another. Each triangle goes into a
    // grid whose cells are about its own size, so a long one spans a few cells and not
    // thousands, and is tested against those of its own grid and of every coarser one.
    // Two triangles touch only if their boxes, grown by the tolerance, overlap; any such
    // pair meets in a cell of the coarser grid of the two.
    let boxes: Vec<(V3, V3)> = triangles
        .iter()
        .map(|t| {
            let lo = [0, 1, 2].map(|k| t.iter().map(|p| p[k]).fold(f32::MAX, f32::min) - tolerance);
            let hi = [0, 1, 2].map(|k| t.iter().map(|p| p[k]).fold(f32::MIN, f32::max) + tolerance);
            (lo, hi)
        })
        .collect();
    let finest = (plant.height / 60.0).clamp(0.004, 0.25);
    let level: Vec<usize> = boxes
        .iter()
        .map(|(lo, hi)| {
            let extent = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
            let mut l = 0;
            while finest * ((1u32 << l) as f32) < extent && l < 24 {
                l += 1;
            }
            l
        })
        .collect();
    let levels = level.iter().max().map_or(0, |l| l + 1);
    let cells_of = |i: usize, l: usize| {
        let cell = finest * (1u32 << l) as f32;
        let (lo, hi) = boxes[i];
        let lo = lo.map(|v| (v / cell).floor() as i32);
        let hi = hi.map(|v| (v / cell).floor() as i32);
        (lo[0]..=hi[0]).flat_map(move |x| {
            (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| [x, y, z]))
        })
    };
    let mut grids: Vec<HashMap<[i32; 3], Vec<u32>>> = vec![HashMap::new(); levels];
    for i in 0..n as usize {
        for c in cells_of(i, level[i]) {
            grids[level[i]].entry(c).or_default().push(i as u32);
        }
    }
    let overlap = |a: usize, b: usize| {
        let ((alo, ahi), (blo, bhi)) = (boxes[a], boxes[b]);
        (0..3).all(|k| alo[k] <= bhi[k] && blo[k] <= ahi[k])
    };
    for a in 0..n as usize {
        for (l, grid) in grids.iter().enumerate().skip(level[a]) {
            for c in cells_of(a, l) {
                let Some(members) = grid.get(&c) else {
                    continue;
                };
                for &b in members {
                    let b = b as usize;
                    // A pair in one grid is met from both sides; test it once.
                    if (l == level[a] && b <= a) || !overlap(a, b) {
                        continue;
                    }
                    if find(&mut parent, a as u32) != find(&mut parent, b as u32)
                        && triangles_touch(triangles[a], triangles[b], tolerance)
                    {
                        union(&mut parent, a as u32, b as u32);
                    }
                }
            }
        }
    }

    let ground = find(&mut parent, n);
    let roots: Vec<u32> = (0..n).map(|i| find(&mut parent, i)).collect();
    let wood: Vec<[V3; 3]> = (0..n as usize)
        .filter(|&i| roots[i] == ground && matches!(plant.parts[owner[i]].name, "bark" | "stems"))
        .map(|i| triangles[i])
        .collect();
    let reach = plant.height * 0.1;
    let mut seen: HashMap<u32, bool> = HashMap::new();
    for i in (0..n as usize).filter(|&i| roots[i] != ground) {
        let piece = seen.entry(roots[i]).or_insert(false);
        *piece = *piece || !triangles[i].iter().all(|&p| buried(p, &wood, reach));
    }
    (0..n)
        .filter(|&i| roots[i as usize] != ground && seen[&roots[i as usize]])
        .map(|i| (owner[i as usize], within[i as usize]))
        .collect()
}

/// Prints where the floating triangles of one plant are. Not run by default:
/// `PROBE="grass 9 36 0.4 0 2.5 4.3" cargo test --release -- --ignored probe --nocapture`
/// (kind, preset, seed, detail, level of `VERDANT_LODS`, wind strength, time).
#[test]
#[ignore]
fn probe() {
    use std::collections::HashSet;
    let probe = std::env::var("PROBE").expect("PROBE");
    let f: Vec<&str> = probe.split_whitespace().collect();
    // `random` in place of a kind takes the random recipe of that number (see
    // `random_recipes_hold_together`) at that seed.
    let mut spec = if f[0] == "random" {
        let k: u64 = f[1].parse().unwrap();
        PlantSpec {
            seed: f[2].parse().unwrap(),
            detail: 1.0,
            params: PlantParams::Recipe(verdant::plant::RecipeParams::random(
                &mut verdant::rng::Rng::new(k * 7919 + 13),
            )),
        }
    } else {
        let kind = PlantKind::ALL
            .into_iter()
            .find(|k| k.label().to_lowercase() == f[0])
            .expect("kind");
        PlantSpec::preset(kind, f[1].parse().unwrap(), f[2].parse().unwrap())
    };
    spec.detail = f[3].parse().unwrap();
    // `AGE=0.2` grows it at that age.
    if let Ok(age) = std::env::var("AGE") {
        spec.params.growth_mut().expect("this kind ages").age = age.parse().unwrap();
    }
    let level: usize = f[4].parse().unwrap();
    let plant = generate_lods(&spec, lod_count()).swap_remove(level).1;
    let (strength, time): (f32, f32) = (f[5].parse().unwrap(), f[6].parse().unwrap());
    println!("height {} radius {}", plant.height, plant.radius);
    let floating = floating_triangles(&plant, strength, time);
    let show = |part: usize, i: usize, what: &str| {
        let m = &plant.parts[part].mesh;
        let moved = add(
            m.positions[i],
            wind_offset(
                &plant,
                m.positions[i],
                m.normals[i],
                m.wind[i],
                m.limb[i],
                strength,
                time,
            ),
        );
        println!(
            "{} {what} v{i}: at {:?} moved {:?} wind {:?}",
            plant.parts[part].name, m.positions[i], moved, m.wind[i]
        );
    };
    let mut loose: HashSet<(usize, usize)> = HashSet::new();
    for &(part, triangle) in &floating {
        for &i in &plant.parts[part].mesh.indices[triangle * 3..triangle * 3 + 3] {
            if loose.insert((part, i as usize)) {
                show(part, i as usize, "loose");
            }
        }
    }
    // What the loose piece should have been joined to: the vertices still on the plant
    // around its foot, the loose vertex that sways least.
    let Some(&(part, foot)) = loose.iter().min_by(|a, b| {
        let sway = |&(part, i): &(usize, usize)| plant.parts[part].mesh.wind[i][1];
        sway(a).total_cmp(&sway(b)).then(a.cmp(b))
    }) else {
        return;
    };
    show(part, foot, "foot");
    let at = plant.parts[part].mesh.positions[foot];
    // An eighth field widens the search, in metres.
    let near = f.get(7).map_or(plant.height * 0.06, |m| m.parse().unwrap());
    for (index, other) in plant.parts.iter().enumerate() {
        let mut seen = HashSet::new();
        for &i in &other.mesh.indices {
            let i = i as usize;
            let p = other.mesh.positions[i];
            let apart = (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f32>().sqrt();
            if apart < near && !loose.contains(&(index, i)) && seen.insert(i) {
                show(index, i, "near");
            }
        }
    }
}

/// The check behind `nothing_floats` has to see a piece that has come off: here the
/// leaves of a tree, moved to one side of it.
#[test]
fn loose_pieces_are_found() {
    let kind = PlantKind::ALL
        .into_iter()
        .find(|k| k.label().to_lowercase() == "tree")
        .expect("kind");
    let mut plant = generate_lods(&PlantSpec::preset(kind, 0, 1), 1)
        .swap_remove(0)
        .1;
    assert_eq!(floating_parts(&plant, 0.0, 0.0), vec![]);
    let aside = plant.radius * 4.0;
    let leaves = plant
        .parts
        .iter_mut()
        .find(|part| part.name == "leaves")
        .expect("leaves");
    for position in &mut leaves.mesh.positions {
        position[0] += aside;
    }
    let count = leaves.mesh.indices.len() / 3;
    assert_eq!(
        floating_parts(&plant, 0.0, 0.0),
        vec![("leaves".to_string(), count)]
    );
}

#[test]
fn nothing_floats() {
    let mut failures = Vec::new();
    for detail in [1.0, 0.4] {
        for (name, plant) in all_plants(detail) {
            // Still air, then a strong wind at two moments.
            for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
                let floating = floating_parts(&plant, strength, time);
                if !floating.is_empty() {
                    failures.push(format!(
                        "{name}, detail {detail}, wind {strength} at {time} s: {floating:?}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "parts not joined to the plant:\n{}",
        failures.join("\n")
    );
}

fn tree(preset: usize, change: impl FnOnce(&mut Wood)) -> Plant {
    let mut spec = PlantSpec::preset(PlantKind::Tree, preset, 7);
    let PlantParams::Tree(params) = &mut spec.params else {
        panic!("tree presets hold tree parameters");
    };
    change(&mut params.wood);
    generate(&spec)
}

fn part<'a>(plant: &'a Plant, name: &str) -> &'a verdant::meshdata::MeshData {
    &plant
        .parts
        .iter()
        .find(|p| p.name == name)
        .expect(name)
        .mesh
}

/// The colour of the leaf texture of the part `name`.
fn leaf_color(plant: &Plant, name: &str) -> [f32; 3] {
    let found = plant.parts.iter().find(|p| p.name == name).expect(name);
    match found.material.texture {
        verdant::texture::TextureSpec::Leaf { color, .. } => color,
        _ => panic!("{name} is not a leaf"),
    }
}

fn mean_height(mesh: &verdant::meshdata::MeshData) -> f32 {
    mesh.positions.iter().map(|p| p[1]).sum::<f32>() / mesh.positions.len() as f32
}

#[test]
fn weights_are_plausible() {
    for (name, plant) in all_plants(1.0) {
        let mass = plant.mass;
        assert!(
            mass.total() > 0.0 && mass.total().is_finite(),
            "{name}: weight {mass:?}"
        );
        for part in &plant.parts {
            let kg = match part.name {
                "bark" => mass.wood,
                "leaves" => mass.leaves,
                "fruits" | "cones" => mass.fruits,
                _ => continue,
            };
            assert!(kg > 0.0, "{name}: {} weigh nothing", part.name);
        }
    }
    // An oak of six and a half metres: hundreds of kilograms, most of it wood.
    let oak = generate(&PlantSpec::preset(PlantKind::Tree, 0, 7)).mass;
    assert!((150.0..3000.0).contains(&oak.total()), "oak weighs {oak:?}");
    assert!(oak.wood > oak.leaves * 3.0, "oak: {oak:?}");
    // A tuft of grass: grams.
    let grass = generate(&PlantSpec::preset(PlantKind::Grass, 0, 7)).mass;
    assert!(grass.total() < 0.5, "grass weighs {grass:?}");
    // Denser wood is heavier.
    let light = tree(0, |w| w.density = 400.0).mass.wood;
    let heavy = tree(0, |w| w.density = 1200.0).mass.wood;
    assert!(heavy > light * 2.5, "{light} kg and {heavy} kg");
}

#[test]
fn flexible_wood_sags_under_its_load() {
    // The apple tree carries fruit.
    let stiff = tree(2, |w| w.flexibility = 0.2);
    let limp = tree(2, |w| w.flexibility = 10.0);
    let (stiff, limp) = (
        mean_height(part(&stiff, "leaves")),
        mean_height(part(&limp, "leaves")),
    );
    assert!(
        limp < stiff - 0.02,
        "leaves at {stiff} m (stiff) and {limp} m (flexible)"
    );
}

#[test]
fn weak_wood_grows_thicker_branches() {
    let strong = tree(2, |w| w.strength = 150.0).mass.wood;
    let weak = tree(2, |w| w.strength = 1.0).mass.wood;
    assert!(
        weak > strong * 1.05,
        "{strong} kg (strong) and {weak} kg (weak)"
    );
}

#[test]
fn bark_thickens_the_trunk_from_the_ground_up() {
    let wood = Wood {
        bark_base: 0.08,
        bark_top: 0.01,
        bark_falloff: 1.0,
        ..Wood::default()
    };
    assert!((wood.bark_thickness(0.0) - 0.08).abs() < 1e-6);
    assert!((wood.bark_thickness(1.0) - 0.01).abs() < 1e-6);
    assert!((wood.bark_thickness(0.5) - 0.045).abs() < 1e-6);
    let steep = Wood {
        bark_falloff: 3.0,
        ..wood
    };
    assert!(steep.bark_thickness(0.5) < wood.bark_thickness(0.5));

    // Width of the plant at the ground.
    let foot = |plant: &Plant| {
        part(plant, "bark")
            .positions
            .iter()
            .filter(|p| p[1] < 0.02)
            .map(|p| p[0].hypot(p[2]))
            .fold(0.0f32, f32::max)
    };
    let bare = tree(0, |w| (w.bark_base, w.bark_top) = (0.0, 0.0));
    let thick = tree(0, |w| (w.bark_base, w.bark_top) = (0.08, 0.0));
    assert!(
        foot(&thick) > foot(&bare) + 0.05,
        "{} m and {} m",
        foot(&bare),
        foot(&thick)
    );
    // The gradient: the same bark leaves the top of the tree as it was.
    assert!((thick.height - bare.height).abs() < 0.02);
}

#[test]
fn conifer_branches_and_palm_fronds_sag_too() {
    let grow = |kind: PlantKind, part_name: &str, flexibility: f32| {
        let mut spec = PlantSpec::preset(kind, 0, 7);
        match &mut spec.params {
            PlantParams::Conifer(p) => p.wood.flexibility = flexibility,
            PlantParams::Palm(p) => p.wood.flexibility = flexibility,
            _ => unreachable!(),
        }
        // Without posture control, which keeps most of these from sagging at all.
        match &mut spec.params {
            PlantParams::Conifer(p) => p.wood.reaction = 0.0,
            PlantParams::Palm(p) => p.wood.reaction = 0.0,
            _ => unreachable!(),
        }
        mean_height(part(&generate(&spec), part_name))
    };
    for (kind, part_name) in [(PlantKind::Conifer, "needles"), (PlantKind::Palm, "fronds")] {
        let (stiff, limp) = (grow(kind, part_name, 0.2), grow(kind, part_name, 10.0));
        assert!(
            limp < stiff - 0.05,
            "{kind:?}: {part_name} at {stiff} m (stiff) and {limp} m (flexible)"
        );
    }
}

#[test]
fn grass_grows_every_seed_head_and_flower() {
    use verdant::plant::{GrassFlower, SeedHead};
    let grass = |change: &dyn Fn(&mut verdant::plant::GrassParams), detail: f32| {
        let mut spec = PlantSpec::preset(PlantKind::Grass, 0, 7);
        spec.detail = detail;
        let PlantParams::Grass(params) = &mut spec.params else {
            panic!("grass presets hold grass parameters");
        };
        change(params);
        generate(&spec)
    };
    let attached = |name: &str, plant: &Plant| {
        for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
            let floating = floating_parts(plant, strength, time);
            assert!(
                floating.is_empty(),
                "{name}, wind {strength} at {time} s: {floating:?}"
            );
        }
    };
    let plain = grass(&|_| {}, 1.0);
    for detail in [1.0, 0.4] {
        for head in SeedHead::ALL {
            for size in [0.5, 1.0, 2.0] {
                let plant = grass(
                    &|p| {
                        p.seed_heads = 0.5;
                        p.seed_head = head;
                        p.seed_size = size;
                    },
                    detail,
                );
                attached(&format!("{head:?} x{size}, detail {detail}"), &plant);
                let made = if head == SeedHead::Plume {
                    "awns"
                } else {
                    "seeds"
                };
                assert!(!part(&plant, made).is_empty());
                assert!(
                    plant.mass.fruits > 0.0,
                    "{head:?}: seed heads weigh nothing"
                );
            }
        }
        for flower in GrassFlower::ALL {
            let plant = grass(
                &|p| {
                    p.flowers = 0.4;
                    p.flower = flower;
                },
                detail,
            );
            attached(&format!("{flower:?}, detail {detail}"), &plant);
            assert!(!part(&plant, "petals").is_empty());
            assert!(
                plant.mass.flowers > 0.0,
                "{flower:?}: flowers weigh nothing"
            );
        }
    }
    // The types really differ, and grass without stalks is what it was.
    let shapes: Vec<usize> = SeedHead::ALL
        .into_iter()
        .map(|head| {
            grass(
                &|p| {
                    p.seed_heads = 0.5;
                    p.seed_head = head;
                },
                1.0,
            )
            .parts
            .iter()
            .map(|part| part.mesh.triangle_count())
            .sum()
        })
        .collect();
    for (i, a) in shapes.iter().enumerate() {
        assert!(
            !shapes[..i].contains(a),
            "two seed heads are alike: {shapes:?}"
        );
    }
    assert!(plain.parts.iter().all(|p| p.name == "blades"));
    assert_eq!(plain.mass.flowers, 0.0);
}

/// Whether two plants are the same meshes.
fn same(a: &Plant, b: &Plant) -> bool {
    a.parts.len() == b.parts.len()
        && a.parts.iter().zip(&b.parts).all(|(x, y)| {
            x.name == y.name
                && x.mesh.positions == y.mesh.positions
                && x.mesh.indices == y.mesh.indices
                && x.mesh.wind == y.mesh.wind
                && x.mesh.glow == y.mesh.glow
                // Atlases and palettes compare by a hash of what they draw.
                && x.material.texture == y.material.texture
        })
}

/// A folder of its own for the files of one test.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("verdant-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parameter_files_load_what_was_saved() {
    let dir = scratch("params");
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            let mut spec = PlantSpec::preset(kind, preset, 77);
            spec.detail = 0.8;
            let file = dir.join(format!("{}_{preset}.json", kind.slug()));
            spec.save(&file).unwrap();
            assert_eq!(PlantSpec::load(&file).unwrap(), spec, "{}", file.display());
            assert_eq!(PlantSpec::from_json(&spec.to_json()).unwrap(), spec);
        }
    }
    // What a file leaves out keeps its default value.
    let sparse = PlantSpec::from_json(r#"{ "params": { "Fern": { "fronds": 5 } } }"#).unwrap();
    assert_eq!((sparse.seed, sparse.detail), (0, 1.0));
    let PlantParams::Fern(fern) = &sparse.params else {
        panic!("a fern was asked for");
    };
    assert_eq!(fern.fronds, 5);
    assert!(fern.frond_length > 0.0);
    // A name the plant does not have is an error that says where it is and what was
    // likely meant: dropped in silence, a misspelt file would grow the default plant.
    let misspelt =
        r#"{ "params": { "Fern": { "frond": 5, "glow": { "leaves": { "strenght": 1 } } } } }"#;
    let error = PlantSpec::from_json(misspelt).unwrap_err().to_string();
    assert!(
        error.contains("'params.Fern.frond' (did you mean 'fronds'?)"),
        "{error}"
    );
    assert!(
        error.contains("'params.Fern.glow.leaves.strenght' (did you mean 'strength'?)"),
        "{error}"
    );
    assert!(PlantSpec::from_json(r#"{ "sed": 1, "params": { "Fern": {} } }"#).is_err());
    // A short name far from every parameter is refused without a guess.
    let error = PlantSpec::from_json(r#"{ "set": 1, "params": { "Fern": {} } }"#)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("'set'") && !error.contains("did you mean"),
        "{error}"
    );
    let rule = r#"{ "params": { "Recipe": { "rules": [{ "lenght": 1.0 }] } } }"#;
    let error = PlantSpec::from_json(rule).unwrap_err().to_string();
    assert!(error.contains("'params.Recipe.rules[0].lenght'"), "{error}");
    // A broken file is an error, not a panic or a default plant.
    assert!(PlantSpec::from_json("{ \"params\": { \"Shrub\": {} } }").is_err());
    std::fs::write(dir.join("broken.json"), "not json").unwrap();
    assert!(PlantSpec::load(&dir.join("broken.json")).is_err());
    assert!(PlantSpec::load(&dir.join("missing.json")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn levels_of_detail_are_the_same_plant_with_less() {
    let levels = Lod::levels(4);
    assert!(levels[0].is_full());
    assert!(
        levels
            .windows(2)
            .all(|w| w[1].keep < w[0].keep && w[1].mesh < w[0].mesh)
    );
    assert_eq!(Lod::levels(0).len(), 1);
    assert_eq!(Lod::levels(99).len(), 6);

    let mut failures = Vec::new();
    let count = lod_count().clamp(2, 6);
    for (name, full) in all_plants(1.0) {
        let lods = generate_lods(&full.spec, count);
        assert_eq!(lods.len(), count, "{name}");
        assert_eq!(lods[0].1.triangle_count(), full.triangle_count(), "{name}");
        let counts: Vec<usize> = lods.iter().map(|(_, p)| p.triangle_count()).collect();
        // Up to four levels each is lighter than the one before. With five or six a small
        // plant runs out of parts to leave out (a tulip is down to its stem, a leaf and
        // its petals), so the last levels may come out the same, never heavier.
        let lighter = counts
            .windows(2)
            .enumerate()
            .all(|(i, w)| w[1] < w[0] || (i >= 3 && w[1] == w[0]));
        if !lighter {
            failures.push(format!(
                "{name}: every level has to be lighter than the one before: {counts:?}"
            ));
        }
        // Crowns of twigs and leaves thin out a lot; a single flower has little to lose.
        let share = match full.spec.kind() {
            PlantKind::Tree | PlantKind::Bush | PlantKind::Conifer => 0.5,
            _ => 0.75,
        };
        if counts[count - 1] as f32 > counts[0] as f32 * share {
            failures.push(format!(
                "{name}: the last level saves too little: {counts:?}"
            ));
        }
        for (index, (lod, plant)) in lods.iter().enumerate().skip(1) {
            if !same(plant, &full.at_lod(lod)) {
                failures.push(format!("{name}, level {index}: not what at_lod gives"));
            }
            // Same size, weight and wind, so levels swap unnoticed.
            if (plant.height, plant.radius, plant.mass) != (full.height, full.radius, full.mass) {
                failures.push(format!("{name}, level {index}: size or weight differs"));
            }
            // The wood is the same wood: nothing of a level reaches far outside the
            // full plant.
            for part in &plant.parts {
                let (_, hi) = part.mesh.bounds().unwrap();
                if hi.y > full.height * 1.25 + 0.05 {
                    failures.push(format!(
                        "{name}, level {index}: {} reaches {} m on a {} m plant",
                        part.name, hi.y, full.height
                    ));
                }
                if !part
                    .mesh
                    .wind
                    .iter()
                    .flatten()
                    .all(|w| (0.0..=1.0).contains(w))
                {
                    failures.push(format!("{name}, level {index}: wind weights out of range"));
                }
            }
            for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
                let floating = floating_parts(plant, strength, time);
                if !floating.is_empty() {
                    failures.push(format!(
                        "{name}, level {index}, wind {strength} at {time} s: {floating:?}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "levels of detail:\n{}",
        failures.join("\n")
    );
}

#[test]
fn glb_holds_the_levels_of_detail() {
    for (kind, preset) in [
        (PlantKind::Tree, 0),
        (PlantKind::Conifer, 0),
        (PlantKind::Grass, 4),
    ] {
        let plant = generate(&PlantSpec::preset(kind, preset, 3));
        let options = ExportOptions {
            texture_size: 64,
            lods: 4,
            ..ExportOptions::default()
        };
        let bytes = glb(&plant, &options).unwrap();
        let (doc, _, images) = gltf::import_slice(&bytes).unwrap();
        // Only the full plant is in the scene; it lists the lower levels.
        let scene: Vec<_> = doc.default_scene().unwrap().nodes().collect();
        assert_eq!(scene.len(), 1);
        assert_eq!(doc.nodes().count(), 4);
        let mut counts = Vec::new();
        for (index, node) in doc.nodes().enumerate() {
            assert!(node.name().unwrap().ends_with(&format!("_LOD{index}")));
            let mesh = node.mesh().unwrap();
            counts.push(
                mesh.primitives()
                    .map(|p| p.indices().unwrap().count() / 3)
                    .sum::<usize>(),
            );
        }
        assert_eq!(counts[0], plant.triangle_count());
        assert!(counts.windows(2).all(|w| w[1] < w[0]), "{counts:?}");
        // The levels share materials and textures.
        assert_eq!(doc.materials().count(), plant.parts.len());
        let single = glb(
            &plant,
            &ExportOptions {
                lods: 1,
                ..options.clone()
            },
        )
        .unwrap();
        let (single_doc, _, single_images) = gltf::import_slice(&single).unwrap();
        assert_eq!(images.len(), single_images.len());
        assert_eq!(single_doc.nodes().count(), 1);

        let json: serde_json::Value = {
            let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            serde_json::from_slice(&bytes[20..20 + length]).unwrap()
        };
        assert_eq!(json["extensionsUsed"][0], "MSFT_lod");
        let node = &json["nodes"][0];
        assert_eq!(
            node["extensions"]["MSFT_lod"]["ids"],
            serde_json::json!([1, 2, 3])
        );
        assert_eq!(
            node["extras"]["MSFT_screencoverage"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        let listed = node["extras"]["verdant"]["lods"].as_array().unwrap();
        for (level, count) in listed.iter().zip(&counts) {
            assert_eq!(level["triangles"], *count);
        }
    }
}

#[test]
fn export_writes_level_and_parameter_files() {
    let dir = scratch("export");
    let spec = PlantSpec::preset(PlantKind::Bush, 1, 5);
    let plant = generate(&spec);
    let path = dir.join("bush.glb");
    let written = write_glb(
        &plant,
        &path,
        &ExportOptions {
            texture_size: 64,
            lods: 3,
            lod_files: true,
            params_file: true,
            ..ExportOptions::default()
        },
    )
    .unwrap();
    let names: Vec<String> = written
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        ["bush.glb", "bush_lod1.glb", "bush_lod2.glb", "bush.json"]
    );
    let mut last = usize::MAX;
    for file in &written[..3] {
        let (doc, _, _) = gltf::import(file).unwrap();
        assert_eq!(doc.nodes().count(), 1);
        let triangles: usize = doc
            .meshes()
            .flat_map(|m| m.primitives())
            .map(|p| p.indices().unwrap().count() / 3)
            .sum();
        assert!(triangles < last, "{}", file.display());
        last = triangles;
    }
    // The parameter file gives the same plant back.
    let loaded = PlantSpec::load(&written[3]).unwrap();
    assert_eq!(loaded, spec);
    assert!(same(&generate(&loaded), &plant));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_level_is_optimized_for_the_graphics_card() {
    use std::collections::HashSet;
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            let spec = PlantSpec::preset(kind, preset, 5);
            for (level, (_, plant)) in generate_lods(&spec, lod_count()).iter().enumerate() {
                for part in &plant.parts {
                    let name = format!("{} {preset} LOD{level} {}", kind.label(), part.name);
                    let mesh = &part.mesh;
                    let n = mesh.positions.len();
                    assert!(
                        mesh.normals.len() == n && mesh.uvs.len() == n && mesh.wind.len() == n,
                        "{name}"
                    );
                    // No two vertices are the same, and every one is used.
                    let bits =
                        |v: &[f32]| v.iter().map(|f| (f + 0.0).to_bits()).collect::<Vec<_>>();
                    let distinct: HashSet<Vec<u32>> = (0..n)
                        .map(|i| {
                            [
                                bits(&mesh.positions[i]),
                                bits(&mesh.normals[i]),
                                bits(&mesh.uvs[i]),
                                bits(&mesh.wind[i]),
                            ]
                            .concat()
                        })
                        .collect();
                    assert_eq!(distinct.len(), n, "{name}: repeated vertices");
                    let used: HashSet<u32> = mesh.indices.iter().copied().collect();
                    assert_eq!(used.len(), n, "{name}: unused vertices");
                    // Vertices are stored in the order the triangles first ask for them.
                    let mut next = 0;
                    for &i in &mesh.indices {
                        assert!(i <= next, "{name}: vertices out of order");
                        next = next.max(i + 1);
                    }
                    // Optimizing again finds nothing to remove and loses no triangle.
                    let mut again = mesh.clone();
                    again.optimize();
                    assert_eq!(again.positions.len(), n, "{name}");
                    assert_eq!(again.triangle_count(), mesh.triangle_count(), "{name}");
                    assert!(
                        (again.area() - mesh.area()).abs() <= mesh.area() * 1e-4,
                        "{name}"
                    );
                    assert!(
                        mesh.cache_misses_per_triangle() <= 2.0,
                        "{name}: {} vertices worked out per triangle",
                        mesh.cache_misses_per_triangle()
                    );
                }
            }
        }
    }
}

#[test]
fn the_simplifier_takes_triangles_out_of_the_lower_levels() {
    let (mut with, mut without) = (0, 0);
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            let full = generate(&PlantSpec::preset(kind, preset, 3));
            for lod in Lod::levels(4) {
                let plain = full.at_lod(&Lod {
                    simplify: 0.0,
                    ..lod
                });
                let simplified = full.at_lod(&lod);
                let name = format!("{} {preset}", kind.label());
                assert!(
                    simplified.triangle_count() <= plain.triangle_count(),
                    "{name}"
                );
                // Leaves, needles, blades and petals are left as they are.
                for (a, b) in simplified.parts.iter().zip(&plain.parts) {
                    if a.material.thin {
                        assert_eq!(a.mesh.positions, b.mesh.positions, "{name} {}", a.name);
                        assert_eq!(a.mesh.indices, b.mesh.indices, "{name} {}", a.name);
                    }
                }
                if lod.simplify == 0.0 {
                    assert!(same(&simplified, &plain), "{name}");
                } else if matches!(kind, PlantKind::Tree | PlantKind::Bush | PlantKind::Conifer) {
                    with += simplified.triangle_count();
                    without += plain.triangle_count();
                }
            }
        }
    }
    println!("woody plants, levels 1 to 3: {with} triangles, {without} without the simplifier");
    assert!(with * 100 <= without * 97, "{with} of {without}");
}

/// Trees stand several times below the height at which their trunk would buckle under
/// its own weight (McMahon found a margin of about four for record trees).
#[test]
fn trunks_stand_well_below_their_buckling_height() {
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            let spec = PlantSpec::preset(kind, i, 1);
            let (wood, radius, height) = match &spec.params {
                PlantParams::Bush(p) | PlantParams::Tree(p) => {
                    // The thinnest stems of a bush are 0.7 times as thick as the thickest.
                    let thinnest = if p.stems > 1 { 0.7 } else { 1.0 };
                    (p.wood, p.trunk_radius * thinnest, p.height)
                }
                PlantParams::Conifer(p) => (p.wood, p.trunk_radius, p.height),
                PlantParams::Palm(p) => (p.wood, p.trunk_radius, p.height),
                _ => continue,
            };
            let margin = wood.buckling_height(radius) / height;
            assert!(
                margin >= 3.0,
                "{name}: only {margin:.1} times below buckling"
            );
        }
    }
}

/// A tree preset with its parameters changed.
fn grown(preset: usize, change: impl FnOnce(&mut verdant::plant::WoodyParams)) -> Plant {
    let mut spec = PlantSpec::preset(PlantKind::Tree, preset, 7);
    let PlantParams::Tree(params) = &mut spec.params else {
        panic!("tree presets hold tree parameters");
    };
    change(params);
    generate(&spec)
}

#[test]
fn twigs_left_in_the_dark_are_shed() {
    // The birch is the densest crown of the presets.
    let leaves = |plant: &Plant| part(plant, "leaves").triangle_count();
    let kept = grown(1, |p| p.shed = 0.0);
    let usual = grown(1, |_| {});
    let greedy = grown(1, |p| p.shed = 0.4);
    assert!(
        leaves(&greedy) < leaves(&usual) && leaves(&usual) < leaves(&kept),
        "{} / {} / {} leaf triangles",
        leaves(&kept),
        leaves(&usual),
        leaves(&greedy)
    );
    // However much light it asks for, a plant keeps most of its twigs.
    assert!(leaves(&greedy) * 2 > leaves(&kept));
    // What is shed leaves nothing behind in the air.
    assert!(floating_parts(&greedy, 2.5, 1.7).is_empty());

    // Competition moves the branches without shedding any.
    let even = grown(0, |p| (p.light, p.shed) = (0.0, 0.0));
    let lit = grown(0, |p| p.shed = 0.0);
    assert!(!same(&even, &lit));
    assert!(leaves(&lit) * 10 > leaves(&even) * 9);
}

#[test]
fn files_from_before_light_and_posture_grow_what_they_did() {
    // A parameter file written before these were added holds none of them.
    let spec = PlantSpec::preset(PlantKind::Tree, 0, 7);
    let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
    let params = json["params"]["Tree"].as_object_mut().unwrap();
    assert!(params.remove("light").is_some() && params.remove("shed").is_some());
    assert!(
        params["wood"]
            .as_object_mut()
            .unwrap()
            .remove("reaction")
            .is_some()
    );
    let old = PlantSpec::from_json(&json.to_string()).unwrap();
    let PlantParams::Tree(p) = &old.params else {
        panic!("a tree")
    };
    assert_eq!((p.light, p.shed, p.wood.reaction), (0.0, 0.0, 0.0));
}

#[test]
fn branches_hold_themselves_up_against_their_load() {
    // The apple tree carries fruit on thin twigs; limp wood shows what that does.
    let apple = |reaction: f32| {
        let plant = tree(2, |w| (w.flexibility, w.reaction) = (4.0, reaction));
        mean_height(part(&plant, "leaves"))
    };
    let (dead, usual, strong) = (apple(0.0), apple(2.0), apple(30.0));
    assert!(
        dead < usual - 0.03 && usual < strong - 0.01,
        "leaves at {dead} m, {usual} m and {strong} m"
    );
}

#[test]
fn wind_moves_a_plant_by_its_size() {
    // How far the twigs swing and the top leans, metres, in wind of strength 1.
    let moves = |plant: &Plant| {
        (
            plant.wind.sway * plant.height,
            plant.wind.bend * plant.height,
        )
    };
    let oak = grown(0, |_| {});
    assert!(oak.wind.limbs);
    let (sway, lean) = moves(&oak);
    assert!((0.02..1.0).contains(&sway), "twigs swing {sway} m");
    assert!((0.0002..0.05).contains(&lean), "the top leans {lean} m");
    // A stout trunk does not swing on its own; its twigs do.
    let bark = part(&oak, "bark");
    let top = bark.wind.iter().map(|w| w[1]).fold(0.0f32, f32::max);
    assert!(top > 0.1, "{top}");
    for (p, w) in bark.positions.iter().zip(&bark.wind) {
        assert!(p[1] > 1.0 || w[1] == 0.0, "the trunk swings at {p:?}");
    }
    // It follows the wind: its own frequency is far above the wind's.
    assert_eq!(oak.wind.rate, 1.0);

    // The same tree on a trunk a third as thick leans much further.
    let slender = grown(0, |p| p.trunk_radius /= 3.0);
    assert!(
        moves(&slender).1 > lean * 10.0,
        "{} m and {lean} m",
        moves(&slender).1
    );
    // A tall whip of limp wood is too slow to follow the wind.
    let whip = grown(0, |p| {
        p.trunk_radius /= 6.0;
        p.height *= 1.5;
        p.wood.flexibility = 10.0;
    });
    assert!(whip.wind.rate < 0.9, "{}", whip.wind.rate);
    // Stiffer wood moves less.
    let stiff = moves(&grown(0, |p| p.wood.flexibility = 0.2));
    let limp = moves(&grown(0, |p| p.wood.flexibility = 3.0));
    assert!(stiff.0 < limp.0 && stiff.1 < limp.1, "{stiff:?} {limp:?}");
    // A bare plant gives the wind little to hold: it moves less than one in leaf.
    let bare = moves(&grown(0, |p| p.leaves = false));
    assert!(bare.1 < lean, "{} m and {lean} m", bare.1);
}

/// A palm preset with its parameters changed.
fn palm(preset: usize, change: impl FnOnce(&mut verdant::plant::PalmParams)) -> Plant {
    let mut spec = PlantSpec::preset(PlantKind::Palm, preset, 7);
    let PlantParams::Palm(params) = &mut spec.params else {
        panic!("palm presets hold palm parameters");
    };
    change(params);
    generate(&spec)
}

#[test]
fn palms_bend_and_swing_by_their_size() {
    let lean = |plant: &Plant| plant.wind.bend * plant.height;
    // How far the top of the trunk stands out from its foot, m.
    let out = |plant: &Plant| {
        let top = part(plant, "bark")
            .positions
            .iter()
            .fold([0.0f32; 3], |a, p| if p[1] > a[1] { *p } else { a });
        top[0].hypot(top[2])
    };
    let coconut = palm(0, |_| {});
    assert!(coconut.wind.limbs);
    assert!(
        (0.005..0.5).contains(&lean(&coconut)),
        "the top leans {} m",
        lean(&coconut)
    );
    // The trunk does not swing; the fronds do, from nothing where they join it.
    assert!(part(&coconut, "bark").wind.iter().all(|w| w[1] == 0.0));
    let fronds = part(&coconut, "fronds");
    let (least, most) = fronds
        .wind
        .iter()
        .fold((1.0f32, 0.0f32), |(a, b), w| (a.min(w[1]), b.max(w[1])));
    assert!(
        least == 0.0 && (0.2..=1.0).contains(&most),
        "{least} {most}"
    );

    // In wind: a thinner trunk leans further, stiffer wood and a smaller crown less.
    let slender = palm(0, |p| p.trunk_radius *= 0.6);
    let stiff = palm(0, |p| p.wood.flexibility = 0.5);
    let sparse = palm(0, |p| {
        p.fronds = 6;
        p.coconuts = 0;
    });
    assert!(lean(&slender) > lean(&coconut) * 2.0);
    assert!(lean(&stiff) < lean(&coconut) * 0.5);
    assert!(lean(&sparse) < lean(&coconut));

    // In still air: a leaning trunk bends further over under its crown, a straight one
    // carries it without bending.
    let limp = palm(0, |p| p.wood.flexibility = 10.0);
    assert!(
        out(&limp) > out(&coconut) + 0.05 && out(&coconut) > out(&stiff),
        "{} {} {}",
        out(&stiff),
        out(&coconut),
        out(&limp)
    );
    let heavy = palm(0, |p| p.coconuts = 40);
    assert!(out(&heavy) > out(&coconut));
    let straight = palm(0, |p| {
        p.trunk_curve = 0.0;
        p.wood.flexibility = 10.0;
    });
    assert!(out(&straight) < 1e-4, "{}", out(&straight));
}

#[test]
fn palm_fronds_show_every_age() {
    let has = |plant: &Plant, name: &str| plant.parts.iter().any(|p| p.name == name);
    let highest = |plant: &Plant, name: &str| {
        part(plant, name)
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::MIN, f32::max)
    };
    // A coconut palm drops its dead leaves: it has green and yellowing fronds only.
    let coconut = palm(0, |_| {});
    assert!(has(&coconut, "fronds") && has(&coconut, "old fronds"));
    assert!(!has(&coconut, "dead fronds"));
    // The youngest frond is a spear standing straight up out of the crown, and the
    // yellowing ones hang lowest.
    let trunk_top = highest(&coconut, "bark");
    assert!(highest(&coconut, "fronds") > trunk_top + 1.5);
    assert!(mean_height(part(&coconut, "old fronds")) < mean_height(part(&coconut, "fronds")));
    // A date palm keeps a skirt of dead ones below the crown.
    let date = palm(1, |_| {});
    assert!(has(&date, "dead fronds"));
    assert!(mean_height(part(&date, "dead fronds")) < mean_height(part(&date, "old fronds")));
    // Asking for them adds them to the same palm.
    let skirted = palm(0, |p| p.dead_fronds = 8);
    assert!(has(&skirted, "dead fronds"));
    assert_eq!(
        part(&skirted, "fronds").triangle_count(),
        part(&coconut, "fronds").triangle_count()
    );
}

/// How far the edges of a part of `plant` are drawn out by the sway of its limbs in
/// strong, gusty wind, as shares of their length: the 95th percentile and the most.
fn drawn_out(plant: &Plant, mesh: &verdant::meshdata::MeshData) -> (f32, f32) {
    out_of_shape(plant, mesh, false)
}

/// [`drawn_out`], counting edges pushed shorter as well as drawn out when `both_ways`
/// (a cube's edges should keep their length; a bending limb's chord shortens).
fn out_of_shape(plant: &Plant, mesh: &verdant::meshdata::MeshData, both_ways: bool) -> (f32, f32) {
    let mut stretch = Vec::new();
    for time in [0.3f32, 1.1, 1.7, 2.9, 4.3, 5.2] {
        // Without the trembling of leaf edges, which is meant to move them.
        let moved: Vec<V3> = (0..mesh.positions.len())
            .map(|i| {
                let [bend, sway, _, phase] = mesh.wind[i];
                let weights = [bend, sway, 0.0, phase];
                add(
                    mesh.positions[i],
                    wind_offset(
                        plant,
                        mesh.positions[i],
                        mesh.normals[i],
                        weights,
                        mesh.limb[i],
                        2.5,
                        time,
                    ),
                )
            })
            .collect();
        for t in mesh.indices.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (a as usize, b as usize);
                let rest = sub(mesh.positions[a], mesh.positions[b]);
                let rest = dot(rest, rest).sqrt();
                if rest > 0.02 {
                    let now = sub(moved[a], moved[b]);
                    let change = dot(now, now).sqrt() / rest - 1.0;
                    stretch.push(if both_ways { change.abs() } else { change });
                }
            }
        }
    }
    stretch.sort_by(f32::total_cmp);
    match stretch.last() {
        Some(&most) => (stretch[(stretch.len() - 1) * 95 / 100], most),
        None => (0.0, 0.0),
    }
}

#[test]
fn limbs_are_not_drawn_out_in_wind() {
    // Each stretch of limb passes on only the part of the swing across it (the limb
    // matrix), so limbs turn about their feet. A small turn made as a shift across the
    // limb still lengthens it by the square of the turn; no stretch of a branch turns by
    // more than `FURTHEST`, and in strong wind limbs swing only a little further than in
    // wind of strength 1, which keeps that small. Before the limb matrix, palm fronds
    // were drawn out by 17% (95th percentile) and 43% at most.
    for kind in [PlantKind::Tree, PlantKind::Bush, PlantKind::Palm] {
        for (i, name) in kind.presets().iter().enumerate() {
            let plant = generate(&PlantSpec::preset(kind, i, 7));
            assert!(plant.wind.limbs);
            for part in &plant.parts {
                let (usual, most) = drawn_out(&plant, &part.mesh);
                assert!(
                    usual < 0.12 && most < 0.2,
                    "{name}, {}: {usual} {most}",
                    part.name
                );
            }
        }
    }
}

#[test]
fn bush_stems_lean_with_the_plant_and_do_not_swing() {
    // The stems of a bush lean with the wind together, as the trunk of a tree does; the
    // branches on them swing, each in a rhythm of its own.
    for (i, name) in PlantKind::Bush.presets().iter().enumerate() {
        let bush = generate(&PlantSpec::preset(PlantKind::Bush, i, 7));
        assert!(bush.wind.bend > 0.0, "{name}");
        let bark = part(&bush, "bark");
        // The stems are what reaches the ground; their rhythm is theirs alone.
        let stems: Vec<f32> = bark
            .positions
            .iter()
            .zip(&bark.wind)
            .filter(|(p, _)| p[1] < bush.height * 0.02)
            .map(|(_, w)| w[3])
            .collect();
        assert!(!stems.is_empty(), "{name}");
        let mut swinging = 0;
        for w in &bark.wind {
            if stems.contains(&w[3]) {
                assert_eq!(w[1], 0.0, "{name}: a stem swings");
            } else if w[1] > 0.0 {
                swinging += 1;
            }
        }
        assert!(swinging > 0, "{name}: no branch swings");
    }
}

/// FNV-1a over the bits of what a plant is made of.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    fn bytes(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn floats(&mut self, values: &[f32]) {
        self.u32(values.len() as u32);
        for v in values {
            self.u32(v.to_bits());
        }
    }
    fn mesh(&mut self, plant: &Plant) {
        let wind = plant.wind;
        self.floats(&[plant.height, plant.radius]);
        self.floats(&[wind.bend, wind.sway, wind.flutter, wind.rate]);
        self.u32(wind.limbs as u32);
        let mass = plant.mass;
        self.floats(&[mass.wood, mass.leaves, mass.flowers, mass.fruits]);
        self.u32(plant.parts.len() as u32);
        for part in &plant.parts {
            let mesh = &part.mesh;
            self.bytes(part.name.as_bytes());
            self.floats(mesh.positions.as_flattened());
            self.floats(mesh.normals.as_flattened());
            self.floats(mesh.uvs.as_flattened());
            self.floats(mesh.wind.as_flattened());
            self.floats(mesh.limb.as_flattened());
            // Only where there is some, so that plants without glow keep the number
            // they had before glow existed.
            if !mesh.glow.is_empty() {
                self.floats(&mesh.glow);
            }
            // The same for a gradient along the plant.
            if !mesh.tint.is_empty() {
                self.floats(&mesh.tint);
            }
            // And for crown shade.
            if !mesh.shade.is_empty() {
                self.floats(&mesh.shade);
            }
            self.u32(mesh.indices.len() as u32);
            for i in &mesh.indices {
                self.u32(*i);
            }
        }
    }
}

/// The meshes of the full plant, the meshes of its lower levels and its surfaces, each
/// as one number.
fn fingerprint(spec: &PlantSpec) -> String {
    let levels = generate_lods(spec, 4);
    let mut full = Fnv::new();
    full.mesh(&levels[0].1);
    let mut lower = Fnv::new();
    for (_, level) in &levels[1..] {
        lower.mesh(level);
    }
    let mut surface = Fnv::new();
    for part in &levels[0].1.parts {
        // A plain look paints nothing: the texture is the one `render` gives.
        let paint = part.material.paint();
        let texture = verdant::texture::render_with(&part.material.texture, &paint, 64);
        surface.bytes(part.name.as_bytes());
        surface.floats(&[part.material.roughness]);
        surface.u32(part.material.thin as u32);
        surface.u32(texture.masked as u32);
        surface.u32(texture.tiles as u32);
        surface.bytes(&texture.rgba);
        surface.bytes(&texture.normal);
        // As for the meshes: only a part that glows adds to the number.
        let glow = &part.material.glow;
        if glow.is_on() {
            surface.bytes(format!("{:?} {:?}", glow.pattern, glow.place).as_bytes());
            surface.floats(&glow.color);
            surface.floats(&[glow.strength, glow.reach]);
            if let Some(map) =
                verdant::texture::render_glow(&part.material.texture, &paint, glow.pattern, 64)
            {
                surface.bytes(&map);
            }
        }
        // And only a part with a look of its own adds that.
        let look = &part.material.look;
        if !look.is_plain() {
            surface.bytes(format!("{look:?}").as_bytes());
        }
    }
    format!("{:016x} {:016x} {:016x}", full.0, lower.0, surface.0)
}

/// Every preset at seeds 1, 7 and 23 is the plant it was when `tests/presets.snapshot`
/// was written: the same meshes at four levels of detail and the same textures. A change
/// that is meant to alter a plant rewrites the file with `VERDANT_BLESS=1`; look at the
/// diff of the file afterwards, since every line that changed is a plant that changed.
///
/// The numbers hold bit for bit on one machine. Another processor or maths library may
/// round a sine differently; if this fails on a fresh machine with untouched code,
/// write the file again there.
#[test]
fn presets_are_what_they_were() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/presets.snapshot");
    let mut now = Vec::new();
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            for seed in [1, 7, 23] {
                let spec = PlantSpec::preset(kind, i, seed);
                now.push((
                    format!("{} / {name} / seed {seed}", kind.label()),
                    fingerprint(&spec),
                ));
            }
        }
    }
    if std::env::var("VERDANT_BLESS").is_ok() {
        let mut text = String::from("# plant: full mesh, lower levels, surfaces\n");
        for (name, print) in &now {
            text += &format!("{name}: {print}\n");
        }
        std::fs::write(&file, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|_| panic!("{} is missing; VERDANT_BLESS=1 writes it", file.display()));
    let was: std::collections::HashMap<&str, &str> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(": "))
        .collect();
    let mut wrong = Vec::new();
    for (name, print) in &now {
        match was.get(name.as_str()) {
            None => wrong.push(format!("{name}: not in the snapshot")),
            Some(old) if old != print => {
                let which: Vec<&str> = ["full mesh", "lower levels", "surfaces"]
                    .into_iter()
                    .zip(old.split(' ').zip(print.split(' ')))
                    .filter(|(_, (a, b))| a != b)
                    .map(|(what, _)| what)
                    .collect();
                wrong.push(format!("{name}: {} changed", which.join(", ")));
            }
            Some(_) => {}
        }
    }
    assert!(
        wrong.is_empty() && was.len() == now.len(),
        "{} of {} presets differ from tests/presets.snapshot ({} lines):\n{}",
        wrong.len(),
        now.len(),
        was.len(),
        wrong.join("\n")
    );
}

/// The presets that give off light: kind, preset index and name.
fn glowing_presets() -> Vec<(PlantKind, usize, &'static str)> {
    let mut out = Vec::new();
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            if kind.preset(i).glow().is_on() {
                out.push((kind, i, *name));
            }
        }
    }
    out
}

/// The JSON part of a `.glb` file.
fn glb_json(bytes: &[u8]) -> serde_json::Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    serde_json::from_slice(&bytes[20..20 + length]).unwrap()
}

#[test]
fn plants_glow_only_when_asked_to() {
    // No plant from before glow existed gives off light, in its meshes or materials.
    let glowing = glowing_presets();
    assert_eq!(glowing.len(), 13, "{glowing:?}");
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            if glowing.iter().any(|&(k, i, _)| k == kind && i == preset) {
                continue;
            }
            let mut spec = PlantSpec::preset(kind, preset, 7);
            spec.detail = 0.5;
            for part in &generate(&spec).parts {
                assert!(
                    part.mesh.glow.is_empty() && !part.material.glow.is_on(),
                    "{} {preset}: {} glows",
                    kind.label(),
                    part.name
                );
            }
        }
    }
    // A parameter file written before glow existed has no `glow` in it: it loads, and
    // grows the plant it always did. Recipes came after glow.
    for kind in PlantKind::ALL {
        if kind == PlantKind::Recipe {
            continue;
        }
        let spec = PlantSpec::preset(kind, 0, 7);
        let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
        let params = json["params"].as_object_mut().unwrap();
        let params = params.values_mut().next().unwrap().as_object_mut().unwrap();
        assert!(params.remove("glow").is_some(), "{}", kind.label());
        let old = PlantSpec::from_json(&json.to_string()).unwrap();
        assert_eq!(old, spec, "{}", kind.label());
        assert!(!old.params.glow().is_on());
        assert!(same(&generate(&old), &generate(&spec)), "{}", kind.label());
    }
    // Turning a glow on changes the light, never the plant.
    for (kind, preset, name) in glowing {
        let lit = PlantSpec::preset(kind, preset, 7);
        let mut dark: serde_json::Value = serde_json::from_str(&lit.to_json()).unwrap();
        let params = dark["params"].as_object_mut().unwrap();
        let params = params.values_mut().next().unwrap().as_object_mut().unwrap();
        params.remove("glow");
        let dark = PlantSpec::from_json(&dark.to_string()).unwrap();
        let (lit, dark) = (generate(&lit), generate(&dark));
        assert_eq!(lit.parts.len(), dark.parts.len(), "{name}");
        for (a, b) in lit.parts.iter().zip(&dark.parts) {
            assert!(
                a.mesh.positions == b.mesh.positions
                    && a.mesh.indices == b.mesh.indices
                    && a.mesh.wind == b.mesh.wind
                    && a.material.texture == b.material.texture,
                "{name}: glow changed the {}",
                a.name
            );
        }
    }
}

#[test]
fn glow_follows_the_plant_at_every_level() {
    use verdant::plant::{GlowGroup, GlowPlace};
    for (kind, preset, name) in glowing_presets() {
        for seed in seeds() {
            let spec = PlantSpec::preset(kind, preset, seed);
            for (index, (_, level)) in generate_lods(&spec, lod_count()).iter().enumerate() {
                let mut lit = 0;
                // The most and the least of each group of parts that fades.
                let mut range: Vec<(GlowGroup, f32, f32)> = Vec::new();
                for part in &level.parts {
                    let (glow, mesh) = (&part.material.glow, &part.mesh);
                    let what = format!("{name} / seed {seed} / level {index} / {}", part.name);
                    if !glow.is_on() {
                        assert!(mesh.glow.is_empty(), "{what}: glow values without a glow");
                        continue;
                    }
                    lit += 1;
                    if glow.place == GlowPlace::Even || mesh.positions.is_empty() {
                        assert!(mesh.glow.is_empty(), "{what}: an even glow needs no values");
                        continue;
                    }
                    assert_eq!(mesh.glow.len(), mesh.positions.len(), "{what}");
                    assert!(
                        mesh.glow.iter().all(|g| (0.0..=1.0).contains(g)),
                        "{what}: glow outside 0 to 1"
                    );
                    let most = mesh.glow.iter().copied().fold(0.0f32, f32::max);
                    let least = mesh.glow.iter().copied().fold(1.0f32, f32::min);
                    let group = GlowGroup::of(part.name).expect("a part that glows has a group");
                    match range.iter_mut().find(|(g, ..)| *g == group) {
                        Some((_, a, b)) => (*a, *b) = (a.max(most), b.min(least)),
                        None => range.push((group, most, least)),
                    }
                }
                // It goes from lit to dim somewhere along the plant. That holds for a
                // group, not for each of its parts: strings that hang in the crown of
                // a tree lit from its roots are all on the dim side.
                for (group, most, least) in range {
                    assert!(
                        most > 0.9 && least < 0.5,
                        "{name} / seed {seed} / level {index} / {}: {least} to {most}",
                        group.label()
                    );
                }
                assert!(
                    lit > 0,
                    "{name} / seed {seed} / level {index}: nothing glows"
                );
            }
        }
    }
}

#[test]
fn glb_carries_the_glow() {
    for (kind, preset, name) in glowing_presets() {
        let plant = generate(&PlantSpec::preset(kind, preset, 3));
        let options = ExportOptions {
            texture_size: 64,
            lods: 4,
            ..ExportOptions::default()
        };
        let bytes = glb(&plant, &options).unwrap();
        let json = glb_json(&bytes);
        let used = json["extensionsUsed"].as_array().unwrap();
        for extension in ["KHR_materials_emissive_strength", "MSFT_lod"] {
            assert!(used.iter().any(|e| e == extension), "{name}: {extension}");
        }
        assert_eq!(
            json["nodes"][0]["extras"]["verdant"]["glow"]["attribute"],
            "_GLOW"
        );
        let (doc, _, _) = gltf::import_slice(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mesh = doc.meshes().next().unwrap();
        for (part, primitive) in plant.parts.iter().zip(mesh.primitives()) {
            let glow = &part.material.glow;
            let material = primitive.material();
            let what = format!("{name} / {}", part.name);
            let written = &json["materials"][material.index().unwrap()];
            let strength = &written["extensions"]["KHR_materials_emissive_strength"];
            let values = primitive
                .attributes()
                .find(|(semantic, _)| matches!(semantic, gltf::Semantic::Extras(n) if n == "GLOW"))
                .map(|(_, accessor)| accessor);
            if !glow.is_on() {
                assert_eq!(material.emissive_factor(), [0.0; 3], "{what}");
                assert!(material.emissive_texture().is_none(), "{what}");
                assert!(strength.is_null() && values.is_none(), "{what}");
                continue;
            }
            assert!(
                material.emissive_factor().iter().any(|&c| c > 0.0),
                "{what}"
            );
            assert!(
                material.emissive_factor().iter().all(|&c| c <= 1.0),
                "{what}"
            );
            assert_eq!(
                strength["emissiveStrength"].as_f64().unwrap() as f32,
                glow.strength,
                "{what}"
            );
            assert_eq!(
                material.emissive_texture().is_some(),
                glow.pattern.has_map(),
                "{what}: glow map"
            );
            match values {
                Some(accessor) => {
                    assert_eq!(accessor.count(), part.mesh.positions.len(), "{what}");
                    assert_eq!(accessor.dimensions(), gltf::accessor::Dimensions::Scalar);
                }
                None => assert!(part.mesh.glow.is_empty(), "{what}: _GLOW is missing"),
            }
        }
    }
    // A plant without glow is written as it always was.
    let plant = generate(&PlantSpec::preset(PlantKind::Tree, 0, 3));
    for lods in [1, 4] {
        let options = ExportOptions {
            texture_size: 64,
            lods,
            ..ExportOptions::default()
        };
        let json = glb_json(&glb(&plant, &options).unwrap());
        let text = json.to_string();
        assert!(!text.contains("emissive") && !text.contains("_GLOW"));
        assert!(json["nodes"][0]["extras"]["verdant"]["glow"].is_null());
        if lods == 1 {
            assert!(json["extensionsUsed"].is_null());
        } else {
            assert_eq!(json["extensionsUsed"], serde_json::json!(["MSFT_lod"]));
        }
    }
}

/// A conifer file written before pines, gaps, hanging sprigs, stubs and needle
/// pictures existed loads and grows the tree it always did.
#[test]
fn conifer_files_from_before_pines_grow_what_they_did() {
    for preset in 0..4 {
        let spec = PlantSpec::preset(PlantKind::Conifer, preset, 7);
        let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
        let params = json["params"].as_object_mut().unwrap();
        let params = params.values_mut().next().unwrap().as_object_mut().unwrap();
        for field in [
            "habit",
            "gaps",
            "hang",
            "stubs",
            "needle_shape",
            "real_needles",
        ] {
            assert!(params.remove(field).is_some(), "{field}");
        }
        let old = PlantSpec::from_json(&json.to_string()).unwrap();
        assert_eq!(old, spec, "preset {preset}");
        assert!(same(&generate(&old), &generate(&spec)), "preset {preset}");
    }
}

/// The presets with a look of their own: a gradient, a sheen, a membrane or shaped leaves.
fn styled_presets() -> Vec<(PlantKind, usize, &'static str)> {
    let mut out = Vec::new();
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            if !kind.preset(i).look().is_plain() {
                out.push((kind, i, *name));
            }
        }
    }
    out
}

#[test]
fn plants_look_as_they_did_unless_asked_to() {
    use verdant::plant::{Along, Gradient, Look};
    // No plant from before the look existed carries any of it.
    let styled = styled_presets();
    // Eight from when the look came, and the Scots pine's orange upper bark.
    assert_eq!(styled.len(), 9, "{styled:?}");
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            if styled.iter().any(|&(k, i, _)| k == kind && i == preset) {
                continue;
            }
            let mut spec = PlantSpec::preset(kind, preset, 7);
            spec.detail = 0.5;
            for part in &generate(&spec).parts {
                assert!(
                    part.mesh.tint.is_empty()
                        && part.mesh.form.is_plain()
                        && part.material.look.is_plain()
                        && part.material.paint().is_plain(),
                    "{} {preset}: {} has a look",
                    kind.label(),
                    part.name
                );
                if part.material.thin {
                    assert_eq!(part.material.translucency(), Look::LEAF_TRANSLUCENCY);
                }
            }
        }
    }
    // A parameter file written before the look existed has no `look` in it: it loads,
    // and grows the plant it always did.
    for kind in PlantKind::ALL {
        let spec = PlantSpec::preset(kind, 0, 7);
        let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
        let params = json["params"].as_object_mut().unwrap();
        let params = params.values_mut().next().unwrap().as_object_mut().unwrap();
        assert!(params.remove("look").is_some(), "{}", kind.label());
        let old = PlantSpec::from_json(&json.to_string()).unwrap();
        assert_eq!(old, spec, "{}", kind.label());
        assert!(same(&generate(&old), &generate(&spec)), "{}", kind.label());
    }
    // Colour, sheen and translucency change the surface, never the mesh.
    let plain = PlantSpec::preset(PlantKind::Tree, 0, 7);
    let mut painted = plain.clone();
    let look = painted.params.look_mut();
    look.leaves = Look {
        gradient: Gradient {
            amount: 0.8,
            ..Gradient::default()
        },
        iridescence: 0.7,
        translucency: 0.9,
        cells: 8.0,
        ..Look::default()
    };
    look.wood.gradient = Gradient {
        amount: 0.6,
        along: Along::Up,
        ..Gradient::default()
    };
    let (plain, painted) = (generate(&plain), generate(&painted));
    assert_eq!(plain.parts.len(), painted.parts.len());
    for (a, b) in plain.parts.iter().zip(&painted.parts) {
        assert!(
            a.mesh.positions == b.mesh.positions
                && a.mesh.normals == b.mesh.normals
                && a.mesh.indices == b.mesh.indices
                && a.mesh.wind == b.mesh.wind
                && a.material.texture == b.material.texture,
            "the look changed the mesh of the {}",
            a.name
        );
    }
    // The leaves' gradient and cells are painted into their texture; the wood's runs up
    // the plant, vertex by vertex.
    let leaves = painted.parts.iter().find(|p| p.name == "leaves").unwrap();
    assert!(leaves.mesh.tint.is_empty() && !leaves.material.paint().is_plain());
    assert_eq!(leaves.material.translucency(), 0.9);
    let bark = painted.parts.iter().find(|p| p.name == "bark").unwrap();
    assert!(bark.material.paint().is_plain());
    assert_eq!(bark.mesh.tint.len(), bark.mesh.positions.len());
    assert_eq!(
        bark.material.translucency(),
        0.0,
        "wood lets no light through"
    );
}

#[test]
fn gradients_follow_the_plant_at_every_level() {
    let mut by_vertex = 0;
    for (kind, preset, name) in styled_presets() {
        for seed in seeds() {
            let spec = PlantSpec::preset(kind, preset, seed);
            for (index, (_, level)) in generate_lods(&spec, lod_count()).iter().enumerate() {
                for part in &level.parts {
                    let (look, mesh) = (&part.material.look, &part.mesh);
                    let what = format!("{name} / seed {seed} / level {index} / {}", part.name);
                    let painted = part.material.paint().amount > 0.0;
                    if !look.gradient.is_on() || painted || mesh.positions.is_empty() {
                        assert!(mesh.tint.is_empty(), "{what}: tint values without need");
                        continue;
                    }
                    by_vertex += 1;
                    assert_eq!(mesh.tint.len(), mesh.positions.len(), "{what}");
                    assert!(
                        mesh.tint.iter().all(|t| (0.0..=1.0).contains(t)),
                        "{what}: tint outside 0 to 1"
                    );
                    // It runs from the part's own colour most of the way to the other (a
                    // trunk ends below the top of its crown).
                    let most = mesh.tint.iter().copied().fold(0.0f32, f32::max);
                    let least = mesh.tint.iter().copied().fold(1.0f32, f32::min);
                    assert!(most > 0.7 && least < 0.3, "{what}: {least} to {most}");
                }
            }
        }
    }
    assert!(by_vertex > 0, "no preset has a gradient along its wood");
}

#[test]
fn large_leaves_stay_inside_the_tree_at_every_level() {
    // The leaves left at a lower level grow to cover for the ones that went, up to
    // threefold. A leaf a metre long at the top of a tree would then stand two metres
    // above the full tree (the Glassleaf tree did, at its sixth level), so a tree's
    // leaf is grown to a quarter of the tree's height at most.
    let glassleaf = PlantKind::Tree
        .presets()
        .iter()
        .position(|name| name.contains("Glassleaf"))
        .unwrap();
    let mut giant = PlantSpec::preset(PlantKind::Tree, 0, 7);
    let PlantParams::Tree(p) = &mut giant.params else {
        unreachable!()
    };
    p.leaf_size *= 6.0;
    let mut specs = vec![("an oak with giant leaves", giant)];
    for seed in 1..=12 {
        let spec = PlantSpec::preset(PlantKind::Tree, glassleaf, seed);
        specs.push(("Glassleaf tree", spec));
    }
    for (name, spec) in specs {
        let lods = generate_lods(&spec, 6);
        let full = lods[0].1.height;
        for (index, (_, plant)) in lods.iter().enumerate() {
            let leaves = plant.parts.iter().find(|p| p.name == "leaves").unwrap();
            let (_, hi) = leaves.mesh.bounds().unwrap();
            assert!(
                hi.y <= full * 1.25,
                "{name}, seed {}, level {index}: leaves reach {} m on a {full} m tree",
                spec.seed,
                hi.y
            );
        }
    }
}

#[test]
fn shaped_leaves_are_finer_and_stay_put() {
    use verdant::{meshdata::LeafForm, plant::Look};
    let flat = PlantSpec::preset(PlantKind::Tree, 0, 7);
    let mut shaped = flat.clone();
    shaped.params.look_mut().leaves = Look {
        form: LeafForm {
            twist: 0.8,
            roll: 1.2,
            wave: 0.2,
            waves: 2.0,
            columns: 6,
        },
        ..Look::default()
    };
    let (flat, shaped) = (generate(&flat), generate(&shaped));
    let (a, b) = (part(&flat, "leaves"), part(&shaped, "leaves"));
    assert!(
        b.positions.len() > a.positions.len() * 2,
        "{} against {} vertices",
        b.positions.len(),
        a.positions.len()
    );
    // The same leaves at the same places: only their shape differs.
    assert_eq!(a.anchors().len(), b.anchors().len());
    assert_eq!(
        part(&flat, "bark").positions,
        part(&shaped, "bark").positions
    );
    for strength in [0.0, 1.0, 2.5] {
        let loose = floating_parts(&shaped, strength, 3.0);
        assert!(loose.is_empty(), "wind {strength}: {loose:?}");
    }
    // A leaf a metre wide is not a flat card any more.
    let glass = generate(&PlantSpec::preset(PlantKind::Tree, 7, 7));
    let leaves = part(&glass, "leaves");
    assert!(leaves.form.columns >= 6 && leaves.form.wave > 0.0);
}

#[test]
fn glb_carries_the_look() {
    let mut seen = (0, 0, 0);
    for (kind, preset, name) in styled_presets() {
        let plant = generate(&PlantSpec::preset(kind, preset, 3));
        let options = ExportOptions {
            texture_size: 64,
            lods: 2,
            ..ExportOptions::default()
        };
        let bytes = glb(&plant, &options).unwrap();
        let json = glb_json(&bytes);
        let used = json["extensionsUsed"].as_array().unwrap();
        let uses = |extension: &str| used.iter().any(|e| e == extension);
        let (doc, _, _) = gltf::import_slice(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mesh = doc.meshes().next().unwrap();
        for (part, primitive) in plant.parts.iter().zip(mesh.primitives()) {
            let look = &part.material.look;
            let what = format!("{name} / {}", part.name);
            let written = &json["materials"][primitive.material().index().unwrap()];
            let film = &written["extensions"]["KHR_materials_iridescence"];
            if look.iridescence > 0.0 {
                seen.0 += 1;
                assert!(uses("KHR_materials_iridescence"), "{what}");
                assert_eq!(
                    film["iridescenceFactor"].as_f64().unwrap() as f32,
                    look.iridescence,
                    "{what}"
                );
                assert_eq!(
                    film["iridescenceThicknessMaximum"].as_f64().unwrap() as f32,
                    look.film,
                    "{what}"
                );
            } else {
                assert!(film.is_null(), "{what}");
            }
            let through = &written["extensions"]["KHR_materials_diffuse_transmission"];
            if part.material.thin && look.translucency != verdant::plant::Look::LEAF_TRANSLUCENCY {
                seen.1 += 1;
                assert!(uses("KHR_materials_diffuse_transmission"), "{what}");
                assert_eq!(
                    through["diffuseTransmissionFactor"].as_f64().unwrap() as f32,
                    look.translucency,
                    "{what}"
                );
            } else {
                assert!(through.is_null(), "{what}");
            }
            let values = primitive
                .attributes()
                .find(|(semantic, _)| matches!(semantic, gltf::Semantic::Extras(n) if n == "TINT"))
                .map(|(_, accessor)| accessor);
            let tint = &written["extras"]["verdant"]["tint"];
            match values {
                Some(accessor) => {
                    seen.2 += 1;
                    assert_eq!(accessor.count(), part.mesh.positions.len(), "{what}");
                    assert_eq!(accessor.dimensions(), gltf::accessor::Dimensions::Scalar);
                    assert_eq!(tint["attribute"], "_TINT", "{what}");
                    assert_eq!(
                        tint["amount"].as_f64().unwrap() as f32,
                        look.gradient.amount,
                        "{what}"
                    );
                }
                None => {
                    assert!(part.mesh.tint.is_empty(), "{what}: _TINT is missing");
                    assert!(tint.is_null(), "{what}");
                }
            }
        }
    }
    assert!(
        seen.0 > 0 && seen.1 > 0 && seen.2 > 0,
        "sheen, translucency, tint: {seen:?}"
    );
    // A plant without a look is written without any of it.
    let plant = generate(&PlantSpec::preset(PlantKind::Tree, 0, 3));
    let options = ExportOptions {
        texture_size: 64,
        lods: 1,
        ..ExportOptions::default()
    };
    let json = glb_json(&glb(&plant, &options).unwrap());
    assert!(json["extensionsUsed"].is_null());
    assert!(json["nodes"][0]["extras"]["verdant"]["tint_attribute"].is_null());
    // (The parameters stored with the model name every setting, used or not.)
    let text = format!("{} {}", json["materials"], json["meshes"]);
    for word in ["iridescence", "diffuse_transmission", "_TINT", "tint"] {
        assert!(!text.contains(word), "a plain oak has '{word}' in its file");
    }
}

#[test]
fn every_skin_has_relief_and_cracks_to_light() {
    use verdant::texture::{
        BarkStyle, GlowPattern, LeafShape, Paint, TextureSpec, render_glow, render_with,
    };
    let lit = |map: &[u8]| {
        map.chunks_exact(4).filter(|p| p[0] > 128).count() as f32 / (map.len() / 4) as f32
    };
    for style in BarkStyle::ALL {
        let spec = TextureSpec::Bark {
            style,
            color: [0.4, 0.3, 0.25],
            seed: 5,
        };
        let texture = render_with(&spec, &Paint::default(), 64);
        let (least, most) = texture
            .rgba
            .chunks_exact(4)
            .map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32)
            .fold((u32::MAX, 0), |(a, b), v| (a.min(v), b.max(v)));
        assert!(most > least + 30, "{}: flat colour", style.label());
        let cracks = render_glow(&spec, &Paint::default(), GlowPattern::Cracks, 128).unwrap();
        let share = lit(&cracks);
        assert!(
            (0.05..=0.4).contains(&share),
            "{}: {:.0}% of the skin is lit",
            style.label(),
            share * 100.0
        );
    }
    // A membrane leaf has walls between its veins, and light comes through its cells in
    // their own colour.
    let leaf = TextureSpec::Leaf {
        shape: LeafShape::Round,
        color: [0.05, 0.3, 0.34],
        accent: [0.1, 0.55, 0.4],
        spray: 1,
    };
    let membrane = Paint {
        cells: 9.0,
        tint: [0.9, 0.25, 0.7],
        amount: 0.85,
        ..Paint::default()
    };
    let plain = render_glow(&leaf, &Paint::default(), GlowPattern::Veins, 128).unwrap();
    let glass = render_glow(&leaf, &membrane, GlowPattern::Veins, 128).unwrap();
    assert!(lit(&glass) > lit(&plain) * 1.3, "cells add no walls");
    assert!(plain.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    assert!(glass.chunks_exact(4).any(|p| p[0].abs_diff(p[1]) > 20));
    assert_ne!(
        render_with(&leaf, &membrane, 64).rgba,
        render_with(&leaf, &Paint::default(), 64).rgba
    );
}

/// Writes textures as pictures, to look at one without the viewer. Not run by default:
/// `SWATCHES=/some/folder cargo test --release -- --ignored swatches`
/// writes every bark style with its glowing cracks beside it, and leaves with cells
/// and a gradient.
#[test]
#[ignore]
fn swatches() {
    use verdant::texture::{
        BarkStyle, GlowPattern, LeafShape, Paint, TextureSpec, render_glow, render_with,
    };
    let folder = std::path::PathBuf::from(std::env::var("SWATCHES").expect("SWATCHES"));
    std::fs::create_dir_all(&folder).unwrap();
    let size = 256u32;
    let save = |name: &str, spec: &TextureSpec, paint: &Paint, pattern: GlowPattern| {
        let texture = render_with(spec, paint, size);
        let glow = render_glow(spec, paint, pattern, size).unwrap();
        let lit = glow
            .chunks_exact(4)
            .map(|p| p[0] as f32 / 255.0)
            .sum::<f32>()
            / (size * size) as f32;
        println!("{name}: {:.0}% lit", lit * 100.0);
        let mut wide = vec![0u8; (size * 3 * size * 4) as usize];
        for y in 0..size as usize {
            for (k, source) in [&texture.rgba, &texture.normal, &glow].iter().enumerate() {
                let row = y * size as usize * 4;
                let to = (y * size as usize * 3 + k * size as usize) * 4;
                wide[to..to + size as usize * 4]
                    .copy_from_slice(&source[row..row + size as usize * 4]);
            }
        }
        image::save_buffer(
            folder.join(format!("{name}.png")),
            &wide,
            size * 3,
            size,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    };
    for style in BarkStyle::ALL {
        let spec = TextureSpec::Bark {
            style,
            color: [0.42, 0.33, 0.25],
            seed: 3,
        };
        save(
            &format!("bark-{}", style.label().to_lowercase().replace(' ', "-")),
            &spec,
            &Paint::default(),
            GlowPattern::Cracks,
        );
    }
    for (name, shape, cells) in [
        ("leaf-ovate-cells", LeafShape::Ovate, 9.0),
        ("leaf-round-cells", LeafShape::Round, 14.0),
        ("leaf-ovate-plain", LeafShape::Ovate, 0.0),
    ] {
        let spec = TextureSpec::Leaf {
            shape,
            color: [0.1, 0.45, 0.5],
            accent: [0.3, 0.75, 0.7],
            spray: 1,
        };
        let paint = Paint {
            tint: [0.85, 0.2, 0.65],
            amount: 0.9,
            reach: 0.7,
            cells,
        };
        save(name, &spec, &paint, GlowPattern::Veins);
    }
    for shape in LeafShape::COMPOUND {
        let spec = TextureSpec::Leaf {
            shape,
            color: [0.16, 0.36, 0.08],
            accent: [0.3, 0.46, 0.12],
            spray: 1,
        };
        let name = shape.label().to_lowercase();
        let name: String = name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect();
        save(
            &format!("leaf-{}", name.replace(' ', "-")),
            &spec,
            &Paint::default(),
            GlowPattern::Veins,
        );
    }
}

/// Old presets with organs switched on: the name, the kind and preset, and what is
/// changed about it. Trees get one organ each; a bush has no preset with organs, so the
/// bushes here carry several.
fn organ_cases() -> Vec<(
    &'static str,
    PlantKind,
    usize,
    fn(&mut verdant::plant::WoodyParams),
)> {
    use verdant::plant::OrganKind;
    vec![
        ("an oak with orbs", PlantKind::Tree, 0, |p| {
            p.organs.tip.kind = OrganKind::Orb;
            p.organs.tip.size = 0.2;
            p.organs.tip.width = 1.0;
        }),
        (
            "a birch with hanging ribbed bulbs",
            PlantKind::Tree,
            1,
            |p| {
                p.organs.tip.kind = OrganKind::Bulb;
                p.organs.tip.hang = 0.3;
                p.organs.tip.ribs = 6;
                p.organs.tip.share = 0.5;
            },
        ),
        ("an apple tree with bent pods", PlantKind::Tree, 2, |p| {
            p.organs.tip.kind = OrganKind::Pod;
            p.organs.tip.size = 0.4;
            p.organs.tip.bend = 0.6;
            p.organs.tip.ribs = 5;
        }),
        ("a bare oak with caps", PlantKind::Tree, 0, |p| {
            p.leaves = false;
            p.organs.tip.kind = OrganKind::Cap;
            p.organs.tip.width = 1.6;
        }),
        ("a willow with hanging bells", PlantKind::Tree, 5, |p| {
            p.organs.tip.kind = OrganKind::Bell;
            p.organs.tip.hang = 0.15;
            p.organs.tip.share = 0.6;
        }),
        ("a bare oak with clubs", PlantKind::Tree, 0, |p| {
            p.leaves = false;
            p.organs.tip.kind = OrganKind::Club;
            p.organs.tip.size = 0.4;
            p.organs.tip.width = 0.25;
        }),
        ("a bare maple with curls", PlantKind::Tree, 4, |p| {
            p.leaves = false;
            p.organs.tip.kind = OrganKind::Curl;
            p.organs.tip.size = 0.3;
        }),
        ("a birch with blossoms", PlantKind::Tree, 1, |p| {
            p.organs.tip.kind = OrganKind::Blossom;
            p.organs.tip.size = 0.5;
            p.organs.tip.share = 0.4;
        }),
        ("an oak with thorns", PlantKind::Tree, 0, |p| {
            p.organs.thorns.density = 14.0;
        }),
        (
            "a birch with bristles on stem and limbs",
            PlantKind::Tree,
            1,
            |p| {
                p.organs.fringe.density = 60.0;
                p.organs.fringe.levels = 1;
            },
        ),
        ("an oak with beaded strings", PlantKind::Tree, 0, |p| {
            p.organs.beard.density = 2.5;
            p.organs.beard.beads = 3;
        }),
        ("a willow with mossy strings", PlantKind::Tree, 5, |p| {
            p.organs.beard.density = 3.0;
            p.organs.beard.fuzz = 3;
            p.organs.beard.length = 1.2;
        }),
        ("an oak with a bottle trunk", PlantKind::Tree, 0, |p| {
            p.organs.flesh.base = 0.8;
            p.organs.flesh.belly = 0.9;
        }),
        ("a bare cherry with club ends", PlantKind::Tree, 3, |p| {
            p.leaves = false;
            p.flowers = false;
            p.organs.flesh.club = 1.4;
        }),
        ("an oak of five strands", PlantKind::Tree, 0, |p| {
            p.organs.strands.count = 5;
        }),
        (
            "a birch of three strands without roots",
            PlantKind::Tree,
            1,
            |p| {
                p.organs.strands.count = 3;
                p.organs.strands.roots = 0.0;
                p.organs.strands.twist = 1.4;
            },
        ),
        (
            "a berry bush with thorns, beaded strings and bells",
            PlantKind::Bush,
            1,
            |p| {
                p.organs.thorns.density = 14.0;
                p.organs.thorns.length = 0.05;
                p.organs.beard.density = 2.0;
                p.organs.beard.length = 0.5;
                p.organs.beard.beads = 3;
                p.organs.tip.kind = OrganKind::Bell;
                p.organs.tip.size = 0.14;
                p.organs.tip.share = 0.5;
                p.organs.tip.hang = 0.1;
            },
        ),
        (
            "a bare thicket with curls and bristles",
            PlantKind::Bush,
            4,
            |p| {
                p.organs.tip.kind = OrganKind::Curl;
                p.organs.tip.size = 0.12;
                p.organs.fringe.density = 80.0;
                p.organs.fringe.length = 0.04;
                p.organs.fringe.levels = 1;
            },
        ),
        (
            "a rose bush with swollen stems of three strands",
            PlantKind::Bush,
            3,
            |p| {
                p.organs.flesh.base = 0.8;
                p.organs.strands.count = 3;
            },
        ),
    ]
}

fn with_organs(
    kind: PlantKind,
    preset: usize,
    seed: u32,
    change: fn(&mut verdant::plant::WoodyParams),
) -> PlantSpec {
    let mut spec = PlantSpec::preset(kind, preset, seed);
    let (PlantParams::Tree(params) | PlantParams::Bush(params)) = &mut spec.params else {
        panic!("tree and bush presets hold woody parameters");
    };
    change(params);
    spec
}

#[test]
fn organs_stay_on_the_plant_at_every_level() {
    let mut failures = Vec::new();
    for (name, kind, preset, change) in organ_cases() {
        for seed in seeds() {
            let spec = with_organs(kind, preset, seed, change);
            let plain = generate(&PlantSpec::preset(kind, preset, seed));
            let lods = generate_lods(&spec, lod_count());
            let full = &lods[0].1;
            if same(full, &plain) {
                failures.push(format!("{name}, seed {seed}: nothing changed"));
            }
            if !same(full, &generate(&spec)) {
                failures.push(format!(
                    "{name}, seed {seed}: grown differently a second time"
                ));
            }
            let counts: Vec<usize> = lods.iter().map(|(_, p)| p.triangle_count()).collect();
            if !counts.windows(2).all(|w| w[1] <= w[0]) {
                failures.push(format!(
                    "{name}, seed {seed}: a level is heavier: {counts:?}"
                ));
            }
            for (index, (_, plant)) in lods.iter().enumerate() {
                for part in &plant.parts {
                    let Some((lo, hi)) = part.mesh.bounds() else {
                        continue;
                    };
                    // Leaves that cover for the ones a level leaves out may reach the
                    // ground under a weeping tree; what is new here may not.
                    let low = part.name != "leaves" && lo.y < -0.05 - full.height * 0.03;
                    if hi.y > full.height * 1.25 + 0.05 || low {
                        failures.push(format!(
                            "{name}, seed {seed}, level {index}: {} spans {} to {} m on a {} m \
                             plant",
                            part.name, lo.y, hi.y, full.height
                        ));
                    }
                    if !part
                        .mesh
                        .wind
                        .iter()
                        .flatten()
                        .all(|w| (0.0..=1.0).contains(w))
                    {
                        failures.push(format!(
                            "{name}, seed {seed}, level {index}: wind weights out of range"
                        ));
                    }
                }
                for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
                    let floating = floating_parts(plant, strength, time);
                    if !floating.is_empty() {
                        failures.push(format!(
                            "{name}, seed {seed}, level {index}, wind {strength} at {time} s: \
                             {floating:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "organs:\n{}", failures.join("\n"));
}

#[test]
fn organs_weigh_on_their_branches() {
    // Pods at every twig end: the plant is heavier by what they weigh, and the limbs
    // that carry them hang lower and grow thicker.
    let plain = grown(0, |_| {});
    let laden = grown(0, |p| {
        p.organs.tip.kind = verdant::plant::OrganKind::Orb;
        p.organs.tip.size = 0.45;
        p.organs.tip.width = 1.0;
    });
    assert_eq!(plain.mass.fruits, 0.0);
    assert!(laden.mass.fruits > 20.0, "pods weigh {:?}", laden.mass);
    assert!(
        laden.mass.wood > plain.mass.wood,
        "wood under pods: {} kg, without: {} kg",
        laden.mass.wood,
        plain.mass.wood
    );
    assert!(
        mean_height(part(&laden, "leaves")) < mean_height(part(&plain, "leaves")),
        "a laden crown hangs lower"
    );
    // Flesh is lighter than the wood it is drawn around.
    let bottle = grown(0, |p| {
        p.organs.flesh.base = 1.0;
        p.organs.flesh.belly = 1.0;
    });
    let woody = grown(0, |p| {
        p.organs.flesh.base = 1.0;
        p.organs.flesh.belly = 1.0;
        p.organs.flesh.density = p.wood.density;
    });
    assert!(
        bottle.mass.wood > plain.mass.wood * 1.2,
        "a bottle trunk weighs more: {} kg, plain {} kg",
        bottle.mass.wood,
        plain.mass.wood
    );
    assert!(
        woody.mass.wood > bottle.mass.wood * 1.3,
        "flesh is lighter than wood: {} kg as wood, {} kg as flesh",
        woody.mass.wood,
        bottle.mass.wood
    );
}

#[test]
fn files_from_before_organs_grow_what_they_did() {
    let spec = PlantSpec::preset(PlantKind::Tree, 0, 7);
    let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
    let params = json["params"]["Tree"].as_object_mut().unwrap();
    assert!(params.remove("organs").is_some());
    let old = PlantSpec::from_json(&json.to_string()).unwrap();
    assert_eq!(old, spec);
    assert!(same(&generate(&old), &generate(&spec)));
    // Part of an organ's settings is enough: the rest is as by default.
    let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
    json["params"]["Tree"]["organs"] = serde_json::json!({ "thorns": { "density": 9.0 } });
    let PlantParams::Tree(p) = PlantSpec::from_json(&json.to_string()).unwrap().params else {
        panic!("a tree")
    };
    assert_eq!(p.organs.thorns.density, 9.0);
    assert_eq!(
        p.organs.thorns.length,
        verdant::plant::Thorns::default().length
    );
    assert!(p.organs.any());
}

#[test]
fn cards_are_the_same_plant_with_less() {
    // Off unless asked for, and then only on the last two levels.
    assert_eq!(Lod::levels_with(4, false), Lod::levels(4));
    let cards = |count| -> Vec<u32> {
        Lod::levels_with(count, true)
            .iter()
            .map(|l| l.cards)
            .collect()
    };
    assert_eq!(cards(4), [0, 0, 1, 2]);
    assert_eq!(cards(2), [0, 1]);
    assert_eq!(cards(1), [0]);
    assert!(
        Lod::levels_with(4, true)
            .iter()
            .skip(2)
            .all(|l| !l.is_full())
    );
    // A level stored before cards existed has none.
    let old: Lod = serde_json::from_str(r#"{"mesh":0.5,"keep":0.3,"screen_height":0.1}"#).unwrap();
    assert_eq!(old.cards, 0);

    let mut failures = Vec::new();
    let count = lod_count().clamp(2, 6);
    for (name, full) in all_plants(1.0) {
        let woody = full.spec.kind().has_cards();
        let plain = Lod::levels(count);
        for (index, lod) in Lod::levels_with(count, true).iter().enumerate() {
            if lod.cards == 0 {
                continue;
            }
            let without = full.at_lod(&plain[index]);
            let with = full.at_lod(lod);
            let carded = with.parts.iter().find(|p| p.name == "cards");
            if !woody {
                // Only trees, bushes and conifers have cards; the rest is as it was.
                if !same(&with, &without) {
                    failures.push(format!("{name}, level {index}: changed without cards"));
                }
                continue;
            }
            let Some(carded) = carded else {
                failures.push(format!("{name}, level {index}: no cards"));
                continue;
            };
            if with.triangle_count() >= without.triangle_count() {
                failures.push(format!(
                    "{name}, level {index}: {} triangles with cards, {} without",
                    with.triangle_count(),
                    without.triangle_count()
                ));
            }
            if !same(&with, &full.at_lod(lod)) {
                failures.push(format!("{name}, level {index}: not the same twice"));
            }
            if (with.height, with.radius, with.mass) != (full.height, full.radius, full.mass) {
                failures.push(format!("{name}, level {index}: size or weight differs"));
            }
            let (_, hi) = carded.mesh.bounds().unwrap();
            if hi.y > full.height * 1.25 + 0.05 {
                failures.push(format!(
                    "{name}, level {index}: cards reach {} m on a {} m plant",
                    hi.y, full.height
                ));
            }
            if !carded
                .mesh
                .wind
                .iter()
                .flatten()
                .all(|w| (0.0..=1.0).contains(w))
            {
                failures.push(format!("{name}, level {index}: wind weights out of range"));
            }
            // The picture shows something, and not one solid sheet. Hanging strands
            // (thorn-moss) cover under 2% of it.
            let image = verdant::texture::render_with(
                &carded.material.texture,
                &carded.material.paint(),
                256,
            );
            let covered = image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 127)
                .count() as f32
                / (image.size * image.size) as f32;
            if !(0.005..0.9).contains(&covered) {
                failures.push(format!(
                    "{name}, level {index}: the cards' picture covers {covered:.3}"
                ));
            }
            for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
                let floating = floating_parts(&with, strength, time);
                if !floating.is_empty() {
                    failures.push(format!(
                        "{name}, level {index}, wind {strength} at {time} s: {floating:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "cards:\n{}", failures.join("\n"));
}

/// The bricks a renderer traces hold the voxel level: every copy's colours match its
/// masks, the first copy fills the cells the cubes fill, and each next copy is coarser,
/// down to a plant at most four cells high. Other levels have none.
#[test]
fn voxel_levels_come_as_bricks() {
    for (kind, preset) in [
        (PlantKind::Conifer, 5),
        (PlantKind::Conifer, 4),
        (PlantKind::Tree, 0),
    ] {
        for seed in [1, 7] {
            let spec = PlantSpec::preset(kind, preset, seed);
            let full = generate(&spec);
            let levels = Lod::levels_for(4, true, true);
            assert!(full.at_lod(&levels[2]).bricks.is_none());
            let plant = full.at_lod(&levels[3]);
            let Some(bricks) = &plant.bricks else {
                panic!("{kind:?} {preset} seed {seed}: no bricks");
            };
            assert!(bricks.cell > 0.0 && bricks.levels.len() >= 2);
            let mut filled = Vec::new();
            for level in &bricks.levels {
                let set: u32 = level.bricks.iter().map(|b| b.mask.count_ones()).sum();
                assert_eq!(set as usize, level.colours.len());
                for pair in level.bricks.windows(2) {
                    assert_eq!(pair[1].first, pair[0].first + pair[0].mask.count_ones());
                }
                assert!(level.bricks.iter().all(|b| b.mask != 0));
                filled.push(set);
            }
            for pair in filled.windows(2) {
                assert!(
                    pair[1] < pair[0],
                    "{kind:?} {preset} seed {seed}: {filled:?}"
                );
            }
            // The cubes' level holds as many cells as faces need: at least a cube's
            // worth of faces for every 6 filled cells (they share faces).
            let cubes = plant.parts.iter().find(|p| p.name == "voxels").unwrap();
            assert!(cubes.mesh.triangle_count() as u32 >= filled[0] / 3);
            let last = bricks.levels.last().unwrap();
            assert!(
                last.bricks.len() <= 8,
                "{kind:?} {preset} seed {seed}: {}",
                last.bricks.len()
            );
        }
    }
}

#[test]
fn voxels_are_the_same_plant_with_less() {
    // Only on the last level, as many orders up as cards would go there.
    assert_eq!(Lod::levels_for(4, true, false), Lod::levels_with(4, true));
    let levels = |count, cards| -> Vec<(u32, bool)> {
        Lod::levels_for(count, cards, true)
            .iter()
            .map(|l| (l.cards, l.voxels))
            .collect()
    };
    assert_eq!(
        levels(4, false),
        [(0, false), (0, false), (0, false), (2, true)]
    );
    assert_eq!(
        levels(4, true),
        [(0, false), (0, false), (1, false), (2, true)]
    );
    assert_eq!(levels(2, false), [(0, false), (1, true)]);
    assert_eq!(levels(1, false), [(0, false)]);
    // A level stored before voxels existed has none.
    let old: Lod =
        serde_json::from_str(r#"{"mesh":0.5,"keep":0.3,"screen_height":0.1,"cards":2}"#).unwrap();
    assert!(!old.voxels);

    let mut failures = Vec::new();
    let count = lod_count().clamp(2, 6);
    for (name, full) in all_plants(1.0) {
        let woody = full.spec.kind().has_cards();
        let plain = Lod::levels(count);
        let lod = Lod::levels_for(count, false, true)[count - 1];
        let without = full.at_lod(&plain[count - 1]);
        let with = full.at_lod(&lod);
        let voxels = with.parts.iter().find(|p| p.name == "voxels");
        if !woody {
            if !same(&with, &without) {
                failures.push(format!("{name}: changed without voxels"));
            }
            continue;
        }
        if with.parts.iter().any(|p| p.name == "cards") {
            failures.push(format!("{name}: cards beside the voxels"));
        }
        // A plant without leaves, or one whose voxels would cost more than they
        // save, keeps the plain level.
        let Some(voxels) = voxels else {
            if !same(&with, &without) {
                failures.push(format!("{name}: no voxels, and not the plain level"));
            }
            continue;
        };
        if with.triangle_count() >= without.triangle_count() {
            failures.push(format!(
                "{name}: {} triangles with voxels, {} without",
                with.triangle_count(),
                without.triangle_count()
            ));
        }
        if !same(&with, &full.at_lod(&lod)) {
            failures.push(format!("{name}: not the same twice"));
        }
        if (with.height, with.radius, with.mass) != (full.height, full.radius, full.mass) {
            failures.push(format!("{name}: size or weight differs"));
        }
        let (_, hi) = voxels.mesh.bounds().unwrap();
        if hi.y > full.height * 1.25 + 0.05 {
            failures.push(format!(
                "{name}: voxels reach {} m on a {} m plant",
                hi.y, full.height
            ));
        }
        if !voxels
            .mesh
            .wind
            .iter()
            .flatten()
            .all(|w| (0.0..=1.0).contains(w))
        {
            failures.push(format!("{name}: wind weights out of range"));
        }
        // Every cube's corners look up the middle of one square of the palette. A cell
        // shut in on every side draws no face, so its colour may go unused.
        let verdant::texture::TextureSpec::Voxels(palette) = &voxels.material.texture else {
            failures.push(format!("{name}: the voxels have no palette"));
            continue;
        };
        let image =
            verdant::texture::render_with(&voxels.material.texture, &voxels.material.paint(), 64);
        let size = image.size as i64;
        let pixel = |uv: [f32; 2], dx: i64, dy: i64| {
            let x = ((uv[0] * size as f32) as i64 + dx).clamp(0, size - 1);
            let y = ((uv[1] * size as f32) as i64 + dy).clamp(0, size - 1);
            let at = ((y * size + x) * 4) as usize;
            [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]]
        };
        let mut seen = std::collections::HashSet::new();
        for &uv in &voxels.mesh.uvs {
            let middle = pixel(uv, 0, 0);
            if [(-2, -2), (2, -2), (-2, 2), (2, 2)]
                .iter()
                .any(|&(dx, dy)| pixel(uv, dx, dy) != middle)
            {
                failures.push(format!(
                    "{name}: a cube's uv {uv:?} is not in a square's middle"
                ));
                break;
            }
            seen.insert(middle);
        }
        if seen.is_empty() || seen.len() > palette.len() {
            failures.push(format!(
                "{name}: the cubes use {} colours of a palette of {}",
                seen.len(),
                palette.len()
            ));
        }
        for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
            let floating = floating_parts(&with, strength, time);
            if !floating.is_empty() {
                failures.push(format!("{name}, wind {strength} at {time} s: {floating:?}"));
            }
        }
        // The stems of a bush swing apart; cubes shared between them were drawn out to
        // more than twice their size. Cubes pushed smaller count as well.
        let (usual, most) = out_of_shape(&with, &voxels.mesh, true);
        if usual > 0.1 || most > 0.4 {
            failures.push(format!(
                "{name}: voxels out of shape by {usual:.3} usually, {most:.3} at most"
            ));
        }
    }
    assert!(failures.is_empty(), "voxels:\n{}", failures.join("\n"));
}

#[test]
fn glb_holds_the_voxels_of_the_last_level() {
    let full = generate(&PlantSpec::preset(PlantKind::Tree, 0, 1));
    let options = ExportOptions {
        voxels: true,
        ..ExportOptions::default()
    };
    let json = glb_json(&glb(&full, &options).unwrap());
    let plain = glb_json(&glb(&full, &ExportOptions::default()).unwrap());
    let materials = json["materials"].as_array().unwrap();
    let before = plain["materials"].as_array().unwrap().len();
    assert_eq!(materials.len(), before + 1, "{}", json["materials"]);
    // Solid: no alpha test, drawn from one side.
    let voxels = materials
        .iter()
        .find(|m| m["name"].as_str().is_some_and(|n| n.contains("voxels")))
        .unwrap_or_else(|| panic!("no voxel material in {}", json["materials"]));
    assert_ne!(voxels["alphaMode"], "MASK");
    assert_ne!(voxels["doubleSided"], true);
    let lods = &json["nodes"][0]["extras"]["verdant"]["lods"];
    let flags: Vec<bool> = lods
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["voxels"].as_bool().unwrap_or(false))
        .collect();
    assert_eq!(flags, [false, false, false, true]);
    // A file without cards or voxels is what it was before they existed.
    for level in plain["nodes"][0]["extras"]["verdant"]["lods"]
        .as_array()
        .unwrap()
    {
        let level = level.as_object().unwrap();
        assert!(
            !level.contains_key("cards") && !level.contains_key("voxels"),
            "{level:?}"
        );
    }
}

/// A conifer's flat branches seen from the side: the cards that lie in them are edge-on
/// there and fade out, so each cluster needs upright cards too, or the far tree is a
/// bare trunk. Two orders up a whole ring of branches is one cluster, with far fewer
/// cards than its branches have between them.
#[test]
fn conifer_cards_show_from_the_side_and_rings_take_fewer() {
    for i in 0..PlantKind::Conifer.presets().len().min(2) {
        let name = PlantKind::Conifer.presets()[i];
        let full = generate(&PlantSpec::preset(PlantKind::Conifer, i, 7));
        let level = Lod::levels(4)[2];
        let cards_of = |rings: bool| {
            let plant = full.at_lod(&Lod {
                cards: 1,
                keep: 1.0,
                rings,
                ..level
            });
            let cards = plant
                .parts
                .iter()
                .find(|p| p.name == "cards")
                .unwrap_or_else(|| panic!("{name}: no cards (rings {rings})"));
            // Five vertices a card, all with the card's normal.
            let all = cards.mesh.normals.len() / 5;
            let upright = cards
                .mesh
                .normals
                .chunks(5)
                .filter(|n| n[0][1].abs() < 0.5)
                .count();
            (all, upright, plant.triangle_count())
        };
        let (branch_cards, branch_upright, branch_triangles) = cards_of(false);
        let (ring_cards, ring_upright, ring_triangles) = cards_of(true);
        // The spruce's branches are the flat ones; a pine's rise, and its cards with them.
        assert!(
            i > 0 || (branch_upright * 5 > branch_cards && ring_upright * 3 > ring_cards),
            "{name}: {branch_upright} of {branch_cards} branch cards and {ring_upright} of \
             {ring_cards} ring cards stand upright"
        );
        assert!(
            ring_cards * 3 < branch_cards && ring_triangles * 2 < branch_triangles,
            "{name}: {ring_cards} ring cards ({ring_triangles} triangles), {branch_cards} \
             branch cards ({branch_triangles})"
        );
    }
}

/// Rings are asked for: the levels `Lod::levels_for` makes draw a conifer's branches as
/// cards whatever the depth, as they did before rings.
#[test]
fn default_card_levels_keep_a_conifers_branch_cards() {
    let full = generate(&PlantSpec::preset(PlantKind::Conifer, 0, 7));
    let levels = Lod::levels_for(4, true, false);
    let last = levels.last().unwrap();
    assert!(last.cards >= 2 && !last.rings);
    let branch = full.at_lod(&Lod { cards: 1, ..*last });
    assert_eq!(
        full.at_lod(last).triangle_count(),
        branch.triangle_count(),
        "a conifer's cards at depth {} are not its branch cards",
        last.cards
    );
}

#[test]
fn default_card_levels_of_trees_and_bushes_are_what_they_were() {
    // Triangles at each default level before conifers had view and ring cards.
    for (kind, was) in [
        (PlantKind::Tree, [8257, 5767, 2702, 524]),
        (PlantKind::Bush, [12630, 8098, 3463, 2368]),
    ] {
        let full = generate(&PlantSpec::preset(kind, 0, 1));
        let now: Vec<usize> = Lod::levels_for(4, true, false)
            .iter()
            .map(|lod| full.at_lod(lod).triangle_count())
            .collect();
        assert_eq!(now, was, "{kind:?}");
    }
}

#[test]
fn glb_holds_the_cards_of_each_level() {
    let full = generate(&PlantSpec::preset(PlantKind::Tree, 0, 1));
    let options = ExportOptions {
        cards: true,
        ..ExportOptions::default()
    };
    let json = glb_json(&glb(&full, &options).unwrap());
    let plain = glb_json(&glb(&full, &ExportOptions::default()).unwrap());
    // The two card levels show different pictures, so each has a material of its own.
    let materials = json["materials"].as_array().unwrap().len();
    let before = plain["materials"].as_array().unwrap().len();
    assert_eq!(materials, before + 2, "{}", json["materials"]);
    let lods = &json["nodes"][0]["extras"]["verdant"]["lods"];
    let cards: Vec<u64> = lods
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["cards"].as_u64().unwrap_or(0))
        .collect();
    assert_eq!(cards, [0, 0, 1, 2]);
}

/// An octahedral impostor is one more level after the last: a quad of two
/// triangles with the material that names its atlas, the atlas holding the plant,
/// and nothing of the levels before it changed.
#[test]
fn glb_holds_an_octahedral_impostor_as_its_last_level() {
    use verdant::plant::impostor::ImpostorOptions;
    let full = generate(&PlantSpec::preset(PlantKind::Bush, 0, 1));
    let options = ExportOptions {
        texture_size: 64,
        impostor: Some(ImpostorOptions {
            frames: 4,
            frame_size: 32,
        }),
        ..ExportOptions::default()
    };
    let plain_options = ExportOptions {
        texture_size: 64,
        ..ExportOptions::default()
    };
    let json = glb_json(&glb(&full, &options).unwrap());
    let plain = glb_json(&glb(&full, &plain_options).unwrap());
    let meshes = json["meshes"].as_array().unwrap();
    let before = plain["meshes"].as_array().unwrap();
    assert_eq!(meshes.len(), before.len() + 1);
    for (mesh, old) in meshes.iter().zip(before) {
        assert_eq!(mesh, old, "a level before the impostor changed");
    }
    let last = &json["nodes"][meshes.len() - 1];
    assert!(
        last["name"]
            .as_str()
            .unwrap()
            .ends_with(&format!("_LOD{}", meshes.len() - 1))
    );
    let quad = &meshes[meshes.len() - 1]["primitives"][0];
    let indices = quad["indices"].as_u64().unwrap() as usize;
    assert_eq!(json["accessors"][indices]["count"], 6);
    let material = &json["materials"][quad["material"].as_u64().unwrap() as usize];
    assert_eq!(material["name"], "octahedral_impostor");
    assert_eq!(material["alphaMode"], "MASK");
    let layout = &material["extras"]["verdant"]["octahedral_impostor"];
    assert_eq!(layout["layout"], "hemi-octahedral");
    assert_eq!(layout["frames"], 4);
    assert!(layout["radius"].as_f64().unwrap() > 0.0);
    // All three maps are there: the pictures, the normals and the depth, in the slot
    // a renderer loads as linear data.
    assert!(material["pbrMetallicRoughness"]["baseColorTexture"].is_object());
    assert!(material["normalTexture"].is_object());
    assert!(material["occlusionTexture"].is_object());
    assert!(
        layout["depth"]
            .as_str()
            .unwrap()
            .starts_with("occlusionTexture")
    );
    // The level list in the extras names the impostor last.
    let lods = json["nodes"][0]["extras"]["verdant"]["lods"]
        .as_array()
        .unwrap();
    assert_eq!(lods.len(), meshes.len());
    assert!(
        lods.last().unwrap()["impostor"].is_object(),
        "{}",
        lods.last().unwrap()
    );
    // The impostor is drawn down to where the plant was culled before, and the last
    // level hands over to it sooner; the levels before keep their ends.
    let coverage = |root: &serde_json::Value| -> Vec<f64> {
        root["nodes"][0]["extras"]["MSFT_screencoverage"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    let (with, without) = (coverage(&json), coverage(&plain));
    let last = without.len() - 1;
    assert_eq!(with.len(), without.len() + 1);
    assert_eq!(with[..last], without[..last]);
    assert_eq!(with[last + 1], without[last]);
    assert!(
        with[last] > without[last] && with[last] < without[last - 1],
        "{with:?}"
    );
}

/// The depth picture places what each picture shows. A pixel of one picture moved out
/// of its plane by its depth lands on the plant (on a pixel it covers more than half
/// of) in the picture next to it far more often than the same pixel left in the plane
/// — which is all a renderer looking the pictures up on their planes alone could
/// blend — and mostly on the depth it brought.
#[test]
fn impostor_depth_lines_up_neighbouring_pictures() {
    use bevy::math::Vec3;
    use verdant::plant::impostor::{self, Bounds, ImpostorOptions};
    let plant = generate(&PlantSpec::preset(PlantKind::Tree, 0, 1));
    let options = ImpostorOptions {
        frames: 8,
        frame_size: 64,
    };
    let bounds = Bounds::framed(&plant, &options);
    let bake = impostor::bake(&plant, bounds, options);
    let (f, size) = (64usize, bake.size() as usize);
    let pixel =
        |i: u32, j: u32, x: usize, y: usize| (j as usize * f + y) * size + i as usize * f + x;
    // Where a point of the plant's frame falls in picture (i, j), if inside it.
    let project = |i: u32, j: u32, p: Vec3| -> Option<(usize, usize)> {
        let (right, up) = impostor::basis(impostor::direction(8, i, j));
        let q = p - bounds.center;
        let x = (q.dot(right) / bounds.radius * 0.5 + 0.5) * f as f32;
        let y = (0.5 - q.dot(up) / bounds.radius * 0.5) * f as f32;
        (x >= 0.0 && y >= 0.0 && x < f as f32 && y < f as f32).then_some((x as usize, y as usize))
    };
    // Two pictures side by side along the horizon, about 16° apart.
    let (a, b) = ((0u32, 3u32), (0u32, 4u32));
    let dir_a = impostor::direction(8, a.0, a.1);
    let (right, up) = impostor::basis(dir_a);
    let (mut opaque, mut moved, mut flat, mut agree) = (0, 0, 0, 0);
    for y in 0..f {
        for x in 0..f {
            let at = pixel(a.0, a.1, x, y);
            // Pixels the plant covers more than half of.
            if bake.albedo[at * 4 + 3] < 128 {
                continue;
            }
            opaque += 1;
            let u = ((x as f32 + 0.5) / f as f32 * 2.0 - 1.0) * bounds.radius;
            let v = (1.0 - (y as f32 + 0.5) / f as f32 * 2.0) * bounds.radius;
            let h = impostor::decode_depth(bake.depth[at], bounds.radius);
            let on_plane = bounds.center + right * u + up * v;
            let covered = |p: Vec3| {
                project(b.0, b.1, p)
                    .map(|(x, y)| pixel(b.0, b.1, x, y))
                    .filter(|&at| bake.albedo[at * 4 + 3] >= 128)
            };
            if let Some(there) = covered(on_plane + dir_a * h) {
                moved += 1;
                let dir_b = impostor::direction(8, b.0, b.1);
                let h_b = impostor::decode_depth(bake.depth[there], bounds.radius);
                if ((on_plane + dir_a * h - bounds.center).dot(dir_b) - h_b).abs()
                    < 0.1 * bounds.radius
                {
                    agree += 1;
                }
            }
            if covered(on_plane).is_some() {
                flat += 1;
            }
        }
    }
    assert!(opaque > 200, "{opaque} opaque pixels");
    let (moved, flat, agree) = (
        moved as f32 / opaque as f32,
        flat as f32 / opaque as f32,
        agree as f32 / opaque as f32,
    );
    // Measured: 0.73 of the pixels land on the plant moved, 0.55 left in the plane, and
    // 0.52 bring the depth they land on.
    assert!(
        moved > 0.6 && moved > flat + 0.1,
        "moved {moved}, in the plane {flat}"
    );
    assert!(agree > 0.4, "depth agrees for {agree}");
}

/// A recipe file written by hand: what it leaves out keeps its default, and a rule may
/// name itself, which the limits on depth and counts end.
#[test]
fn recipe_files_load_and_grow() {
    use verdant::plant::{Grows, Place, RecipeParams};
    let json = r#"{ "params": { "Recipe": {
        "stems": 3,
        "rules": [
            { "length": 1.2, "grows": [
                { "grows": { "Axis": 0 }, "place": "Along", "count": 4, "scale": 0.7 },
                { "grows": { "Leaf": { "size": 0.1 } }, "place": "Rings", "count": 3 },
                { "grows": { "Organ": { "kind": "Orb", "size": 0.08 } }, "place": "Tip" }
            ] }
        ]
    } } }"#;
    let spec = PlantSpec::from_json(json).unwrap();
    let PlantParams::Recipe(recipe) = &spec.params else {
        panic!("a recipe was asked for");
    };
    assert_eq!(recipe.stems, 3);
    assert_eq!(recipe.rules[0].grows[0].grows, Grows::Axis(0));
    assert_eq!(recipe.rules[0].grows[1].place, Place::Rings);
    assert_eq!(
        recipe.rules[0].radius,
        RecipeParams::default().rules[0].radius
    );
    assert_eq!(PlantSpec::from_json(&spec.to_json()).unwrap(), spec);
    let plant = generate(&spec);
    assert!(plant.triangle_count() > 0);
    assert!(plant.parts.iter().any(|p| p.name == "leaves"));
    assert!(plant.parts.iter().any(|p| p.name == "pods"));
    for (strength, time) in [(0.0, 0.0), (2.5, 1.7)] {
        let floating = floating_parts(&plant, strength, time);
        assert!(floating.is_empty(), "wind {strength}: {floating:?}");
    }
    // An empty recipe is one plain stem, not a panic.
    let empty = PlantSpec::from_json(r#"{ "params": { "Recipe": { "rules": [] } } }"#).unwrap();
    assert!(generate(&empty).triangle_count() > 0);
}

/// Recipes nobody tried, drawn from the ranges the panel offers: each must build, the
/// same twice, stay joined in still air and wind at full detail, at less detail and at
/// the lowest level, and keep within the limits.
#[test]
fn random_recipes_hold_together() {
    use verdant::{plant::RecipeParams, rng::Rng};
    let count: u64 = std::env::var("VERDANT_RECIPES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let mut failures = Vec::new();
    for k in 0..count {
        let params = RecipeParams::random(&mut Rng::new(k * 7919 + 13));
        for detail in [1.0, 0.4] {
            let spec = PlantSpec {
                seed: k as u32,
                detail,
                params: PlantParams::Recipe(params.clone()),
            };
            let started = std::time::Instant::now();
            let lods = generate_lods(&spec, 4);
            let took = started.elapsed().as_secs_f32();
            let full = &lods[0].1;
            if took > 20.0 {
                failures.push(format!("recipe {k}, detail {detail}: took {took:.1} s"));
            }
            if !same(full, &generate(&spec)) {
                failures.push(format!("recipe {k}, detail {detail}: grown differently"));
            }
            if full.triangle_count() > 3_000_000 {
                failures.push(format!("recipe {k}: {} triangles", full.triangle_count()));
            }
            for (index, (_, plant)) in lods.iter().enumerate() {
                if index != 0 && index != lods.len() - 1 {
                    continue;
                }
                for part in &plant.parts {
                    if !part.mesh.positions.iter().flatten().all(|v| v.is_finite()) {
                        failures.push(format!(
                            "recipe {k}: {} has a vertex at infinity",
                            part.name
                        ));
                    }
                    if !part
                        .mesh
                        .wind
                        .iter()
                        .flatten()
                        .all(|w| (0.0..=1.0).contains(w))
                    {
                        failures.push(format!("recipe {k}: wind weights out of range"));
                    }
                }
                for (strength, time) in [(0.0, 0.0), (2.5, 1.7), (2.5, 4.3)] {
                    let floating = floating_parts(plant, strength, time);
                    if !floating.is_empty() {
                        failures.push(format!(
                            "recipe {k}, detail {detail}, level {index}, wind {strength} at \
                             {time} s: {floating:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "random recipes:\n{}",
        failures.join("\n")
    );
}

/// Prints random recipe `RECIPE` (see `random_recipes_hold_together`) as a parameter
/// file, for `--params` in the viewer.
#[test]
#[ignore]
fn recipe_dump() {
    use verdant::{plant::RecipeParams, rng::Rng};
    let k: u64 = std::env::var("RECIPE").expect("RECIPE").parse().unwrap();
    let spec = PlantSpec {
        seed: k as u32,
        detail: 1.0,
        params: PlantParams::Recipe(RecipeParams::random(&mut Rng::new(k * 7919 + 13))),
    };
    println!("{}", serde_json::to_string_pretty(&spec).unwrap());
}

/// `describe` reads the notes and the names of the parameters from the source. A
/// declaration it cannot read shows as a value without one.
#[test]
fn every_parameter_is_described() {
    for kind in PlantKind::ALL {
        for preset in 0..kind.presets().len() {
            let spec = PlantSpec::preset(kind, preset, 1);
            let (fields, lost) = verdant::describe::fields(&spec);
            assert_eq!(lost, Vec::<String>::new(), "{} {preset}", kind.slug());
            // Every value of the file is there, at the path it has in the file.
            let file: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
            for field in fields.iter().filter(|f| f.value.is_some()) {
                let mut at = &file;
                for step in field.path.split(['.', '[']) {
                    at = match step.strip_suffix(']') {
                        Some(index) => &at[index.parse::<usize>().unwrap()],
                        None => &at[step],
                    };
                }
                let value = field.value.as_ref().unwrap();
                // An enum that holds a value is told by its name alone.
                let same = at == value || at.get(value.as_str().unwrap_or("")).is_some();
                assert!(same, "{}: {value} is not {at}", field.path);
            }
        }
    }
    let spec = PlantSpec::preset(PlantKind::Grass, 0, 1);
    let (fields, _) = verdant::describe::fields(&spec);
    let field = |path: &str| fields.iter().find(|f| f.path == path).expect(path);
    assert_eq!(field("params.Grass.height").doc, "Metres.");
    assert_eq!(field("params.Grass.height").ty, "f32");
    let heads = field("params.Grass.seed_head");
    let names: Vec<&str> = heads.options.iter().map(|o| o.name.as_str()).collect();
    for head in verdant::plant::SeedHead::ALL {
        assert!(names.contains(&format!("{head:?}").as_str()), "{head:?}");
    }
    assert_eq!(names.len(), verdant::plant::SeedHead::ALL.len());
}

/// Crown shade: off, no plant carries any; on, every vertex of every level gets the
/// share of the sky the full plant's crown leaves it, and the inside of the crown and
/// the trunk under it get less than the top.
#[test]
fn crown_shade_darkens_the_inside_of_the_crown_at_every_level() {
    for (_, level) in generate_lods(&PlantSpec::preset(PlantKind::Bush, 0, 1), 4) {
        assert!(level.parts.iter().all(|p| p.mesh.shade.is_empty()));
    }
    let mut spec = PlantSpec::preset(PlantKind::Bush, 0, 1);
    spec.params.look_mut().crown_shade = 1.0;
    let levels = generate_lods(&spec, 4);
    // Mean shade of the leaves in the top and the bottom fifth of the plant.
    let band = |plant: &Plant, lo: f32, hi: f32| {
        let (mut sum, mut n) = (0.0, 0);
        for part in plant.parts.iter().filter(|p| p.material.thin) {
            for (p, s) in part.mesh.positions.iter().zip(&part.mesh.shade) {
                let up = p[1] / plant.height;
                if (lo..hi).contains(&up) {
                    sum += s;
                    n += 1;
                }
            }
        }
        sum / n.max(1) as f32
    };
    let (full_top, full_low) = (band(&levels[0].1, 0.8, 1.01), band(&levels[0].1, 0.0, 0.4));
    assert!(full_top > full_low + 0.15, "top {full_top}, low {full_low}");
    for (lod, level) in &levels {
        for part in &level.parts {
            assert_eq!(
                part.mesh.shade.len(),
                part.mesh.positions.len(),
                "{}",
                part.name
            );
            assert!(part.mesh.shade.iter().all(|s| (0.0..=1.0).contains(s)));
        }
        // A lower level is shaded by the full plant's crown, so it is about as dark.
        // Its fewer, larger leaves reach further out of the crown, into more light:
        // the Berry bush's last level is 0.12 brighter at the top and 0.13 at the foot.
        let (top, low) = (band(level, 0.8, 1.01), band(level, 0.0, 0.4));
        assert!(
            (top - full_top).abs() < 0.15 && (low - full_low).abs() < 0.15,
            "{lod:?}: top {top} against {full_top}, low {low} against {full_low}"
        );
        assert!(top > low + 0.15, "{lod:?}: top {top}, low {low}");
    }
    let json = glb_json(&glb(&levels[0].1, &ExportOptions::default()).unwrap());
    let attributes = &json["meshes"][0]["primitives"][0]["attributes"];
    assert!(attributes["_SHADE"].is_u64(), "{attributes}");
    assert_eq!(
        json["nodes"][0]["extras"]["verdant"]["shade_attribute"],
        "_SHADE"
    );
}

/// Collision shapes go into the file only when asked for, as `KHR_implicit_shapes`
/// on collider nodes under one node in the scene.
#[test]
fn glb_holds_collision_shapes_when_asked() {
    use verdant::plant::CollisionOptions;
    let full = generate(&PlantSpec::preset(PlantKind::Tree, 0, 1));
    let plain = glb_json(&glb(&full, &ExportOptions::default()).unwrap());
    assert!(plain["extensions"].is_null());
    assert_eq!(plain["scenes"][0]["nodes"], serde_json::json!([0]));

    let asked = CollisionOptions {
        foliage: true,
        ..CollisionOptions::default()
    };
    let shapes = full.collision(&asked);
    assert!(shapes.capsules.len() > 5 && !shapes.spheres.is_empty());
    let options = ExportOptions {
        collision: Some(asked),
        ..ExportOptions::default()
    };
    let json = glb_json(&glb(&full, &options).unwrap());
    let all = json["extensions"]["KHR_implicit_shapes"]["shapes"]
        .as_array()
        .unwrap();
    assert_eq!(all.len(), shapes.capsules.len() + shapes.spheres.len());
    let root = json["nodes"][0]["extras"]["verdant"]["collision"]["node"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(json["scenes"][0]["nodes"], serde_json::json!([0, root]));
    let children = json["nodes"][root]["children"].as_array().unwrap();
    assert_eq!(children.len(), all.len());
    // The first capsule stands on the ground at the foot of the trunk, upright.
    let first = &json["nodes"][children[0].as_u64().unwrap() as usize];
    let shape = first["extensions"]["KHR_physics_rigid_bodies"]["collider"]["geometry"]["shape"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(all[shape]["type"], "capsule");
    let c = shapes.capsules[0];
    assert!(c.a.y.abs() < 0.2 && c.a.x.hypot(c.a.z) < 0.5, "{c:?}");
    let used: Vec<&str> = json["extensionsUsed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e.as_str())
        .collect();
    assert!(used.contains(&"KHR_implicit_shapes") && used.contains(&"KHR_physics_rigid_bodies"));
}

/// The wood of a plant of `kind`, if it has any.
fn wood_of(params: &mut PlantParams) -> Option<&mut Wood> {
    match params {
        PlantParams::Bush(p) | PlantParams::Tree(p) => Some(&mut p.wood),
        PlantParams::Conifer(p) => Some(&mut p.wood),
        PlantParams::Palm(p) => Some(&mut p.wood),
        PlantParams::Recipe(p) => Some(&mut p.wood),
        _ => None,
    }
}

#[test]
fn sunk_trunks_reach_into_the_ground_and_change_nothing_above_it() {
    const SINK: f32 = 0.6;
    let mut failures = Vec::new();
    for kind in [
        PlantKind::Tree,
        PlantKind::Bush,
        PlantKind::Conifer,
        PlantKind::Palm,
        PlantKind::Recipe,
    ] {
        for seed in seeds() {
            let plain_spec = PlantSpec::preset(kind, 0, seed);
            let mut spec = plain_spec.clone();
            *wood_of(&mut spec.params).expect("woody kinds have wood") = Wood {
                sink: SINK,
                ..*wood_of(&mut plain_spec.clone().params).unwrap()
            };
            let name = format!("{}, seed {seed}", kind.label());
            let plain = generate(&plain_spec);
            let sunk = generate(&spec);
            let lowest = part(&sunk, "bark")
                .positions
                .iter()
                .map(|p| p[1])
                .fold(f32::MAX, f32::min);
            if (lowest + SINK).abs() > 0.05 {
                failures.push(format!("{name}: the bark reaches down to {lowest} m"));
            }
            // What is above the ground is what it was; the mass counts none of the rest.
            if (sunk.height - plain.height).abs() > 1e-4 {
                failures.push(format!(
                    "{name}: {} m high, was {}",
                    sunk.height, plain.height
                ));
            }
            let (a, b) = (sunk.mass.total(), plain.mass.total());
            if (a - b).abs() > b * 1e-3 {
                failures.push(format!("{name}: weighs {a} kg, was {b}"));
            }
            for (other, base) in sunk.parts.iter().zip(&plain.parts) {
                if other.name != "bark" && other.mesh.positions != base.mesh.positions {
                    failures.push(format!("{name}: {} moved", other.name));
                }
            }
            if !floating_parts(&sunk, 2.5, 1.7).is_empty() {
                failures.push(format!("{name}: parts float"));
            }
            // The collision shapes follow the trunk down.
            let shapes = sunk.collision(&verdant::plant::CollisionOptions::default());
            let deepest = shapes
                .capsules
                .iter()
                .map(|c| c.a.y.min(c.b.y))
                .fold(f32::MAX, f32::min);
            if deepest > -SINK * 0.9 {
                failures.push(format!("{name}: the lowest capsule ends at {deepest} m"));
            }
        }
    }
    assert!(failures.is_empty(), "sink:\n{}", failures.join("\n"));
}

#[test]
fn broken_limbs_are_stubs_that_stay_on_the_tree() {
    let mut failures = Vec::new();
    for (kind, preset) in [
        (PlantKind::Tree, 0),
        (PlantKind::Tree, 1),
        (PlantKind::Tree, 2),
        (PlantKind::Bush, 0),
    ] {
        for seed in seeds() {
            let plain_spec = PlantSpec::preset(kind, preset, seed);
            let mut spec = plain_spec.clone();
            let (PlantParams::Tree(p) | PlantParams::Bush(p)) = &mut spec.params else {
                panic!("trees and bushes hold woody parameters");
            };
            p.broken = 0.4;
            let name = format!("{} {preset}, seed {seed}", kind.label());
            let plain = generate(&plain_spec);
            let lods = generate_lods(&spec, lod_count());
            let full = &lods[0].1;
            if !same(full, &generate(&spec)) {
                failures.push(format!("{name}: grown differently a second time"));
            }
            // Whatever grew on a broken limb went with it.
            let leaves = |plant: &Plant| part(plant, "leaves").triangle_count();
            if leaves(full) >= leaves(&plain) {
                failures.push(format!(
                    "{name}: {} leaf triangles, {} without breaks",
                    leaves(full),
                    leaves(&plain)
                ));
            }
            let counts: Vec<usize> = lods.iter().map(|(_, p)| p.triangle_count()).collect();
            if !counts.windows(2).all(|w| w[1] <= w[0]) {
                failures.push(format!("{name}: a level is heavier: {counts:?}"));
            }
            // Plain levels, and the levels drawn with cards and with voxels: a stub of
            // the order drawn as cards opens a cluster that holds only its own bark.
            let count = lod_count().clamp(2, 6);
            let drawn = lods
                .iter()
                .map(|(_, plant)| ("plain", plant.clone()))
                .chain(
                    Lod::levels_with(count, true)
                        .into_iter()
                        .map(|lod| ("cards", full.at_lod(&lod))),
                )
                .chain(
                    Lod::levels_for(count, false, true)
                        .into_iter()
                        .map(|lod| ("voxels", full.at_lod(&lod))),
                );
            for (index, (how, plant)) in drawn.enumerate() {
                for (strength, time) in [(0.0, 0.0), (2.5, 1.7)] {
                    let floating = floating_parts(&plant, strength, time);
                    if !floating.is_empty() {
                        failures.push(format!(
                            "{name}, {how} level {index}, wind {strength} at {time} s: \
                             {floating:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "broken limbs:\n{}",
        failures.join("\n")
    );
}

/// The ages the age tests grow every preset that ages at: `VERDANT_AGES=0,0.1,0.6`
/// widens them.
fn ages() -> Vec<f32> {
    match std::env::var("VERDANT_AGES") {
        Ok(list) => list
            .split(',')
            .map(|a| {
                a.trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("VERDANT_AGES: '{a}' is not a number"))
            })
            .collect(),
        Err(_) => vec![0.0, 0.2, 1.0],
    }
}

fn aged(kind: PlantKind, preset: usize, seed: u32, age: f32) -> PlantSpec {
    let mut spec = PlantSpec::preset(kind, preset, seed);
    spec.params.growth_mut().expect("this kind ages").age = age;
    spec
}

/// Every preset that changes with age, at the ages of [`ages`] and seed 1.
fn aged_plants() -> Vec<(String, Plant)> {
    let mut out = Vec::new();
    for kind in PlantKind::ALL {
        for (i, name) in kind.presets().iter().enumerate() {
            if PlantSpec::preset(kind, i, 1)
                .params
                .growth()
                .is_none_or(|g| g.ranges.is_empty())
            {
                continue;
            }
            for age in ages() {
                out.push((
                    format!("{} / {name} / age {age}", kind.label()),
                    generate(&aged(kind, i, 1, age)),
                ));
            }
        }
    }
    out
}

#[test]
fn every_age_holds_together() {
    let mut failures = Vec::new();
    let mut aging = 0;
    for (name, plant) in aged_plants() {
        aging += 1;
        assert!(
            plant
                .parts
                .iter()
                .all(|p| p.mesh.positions.iter().flatten().all(|v| v.is_finite())),
            "{name}"
        );
        assert!(plant.triangle_count() > 0, "{name}");
        for (strength, time) in [(0.0, 0.0), (2.5, 1.7)] {
            let floating = floating_parts(&plant, strength, time);
            if !floating.is_empty() {
                failures.push(format!("{name}, wind {strength}: {floating:?}"));
            }
        }
        // A level of detail of an aged plant is the same aged plant with less.
        let low = plant.at_lod(&Lod::levels(3)[2]);
        if low.triangle_count() > plant.triangle_count() {
            failures.push(format!("{name}: its last level is heavier"));
        }
    }
    // Trees, bushes, conifers and palms.
    assert!(aging >= 28 * ages().len(), "{aging}");
    assert!(failures.is_empty(), "aged plants:\n{}", failures.join("\n"));
}

/// The middle height of the leaves, needles or fronds, as a share of the plant's height.
fn foliage_middle(plant: &Plant) -> f32 {
    let mut heights: Vec<f32> = plant
        .parts
        .iter()
        .filter(|p| p.material.thin)
        .flat_map(|p| p.mesh.positions.iter().map(|v| v[1] / plant.height))
        .collect();
    heights.sort_by(f32::total_cmp);
    heights[heights.len() / 2]
}

#[test]
fn a_sapling_is_not_a_small_old_tree() {
    // Broad-leaved trees spread with age; spruces and palms grow up out of a wide
    // young form; a pine's crown climbs its trunk and spreads into a broad top, so it
    // ends no narrower than its sapling. A conifer's crown climbs its trunk.
    #[derive(PartialEq)]
    enum Width {
        Spreads,
        Narrows,
        Holds,
    }
    for (kind, preset, width) in [
        (PlantKind::Tree, 0, Width::Spreads),
        (PlantKind::Tree, 1, Width::Spreads),
        (PlantKind::Tree, 2, Width::Spreads),
        (PlantKind::Conifer, 0, Width::Narrows),
        (PlantKind::Conifer, 4, Width::Holds),
        (PlantKind::Palm, 0, Width::Narrows),
    ] {
        let plants: Vec<Plant> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .into_iter()
            .map(|age| generate(&aged(kind, preset, 7, age)))
            .collect();
        let name = kind.presets()[preset];
        // It grows: taller and heavier every step.
        for w in plants.windows(2) {
            assert!(w[1].height > w[0].height, "{name} grows taller");
            let mass = |p: &Plant| p.mass.wood + p.mass.leaves;
            assert!(mass(&w[1]) > mass(&w[0]), "{name} grows heavier");
        }
        let (sapling, old) = (&plants[0], &plants[4]);
        // Not the same shape at another scale.
        let wide = |plant: &Plant| plant.radius / plant.height;
        let (more, less, by) = match width {
            Width::Spreads => (wide(old), wide(sapling), 1.4),
            Width::Narrows => (wide(sapling), wide(old), 1.4),
            Width::Holds => (wide(old), wide(sapling), 1.0),
        };
        assert!(
            more > by * less,
            "{name}: {} against {}",
            wide(sapling),
            wide(old)
        );
        if kind == PlantKind::Conifer {
            assert!(
                foliage_middle(old) > foliage_middle(sapling) + 0.1,
                "{name}: needles around {} against {}",
                foliage_middle(sapling),
                foliage_middle(old)
            );
        }
        // A sapling is a whip, an old tree stout: the trunk thickens far more than the
        // tree grows taller. A pine stays the most slender, at about 1.7.
        let trunk = |plant: &Plant| match &plant.spec.params {
            PlantParams::Tree(p) | PlantParams::Bush(p) => p.trunk_radius,
            PlantParams::Conifer(p) => p.trunk_radius,
            PlantParams::Palm(p) => p.trunk_radius,
            _ => unreachable!(),
        };
        let slender = |plant: &Plant| plant.height / trunk(plant);
        if kind != PlantKind::Palm {
            assert!(
                slender(sapling) > 1.5 * slender(old),
                "{name}: {} against {}",
                slender(sapling),
                slender(old)
            );
        }
        // A young plant bears nothing.
        assert_eq!(sapling.mass.fruits, 0.0, "{name}");
        assert_eq!(sapling.mass.flowers, 0.0, "{name}");
    }
    // The apple bears once it is grown.
    assert!(generate(&aged(PlantKind::Tree, 2, 7, 0.75)).mass.fruits > 0.0);
}

#[test]
fn a_file_from_before_ages_loads_and_grows_as_it_did() {
    for kind in [PlantKind::Tree, PlantKind::Conifer, PlantKind::Palm] {
        let spec = PlantSpec::preset(kind, 0, 7);
        let mut file: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
        let own = file["params"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        own.as_object_mut().unwrap().remove("growth");
        own.as_object_mut().unwrap().remove("shoots");
        let old = PlantSpec::from_json(&file.to_string()).unwrap();
        assert!(old.params.growth().unwrap().ranges.is_empty());
        assert_eq!(
            generate(&old).parts[0].mesh.positions,
            generate(&spec).parts[0].mesh.positions,
            "{}",
            kind.label()
        );
    }
    // A range that names no parameter is refused with its name.
    let mut spec = PlantSpec::preset(PlantKind::Tree, 0, 7);
    spec.params.growth_mut().unwrap().ranges[0].path = "hieght".into();
    let error = PlantSpec::from_json(&spec.to_json())
        .unwrap_err()
        .to_string();
    assert!(error.contains("hieght"), "{error}");
}

/// Bristles on a stout trunk lean down into its flared foot; one that ends inside the
/// wood used to stick out of nothing.
#[test]
fn bristles_hold_on_a_thick_trunk() {
    let mut failures = Vec::new();
    for thicker in [1.8, 2.0] {
        for seed in 1..=30 {
            let mut spec = PlantSpec::preset(PlantKind::Tree, 9, seed);
            let PlantParams::Tree(p) = &mut spec.params else {
                panic!("preset 9 is a tree")
            };
            p.trunk_radius *= thicker;
            let plant = generate(&spec);
            for (strength, time) in [(0.0, 0.0), (2.5, 1.7)] {
                let floating = floating_parts(&plant, strength, time);
                if !floating.is_empty() {
                    failures.push(format!(
                        "trunk x{thicker}, seed {seed}, wind {strength}: {floating:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A very old tree has dead limbs and withered leaves, more of both towards the top of
/// its crown, where its failing roots reach least; a mature one has neither.
#[test]
fn a_very_old_tree_dies_back_from_the_top() {
    let has = |plant: &Plant, name: &str| plant.parts.iter().any(|p| p.name == name);
    for seed in [1, 7, 23] {
        let mature = generate(&aged(PlantKind::Tree, 0, seed, 0.7));
        assert!(
            !has(&mature, "dead wood")
                && !has(&mature, "dead leaves")
                && !has(&mature, "yellowing leaves")
        );
        let old = generate(&aged(PlantKind::Tree, 0, seed, 1.0));
        assert!(has(&old, "dead wood"), "seed {seed}: no dead limb");
        let (green, yellow, brown) = (
            part(&old, "leaves"),
            part(&old, "yellowing leaves"),
            part(&old, "dead leaves"),
        );
        let withered = yellow.area() + brown.area();
        let share = withered / (withered + green.area());
        assert!(
            (0.1..0.4).contains(&share),
            "seed {seed}: {share:.2} withered"
        );
        assert!(
            mean_height(brown) > mean_height(green),
            "seed {seed}: withered leaves sit lower than green ones"
        );
        // A leaf yellows before it browns.
        let (g, y) = (
            leaf_color(&old, "leaves"),
            leaf_color(&old, "yellowing leaves"),
        );
        assert!(
            y[0] > g[0] + 0.2 && y[1] > y[2] + 0.2,
            "seed {seed}: yellowing leaves are {y:?}"
        );
        // What dies keeps its wood and loses everything green on it.
        assert!(part(&old, "dead wood").volume > 0.0);
    }
    // Old files and the presets have neither.
    for (kind, i) in [(PlantKind::Tree, 0), (PlantKind::Bush, 0)] {
        let (PlantParams::Tree(p) | PlantParams::Bush(p)) = PlantSpec::preset(kind, i, 1).params
        else {
            panic!("woody")
        };
        assert_eq!((p.dead, p.withered), (0.0, 0.0));
    }
}

/// A very old conifer has grey dead branches with no needles, low in the crown where
/// those above shade them, and rusty withered sprigs, more of them high up. A very old
/// palm has more yellowing fronds than a mature one.
#[test]
fn an_old_conifer_dies_back_and_an_old_palm_yellows() {
    let has = |plant: &Plant, name: &str| plant.parts.iter().any(|p| p.name == name);
    for (preset, name) in [(0, "Spruce"), (4, "Scots pine")] {
        for seed in [1, 7, 23] {
            let mature = generate(&aged(PlantKind::Conifer, preset, seed, 0.7));
            assert!(!has(&mature, "dead wood") && !has(&mature, "dead needles"));
            let old = generate(&aged(PlantKind::Conifer, preset, seed, 1.0));
            assert!(has(&old, "dead wood"), "{name} seed {seed}: no dead branch");
            // The Scots pine's full level gives a withered shoot's single needles the
            // yellowing and dead shades; its tufts are on the next level.
            let old = if preset == 4 {
                generate_lods(&aged(PlantKind::Conifer, preset, seed, 1.0), 2)
                    .swap_remove(1)
                    .1
            } else {
                old
            };
            let (green, rust) = (part(&old, "needles"), part(&old, "dead needles"));
            let share = rust.area() / (rust.area() + green.area());
            assert!(
                (0.03..0.4).contains(&share),
                "{name} seed {seed}: {share:.2} withered"
            );
            assert!(
                mean_height(rust) > mean_height(green),
                "{name} seed {seed}: withered needles sit lower than green ones"
            );
            assert!(
                mean_height(part(&old, "dead wood")) < mean_height(green),
                "{name} seed {seed}: dead branches sit higher than the needles"
            );
            let c = leaf_color(&old, "dead needles");
            assert!(
                c[0] > c[1] && c[1] > c[2],
                "{name}: withered needles are {c:?}"
            );
        }
    }
    let yellowing = |age: f32| {
        let plant = generate(&aged(PlantKind::Palm, 1, 1, age));
        let (green, old) = (part(&plant, "fronds"), part(&plant, "old fronds"));
        old.area() / (old.area() + green.area())
    };
    let (mature, old) = (yellowing(0.7), yellowing(1.0));
    assert!(
        old > mature * 1.8,
        "date palm: {mature:.2} yellowing at 0.7, {old:.2} at 1"
    );
    // The presets have none of it.
    let PlantParams::Conifer(p) = PlantSpec::preset(PlantKind::Conifer, 0, 1).params else {
        panic!("a conifer")
    };
    assert_eq!((p.dead, p.withered), (0.0, 0.0));
    let PlantParams::Palm(p) = PlantSpec::preset(PlantKind::Palm, 1, 1).params else {
        panic!("a palm")
    };
    assert_eq!(p.withered, 0.0);
}

/// A tree never stops growing: past maturity it is taller at every step, more
/// branched, and thicker in the trunk.
#[test]
fn an_old_tree_grows_on() {
    for seed in [1, 7, 23] {
        let mut last: Option<(f32, usize, f32)> = None;
        for age in [0.7, 0.8, 0.9, 1.0] {
            let spec = aged(PlantKind::Tree, 0, seed, age);
            let PlantParams::Tree(p) = spec.params.aged(seed).into_owned() else {
                panic!("a tree")
            };
            let plant = generate(&spec);
            let now = (plant.height, plant.triangle_count(), p.trunk_radius);
            if let Some(before) = last {
                assert!(
                    now.0 > before.0 && now.2 > before.2,
                    "seed {seed} at {age}: {now:?} after {before:?}"
                );
            }
            last = Some(now);
        }
        let (young, old) = (
            generate(&aged(PlantKind::Tree, 0, seed, 0.7)),
            generate(&aged(PlantKind::Tree, 0, seed, 1.0)),
        );
        assert!(old.height > young.height * 1.25, "seed {seed}");
        assert!(
            old.triangle_count() > young.triangle_count() * 2,
            "seed {seed}"
        );
    }
}

/// The plants the remains tests cut down: an oak, a weeping willow, a tree with organs,
/// a bush, a spruce, a Scots pine, a palm and a recipe plant.
fn remains_cases() -> Vec<(PlantKind, usize)> {
    let named = |kind: PlantKind, word: &str| {
        let i = kind
            .presets()
            .iter()
            .position(|name| name.to_lowercase().contains(word))
            .unwrap_or_else(|| panic!("no {word} among the {} presets", kind.label()));
        (kind, i)
    };
    vec![
        named(PlantKind::Tree, "oak"),
        named(PlantKind::Tree, "willow"),
        named(PlantKind::Tree, "lantern"),
        named(PlantKind::Bush, "berry"),
        named(PlantKind::Conifer, "spruce"),
        named(PlantKind::Conifer, "scots"),
        named(PlantKind::Palm, "coconut"),
        (PlantKind::Recipe, 0),
    ]
}

fn cut_down(kind: PlantKind, preset: usize, seed: u32, remains: Remains) -> PlantSpec {
    weathered(kind, preset, seed, remains, Face::Sawn, 0.0)
}

/// The remains of a preset, parted as `face` says, `years` ago.
fn weathered(
    kind: PlantKind,
    preset: usize,
    seed: u32,
    remains: Remains,
    face: Face,
    years: f32,
) -> PlantSpec {
    let mut spec = PlantSpec::preset(kind, preset, seed);
    let wood = match &mut spec.params {
        PlantParams::Tree(p) | PlantParams::Bush(p) => &mut p.wood,
        PlantParams::Conifer(p) => &mut p.wood,
        PlantParams::Palm(p) => &mut p.wood,
        PlantParams::Recipe(p) => &mut p.wood,
        _ => panic!("{} has no wood", kind.label()),
    };
    wood.remains = remains;
    wood.face = face;
    wood.years = years;
    spec
}

fn bounds(plant: &Plant) -> (V3, V3) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for part in &plant.parts {
        for p in &part.mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}

/// A stump, a felled tree and a fallen trunk hold together and stand or lie still on
/// the ground at every level, and every level lies where the full plant does.
#[test]
fn remains_hold_together_at_every_level() {
    let mut failures = Vec::new();
    let count = lod_count().clamp(2, 6);
    for (kind, preset) in remains_cases() {
        for seed in seeds() {
            let standing = generate(&PlantSpec::preset(kind, preset, seed));
            let (slo, _) = bounds(&standing);
            for (remains, face, years) in [Remains::Stump, Remains::Felled, Remains::Fallen]
                .into_iter()
                .flat_map(|r| {
                    [
                        (r, Face::Sawn, 0.0),
                        (r, Face::Broken, 0.5),
                        (r, Face::Broken, 3.0),
                        (r, Face::Sawn, 12.0),
                    ]
                })
            {
                let spec = weathered(kind, preset, seed, remains, face, years);
                let name = format!(
                    "{} / {} / seed {seed} / {} / {} / {years} years",
                    kind.label(),
                    kind.presets()[preset],
                    remains.label(),
                    face.label()
                );
                let lods = generate_lods(&spec, count);
                let full = &lods[0].1;
                let (lo, hi) = bounds(full);
                let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
                if full.triangle_count() == 0 {
                    failures.push(format!("{name}: nothing is left"));
                    continue;
                }
                if full.wind.bend != 0.0 || full.wind.sway != 0.0 || full.wind.flutter != 0.0 {
                    failures.push(format!("{name}: moves in the wind: {:?}", full.wind));
                }
                // What lies is lower than what stood, unless it was wider than tall (a
                // limb that reached out sideways can stand up once it lies) or the
                // stump beside it is most of its height.
                if remains != Remains::Stump
                    && full.height > standing.height * 0.75
                    && full.height > standing.radius * 1.2
                    && full.height > 0.4 * 1.5
                {
                    failures.push(format!(
                        "{name}: {} m high, standing it was {} m",
                        full.height, standing.height
                    ));
                }
                // Nothing goes deeper into the ground than the roots of the plant that
                // stood, or the trunk's sunk foot, and what has lain for years sinks
                // into it.
                let roots = slo[1].min(0.0);
                let sunk = if years > 1.0 {
                    standing.height * 0.05
                } else {
                    0.0
                };
                if lo[1] < roots - 0.031 - sunk {
                    failures.push(format!("{name}: reaches {} m into the ground", -lo[1]));
                }
                let mut counts = Vec::new();
                for (index, (_, plant)) in lods.iter().enumerate() {
                    counts.push(plant.triangle_count());
                    for part in &plant.parts {
                        if part.mesh.wind.iter().any(|w| w[1] != 0.0 || w[2] != 0.0) {
                            failures.push(format!("{name}, level {index}: {} sways", part.name));
                        }
                    }
                    let floating = floating_parts(plant, 0.0, 0.0);
                    if !floating.is_empty() {
                        failures.push(format!("{name}, level {index}: {floating:?} float"));
                    }
                    // Every level lies where the full plant lies.
                    let (l, h) = bounds(plant);
                    // Leaves of lower levels grow to stand in for those left out, as on a
                    // standing plant, and reach out by up to a leaf; a level that lay
                    // elsewhere would be metres off.
                    let leaf = plant
                        .parts
                        .iter()
                        .filter(|p| p.material.thin)
                        .flat_map(|p| {
                            p.mesh.indices.chunks(3).map(|t| {
                                (0..3)
                                    .map(|k| {
                                        let c = t.iter().map(|&i| p.mesh.positions[i as usize][k]);
                                        c.clone().fold(f32::MIN, f32::max)
                                            - c.fold(f32::MAX, f32::min)
                                    })
                                    .fold(0.0, f32::max)
                            })
                        })
                        .fold(0.0, f32::max);
                    let margin = leaf + size * 0.05;
                    if (0..3).any(|k| l[k] < lo[k] - margin || h[k] > hi[k] + margin) {
                        failures.push(format!(
                            "{name}, level {index}: {l:?}–{h:?} outside the full plant's {lo:?}–{hi:?}"
                        ));
                    }
                }
                if counts.windows(2).any(|w| w[1] > w[0]) {
                    failures.push(format!(
                        "{name}: a level is heavier than the one before: {counts:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "remains:\n{}", failures.join("\n"));
}

/// The stump of a felled tree is the stump on its own, cut flat; the cut is through the
/// trunk of the tree that stood; a fallen trunk is bare wood.
#[test]
fn remains_are_cut_from_the_plant_that_stood() {
    use std::collections::HashSet;
    let key = |p: &[f32; 3]| p.map(|v| (v * 1e4).round() as i64);
    for (kind, preset) in remains_cases() {
        let name = format!("{} / {}", kind.label(), kind.presets()[preset]);
        let standing = generate(&PlantSpec::preset(kind, preset, 1));
        let stump = generate(&cut_down(kind, preset, 1, Remains::Stump));
        let felled = generate(&cut_down(kind, preset, 1, Remains::Felled));
        let fallen = generate(&cut_down(kind, preset, 1, Remains::Fallen));

        let on_felled: HashSet<[i64; 3]> = felled
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter().map(key))
            .collect();
        let missing = stump
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .filter(|p| !on_felled.contains(&key(p)))
            .count();
        assert_eq!(
            missing, 0,
            "{name}: the felled tree's stump is not the stump"
        );
        // Still so once the thin wood of what lies has gone.
        let old_stump = generate(&weathered(kind, preset, 1, Remains::Stump, Face::Sawn, 3.0));
        let old_felled = generate(&weathered(
            kind,
            preset,
            1,
            Remains::Felled,
            Face::Sawn,
            3.0,
        ));
        let on_old_felled: HashSet<[i64; 3]> = old_felled
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter().map(key))
            .collect();
        let missing = old_stump
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .filter(|p| !on_old_felled.contains(&key(p)))
            .count();
        assert_eq!(
            missing, 0,
            "{name}: three years on, the felled tree's stump is not the stump"
        );

        // Flat on top, at the height of the cut.
        let cut = Wood::default().cut;
        let (_, hi) = bounds(&stump);
        assert!(
            (hi[1] - cut).abs() < 1e-3,
            "{name}: the stump ends at {} m",
            hi[1]
        );
        let face = stump
            .parts
            .iter()
            .find(|p| p.name == "cut")
            .expect("a cut face");
        assert!(
            face.mesh.normals.iter().all(|n| n[1] > 0.999),
            "{name}: the cut is not flat"
        );

        // Every stump vertex was on the standing plant, or on its cut.
        let on_standing: HashSet<[i64; 3]> = standing
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter().map(key))
            .collect();
        let new = stump
            .parts
            .iter()
            .filter(|p| p.name != "cut")
            .flat_map(|p| p.mesh.positions.iter())
            .filter(|p| !on_standing.contains(&key(p)) && (p[1] - cut).abs() > 1e-4)
            .count();
        assert_eq!(
            new, 0,
            "{name}: the stump has wood the standing plant had not"
        );

        // A stump weighs less than the plant (much less, but for a mushroom's stalk); a
        // felled one about all of it.
        assert!(stump.mass.total() < standing.mass.total(), "{name}");
        let felled_share = felled.mass.total() / standing.mass.total();
        assert!(
            (0.8..=1.01).contains(&felled_share),
            "{name}: felled weighs {felled_share}"
        );

        assert!(
            fallen
                .parts
                .iter()
                .all(|p| matches!(p.name, "bark" | "stems" | "twigs" | "cut")),
            "{name}: a fallen trunk keeps {:?}",
            fallen.parts.iter().map(|p| p.name).collect::<Vec<_>>()
        );
        assert!(
            fallen.mass.leaves == 0.0 && fallen.mass.fruits == 0.0,
            "{name}"
        );
    }
}

/// Standing is what a plant always was, whatever its cut; the remains survive a
/// parameter file, and a file from before them grows a standing plant.
#[test]
fn standing_plants_ignore_the_cut() {
    let (kind, preset) = remains_cases()[0];
    let plain = generate(&PlantSpec::preset(kind, preset, 7));
    let mut spec = cut_down(kind, preset, 7, Remains::Standing);
    if let PlantParams::Tree(p) = &mut spec.params {
        p.wood.cut = 2.0;
        p.wood.thinnest = 0.9;
        p.wood.face = Face::Broken;
        p.wood.years = 6.0;
    }
    assert!(same(&plain, &generate(&spec)));

    let felled = cut_down(kind, preset, 7, Remains::Felled);
    let text = felled.to_json();
    assert!(text.contains("\"remains\": \"felled\""), "{text}");
    assert_eq!(PlantSpec::from_json(&text).unwrap(), felled);
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    let wood = old["params"]["Tree"]["wood"].as_object_mut().unwrap();
    for name in ["remains", "cut", "thinnest", "face", "years"] {
        wood.remove(name);
    }
    let loaded = PlantSpec::from_json(&old.to_string()).unwrap();
    assert_eq!(loaded.params.remains(), Remains::Standing);
}

/// A broken stump is splintered, higher than the cut; the years grey the wood, take
/// the leaves within the first, then the thin wood, and sink what lies.
#[test]
fn remains_weather_with_the_years() {
    use verdant::texture::TextureSpec;
    for (kind, preset) in [remains_cases()[0], remains_cases()[4]] {
        let name = format!("{} / {}", kind.label(), kind.presets()[preset]);
        let make =
            |remains, face, years| generate(&weathered(kind, preset, 3, remains, face, years));
        let cut = 0.4;
        let top = |plant: &Plant| bounds(plant).1[1];
        let sawn = make(Remains::Stump, Face::Sawn, 0.0);
        let broken = make(Remains::Stump, Face::Broken, 0.0);
        assert!((top(&sawn) - cut).abs() < 1e-3, "{name}: {}", top(&sawn));
        assert!(
            top(&broken) > cut + 0.02,
            "{name}: broken stump {} m",
            top(&broken)
        );

        let textures = |plant: &Plant| -> Vec<&'static str> {
            plant
                .parts
                .iter()
                .map(|p| p.material.texture.name())
                .collect()
        };
        assert!(!textures(&sawn).contains(&"deadwood"), "{name}");
        let old = make(Remains::Stump, Face::Sawn, 6.0);
        assert!(
            textures(&old).contains(&"deadwood"),
            "{name}: {:?}",
            textures(&old)
        );
        // The heart of an old stump has rotted into a hollow.
        let face = old.parts.iter().find(|p| p.name == "cut").unwrap();
        let low = face
            .mesh
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        assert!(low < cut - 0.01, "{name}: old stump's face {low} m");
        for part in &old.parts {
            if let TextureSpec::EndGrain { years, .. } = part.material.texture {
                assert_eq!(years, 6.0);
            }
        }

        let fresh = make(Remains::Felled, Face::Sawn, 0.0);
        let withering = make(Remains::Felled, Face::Sawn, 0.5);
        let bare = make(Remains::Felled, Face::Sawn, 1.5);
        assert!(fresh.mass.leaves > 0.0, "{name}");
        assert!(withering.mass.leaves > 0.0, "{name}");
        assert_eq!(bare.mass.leaves, 0.0, "{name}");
        let leaf = |plant: &Plant| {
            plant.parts.iter().find_map(|p| match p.material.texture {
                TextureSpec::Leaf { color, .. } => Some(color),
                _ => None,
            })
        };
        assert_ne!(
            leaf(&fresh),
            leaf(&withering),
            "{name}: the leaves don't wither"
        );

        let fallen = make(Remains::Fallen, Face::Sawn, 0.0);
        let rotten = make(Remains::Fallen, Face::Sawn, 10.0);
        assert!(
            rotten.mass.wood < fallen.mass.wood,
            "{name}: {} kg of wood after ten years, {} kg fresh",
            rotten.mass.wood,
            fallen.mass.wood
        );
        assert!(
            bounds(&rotten).0[1] < bounds(&fallen).0[1],
            "{name}: it doesn't sink"
        );
    }
}

/// Every preset of every kind in `season`, at every level of `levels` (summer first).
fn in_season(
    kind: PlantKind,
    preset: usize,
    seed: u32,
    season: verdant::plant::Season,
    levels: &[Lod],
) -> Vec<Plant> {
    let mut spec = PlantSpec::preset(kind, preset, seed);
    spec.params.seasons_mut().season = season;
    let full = generate(&spec);
    levels.iter().map(|lod| full.at_lod(lod)).collect()
}

#[test]
fn seasons_change_colours_and_take_parts_off_never_the_shape() {
    use verdant::plant::{LeafHabit, Season};
    let mut failures = Vec::new();
    for kind in PlantKind::ALL {
        // Voxels for the kinds that have them, on their last level; cards before it.
        let levels = Lod::levels_for(4, true, kind.has_cards());
        for (i, name) in kind.presets().iter().enumerate() {
            let summer = in_season(kind, i, 7, Season::Summer, &levels);
            let habit = PlantSpec::preset(kind, i, 7)
                .params
                .seasons()
                .habit
                .of(kind);
            for season in [Season::Autumn, Season::Winter] {
                let other = in_season(kind, i, 7, season, &levels);
                for (level, (s, o)) in summer.iter().zip(&other).enumerate() {
                    let what = format!("{} / {name} / {season:?} / level {level}", kind.label());
                    // Every part that stays is the summer one's, in the same order.
                    let mut next = 0;
                    for part in &o.parts {
                        match (next..s.parts.len()).find(|&j| {
                            s.parts[j].name == part.name
                                && s.parts[j].mesh.same_vertices(&part.mesh)
                        }) {
                            Some(j) => next = j + 1,
                            None => failures.push(format!("{what}: '{}' moved", part.name)),
                        }
                    }
                    let names = |p: &Plant| p.parts.iter().map(|p| p.name).collect::<Vec<_>>();
                    // Autumn takes only the blossoms off; an evergreen nothing.
                    let kept = |p: &Plant| {
                        p.parts
                            .iter()
                            .map(|p| p.name)
                            .filter(|n| {
                                habit == LeafHabit::Evergreen
                                    || !matches!(
                                        *n,
                                        "flowers" | "umbels" | "petals" | "centres" | "tassels"
                                    )
                            })
                            .collect::<Vec<_>>()
                    };
                    let autumn_or_evergreen =
                        season == Season::Autumn || habit == LeafHabit::Evergreen;
                    if autumn_or_evergreen && kept(o) != kept(s) {
                        failures.push(format!(
                            "{what}: parts {:?} became {:?}",
                            names(s),
                            names(o)
                        ));
                    }
                    if habit == LeafHabit::Evergreen
                        && s.parts
                            .iter()
                            .zip(&o.parts)
                            .any(|(a, b)| a.material.texture != b.material.texture)
                    {
                        failures.push(format!("{what}: an evergreen changed colour"));
                    }
                    let blossoms = ["flowers", "umbels", "petals", "centres", "tassels"];
                    if habit != LeafHabit::Evergreen
                        && let Some(left) = names(o).into_iter().find(|n| blossoms.contains(n))
                    {
                        failures.push(format!("{what}: blossoms over, but '{left}' is left"));
                    }
                    // Voxels stand for the small branches too: they stay in every season.
                    if names(s).contains(&"voxels") && !names(o).contains(&"voxels") {
                        failures.push(format!("{what}: the voxels went"));
                    }
                    if season == Season::Winter && habit == LeafHabit::Deciduous {
                        let fallen = [
                            "leaves",
                            "yellowing leaves",
                            "dead leaves",
                            "needles",
                            "dead needles",
                        ];
                        let left: Vec<_> = names(o)
                            .into_iter()
                            .filter(|n| fallen.contains(n))
                            .collect();
                        if !left.is_empty() {
                            failures.push(format!("{what}: bare, but still has {left:?}"));
                        }
                        let stays = PlantSpec::preset(kind, i, 7).params.seasons().fruit_stays;
                        let had = names(s).contains(&"fruits");
                        if had && names(o).contains(&"fruits") != stays {
                            failures.push(format!(
                                "{what}: fruit should {}",
                                if stays { "stay" } else { "fall" }
                            ));
                        }
                    }
                    // Herbs stand on dry in winter: what stays of their leaves is
                    // another colour.
                    if season == Season::Winter && habit == LeafHabit::Withering {
                        for part in &o.parts {
                            let dries =
                                matches!(part.name, "leaves" | "blades" | "fronds" | "stems");
                            let summer = s.parts.iter().find(|p| p.name == part.name);
                            if dries
                                && summer
                                    .is_some_and(|p| p.material.texture == part.material.texture)
                            {
                                failures.push(format!("{what}: '{}' did not dry", part.name));
                            }
                        }
                    }
                }
                // Autumn turns the leaves of every plant that is not evergreen.
                if season == Season::Autumn
                    && habit != LeafHabit::Evergreen
                    && let Some(green) = summer[0]
                        .parts
                        .iter()
                        .find(|p| matches!(p.name, "leaves" | "needles" | "blades" | "fronds"))
                    && other[0]
                        .parts
                        .iter()
                        .find(|p| p.name == green.name)
                        .is_none_or(|turned| turned.material.texture == green.material.texture)
                {
                    failures.push(format!(
                        "{} / {name}: autumn left the leaves green",
                        kind.label()
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn bare_plants_hold_together() {
    use verdant::plant::Season;
    // Cards on the levels before the last, voxels on the last.
    let levels = Lod::levels_for(4, true, true);
    let mut failures = Vec::new();
    for kind in [PlantKind::Tree, PlantKind::Bush, PlantKind::Conifer] {
        for i in 0..kind.presets().len() {
            for (level, plant) in in_season(kind, i, 7, Season::Winter, &levels)
                .iter()
                .enumerate()
            {
                for (strength, time) in [(0.0, 0.0), (2.5, 1.7)] {
                    let floating = floating_parts(plant, strength, time);
                    if !floating.is_empty() {
                        failures.push(format!(
                            "{} / {} / level {level}, wind {strength}: {floating:?}",
                            kind.label(),
                            kind.presets()[i]
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn seasons_share_one_buffer() {
    let dir = scratch("seasons");
    let spec = PlantSpec::preset(PlantKind::Tree, 0, 1);
    let options = ExportOptions {
        lods: 3,
        cards: true,
        texture_size: 64,
        ..ExportOptions::default()
    };
    let written = verdant::export::write_seasons(&spec, &dir, "oak", &options).unwrap();
    let bin = std::fs::read(dir.join("oak.bin")).unwrap();
    let mut accessors = None;
    for season in ["summer", "autumn", "winter"] {
        let path = dir.join(format!("oak_{season}.gltf"));
        assert!(written.contains(&path));
        let root: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(root["buffers"][0]["uri"], "oak.bin");
        assert_eq!(root["buffers"][0]["byteLength"], bin.len());
        // One set of accessors into one buffer for every season.
        match &accessors {
            None => accessors = Some(root["accessors"].clone()),
            Some(a) => assert_eq!(*a, root["accessors"], "{season}"),
        }
        for image in root["images"].as_array().unwrap() {
            assert!(dir.join(image["uri"].as_str().unwrap()).exists());
        }
        let leaves = root["meshes"][0]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                root["materials"][p["material"].as_u64().unwrap() as usize]["name"] == "leaves"
            })
            .count();
        assert_eq!(leaves, if season == "winter" { 0 } else { 1 }, "{season}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The hedge presets: index and name.
fn hedges() -> Vec<(usize, &'static str)> {
    PlantKind::Bush
        .presets()
        .iter()
        .enumerate()
        .filter(
            |(i, _)| match PlantSpec::preset(PlantKind::Bush, *i, 1).params {
                PlantParams::Bush(p) => p.clip.on(),
                _ => false,
            },
        )
        .map(|(i, name)| (i, *name))
        .collect()
}

#[test]
fn a_hedge_is_clipped_to_one_body() {
    let found = hedges();
    assert!(found.len() >= 2, "{found:?}");
    for (i, name) in found {
        for seed in seeds() {
            let spec = PlantSpec::preset(PlantKind::Bush, i, seed);
            let PlantParams::Bush(p) = &spec.params else {
                unreachable!()
            };
            let (length, height, clip) = (p.clip.length, p.height, p.clip);
            // Half the width across the row at height `y`, as the body narrows.
            let across =
                |y: f32| clip.width * 0.5 * (1.0 - clip.batter * (y / height).clamp(0.0, 1.0));
            let plant = generate(&spec);
            // The wood stays inside the body; the leaves on the cut shoots reach out
            // over it by no more than a leaf.
            for part in &plant.parts {
                let reach = if part.name.contains("leaves") {
                    p.leaf_size * 1.2
                } else {
                    0.02
                };
                for v in &part.mesh.positions {
                    assert!(
                        v[0].abs() <= length * 0.5 + reach
                            && v[2].abs() <= across(v[1]) + reach
                            && v[1] <= height + reach,
                        "{name} seed {seed}: {} at {v:?} is outside the hedge",
                        part.name
                    );
                    // Leaves stand upright on the sides and lie flat at the foot.
                    assert!(
                        v[1] > -0.05,
                        "{name} seed {seed}: {} at {v:?} is under the ground",
                        part.name
                    );
                }
            }
            // A lower level grows its leaves to cover for the rest, never far out of
            // the body.
            for (_, level) in generate_lods(&spec, 4).iter().skip(1) {
                for part in level.parts.iter().filter(|p| p.name.contains("leaves")) {
                    let reach = p.leaf_size * 2.0;
                    for v in &part.mesh.positions {
                        assert!(
                            v[0].abs() <= length * 0.5 + reach
                                && v[2].abs() <= across(v[1]) + reach
                                && v[1] <= height + reach,
                            "{name} seed {seed}: a lower level's leaf at {v:?} is outside"
                        );
                    }
                }
            }
            // It is one body, not a row of bushes: leaves cover both sides and the top
            // in cells of 20 cm, near the surface.
            let leaves = part(&plant, "leaves");
            let cell = 0.2;
            let (nx, ny, nz) = (
                ((length - 0.5) / cell) as usize,
                ((height * 0.75) / cell) as usize,
                ((across(height) * 2.0 - 0.2) / cell).max(1.0) as usize,
            );
            let mut sides = [vec![false; nx * ny], vec![false; nx * ny]];
            let mut top = vec![false; nx * nz];
            for v in &leaves.positions {
                let x = ((v[0] + length * 0.5 - 0.25) / cell).floor();
                if x < 0.0 || x >= nx as f32 {
                    continue;
                }
                let y = ((v[1] - height * 0.2) / cell).floor();
                if y >= 0.0 && y < ny as f32 && v[2].abs() > across(v[1]) - 0.25 {
                    let side = usize::from(v[2] > 0.0);
                    sides[side][y as usize * nx + x as usize] = true;
                }
                // The band along the top is centred on the row.
                let z = ((v[2] + nz as f32 * cell * 0.5) / cell).floor();
                if z >= 0.0 && z < nz as f32 && v[1] > height - 0.25 {
                    top[z as usize * nx + x as usize] = true;
                }
            }
            let share = |cells: &[bool]| {
                cells.iter().filter(|&&c| c).count() as f32 / cells.len().max(1) as f32
            };
            for (what, cells) in [
                ("one side", &sides[0]),
                ("the other side", &sides[1]),
                ("the top", &top),
            ] {
                assert!(
                    share(cells) > 0.9,
                    "{name} seed {seed}: {what} is covered in {:.0}% of its cells",
                    share(cells) * 100.0
                );
            }
        }
    }
}

#[test]
fn a_young_hedge_is_lower_and_narrower() {
    for (i, name) in hedges() {
        let young = generate(&aged(PlantKind::Bush, i, 7, 0.1));
        let grown = generate(&PlantSpec::preset(PlantKind::Bush, i, 7));
        let width = |plant: &Plant| {
            plant
                .parts
                .iter()
                .flat_map(|p| &p.mesh.positions)
                .map(|v| v[2].abs())
                .fold(0.0f32, f32::max)
        };
        assert!(young.height < grown.height * 0.75, "{name}");
        assert!(width(&young) < width(&grown), "{name}");
        // The row is planted all at once: as long young as grown.
        let long = |plant: &Plant| {
            plant
                .parts
                .iter()
                .filter(|p| p.name == "bark")
                .flat_map(|p| &p.mesh.positions)
                .map(|v| v[0].abs())
                .fold(0.0f32, f32::max)
        };
        assert!(long(&young) > long(&grown) * 0.8, "{name}");
    }
}

#[test]
fn files_from_before_hedges_grow_what_they_did() {
    let spec = PlantSpec::preset(PlantKind::Bush, 1, 7);
    let mut json: serde_json::Value = serde_json::from_str(&spec.to_json()).unwrap();
    let params = json["params"]["Bush"].as_object_mut().unwrap();
    assert!(params.remove("clip").is_some());
    let old = PlantSpec::from_json(&json.to_string()).unwrap();
    assert_eq!(old, spec);
    assert!(same(&generate(&old), &generate(&spec)));
    // Part of the clip is enough: the rest is as by default.
    json["params"]["Bush"]["clip"] = serde_json::json!({ "shape": "hedge", "width": 1.5 });
    let PlantParams::Bush(p) = PlantSpec::from_json(&json.to_string()).unwrap().params else {
        panic!("a bush")
    };
    assert!(p.clip.on());
    assert_eq!(p.clip.width, 1.5);
    assert_eq!(p.clip.length, verdant::plant::Clip::default().length);
}
