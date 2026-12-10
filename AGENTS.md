# AGENTS.md

Working notes for anyone (human or agent) changing Verdant. The README explains what the
generator does and why, for users. This file holds what you only learn by working on it:
the rules that must not break, the traps, and the approaches that were tried and dropped.

## Commands

Run everything from the repository root; shaders load from `assets/`.

| Task | Command |
|---|---|
| Viewer | `cargo run --release -- --kind tree --preset oak` |
| Export every preset | `cargo run --release -- export --all` |
| List kinds and presets | `cargo run --release -- list` (`--json` for a program) |
| Every parameter of a plant | `cargo run --release -- describe --kind tree --preset oak` (see below) |
| The tools for an agent | `target/release/verdant mcp` (see below) |
| Tests | `cargo test --release` (about a minute; a debug run takes four) |
| One test | `cargo test --release -- nothing_floats` |
| More seeds, more levels | `VERDANT_SEEDS=1-100 VERDANT_LODS=6 cargo test --release` (see below) |
| Only some presets | `VERDANT_PRESETS=lantern,finger cargo test --release` (see below) |
| Look at one failing plant | `PROBE="conifer 2 10 1.0 3 2.5 1.7" cargo test --release -- --ignored probe --nocapture` |
| More random recipes | `VERDANT_RECIPES=60 cargo test --release --test generate -- random_recipes` (see Recipes) |
| Every aging preset at more ages | `VERDANT_AGES=0,0.1,0.35,0.6,0.9 cargo test --release -- every_age` |
| One plant at an age | `--age 0.2` in the viewer, export and screenshots; `AGE=0.2 PROBE=...` in `probe` |
| One plant in a season | `--season autumn` (or `winter`) in the viewer, export and screenshots |
| Every season sharing one buffer | `cargo run --release -- export --kind tree --preset oak --cards --seasons` |
| One random recipe as a file | `RECIPE=50 cargo test --release --test generate -- --ignored recipe_dump --nocapture` |
| Accept changed plants | `VERDANT_BLESS=1 cargo test --release -- presets_are` (see below) |
| See every texture | `SWATCHES=/some/folder cargo test --release -- --ignored swatches --nocapture` |
| The panel in a picture | `--ui --screenshot file.png`, worked first with `--input "click 75 509"` (see below) |
| A picture with no window | `--headless --screenshot file.png` (also with `--ui` and `--input`) |
| 1000 trees, levels switching | `cargo run --release --example forest` |
| Levels against full detail | `cargo run --release --example forest -- --compare /some/folder` |
| Frame times per way of drawing | `cargo run --release --example forest -- --profile --headless` |
| Dense conifer forest with haze and sky | `cargo run --release --example forest -- --scene taiga` |
| 500 000 trees, timed | `cargo run --release --example forest -- --scene taiga --count 500000 --profile --headless --modes plain,cards,voxels` |
| Export with collision shapes | `cargo run --release -- export --kind tree --preset oak --collision --collision-leaves` |
| Show them in a picture | `--show-collision --collision-leaves --headless --screenshot file.png` |
| Format | `cargo fmt` |

- Running `target/release/verdant` directly shows no plants unless
  `BEVY_ASSET_ROOT` is the repository root. `cargo run` sets it.
- The tests build every preset at seeds 1, 7 and 23 with four levels of detail.
  `VERDANT_SEEDS=a-b` and `VERDANT_LODS=n` (up to 6) widen that. A hundred seeds at six
  levels take about an hour on one core, so split the range into chunks and run them
  side by side. The quiet runner (`-q`) prints what failed only when the run ends.
- `VERDANT_PRESETS=word,word` keeps the presets whose name holds one of the words (any
  kind, any case) in the tests that go through `all_plants`, the float and level tests
  among them. With it, the whole suite over three presets, 25 seeds and six levels takes
  about two minutes.
  The stored-hash test and the tests of single presets walk the presets themselves and
  are not narrowed by it.
- `probe` takes kind, preset, seed, detail, level (of `VERDANT_LODS`), wind strength and
  time. The preset is its number, not a word (`tree 9 94 1 0 2.5 1.7`). It prints every vertex that came loose and the vertices still on the plant
  near the first of them, which usually shows what the loose part should be touching.
  `random K` in place of kind and preset takes random recipe number K
  (`random 50 50 1 0 0 0`), as `random_recipes_hold_together` grows it.
- The float check (`floating_triangles`) sorts triangles into grids of several cell
  sizes, each triangle into the one whose cells are about its size, and tests it
  against its own grid and every coarser one. One grid of one cell size made a long
  stem span thousands of cells, and a random recipe took hours to check.
- `cargo run` started from a script (`/usr/bin/python3`) and from the shell have
  different environments, and each rebuilds the viewer after the other (two minutes).
  In scripts run `BEVY_ASSET_ROOT=$PWD target/release/verdant` instead.
- `presets_are_what_they_were` compares every preset at seeds 1, 7 and 23 (meshes at
  four levels, textures) with the hashes in `tests/presets.snapshot`. When it fails,
  either the change was not meant to alter that plant, or it was: then write the file
  again with `VERDANT_BLESS=1` and read its diff, since each changed line is a changed
  plant. A new preset is a new line and needs the same. The hashes hold bit for bit on
  one machine; another processor or maths library may round differently, so on a fresh
  machine with untouched code, write the file again there.
- `describe` prints every value of a parameter file as JSON: path, type, value, the
  note above the field, the names of an enum, and the label and range of its slider.
  Nothing of this is written down a second time. The notes and names are read from
  the source text, built into the library (`src/describe.rs`), which leans on one
  field or variant to a line as `cargo fmt` leaves them; a serialised type in a file
  not yet in its `SOURCES` shows as `undescribed` and fails
  `every_parameter_is_described`. The ranges come from the panel: `describe` goes
  through `plant_controls` with the controls not drawn, has one control at a time
  change its value (`probed` in `src/main.rs`), and the one value that then differs is
  the one that control sets. So a new control must go through the `Editor` methods
  (`f`, `u`, `cm`, `check`, `color`, `pick`) to be described; a slider added to `ui`
  directly is drawn but has no range in `describe`. What is not a control goes through
  `Editor` as well (`button`, `note`, `separator`, `indent`), which leaves it out of
  the thousands of passes `describe` makes. Hidden controls are reached by moving the
  ones that bring them out, two moves deep; `label_fields` takes it that a control
  brings out only controls below it in the panel, so put a switch above what it
  shows. An enum variant the reading cannot make out shows as `undescribed` too.
- A parameter file with a name the plant does not have is refused
  (`PlantSpec::from_json`): the file is compared with the spec written out again, so
  a field that is not serialised (`skip_serializing`) would make its own name unknown.
- `verdant mcp` (`src/mcp.rs`) is a Model Context Protocol server written by hand:
  JSON-RPC, one message to a line, with `serde_json` and no library for it, because
  one would bring an async runtime for six tools. A tool that needs the panel or the
  renderer (`describe`, `render`, `export`) writes its plant to a parameter file and
  runs this same program on it, so a new command line option reaches an agent by one
  name added to the tool's list of properties and to its `numbers` or `switches`.
  Nothing but protocol messages may be printed to stdout while it serves. A run sets
  `BEVY_ASSET_ROOT` to the folder the program was built in when it is not set.
  `tests/mcp.rs` speaks to the real program but leaves `render` out (it needs a
  graphics card); try that by hand: write the messages to a file, one to a line
  (`initialize`, then `tools/call` with `"name": "render"`), and run
  `target/release/verdant mcp < file`. The picture is base64 in the answer, or at
  `save_to`.
- There is no CI. Run `cargo fmt` and `cargo test --release` before a commit.
- `cargo clippy --all-targets` reports three warnings in the library, one in
  `src/export.rs` and two in `src/meshdata.rs`, and six `chunks_exact` ones in
  `tests/generate.rs`, all older than the LOD work; keep new code free of them.

## Checking a change by eye

`--screenshot <file>` renders 1600×900 off screen and quits. It exists because a window
opened from an agent session is often never shown by macOS.

- `--headless` renders that picture with no window and no winit event loop: Bevy's
  `ScheduleRunnerPlugin` drives the frames at 60 a second. Use it for every scripted
  picture. It needs no desktop, the window can't slow down or stop drawing, and it is
  faster (5 s against 7 for the oak). Its pictures, with and without `--ui` and a
  script, were checked equal to the windowed ones pixel for pixel. Systems that read
  the window take `Option<Single<&Window, With<PrimaryWindow>>>`; the camera frames
  the screenshot from `SHOT_SIZE`, not from the window, in either mode.

- Render one screenshot at a time. The first one after a build can be framed wrongly;
  render it again. (A "before" picture taken as that first render cost an hour once:
  compare the horizon row of both pictures before believing a difference.)
- `--scene day|dusk|night|blacklight` picks the light, `--glow <f>` scales the glow
  shown. Judge shape in the day scene: a night render with bloom hides gaps.
- A screenshot run leaves with `std::process::exit` once the picture is saved. Leaving
  through `AppExit` hung for good about once in a few dozen runs: the render thread
  closes the window and waits for the main thread, which waits for the render thread.
- In zsh, flags kept in a variable (`$FLAGS`) arrive as one argument, and a glob that
  matches nothing aborts the whole command line. Use a shell function for shared flags.
- `--ui` draws the control panel into the screenshot (it is 340 pixels wide, and the
  plant keeps the rest). `--input "<steps>"` works it first, as a pointer would, and
  implies `--ui`. Steps are separated by `;`, positions are pixels of the screenshot:
  `click X Y`, `drag X1 Y1 X2 Y2`, `scroll X Y DY` (negative moves down the panel),
  `wait FRAMES`. The `--frames` before the picture count from the end of the script.
  - Find positions by rendering first: `--input "scroll 170 500 -780"` shows the Organs
    section of a tree, `-1500` its Trunk shape section. Rows are 21 pixels apart, a
    slider's track runs from x 26 to 126 (44 to 144 where it is set in).
  - A list opens on a click and its entries are 21 pixels apart below it: `click 75
    509; click 60 555` picks the second entry of the list at 509.
  - Positions move when the text above them changes its number of lines: the weight
    line loses "leaves …" when the last leaf goes, and everything below moves up a row.
    Render again before trusting old positions.
  - With a script the panel does not animate and a scroll is sent as many small
    notches. Both are there because frames here are not of one length: egui eases a
    large wheel step in over a tenth of a second, and the same script landed 16 pixels
    apart on two runs.
- The panel's sliders are made by `slider()` in `src/main.rs`, which leaves a value
  outside its range alone until it is dragged. A plain `egui::Slider` pulls such a
  value into its range the moment it is drawn: switching thorns on in the panel turned
  their default, then 8 branch levels, into 3. `drawing_the_panel_changes_no_preset` and
  `controls_that_appear_change_nothing` (unit tests in `src/main.rs`, run by `cargo
  test`) draw the panel without a window for every preset and hold the parameters to
  what they were. A new control that shows only when something is switched on belongs
  in the second test's list of switches. `presets_stay_within_their_sliders` holds
  every number of every preset, and of what the recipe panel makes (an added rule,
  what a rule grows, 200 random recipes by the controls they show), to the ends of
  its slider: for a preset that needs more, widen the slider. With every preset in range, it is
  `a_value_beyond_its_slider_is_left_alone` that catches a slider that clamps.
- Useful flags: `--no-ui --wind 0 --zoom 2.2 --look 0.6 --yaw --pitch --lod <n>`.
- `--wind-time <s>` holds the wind at one moment. Screenshots at a row of moments (0.1 s
  apart, `--frames 40` each) make a film strip of the motion; the difference of two of
  them shows what moved.
- To compare wood settings without the panel: `--density --flexibility --strength
  --bark --bark-top --bark-gradient`.
- To render a parameter the command line has no flag for: `export --save-params`, edit
  the JSON, then `view --params file.json`.
- For a before and after pair, build and render the old code first (`git stash`), since
  both runs share one binary.

## The pictures in `docs/`

Render them again after a change that alters how plants look. All use seed 1 and the
default camera unless flags say otherwise.

| Picture | Flags |
|---|---|
| `apple`, `willow` | `--kind tree --preset apple` / `willow` |
| `palm`, `spruce` | `--kind palm --preset coconut`, `--kind conifer --preset spruce` |
| `berry-bush`, `tulips`, `fern` | `--kind bush --preset berry`, `--kind flower --preset tulip`, `--kind fern --preset forest` |
| `grass-patch` | `--kind grass --preset meadow --patch` |
| `wood-stiff`, `wood-flexible` | `--kind tree --preset apple --flexibility 0.3` / `10` |
| `bark-none` | `--kind tree --preset oak --bark 0 --bark-top 0 --zoom 3 --look 0.12` |
| `bark-thick` | `--kind tree --preset oak --bark 10 --zoom 3 --look 0.12` |
| `grass-wheat`, `-cattail`, `-plume`, `-bluebells` | `--kind grass --preset 4` / `3` / `6` / `9`, each with `--zoom 2.6 --look 0.78 --wind 0.3` |
| `light-off`, `light-on` | `--kind tree --preset birch --light 0 --shed 0` / no extra flags |
| `posture-off`, `posture-on` | `--kind tree --preset apple --flexibility 4 --reaction 0` / `30` |
| `tree-lods` | `--kind tree --preset 0 --seed 7 --zoom 1.25` with `--lod 0` to `3` |
| `glow-willow` | `--kind tree --preset moon --scene night --zoom 3 --look 0.15` |
| `glow-orchid` | `--kind flower --preset neon --scene blacklight --zoom 1.3 --look 0.55` |
| `glow-bush`, `glow-grass` | `--kind bush --preset lantern --scene night`, `--kind grass --preset glow --patch --scene night` |
| `glow-fern-day`, `-dusk`, `-night` | `--kind fern --preset ember --zoom 2 --look 0.3` with `--scene day`, `dusk`, `night` |
| `look-glassleaf-tree`, `look-glassleaf`, `look-glassleaf-night` | `--kind tree --preset glassleaf`; with `--zoom 2.6 --look 0.72`; with that and `--scene night` |
| `look-palm`, `look-fern`, `look-lily` | `--kind palm --preset sunset --zoom 1.6 --look 0.7`, `--kind fern --preset flame --zoom 2 --look 0.3`, `--kind flower --preset opal --zoom 2.4 --look 0.8` |
| `look-scarab`, `look-grass`, `look-spruce` | `--kind bush --preset scarab --zoom 2.4 --look 0.6`, `--kind grass --preset aurora --zoom 2.2 --look 0.4`, `--kind conifer --preset crystal --zoom 3 --look 0.12` |
| `skins` | the `swatches` test: `bark-smooth`, `-scales`, `-striped`, `-crystal`, `-spiral-ridges` side by side, each 256 pixels high |
| `organs-lantern`, `organs-finger`, `organs-thorn` | `--kind tree --preset lantern --scene dusk`, `--kind tree --preset finger --scene night --zoom 1.3 --look 0.6`, `--kind tree --preset thorn` |
| `organs-strands`, `organs-hairs`, `organs-thorns` | `--kind tree --preset lantern --zoom 3 --look 0.12`, `--kind tree --preset finger --zoom 2.4 --look 0.25`, `--kind tree --preset thorn --zoom 2.6 --look 0.3` |
| `crown-shade` | `--kind bush --preset berry` without and with `--crown-shade 1`, each shrunk to 800×450, side by side: 1600×450 |
| `collision` | `--kind tree --preset oak --collision-leaves --show-collision`, shrunk to 800×450 |
| `broken` | `--kind tree --preset oak --no-ui --wind 0` without and with `--broken 0.35`, each shrunk to 800×450, side by side: 1600×450 |
| `age` | `--kind tree --preset oak` and `--kind conifer --preset scots`, each `--no-ui --wind 0` with `--age 0`, `0.35`, `0.7`, `0.85`, `1`; columns 400–1200 of each, shrunk to 320×360, two rows of five with the age under each: 1600×760 |
| `remains` | `--kind tree --preset oak` with no `--remains`, then `stump`, `felled`, `fallen`, each shrunk to 800×450, laid out 2×2: 1600×900 |
| `remains-years` | `--kind tree --preset oak` with `--remains stump --face broken`, `--remains stump --years 1`, `--remains stump --face broken --years 8`, `--remains felled --years 0.5`, `--remains felled --years 3`, `--remains fallen --years 10`, each shrunk to 533×300, laid out 3×2: 1599×600 |
| `organs-tips` | the Finger tree's parameter file (`export --save-params`) with `organs.tip.kind` set to `Orb`, `Bulb`, `Pod`, `Cap`, `Bell`, `Blossom` (size 0.5 to 0.6, width 0.8 to 1.0, `organs.fringe.density` 0), each `--params file.json --glow 0 --zoom 2.0 --look 0.72` |
| `compound-leaves` | `--kind tree --preset ash`, `rowan`, `locust`, `chestnut`, each `--no-ui --wind 0 --zoom 3 --look 0.75`, shrunk to 800×450, laid out 2×2: 1600×900 |
| `seasons` | `--kind tree --preset oak` and `--kind bush --preset dogwood`, each `--no-ui --wind 0` with `--season summer`, `autumn`, `winter`, shrunk to 533×300, laid out 3×2: 1599×600 |
| `recipes` | `--kind recipe --preset 0` to `7`, each cropped to columns 320–1280, shrunk to 480×450, laid out 4×2 with its name under it: 1600×750 |
| `hedges` | `--kind bush --preset "privet hedge"` and `"hornbeam hedge"`, each `--no-ui --wind 0 --zoom 1.6 --look 0.5`, shrunk to 800×450, side by side: 1600×450 |
| `recipes-night` | `--kind recipe --preset 0`, `1`, `5`, `7` with `--scene night`, the same crop, one row of four shrunk to 1600×375 |

- The first eight and the first four glow pictures stay at 1600×900. The wood, bark,
  grass, light, posture, glow fern, look and organ pictures are shrunk to 800×450.
- `--preset` takes the first preset whose name contains the word: `willow`, `berry`,
  `fern` and `grass` are the old presets, the glowing ones are `moon`, `lantern`,
  `ember`, `glow` and `neon`, the ones with a look `glassleaf`, `flame`, `opal`,
  `scarab`, `aurora`, `crystal` and `sunset`, the ones with organs `lantern`, `finger`
  and `thorn`. `lantern` is the Lantern-berry bush with `--kind bush` and the Lantern
  tree with `--kind tree`.
- `organs-tips` is columns 480 to 1280 of each of its six renders side by side, each
  shrunk to 400×450.
- `tree-lods` is the middle 520 pixels of each of its four renders side by side, shrunk
  to 1040×450.
- Stitching needs an image library. `/usr/bin/python3` has Pillow on this machine; the
  Homebrew Python does not.

## Rules that must not break

1. **Nothing floats.** No part of a plant may come off it, in still air or wind, at any
   level of detail. `nothing_floats` and `levels_of_detail_are_the_same_plant_with_less`
   in `tests/generate.rs` enforce it. In practice:
   - Leaves, blossoms, fruits, sprigs and cones sit at a joint of the tube they grow
     from, never between two joints. Wind bends a tube joint by joint.
   - Whatever is attached shares the wind phase of what it is attached to. A branch gets
     its own phase only where it leaves a part that does not sway.
   - A branch is drawn no thicker at its foot than the wood it leaves (`Branch.collar`
     in `woody.rs`). One that left the narrowing last stretch of its parent was a
     sleeve around the parent's tip and touched nothing.
   - A piece that lies wholly inside the plant's wood does not count as floating
     (`buried` in the tests): a twig starts on the axis of its stem, and a coarse level
     can leave a short one sealed in there, where nobody sees it. Building such a twig
     only when it shows was tried and dropped: at full detail it does come out of the
     stem, and only the simplified meshes stop crossing. `loose_pieces_are_found` checks
     that the exception does not hide a piece that really came off.
2. **Same seed, same plant.** Generation is deterministic (`same_seed_same_plant`).
3. **Every level of detail is the same plant.** Lower levels leave parts out; they never
   move a branch. See the next section for how that is kept.
4. **Old parameter files load.** Parameter structs are `#[serde(default)]`; a new field
   needs a default that reproduces the old behaviour.
5. **A new feature changes no old plant.** `presets_are_what_they_were` holds every
   preset to its stored hash. Glow was added under it: a plant with glow off has the
   same meshes, textures and export as before glow existed.

## Random numbers

The shape of a plant is the order in which random numbers are drawn. Anything that
changes how many are drawn, or in what order, changes every plant.

- Each child branch gets `r.fork()`, so what happens inside one branch does not disturb
  its siblings.
- A part left out of a level of detail is still grown, with the builder muted
  (`Builder::mute`), so the numbers stay in step.
- `woody.rs` grows a plant up to five times from clones of the same generator. The
  passes stay in step only because each draws the same numbers in the same order.
- Light changes how long a twig grows, and length used to decide how many children a
  branch has. Whether a child exists is therefore decided on `Branch.nominal`, the
  length before light, and a shed twig is still grown, muted. Never let a value that
  differs between passes decide how many numbers are drawn.
- When a new option needs a random number, draw it for every option and ignore it where
  it is not used. `Phyllotaxis` does this so that `Spiral` plants did not change.

## How woody plants are built

`src/plant/woody.rs`. Each pass grows the whole plant; `Known` carries what the earlier
passes found into the later ones.

1. **Light, twice** (skipped when `light` and `shed` are 0). The first pass records
   where the foliage is; `light.rs` turns that into the light on every twig, which
   sets its vigour and which twigs are shed. The second pass grows the plant with
   those and gives the canopy the final passes bend towards.
2. **Forks.** How the plant branches: for each branch, where its children leave and how
   much leafy twig each feeds (`Load::forks`, `Load::pipes`).
3. **Weights.** With the final thickness known, the mass each branch carries and
   where it pulls (`Load::mass`, `arm`, `reach`), and the area it holds into the wind
   (`Load::drag`, `lever`). This pass also measures the widest swing of any part
   (`Grown::swing`), which the final pass scales the sway weights by.
4. **Final.** Branches sag under that weight, less what reaction wood holds, and the
   mesh is built.

Wind, inside those passes:

- Swing is worked out in metres per joint (`Branch.sway`, `Branch.tilt`) and turned
  into a 0 to 1 weight only when written to a vertex (`Grower::sway`), by dividing by
  the reference swing: 1.25 × the widest found. It is clamped to the reference at
  joints, so a leaf and its joint clamp together.
- `build()` returns bend and sway in metres; `grow()` in `mod.rs` divides by the
  plant's height.
- No stem swings: its deflection is the plant's `bend` (for a bush, the mean over its
  stems). Bush stems used to keep their swing as well, which moved them twice as far.
  Branches leaving a stem get a phase of their own.
- A joint's swing is the sum of the capped turns of the stretches before it, so no
  stretch is drawn out by more than `FURTHEST` of its length. Capping the total swing
  alone let thin tips jump by up to 0.9 of a segment.
- Shedding (`shed_bare_branches`) drops a branch only when every twig under it fell. A
  branch that never had a twig stays, and holds up what it grows from.
- Muting nests (a shed twig inside a branch a level of detail leaves out); `Grower`
  counts it in `muted`. Do not call `out.mute(false)` directly in `woody.rs`.

Thickness comes from `Taper` in `src/plant/mod.rs`. Only the trunk radius at the ground
is a parameter:

- Leonardo's rule at each fork: cross-sections leaving add up to the one entering.
- Pipe model: a fork shares the cross-section by the leafy twig length each side feeds.
- Even strength (Metzger) below the first fork: r³ grows with the distance to where the
  load pulls.
- The wood's strength is only a lower limit and rarely decides anything.

Conifers (`conifer.rs`) use the same `Taper` with one fork per ring of branches. A
conifer branch swings in proportion to its length (`FULL_SWAY_LENGTH`): with one swing
in metres for every branch, the short upswept branches of a cypress were thrown through
the trunk, which counts as floating once the trunk of a low level encloses them.

Pines, gaps, hanging shoots and stubs came later (`ConiferParams::habit`, `gaps`,
`hang`, `stubs`, `needle_shape`; all off by default):

- `ConiferHabit::Pine` goes to `pine()`, a builder of its own: crooked trunk, limbs
  that fork into shoots, tufts (`tuft()`) at the shoot joints. Whorled conifers never
  reach it, so it is free to draw numbers in its own order.
- Gaps and stubs draw from a second generator (`RAGGED_SEED` xor the seed), not from
  the branch's, so a tree with them off draws exactly what it did. Hanging draws one
  more number from the branch's generator per sprig, only when `hang` is above 0.
- A lost branch is grown muted, a dead one is grown with its sprigs and cones muted;
  `out.mute(muted)` puts back the level's own muting afterwards.
- The branch strength sum in `build()` is written out, not a call to `strong()` (which
  `pine()` uses). Moving it into the function changed the rounding and with it every
  old conifer's stored hash; the same code compiled in another place is not
  necessarily the same numbers.
- The textures are `LeafShape::Shoot` (side twigs with needles leaning forward; a
  needle counts only where it projects onto its twig, or the ends grow blobs) and
  `LeafShape::Tuft` (34 needles fanning from one root).
- `real_needles` (single needles, the Scots pine) gives every shoot 9 joints instead of
  3 at every level, so all levels are one plant; the joint step and the turn per step
  are scaled so that 3 joints draw exactly the old numbers. On the full level only
  (`Builder::is_full`), the tufts are grown muted and `Brush::whorl` sets needles
  (`LeafShape::Needle`) round joints 3 to 8 of each shoot (bare below), the last two
  joints of each limb and the leader's top, and grows the candelabra forks (`fork`, one
  at joint 3 by chance, two at joint 6, `YEAR_JOINTS`) with brushes of their own. The
  needles and forks draw from `NEEDLE_SEED`, a generator no other level touches; the
  kink at each year joint draws from the limb's generator at every level, so all levels
  keep one shoot. The full level is about 200 000 triangles against 9 100 for level 1;
  the `forest` example's taiga switches the needles off (with them on it ran for more
  than ten minutes instead of under one).
- From a distance the full level reads thinner than level 1's tufts (thin blades
  against a filled card); longer, denser and wider needles (0.56 of the sprig size, 20
  per joint, aspect 0.045) brought it close.
- Single-needle shoots and forks are the part `twigs` (`TWIG_COLOR`, scaly grey-brown):
  in the wood group for glow and mass, but `PlantLook::of` drops the gradient for it,
  so the Scots pine's orange stays on the limbs and trunk. A darker grey read black
  under the needles; 0.6 albedo reads as lichen grey.
- The `LeafShape::Needle` texture holds `NEEDLE_SHADES` (6) needles side by side
  (fresh, silvery, pale, dark, yellowing, dead); each needle picks one through
  `Leaf::u_range` (`needle_shade_u`, weights in `needle_shade`). The fresh shade is
  mixed halfway to `YOUNG_NEEDLE` (a vivid green, no yellow) and dominates the shoot's
  end; yellowing and dead are 0 over its newest `NEEDLE_NEW` (0.4) and most at the
  oldest joint (`new_needles_are_never_yellow_or_brown`).
- The lower levels' `LeafShape::Tuft` texture shades each of its 34 needles by its
  age (`tuft_needle`, `tuft_texel`): the middle of the fan, pointing on along the
  shoot, is this year's (brighter, and halfway to `YOUNG_NEEDLE` on a green tuft),
  the sides older and darker, the very edge yellowing a little. Only a green colour
  is shifted towards green (`green` in `tuft_texel`): a withered tuft uses the same
  texture in rust and must stay brown
  (`a_tufts_young_needles_are_greener_and_withered_ones_stay_brown`). The stored
  hashes cover the full level's textures only, so this changed none of them.
- The Norway spruce's trunk is 0.36 m at 20 m: at 0.3 it stood only 2.8 times below
  buckling, and `trunks_stand_well_below_their_buckling_height` wants 3.

Palms (`frond.rs`) plan the crown before the trunk, because the trunk bends under it:
fronds and coconuts are drawn into `Frond` and `Nut` lists first, in the order the
random numbers were always drawn, then the trunk is bent and everything is built. Dead
fronds draw their numbers last, so `dead_fronds` changes nothing else. Palms return
bend and sway in metres, like `woody.rs`.

What the measurements showed:

- A branch loses about 40% of its cross-section between its foot and its first fork
  (the even-strength taper), so the sum over all twigs is about a fifth of the trunk's.
  Area is conserved exactly at forks, not from trunk to twigs.
- A tree here has three or four orders of branches where a real one has six or more. A
  twig stands for a small branch with its side shoots and is as thick as one. This is
  expected; do not "fix" thick twigs by breaking Leonardo's rule.
- Using the centre of mass of the load instead of the fork-weighted centre for the taper
  changes nothing: it is never further out.

## Levels of detail

`grow()` in `src/plant/mod.rs` builds each level, then runs two passes on every part:

- `MeshData::simplify`: removes triangles from solid parts of lower levels.
- `MeshData::optimize`: welds, then orders for the vertex cache, overdraw and fetch.

The simplifier took several attempts. What failed, so nobody repeats it:

- **Letting meshopt simplify freely** saved 40–60% at the lowest level and detached
  leaves, fruits and twigs. It pinches sub-millimetre twigs apart, and a twig leaving a
  branch at a shallow angle exits past the joint that was kept.
- **Locking the vertices nearest each attachment** either failed to hold the part or
  locked so much that nothing was saved.

What works: tubes are thinned ring by ring (`thin_tubes`), keeping every ring an anchor
sits on, and meshopt only touches rings thicker than twice the allowed error. Thin parts
(leaves, petals) and small solids (fruits, cones) are never simplified. Every primitive
records its `Anchor`s for this.

The lossless optimizer pass gains little (0.3% fewer vertices). The saving is in the
simplifier, and on wood-heavy plants it is modest (about 5% over levels 1 to 3).

### Cards

`Lod.cards` (0 = none) says how many orders up from the twigs a level draws as cards;
`Lod::levels_with(n, true)` gives the last level 2 and the one before it 1 for three
levels or more; with two it gives `[0, 1]` (level 0 is always the full plant).
`cluster_level` turns that into the branch order, never the trunk. Trees, bushes and
conifers read it (`PlantKind::has_cards`).

- `cards::plan` grows the full plant again with a `Recording` on the builder, which
  notes the index range of every part between `begin_cluster` and `end_cluster` in
  `Grower::grow`. From that it lays a billboard cloud per cluster, packs the atlas
  tiles and keeps the triangles to draw. The atlas itself is drawn lazily by
  `CardAtlas::render` when the texture is asked for, tile by tile at 2×2 samples.
- The cloud: planes through up to `JOINTS_TRIED` joints (past the foot), facing the
  three principal axes or 40 hemisphere directions, are scored by the unclaimed area
  that fits within `CARD_DEPTH` of the cluster's size; the best is laid, its faces
  claimed, until `MOST_CARDS` or the best plane's score is under `LEAST_SHARE` of the
  cluster's area. The score is weighted (leaves × (0.2 + 0.8|cos|), wood × 0.4), so
  edge-on or wood-only leftovers need up to 15% or 7.5% of the area for a card. The rest
  go to the nearest card that also faces them. A leaf (thin triangles sharing
  corners) then goes whole to its largest triangle's card and is turned about its
  middle until the card shows `LEAST_SHOWN` of it; pieces over `TURNED_SIZE` of the
  cluster (hanging strands) are not turned.
- What was tried: one or two crossed cards per cluster showed every leaf twice and
  looked like two flat sheets. A fit test that needed every corner of a leaf near the
  card (not its middle) left a quarter of the area unfitted, which ended on the
  nearest card as confetti and added cards. Pressing a leaf flat onto a card it
  stands across drew a streak; that is what the turn fixes.
- **View cards.** Every face is drawn on one card, the one it lies in, and a card
  seen edge-on fades out. A spruce's branches are flat, so all their cards were level:
  from the side a far spruce was a bare trunk (in the forest that was level 2, from
  about 6 to 15 tree heights away). After the cloud is laid, each candidate direction
  is scored by what the cluster shows from there (thin area × |n·d|) less what the
  laid cards show (their picture, foreshortened and faded as `card_kept` fades it).
  While the largest gap is at least `VIEW_SHARE` of the fullest view, one more card
  faces that way with a true projection of the whole cluster, up to `MOST_VIEWS`.
  Conifers only: trees and bushes would get them too (10 to 12% more triangles at
  their card levels), and nothing of theirs was bare, so their cards stay as they
  were (`default_card_levels_of_trees_and_bushes_are_what_they_were`).
- **The bake keeps coverage.** A needle covers a quarter to a half of a texel and
  fails the alpha cut of 0.5, so thin foliage vanished from small tiles. `render`
  scales each tile's alpha up until as many texels pass the cut as the picture
  covers. It never lowers alpha. Conifers only (`Bake::keep_coverage`): it also
  shifted the soft edges of every tree and bush atlas, which rule 5 forbids.
- **Rings.** A conifer has one order of branches: with cards, each branch off the
  trunk is a cluster on a stick of its own wood, whatever the depth. With `rings: true`
  (a `Lod` field, off in every level `Lod::levels_for` makes, so no old plant changes)
  each ring of branches is one cluster (`Builder::ring_level`, `ringed` in `conifer.rs`): `RING_CARDS` (one)
  plane and its view cards, fixed to the trunk where the ring leaves it, and nothing
  of the branches' wood is drawn. A spruce goes from 327 cards and 3081 triangles to
  51 and 309. Voxels stay with the branches whatever the depth
  (`voxels::plan` records without rings). The ring's cards sway with the trunk only.
- **One plan per (plant, depth).** `cards::plan` keeps the last plan it laid (a
  thread-local), so two levels with the same depth share their cards and their atlas.
  The forest example keys the atlas texture on the atlas itself for the same reason.
- At the level itself `begin_cluster` emits the cards into part `"cards"` and returns
  true; the grower then mutes the builder for the subtree (the `muted` counter, so it
  nests with shed twigs) and still grows it, so the random numbers stay in step.
- The card mesh is a fan around the anchor vertex. Every vertex takes sway and limb
  from the cluster joint nearest to it (the anchor lies on its joint), and the
  cluster's phase; the corners add `CARD_FLUTTER`, the anchor none. The anchor on the
  wood is what keeps cards on the plant in `nothing_floats`-style checks.
- `TextureSpec::Cards` is `#[serde(skip)]`: it lives only in a grown plant, never in a
  parameter file. Export matches materials on name and texture, because two carded
  levels have two different atlases under one name.
- **Traps.** The plan regrows the whole plant for every carded level (about 3× the
  export time). A card seen edge-on is a thin line of leaves, so the viewer's shader
  fades cards out between |n·v| 0.45 and 0.2 (`card_kept` in `wind.wesl`, switched on
  by `shape.y`, which `WindExtension::with_look` sets for a `TextureSpec::Cards`
  material). It drops pixels in a fixed screen pattern; a band from 0.12 to 0.4 left
  edge-on cards as dotted lines. Shadows don't fade (the default prepass fragment), and
  a glTF file carries no fade: an engine has to do its own. Cards drop glow,
  iridescence and pulse; the gradient is baked in. Cards and voxels take the leaves'
  translucency (`look.translucency` of `"leaves"`), and glow and gradients on the parts
  a carded or voxel level still draws measure the tips against the plain level's
  furthest sway, so they don't change when the clusters leave. The
  tests' atlas coverage floor is 0.5% because the thorn-moss tree's hanging strands
  cover under 2% of their tiles. `cards_are_the_same_plant_with_less` and
  `glb_holds_the_cards_of_each_level` hold the rules; presets without `--cards` are
  unchanged (the stored hashes pass untouched).

- **Conifers.** A conifer has one order of branches, so its cluster is every branch
  off the trunk at either depth (`clustered` in `conifer.rs`: `cluster_level(2) ==
  Some(1)`), spruce branches and pine limbs alike. A card level thins out branches as
  the plain level does (`keeps_twig`), and keeps of a carded branch's wood only a
  3-sided stick from its foot through the joints its cards hang on (`coarse`,
  `Builder::cluster_anchors`); the cards show the rest. What failed: muting all the
  wood left one or two cards per plant touching nothing (`nothing_floats` in
  `cards_are_the_same_plant_with_less`); the full wood under every branch made the
  small spruce's last level 3862 triangles against 1716 without cards; a straight stick
  from foot to tip still missed a card on Spruce seed 1. A voxel level keeps every
  branch (`voxelled`: voxels are made from all clusters of the full plant, and a
  thinned branch's voxels would float) and draws no wood under them; a stick there
  stuck out of the cubes as bare spikes.

### Voxels

`Lod.voxels` (serde default false) draws what `Lod.cards` picks as solid voxels
instead; `Lod::levels_for(n, cards, voxels)` puts it on the last level only
(`src/plant/voxels.rs`).

- `grow` on a voxel level grows three times: the plain level, the level with the
  clusters left out (`Builder.voxels` makes `begin_cluster` return true), and, if
  `voxels::plan` fits in 3/4 of the difference, the level again with the voxel part
  added after `build`. Otherwise it returns the plain level.
- `voxels::plan` uses `cards::record` (the full plant regrown with cluster triangle
  ranges), samples every cluster triangle at n² sub-triangle centroids (no further
  apart than half a cell) into a global grid of `CELLS` cells up the plant, fills the
  densest cells until `FULLNESS` of the hidden leaf area, keeps 26-connected groups
  that touch a root cell or reach one by BFS through bark cells (a group an earlier
  group's path ran through is kept whole: it hangs on that path), and emits only
  exposed faces. A coarser grid (×0.8, ending at exactly `COARSEST`) is tried while
  the budget isn't met or a grid comes out empty.
- Root cells come from the bark the level still draws (`plan` gets the level without
  clusters, `voxels::Wood`): bark triangles (not `beards`: they hang from the wood and swing with the strand) are
  sampled 0.2 cell apart, a sample
  counts only `DEEP` (0.2 cell) or more inside its cell and stands for its share of
  the triangle's area, and a cell takes the phase with the most bark area in it. Roots used to be the cells the clusters' own branch
  joints ran through; simplification often drops those branches at the last level, so
  a shell hung on wood that wasn't drawn (9 floating cases on seeds 1–30, 4 after the
  shells below). Bark that only grazes a cell left 5 cases floating: the contact held
  at rest and was lost in wind.
- Wind: every kept cell gets a phase by BFS (26-neighbours) from the root cells.
  Cells of one phase share corners; a face is built between cells of different
  phases too, so each phase is a closed shell. A corner takes a blend of the drawn
  bark of its phase around it (`Wood::wind_at`): every bark triangle at its closest
  point, sway and `Limb` interpolated there, weighted `(1 − d²/R²)²/(d² + s²)²` with
  s = 1.5 cells and R = `REACH`·s = 12 cells (offset is linear in both, so a blend of
  one phase is a valid wind). Bark beyond R counts not at all, so a dense trunk far
  off can't outweigh the bark beside a cube; with none within R a corner takes the
  nearest bark's wind. R = 4·s stretched lantern seed 16 to 0.71; R = 8·s and 12·s
  pass.
  One shared skin with nearest-joint corners drew bush cubes out by p95 0.2, max 1.6
  at strength 2.5 (stems have ~30 phases). Seeds 1–60: no floats; counting edges
  pushed shorter as well (`out_of_shape`), worst max 0.24 (flowering bush), bushes ≤
  0.24, willows 0.13, other trees ≤ 0.08; guarded in
  `voxels_are_the_same_plant_with_less` (p95 0.1, max 0.4). Thorn-moss was at 0.31
  and lantern 0.26 while the beards counted as wood: cubes rooted on a strand swung
  with it, away from the crown. Without them both are under 0.01. `drawn_out` alone counts
  only lengthening, since a bending limb's chord shortens.
- Tried and dropped for the corner wind: the nearest point of the clusters' own
  branch stretches (the branches aren't drawn, so dozens of shells float off the
  drawn bark); the nearest point of the drawn bark alone, or s = 0.5 cell (thorn-moss
  and lantern trees stretch to 0.45–0.85 where neighbouring triangles' limbs
  differ); s = 2.5 cells (thorn-moss seed 26 floats: far bark outweighs the bark the
  cube holds on to). s = 1 cell passes too, with less margin (max 0.37). These were
  measured while the beards still counted as wood.
- Colours are quantised (`& 0xfc`) into `VoxelPalette`, a `#[serde(skip)]`
  `TextureSpec::Voxels` drawn as 8-pixel squares. Bark-only connector cells take
  their kept leafy neighbours' colour, or the whole plant's leaf average (summed in
  the dense cells' fixed order: a float sum over a `HashMap` changed with its order,
  and the same seed gave other colours): a brown
  cube is many times thicker than the twig in it and stands out.
- **Traps.** Voxels shadowed themselves: the far side of a cube lies in its near
  side's shadow, so the light Bevy's diffuse transmission lets through leaves was
  lost and the oak's crown came out at 0.66 of the full plant's mean brightness
  (berry 0.75, birch and willow 0.88). The viewer now spawns the voxel part with
  `NotShadowReceiver` (oak 0.95, berry 0.92, thorn 1.08, birch 1.14, willow 1.26;
  crown pixels against the sky at yaw 34 and 214, `--pitch 0 --look 0.75 --zoom
  1.3`). The rest is coverage: solid cubes hide the dark wood and shade an open crown
  shows. Normals leaning out of the crown (`CROWN_NORMAL`) matter little either way
  (the oak's median with self-shadow: 27 with fully outward normals, 48 with face
  normals, against 104). A glTF file can't carry the flag. Voxels skip `simplify` (it
  would round the cubes off). The first version filled every cell a twig ran through and
  came out a solid blob; bark is a connector only. Before the budget, the berry bush's
  28-cell grid left 32 triangles of cubes floating in
  `voxels_are_the_same_plant_with_less` (lantern-berry 12, in wind only); the coarser
  grids the budget picks pass for every preset. Voxels drop glow, iridescence and
  pulse as cards do (the part is `voxels`, in no glow group, and `glow_at` is 0 for
  `TextureSpec::Voxels`): a glowing plant's far voxel level is dark at night. A new
  preset that floats: look at its
  root cells (`DEEP`) and the corner wind's blend (`soft`, `REACH`) before anything
  else, and at the approaches above that were dropped.

## Glow

`PlantGlow` (in `src/plant/mod.rs`) sits on every parameter struct: a `Glow` for each of
four groups of parts and one `Pulse`. Nothing in the generators knows about it.

- `grow()` hands each part its group's `Glow` by the part's name (`GlowGroup::of`). A
  new part name must be added there, or it never glows; the panel shows the groups the
  current plant has parts for.
- The glow along the plant (`Glow::along`) is read off the finished vertices, their
  height and how far they swing, after the level of detail is built. It draws no random
  numbers and is the same function at every level. `MeshData.glow` is empty when the
  glow is even or off, which is what keeps old plants' hashes and exports unchanged:
  write code that treats empty as "1 everywhere".
- Glow maps come from `texture::render_glow`, apart from `texture::render`, for the
  same reason: `render` returns what it always did. A map is a grey mask in sRGB; the
  colour and strength are in the material. `Off` and `Whole` have no map.
- The masks were calibrated by measuring: bark "cracks" are the lowest part of each
  bark style's height field (about 15–25% of the surface lit). The first thresholds lit
  2% of furrowed bark and nothing showed. After changing a bark style, measure its
  height percentiles again.
- In the viewer the per-vertex glow rides in `UV_1.x` (1 when a mesh has none). The
  vertex shader multiplies it by `glow_now` (viewer gain × pulse) and the fragment
  shader (`plant_fragment.wesl`) scales the emission by it. `UV_1.y` is the gradient
  along the plant (see Look). So `uv_b` is taken: do not use a second UV set for
  anything else.
- Emission is not scaled by the camera's exposure here, so scenes change the lights,
  never the exposure, and a glow strength means the same in every scene.
- With `Hdr` on the camera the clear colour is tone-mapped like everything else. The
  day sky is therefore given in linear values that tone-map to the old sky colour
  (`Scene::lighting`), and the day bloom threshold (`spill_from` 3.0) sits above the
  sky's blue: at 2.0 the bloom's soft knee caught the sky and drew a band on the
  horizon. Day renders now differ from those before HDR only at edges (well under 1%
  of pixels), because HDR resolves multisampling before tone mapping.
- Export: `emissiveFactor` is the colour in linear values, the strength goes into
  `KHR_materials_emissive_strength`, the map into `emissiveTexture` with the sampler of
  the colour texture, `_GLOW` only on primitives whose glow is not even.
  `extensionsUsed` is built as a list; a plant without glow gets exactly the JSON it
  got before.

## Look

`PlantLook` sits beside `PlantGlow` on every parameter struct: a `Look` for each of the
same four groups (gradient, iridescence, film, translucency, cells, leaf form). Like
glow it is handed out in `grow()` by part name, and the generators know only one thing
of it: `Builder::part()` sets `MeshData.form`, which `leaf()` reads.

- **Plain takes the old path.** A default `Look` and a plain `LeafForm` must run the
  code that ran before, not new code that happens to give the same numbers: that is
  what keeps the hashes. `leaf()` branches to `sheet()` only when the form is not
  plain; `texture::render` calls `render_with` with an empty `Paint`; the export writes
  an extension only when its value differs from the default.
- **Two homes for a gradient.** `Along::Each` on anything but bark is painted into the
  texture (`texture::Paint`, from `Look::paint`), because each leaf has its own UVs
  from base to tip. Everything else is one value per vertex (`MeshData.tint`, from
  `Look::tint`), read off the finished vertices as the glow is. Never both: `tint` is
  empty when the texture carries the gradient. Bark with `Each` goes by how far the
  wood swings.
- **`Tips` is per plant.** On the Crystal spruce it whitened only the ends of the
  lowest branches. "Every sprig pale at its end" is `Each`.
- **`Paint` is derived, not stored.** Parameter files hold `look`; the texture spec is
  unchanged by it, which the look test checks. A texture cache keyed by the spec alone
  would be wrong: key it by spec and paint.
- **Shaped leaves keep their anchors.** `sheet()` moves the surface of a leaf, never
  its foot, and gives every vertex the wind of its leaf, so twist, roll and waves
  cannot pull a leaf off (`shaped_leaves_are_finer_and_stay_put`). It draws no random
  numbers. `LeafForm::segments` raises the count along the leaf for a roll, a twist or
  waves; `columns` 0 means as few strips as the shape needs.
- **Thin film.** `film()` in `wind.wesl` is two-beam interference at ior 1.3 (the same
  ior the export writes), three wavelengths. Thickness was chosen by rendering one
  bush at 200, 260, 400 and 560 nm: 200 is blue, 260 teal with gold, 400 brown and
  orange on dark green (muddy), 560 green and magenta. On a pale base 400 is pastel
  pink and blue. Dark base colours make every film look dirty; brighten the base
  first. The fragment shader lays the film's hue over the base colour, most of it at
  grazing angles, and tints highlights; both faces of a leaf shine.
- **Stained glass.** A glow map is grey, except for a leaf with cells and a `Veins` or
  `Cracks` glow: `texture::glass` lights each cell in its own colour, deepened
  (`powf(1.5)`), under white veins. Without it the night render of the Glassleaf tree
  was a net of cyan lines with black between them and the gradient was lost.
- **Large leaves and levels of detail.** The leaves a lower level keeps grow up to
  threefold to cover for the rest. The Glassleaf tree's leaves are about a metre long,
  and at the sixth level one stood 2 m above the full tree (seed 6, found by the wide
  check, not by the default four levels). A tree's leaf is now grown to a quarter of
  the full tree's height at most (`LONGEST_LEAF`, `Thinning::longest`). Two limits
  that were tried changed old plants and were dropped: the same cap on bushes (every
  bush's lower levels changed: their leaves are a large share of their height), and a
  cap on the added length (the Rose bush changed, and a bent leaf can still rise by
  its whole length). Bushes have no cap.
- **Flower heads** (`WoodyParams::flower_head`, 1 by default: the old single card).
  Above 1 a blossom is an umbel (`Grower::umbel`): a stalk, rays and florets set by
  the golden angle. It draws the same numbers as a single blossom (the head turns by
  the card's spin) and asks `keeps_whole` per head, as fruits do. Its florets are the
  part `umbels`, which a level only makes coarser: in `flowers` they were thinned a
  second time and left heads of bare rays. A conifer's
  `cone_shape` `Berry` draws a fruit-textured sphere in the part `cones` from the same
  numbers as a cone.
- **New bark styles** need what the old ones have: relief in the normal map and 5–40%
  of the surface as cracks for the glow (`every_skin_has_relief_and_cracks_to_light`).
- **Export.** `KHR_materials_iridescence` with minimum and maximum thickness both set
  to `film` (without a thickness texture a viewer takes the maximum).
  `KHR_materials_diffuse_transmission` only for a thin part or the voxels whose
  translucency is not `Look::LEAF_TRANSLUCENCY` (0.3). The `lods` summary in the
  scene's extras names `cards` and `voxels` only on levels that have them, so an old
  plant's file is what it was. `_TINT` only on primitives with a per-vertex
  gradient, with colour and amount in the material's `extras.verdant.tint`. A plant's
  stored parameters name every look setting, so a test that searches the whole file
  for "iridescence" finds it in a plain oak: search `materials` and `meshes`.

## Compound leaves

`LeafShape::Pinnate`, `PinnateNarrow`, `PinnateRound` and `Palmate` (`texture.rs`) are
whole compound leaves on one card: `compound()` draws a stalk with pairs of leaflets
(a `Leaflets` layout: `ASH`, `ROWAN`, `ROBINIA`), `palmate()` seven from a hub, both
through `leaflet()` (a `Blade` outline with teeth and side veins). They are textures
only: the generators know nothing of them and draw no other numbers.

- **Random recipes pick from `LeafShape::BROAD`**, the five simple shapes, as before;
  the panel's lists use `LeafShape::LEAVES`. Adding the new shapes to `BROAD` would
  change how many numbers a random recipe draws and with it every random recipe.
- **Only one leaflet's veins show.** Each pixel takes the outline and veins of the
  leaflet it lies deepest in. Taking the nearest vein of any leaflet drew a cross-hatch
  where the palmate leaflets overlap.
- **One leaf to a card was too sparse.** With `leaf_spray` 1 the four presets' crowns
  were a few specks; they use three to a card, as a twig stands for a small branch.
- **A wide card on a sapling.** The terminal card of a twig hangs from the twig's
  pointed end by the middle of its foot edge. Wind is not linear across a card, so
  that middle leaves the point by about the square of the card's width. A sapling's
  card is the smaller of `leaf_size × 0.3` and `height × 0.024`; for the older presets
  that is at most 0.156 m (the Lantern tree). The horse chestnut's first 0.95 m card
  made 0.24 m and came loose at age 0, wind 2.5 (seed 1), and so did 0.8 m (the same
  0.24 m sapling card); 0.7 m passed. A sapling tree's card is now also no larger than
  `SAPLING_CARD` (0.16 m, `age.rs`), above every older preset's, so none of them
  changed. The four compound-leaf trees then hold at age 0 over seeds 1–40, levels 0
  and 3, in still air and wind 2.5 (`AGE=0 PROBE=...` in a loop). An override by name
  for the horse chestnut alone was tried first and dropped: the ash's and robinia's
  sapling cards (0.24 and 0.21 m) sat on the same edge, and so does any file with a
  large card.
- **Card area per metre of twig.** Leaf weight and drag go by card area
  (`leaf_size² × aspect × leaf_density`), not by how much of the card is leaf. The
  horse chestnut at 0.95 m and density 9 carried 7.3 m² of card per metre of twig
  (the linden 1.1, the elm 2.7), its limbs swung far, and its voxel level stretched
  past the limit (`voxels_are_the_same_plant_with_less`, 0.52 at most on seed 57;
  the older trees stayed under 0.13 over seeds 1–60). Only the wide check found it;
  0.7 m at density 11 still failed seed 41. At 0.7 m and density 8 (3.5; the robinia
  carries 4.4) all 100 seeds pass at six levels. Cards of three
  compound leaves cover 8 to 18% of the card, about what three simple leaves do
  (10 to 34%), so a weight by coverage would not have helped.
- The `swatches` test writes the four textures (`leaf-pinnate-ash` and so on).
- The forest example's woody scenes pick from every tree preset, so the four new
  trees changed their mix of species; its timings above were measured before.

## Organs

`src/plant/organs.rs` holds everything a woody plant carries besides leaves, flowers and
fruits (`Organs` on `WoodyParams`): what sits at the twig ends, beards, fringe, thorns,
and the two ways of drawing wood other than as one tube, flesh and strands.
`Organs::any()` is false by default, and `woody.rs` then runs the code it ran before.

- **Organs have generators of their own.** `Dice::new(seed, index)` makes one generator
  per kind of organ for the branch grown as number `index`. Nothing an organ draws
  comes from the generator that shapes the plant, so switching thorns on does not move
  a branch, and switching one organ on leaves the others where they were. Inside an
  organ, draw every number before the first `continue`: a thorn that is skipped (too
  close to the ground, left out at this level) must use up what a built one does.
- **A `Socket` is where an organ sits**: a point on the axis of the branch with the
  direction, the drawn radius, the swing in metres, the limb matrix and the phase
  there. An organ takes its wind from the socket (`Socket::wind`, `Socket::point`), as
  everything fixed to a joint does.
- **Organs start on the axis, not on the bark.** A thorn is a cone from the axis of
  its branch, a bristle a sliver from the axis, a string a tube whose first point is on
  the axis. A level of detail redraws the bark with fewer sides, and whatever started
  on the old surface then hung in the air beside the new one.
- **Not under the rim of a leaning trunk** (`Socket::clears_ground`). The foot of a
  leaning, swollen trunk has its rim off the ground on one side. A bristle leaving the
  axis there came out under the rim, touching nothing, and passed in still air only
  because its tip was below the height that counts as grounded: Finger tree, seed 94,
  wind 2.5 at 1.7 s, found by the wide check and by none of seeds 1, 7 and 23.
  Bristles and thorns are skipped where they would come out lower than 0.4 of the
  drawn radius.
- **Not ending inside thicker wood.** A bristle is as long as the drawn radius at its
  socket plus its own length. On a stout trunk one leaning down into the flared foot
  could end inside the wood there and stick out of nothing: Finger tree with its
  trunk 1.8 times the preset's, seed 5, still air and wind
  (`bristles_hold_on_a_thick_trunk`). `organs::fringe` skips a bristle whose tip is
  not outside the drawn radius at the point on the branch level with it.
- **Each organ returns what it adds** (`Carried`): mass, drag area and their moments,
  and for strings how far their ends swing. `Grower::carry` adds that to the weight and
  drag of the branch in the weights pass, so sag, taper and sway follow, and a string's
  swing counts towards the widest swing that the sway weights are scaled by. Pods count
  as fruits in `Plant::mass`.
- **Flesh and strands are drawn only** (`organs::wood` returns a `Drawn`). The joints,
  the taper and the bending are those of the plain branch. The flesh is the volume
  drawn beyond the plain tube, weighed at `Flesh::density`. Sockets use the drawn
  radius (`Drawn::outline`), or organs would start inside the flesh and never show.
- **A strand trunk's core is thinner than the trunk** (`CORE`, 0.62 of the drawn
  radius), so a branch leaving it is drawn no thicker than `Drawn::collar` of the wood
  it leaves: the collar rule again. The first strands were as thick as the gaps between
  them and the trunk looked like one round tube; they are thinner (1.7 over their
  number, of the radius), sit further out, and the core shows between them.
- **A turned shape is one primitive**, `MeshData::lathe`: an outline spun about an axis
  that may bend, with ribs. A row of the outline that lies on the axis is written as
  identical vertices, which the optimizer welds into one: a cone of two rows with a
  full ring of separate vertices at its point failed the vertex cache test (2.2
  vertices worked out per triangle, 2.0 allowed).
- **Levels of detail.** Thorns, strings and beads ask `Builder::keeps_whole`, as
  fruits do; bristles and moss are thinned like grass blades (fewer and wider);
  a pod goes with its twig. Twigs that carry an organ or a club end are not `bare`
  for `keeps_twig` (`Organs::dress_twigs`), or a bare tree with lanterns would lose
  its twigs as fast as one with nothing on them. A string's joints do not depend on the
  level, because its beads sit on them.
- **"Tips" is per plant here too.** The Finger tree's lit ends were first a glow on the
  wood placed at `Tips`: two limbs lit up and the rest stayed dark, as on the Crystal
  spruce. The ends are now the `Club` organ, a part of its own in the fruits group,
  whose colour pales along it and which glows with the `Edges` pattern.
- **Part names**: `pods`, `beads`, `beards`, `thorns`, `hairs`, `moss`; stalks and
  curls are `bark`, a blossom's parts are the flower's. Each is in `GlowGroup::of`.
  Beards are in the wood group and hang in the crown, so on a tree lit from its roots
  they are all on the dim side; `glow_follows_the_plant_at_every_level` therefore
  checks the lit and the dim end per group, not per part.
- **Tests**: `organs_stay_on_the_plant_at_every_level` switches one organ at a time on
  for old tree presets and several at once for three bushes (`organ_cases`, 19 of
  them) and holds each to the float test, in still air and wind, at every level;
  `organs_weigh_on_their_branches`;
  `files_from_before_organs_grow_what_they_did`.

## Crown shade and collision

Both are off by default and change no old plant or file: `MeshData.shade` stays empty
(the hash and the export skip it when empty, as for glow and tint), and the export
writes no collision nodes or extensions unless `ExportOptions::collision` is set.

- **Crown shade** (`PlantLook::crown_shade`, `src/plant/mod.rs`). `Plant::crown`
  builds a `light::Canopy` from the thin parts' triangles (middle and area) of the
  plant it is called on, and `Plant::shade_crown` sets every vertex to
  `1 − strength · (1 − light_at(p))`. `generate` shades the full plant by its own
  crown; `at_lod` shades the level by the full plant's crown, so cards, voxels and
  thinned leaves get the full plant's shade. `Canopy::light_at` treats a point below
  the grid as standing in its bottom layer: the trunk under a crown is in its shade.
  It draws no random numbers.
- In the viewer the shade is the vertex attribute `Shade` (`render::ATTRIBUTE_SHADE`,
  shader location 12, 1 where there is none). The vertex shader passes it on in the
  alpha of `out.color`; the fragment shader takes it out and sets `in.color` back to
  white before `pbr_input_from_standard_material`, which would otherwise multiply the
  base colour by it, and multiplies `diffuse_occlusion` (ambient and environment
  light only) by it. Darkening the base colour as well was not tried; the shadows
  already take the sun from the inside of the crown.
- **Collision** (`src/plant/collision.rs`). `MeshData::optimize` clears the tubes, so
  `grow_with` copies every bark part's tube paths (ring centre and radius) into
  `Plant.wood` before it. Capsules are fitted to those paths greedily (`STRAIGHT`,
  `TAPER`); a limb ends at the first ring under `thinnest`, which still closes the
  last capsule, or a limb that thins right after its foot gets none. The default
  `thinnest` is 0.015 m: at 0.04 no bush stem (about 0.02 m) got a capsule. Foliage
  spheres come from a grid of `FOLIAGE_CELLS` across the leaves.
  `the_shapes_cover_the_limbs_and_most_of_the_leaves` holds every ring inside a
  capsule and 60% of the leaf area inside the spheres for a tree, bush, conifer and
  palm.
- The export writes `KHR_implicit_shapes` (top-level `extensions.shapes`) and a node
  per shape with a `KHR_physics_rigid_bodies` collider, under a node `name_collision`
  added to the scene. Not checked in any engine or in Blender.

## Octahedral impostors

`src/plant/impostor.rs`, `ExportOptions::impostor` (`None` by default: an export
without `--impostor` is what it was, and no plant or hash changes; nothing in the
growers knows of it).

- **The layout is a contract.** `encode`, `decode`, `direction`, `basis`,
  `frames_around` and the depth's `encode_depth` / `decode_depth` are written again in
  WGSL by the renderer that draws the impostor (Connected Rails,
  `crates/world-render/src/octahedral.wesl`), and it finds the depth map by the
  extras' `"depth"` text starting with `occlusionTexture`. Change one, change both:
  the atlas then still loads and shows the wrong picture, which no test here sees. The unit tests in `impostor.rs` hold the round trip, the corner pictures and
  the three-frame weights.
- **Bounds from the full summer plant.** `Bounds::of` is the box's middle and the
  furthest vertex from it; `Bounds::framed` grows it so the plant keeps a sixteenth
  of a picture clear of the edges (at least 2 px). Without that gutter a tall tree
  seen from the side touches the top and bottom of its picture, and a renderer's
  coarser mip levels mix the next picture into it; the shader's half-texel margin
  holds only at the full level. `write_seasons` frames every season's pictures by the
  summer plant, so the quad is one mesh in the shared buffer; a winter plant framed by
  its own (smaller) bounds would need a quad of its own.
- **The bake is a CPU rasteriser** (3×3 samples a pixel, averaged in sRGB as the
  card bake does; the pictures shared out over `available_parallelism` threads), not
  the viewer's renderer, so an export stays headless and deterministic. It draws every
  part but cards and voxels (they are pictures of the same parts) and samples the
  textures `texture::render_with` gives, with the part's gradient.
- **Thin parts face the eye.** A leaf seen from behind writes its normal turned
  towards the camera, as a double-sided material lights it.
- **Edges are filled out** (`spread`: eight rings of the nearest covered colour, then
  the picture's mean), so that filtering and mip levels do not pull the black of
  empty texels into the outline.
- **Depth for parallax.** `picture` keeps the mean distance of each pixel's covered
  samples from the picture's plane towards the eye (`encode_depth`: `0.5 + d / 2r`,
  one byte), `spread` fills it out like the colours. `export` writes it as a grey PNG
  in the material's `occlusionTexture`, not in extras, so a glTF loader takes it as
  linear data. A renderer that walks the view ray to that depth sees neighbouring
  pictures show a leaf in one place; `impostor_depth_lines_up_neighbouring_pictures`
  holds that (about 0.73 of the crown lands on the crown in the next picture with the
  depth, 0.55 on the plane alone).
- **Sky light in the normal map's alpha** comes from `light::Canopy` over the thin
  parts, as crown shade does; the renderer darkens the ambient light by it, standing
  in for the self-shading the near levels get from their own leaves. It is each
  season's own canopy, not the summer crown that `crown_shade` uses: a bare winter
  impostor is lit inside, as the near winter levels are without crown shade.
- **Where it is drawn.** `impostor::handovers` gives the ends in `MSFT_lod`, the
  `lods` extras and the export's summary alike: the impostor runs on to the last
  level's old end (the cull), and that level ends at the geometric mean of its
  band. The first version gave the impostor only the band from the cull down to half
  of it, about 10 to 5 pixels on a 1080-line screen.
- **What a renderer has to do that the file can't say:** turn the quad to the eye
  (and to the light in a shadow pass); keep a pixel with the chance of its alpha,
  since alpha is coverage (a cut at 0.5 would drop the open parts of a crown and
  double the overlap of three blended pictures); look each picture up where the view
  ray meets that picture's plane, so pictures taken a few degrees apart show the
  plant in one place (and, with the depth map, where the ray meets the plant); and
  keep its culling box at the sphere, not at the flat square. Connected Rails does
  all four; seen there from 40 m the impostor shows its
  dithering, from 240 m (where a 24 m beech hands over) a wood of them reads as a
  wood, in summer, autumn and winter.
- **Size.** 12 × 128 makes a 1536² atlas per map and season, colour and normal at
  four bytes a texel, the depth map at one. The Connected Rails vegetation import
  uses 10 × 128 (1280², colour and normal in BC7, the depth in BC4 at half that). Verdant's card levels
  carry a 2048² atlas per level and season, about five times that, so that import
  draws no cards: the impostor takes over where they would.

## Broken limbs and sunk trunks

Both are off by default and change no old plant (the stored hashes pass untouched).

- **Broken limbs** (`WoodyParams::broken`, `woody.rs`). Whether a limb breaks, how
  much of it is left and how far it droops come from a generator of its own,
  seeded by the seed, the branch's number and `BROKEN_SEED`, so every pass and level
  breaks the same limbs and a plant with `broken` 0 draws what it did. The decision
  does not look at shedding, which differs between passes; a shed limb stays shed.
  Only children below the last level break (`b.level + 1 < p.levels`), never stems or
  twigs. A stub is at least three times as long as its collar is thick, so it comes
  out of the wood it leaves. A stub
  (`Branch.broken`) grows its children as if shed: muted, weightless, and left out
  of its forks. `Grower.broken` counts how deep inside a stub the grower is; twigs in
  there push no foliage, so the light passes see the gap, and nothing in there
  raises the widest swing that the sway weights are scaled by. A stub keeps its weight but
  is not in its parent's forks, so it takes no share of the pipe model and is drawn
  at `(radius * 0.62).min(foot * 0.55)`, the forks pass's thickness.
- **Sunk trunks** (`Wood::sink`). `MeshData::tube_sunk` puts one ring `sink` metres
  straight below the first, starts the texture lower by as much, so the bark above
  the ground does not move, and takes the sunk cylinder off the volume. It anchors
  the ring at the ground, so lower levels keep it as they keep a tube's first ring. Callers sink
  only stems: woody `level == 0`, recipe `depth == 0`, the conifer and palm trunks.
  The ring lands in `Plant.wood` too, so the collision capsules follow it down.

## Dead limbs and withered leaves

`WoodyParams::dead` and `withered` (trees and bushes, 0 by default, so old plants and
files are unchanged and the stored hashes hold).

- **Who dies is decided by number**, as broken limbs are: a generator seeded by the
  seed, the branch's number and `DEAD_SEED`, one draw, never from the branch's own
  generator. Only children below the last level die (`b.level + 1 < p.levels`); a
  broken limb doesn't. `dead` is about the share of the crown that dies: each order
  that can die takes `1 − (1 − dead)^(1/(levels − 1))`, a main limb
  `MAIN_LIMB_DEATHS` (0.4) of that.
- **Dieback runs from the top**: an old tree's roots fail first, and what is
  furthest from them dies first, so the lower limbs stay green. Both chances are
  multiplied by `dieback(top)` = 2.5·top^1.5, which averages 1 over the crown.
  `Branch.top` is the limb's place among the branches of its stem (`tn`), and a
  little more or less for what grows from it. It is not the height: a branch's
  height changes between passes as it bends, and the decision must be the same in
  every pass.
- **A dead limb** (`Branch.dead`, inherited) is drawn in the part `dead wood` (smooth
  bark, the bark colour 0.85 of the way to `WEATHERED`) and grows no leaves,
  blossoms, fruits or twig-end organs. It keeps its twigs, bare: an old oak's dead
  top stands above its living crown. It stays in its parent's forks, so its wood
  keeps the thickness it grew alive, and its twigs still push foliage for the light
  passes: the crown took its shape while the limb was alive. Both were tried the
  other way. Muting the dead twigs and leaving them out of the light passes made the
  living wood grow differently (the canopy changed) and lowered the oak's top by up
  to a metre between ages 0.9 and 1.
- **A withered leaf** is decided per leaf by its own generator (`WITHERED_SEED`, the
  branch's number and the leaf's); a second draw from it says whether it is still
  yellow (`STILL_YELLOW`: 0.6 at the foot of the crown, 0.3 at its top). Yellowing
  leaves are the part `yellowing leaves`, their colour `YELLOWING_OWN` (0.75) of the
  way from the species' green to `YELLOWING_LEAF`, folded 0.25 and drooping 0.2 more.
  Brown ones are `dead leaves`: `DEAD_LEAF` brown, `DEAD_LEAF_OWN` (0.2) of the way
  to the species' green, with darker edges, 0.85 as long, 0.8 as wide, folded 0.7
  and drooping 0.6 more. Their weight and drag are those of a green leaf.
- The part names are in `GlowGroup::of` (wood and leaves) and the withered leaf and
  needle parts thin with the leaves at lower levels.
- **Conifers** (`ConiferParams::dead`, `withered`, `conifer.rs`) decide by `fate`, a
  generator of their own per branch (`DEAD_SEED`, `WITHERED_SEED`, ring and branch,
  and sprig or shoot). Withered sprigs take `dieback` of the ring's height up the
  crown, dead branches `conifer_dieback`, the same turned upside down: an old
  conifer's lowest branches die, shaded by those above. Dying from the top as a
  broad-leaved tree does lowered the old spruce's foliage until its crown no longer
  climbed (`a_sapling_is_not_a_small_old_tree`); sparing the top fifth was not
  enough. A dead
  branch is drawn in `dead wood` (`old_age`: smooth bark weathered grey) with its
  sprigs, tufts, single needles and cones muted; a pine's dead limb keeps its shoots
  as grey twigs. The muting is set back to `unseen` before each shoot, or one dead
  limb's mute carried onto the next shoot's twig. `gaps` is the older, separate
  shade death of the lower crown and still draws in `bark`, so old files grow what
  they did. A withered sprig or tuft is the part `dead needles` (the needle texture
  `RUST_SHARE` of the way to `RUST`); on the Scots pine's full level a withered
  shoot's single needles stay in `needles` and take the yellowing and dead shades
  (`Brush::withered`), drawing the same numbers.
- **Palms** (`PalmParams::withered`) add to `YELLOWING`, the oldest tenth of the
  living fronds that is always yellowing (`old fronds`); an old palm's crown yellows
  from below.
- `a_very_old_tree_dies_back_from_the_top` holds it: the oak at 1 has dead wood and
  10–40% of its leaf area withered (yellowing and brown), sitting higher than the
  green leaves, the yellowing ones yellow; at 0.7 neither.
  `an_old_conifer_dies_back_and_an_old_palm_yellows` does the same for the spruce
  and the Scots pine (its tuft level), with the dead wood lower than the needles and
  the withered sprigs higher, and holds the date palm's yellowing share at 1
  to at least 1.8 times that at 0.7.

## Age

`src/plant/age.rs`. Trees, bushes, conifers and palms carry a `Growth`: an `age` (0
a sapling, 1 a very old plant), the age their own parameters describe (`mature`, 0.7
for every preset: a tree is mature at about seven tenths of its life) and a list of
`AgeRange`s, each a path into the kind's parameters with a value for a sapling and
one for a very old plant. `PlantParams::aged(seed)` moves every ranged number from
the sapling's value through the plant's own value at maturity to the old one, and
`generate` grows that plant. The rest is the grower's: a sapling's thin trunk bends
further in the wind, an old crown shades itself and sheds more.

- **Old plants are unchanged.** At `age == mature` `aged` returns the plant as it
  is, so every stored hash holds. It writes `mature = age` into what it returns, so
  aging the plant a `Plant` keeps (`at_lod`, the cards plan) again changes nothing.
  A file without `growth` has no ranges and does not age.
- **Each seed matures at its own age** (`Growth::mature_for`): `mature` ±
  `MATURITY_SPREAD` (0.04) from a generator seeded by the seed and `MATURITY_SEED`.
  The spread fades in over `SPREAD_FADE` (0.1) away from `mature`, so at `mature`
  every seed is the preset (the hashes hold) and the slider has no step there. A
  spread that applied in full a hundredth away made the oak 7% shorter between 0.70
  and 0.69. The panel's slider, the MCP tools and `--age` all still take one number.
- **Ranges are data.** `give_presets_growth` writes them into each preset from rules
  per kind (`tree`, `bush`, `conifer`, `palm`), worked out from the preset's own
  values, then overrides some species by name. A parameter file carries them with
  absolute values, so editing the file changes how that plant ages. Paths are
  checked when a file loads (`check_growth`); a range on a whole number rounds it.
- **`curve`** bends the sapling half of a range: 2 on trunk radius (elastic
  similarity, r ∝ h^1.5, with height growing evenly with age), 3 on fruit, flower,
  cone and coconut counts (`JUVENILE`: nothing for years, then slowly). **`late`**
  bends the old half. At 1 or more it is a power: 1.5 on broken limbs, 2.5 on `dead`
  and 3 on `withered` (hardly any until near 1). Below 1 it slows down: the share
  of the change done is `1 − (1 − t)^(1/late)`, as fast as 1/late times the even pace
  at maturity and not at all at 1. A file without `late` reads 1, a straight old
  half. A power below 1 (t^0.4) was tried for the height and dropped: it is
  infinitely steep at maturity, and the oak grew 8% between 0.70 and 0.71.
- **A tree never stops growing.** Height (old 1.15 times the preset's) slows with
  `SLOWING` (0.5): it goes on at about the pace it grew up at (0.8 of it, held by
  `height_grows_on_past_maturity_ever_more_slowly`) and adds little near 1. The
  crown's ranges (levels, ramify, branch length, start and angle, taper, upward) slow
  with `CROWN_SLOWING` (0.7), more evenly, so the new order keeps lengthening
  through old age. The trunk radius is straight to 2.4 times the preset's: trunks
  thicken a ring a year whatever the height does. The oak's whole height (crown top)
  grows by about 45% from 0.7 to 1 (`an_old_tree_grows_on`: taller and thicker at
  every tenth, 1.25 times as tall and twice the triangles at 1). Whole-number steps
  in the crown make that top noisy: it can drop by a few centimetres over a
  hundredth just past 0.7.
- **More side branches** (`WoodyParams::ramify`, default 1, `x * 1.0` keeps the old
  count bit for bit): multiplies the branch count of every branch but the stems, so
  the limbs off the trunk keep their number and places. Old trees 1.35, bushes 1.25.
- **Organs age too** (`organs()` in `age.rs`, for trees and bushes, only for an
  organ that is on). A sapling's twig ends, strings, thorns and bristles are
  `young` (0.3 tree, 0.5 bush) of their size, a twig end no longer than a fifth of
  the sapling's height; borne twig ends (not clubs or curls) and strings come in with
  `JUVENILE`. The sapling's leaves are capped the same way. Before that, the Lantern
  tree's sapling stood under a lantern bigger than itself, the Finger sapling was two
  clubs on a stick and the Glassleaf's was a heap of three metre-long leaves.
- **Age 1 is very old.** `stage()` names the panel's stretches: sapling under 0.1,
  young under 0.45, mature under 0.8, old under 0.92, very old above. Bark goes to
  2.2 times the preset's, shed 1.6 times, broken limbs to at least 0.1, dead to
  0.25, withered to 0.25, leaf density 1.1 times. A conifer's dead goes to 0.15 and
  withered to 0.2, a palm's withered to 0.25, all held back to great age (`late`
  2.5 and 3). The old-pine shape (`"Scots pine" | "Pine"`) applies only to a
  `ConiferHabit::Pine`: the ringed Pine preset, stretched the same way, became a
  wheel of long bare spokes. Tried and dropped: lowering
  `wood.strength` for thicker old limbs (strength is only a lower limit and changed
  nothing you could see); `dead` as a chance per limb at every order (0.3 compounded
  over three orders killed two thirds of the crown).
- **`levels` keeps its fraction.** For a tree or bush, 2.4 levels becomes 3 levels
  with `WoodyParams::shoots` 0.4: the last order exists and is short. An order comes
  out once its fraction reaches `FIRST_SHOOT` (0.1, the shortest shoot the grower
  draws); before that rule a new order came out as a crowd of stubs a hundredth past
  maturity and the triangles grew by half at once. In `woody.rs` a child of the
  last order is drawn `shoots` as long (at least `SHORTEST_SHOOT`), but which twigs
  exist is still decided on the full length (`nominal`), and the twig keeps
  shoots^¼ of the leaves its full length would carry (`leaf_nodes`), so a new order
  does not strip the crown. With √shoots the oak's leaf area over its height squared
  fell by a quarter just after a new order. `shoots` 1 multiplies by nothing.
- **What stays from one age to the next.** Height and most ranges are continuous
  and change no random draws, so the trunk and limbs keep their places. Whole
  numbers step: at each new order of branches the crown gets a little denser and the
  branches of the order before it shift, because a branch that stops being the last
  order draws a different number of segments; `ramify` steps the same way. A
  conifer gains rings (`whorls`) and a palm fronds one at a time, each a small jump.
  `branches` and `stems` are not ranged for trees, so the limbs stay where they are.
- **Old trees gain an order of branches** (`levels` old = own + 1). Leaves are
  absolute in size, so without it an old crown was the same twigs spread over a
  bigger tree and read sparse. It costs triangles: the oak goes from about 8 000 at
  0.7 to 20 000 at 1.
- What was tried: a linear trunk radius made a stout tree by age 0.15; a leaf count
  by twig length thinned the crown to two leaves a twig just past each new order;
  shedding at 1.8 times the preset's left the old oak thinner than the mature one.
- `a_sapling_is_not_a_small_old_tree` holds the shapes: taller and heavier at every
  step, broad-leaved crowns widening by at least 1.4, spruces and palms narrowing
  as much, a pine ending no narrower than its sapling (its old crown spreads into a
  broad top: crown base +0.12, limbs 1.7 times as long, upper limbs nearly as long
  as the lower, fewer rings), a conifer's needles moving up by at least a tenth of the height,
  saplings at least 1.5 times as slender, nothing borne by a sapling.
  `every_age_holds_together` grows every aging preset at `VERDANT_AGES` (0, 0.2, 1)
  and checks floating parts and its last level.

## Seasons

`plant/season.rs`. `Seasons` sits beside `look` on every parameter struct (not inside
`PlantLook`: presets carry their autumn colours, and a look that is not default
counts as styled). `Season::Summer` is the default and changes nothing.

- **Laid on afterwards.** No generator reads the season. `generate` grows the summer
  plant, shades the crown with the summer leaves, then `Plant::lay_season` repaints
  or drops parts by name (`Seasons::change`); `at_lod` does the same per level. The
  height, wind response, glow, tint and shade come from the summer plant, so every
  part that stays is the same mesh to the bit. That is the point: the export of the
  seasons shares one buffer. Do not let a season reach the growers or the per-vertex
  data (a tint, a sway weight, the height that `bake_bend` divides by), or it breaks.
- **Cards** are laid from the summer parts; `cards::lay` gives the season's textures
  to the atlas sources and leaves the dropped parts' triangles out of the bake.
- **Voxels** pick their cells and their palette slots from the summer colours, and
  only the slot colours are the season's mean (`Source::season`, `Fill::turned`).
  Quantising the season's colours directly gave other slots, other texture
  coordinates, and a buffer that could not be shared. What the season takes off
  gives the season's colour nothing (`Seasonal::Gone`, `Fill::turned_weight`): a
  bare plant's voxels take the colour of the bark in them, or the plant's bark where
  there is none, and an autumn cherry's voxels no pink of its blossoms. Dropping a
  bare plant's voxels was tried first and was wrong: at a voxel level the clusters'
  branches are not drawn, the voxels stand for them, and the far level was a trunk
  with stubs (a larch a bare pole) next to the bare branches of the card level.
- **Crown shade** of every level is the summer crown's: `generate` keeps it in
  `Plant::summer_crown` before laying the season, so `at_lod` never grows the
  summer plant again. `Plant::season_took` names the parts the season took off; the
  panel keeps their Glow and Look controls with it.
- **Mass** is weighed again (`weigh`) after the season on the full plant; lower levels
  take the full plant's as before.
- `export::write_seasons` matches each season's parts to the summer's in order by
  name and `MeshData::same_vertices`, and fails rather than write a file that
  would not fit the buffer. `glb_levels` and the season export share `gltf()`; a
  `.glb`'s binary chunk and its JSON, but for the `seasons` the stored spec now
  carries, are what they were (checked against main for eight plants: the oak with
  cards and voxels, the Lantern tree with collision, a berry bush with crown shade,
  the Glassleaf tree, a carded spruce, a recipe with wind as colour, a tulip). Unused
  accessors (the parts a season took off) stay in the autumn and winter files; a
  validator notes them and that is all.
- Tests: `seasons_change_colours_and_take_parts_off_never_the_shape` (every preset,
  four levels with cards and voxels: what goes, what stays, which fruit stays, herbs
  dried), `bare_plants_hold_together` (with a voxel level),
  `seasons_share_one_buffer`. With the season added, the stored preset hashes on this
  machine were the same as main's, line for line.
- Autumn takes the blossoms off (flower group), on trees and herbs: a cherry in
  blossom or a tulip in flower among turned leaves looked wrong. The default winter
  colour of herbs is a dark straw brown: the first, paler one (0.6, 0.52, 0.38) read
  silvery white on tulip leaves and ferns in the day scene.
- Not done: spring (fresh leaves, blossom), snow, marcescent leaves (young beech and
  oak keep brown leaves through winter), and leaves varying in colour across one
  crown: a part has one picture, and splitting it would change the geometry.

## Hedges

`plant/hedge.rs`, `WoodyParams::clip` (`ClipShape::Off` by default: an unclipped
plant runs the old code path, `walk` with the branch's own length, and the stored
hashes hold).

- **Cut by halving.** `grow` walks a branch as before, inside a closure (`walk`) that
  draws the same numbers however long the branch is. With `Shears`, walks on clones
  of the branch's generator halve the length (`CUTS`, 10 times) until every joint past
  the foot lies inside the body less `inset` (a third of a leaf card), then the branch
  is walked for real. A cut branch is at least `SHORTEST_CUT`. The cut differs between
  passes (sag, light), which is safe: it changes no count of children or of draws on
  anything but the twig's own generator.
- **What grows from a cut branch keeps its length.** Children use `b.length` (the
  uncut length), so they reach the surface and are cut in turn; a cut twig keeps
  `leaf_nodes(b)` of its uncut length, its leaves crowded on the stub. That is the
  dense skin. Organs along a branch use the cut length.
- **Stems stand clear of the surface.** A stem on the edge of the body, or leaning out
  of it, was cut back to centimetres and its limbs left it at the ground:
  `bush_stems_lean_with_the_plant_and_do_not_swing` counts anything under 2% of the
  height as a stem and found it swinging. The row ends `Shears::room` inside the
  ends, and a stem's lean is cut by 0.6 until its point twice `room` below the top
  is inside by half of that (tested at 0.9 of the height, the top's own margin ruled
  out every lean and all stems stood upright). `branch_start` 0.06 on the presets
  keeps limbs off the ground.
- **Inset.** The wood ends a third of a leaf card inside the body, at most half of
  the top's half width (or a narrow body would hold no wood), 0.02 m on a plant
  without leaves. A cut shoot is at least three times as long as its collar is
  thick, as a broken limb is, so it comes out of the wood it leaves.
- **Stiff wood.** With the first presets' flexibility (1.1, the Privet bush's; shrubs
  start from 1.5) the privet hedge's bark was drawn
  out by 0.25 at most in wind 2.5 (`limbs_are_not_drawn_out_in_wind` allows 0.2): the
  leaves of a full shoot weigh on a stub. The presets use 0.35, and a clipped hedge
  barely moves in wind anyway.
- **Leaves on the skin.** `foliage` takes the body's normal as the outward direction,
  flattens a leaf pointing out of the body by `FLATTEN`, and shades leaves away from
  `Shears::core` (the middle of the body) instead of the crown centre. The leaves of
  the sides stand upright, so their floor is raised by half the card's width; at
  0.02 the full level's leaves reached 8 cm under the ground.
- **Leaves at lower levels.** A bush's leaves grow up to threefold at a lower level
  (no `LONGEST_LEAF`); on a hedge the lowest level stood a metre out of its body.
  A clipped plant's leaves are grown to `CLIPPED_LEAF_GROWTH` (1.6) of their card at
  most.
- **Triangles.** Wood is most of a hedge: the first privet hedge (ramify 2, leaf cards
  of 0.16 m) was 145 000 triangles at full detail, 60 000 of them bark at a later try.
  The presets (`levels` 3, `ramify` 1.3, cards of 0.2 and 0.24 m) are about 77 000 and
  75 000; a single Privet bush is 70 000. Two orders with more side shoots were worse:
  twigs keep the leaves (and so the joints) of their uncut length.
- **Leafy to the ground.** With the shrubs' round crown (`crown_taper` 0, the lowest
  limbs shortest) and the first presets' limbs leaving at 55° (`upward` 0.4 and
  0.45), the lower third of both
  hedges was bare stems under a leafy box, a row of standards rather than a hedge.
  A conical crown (`crown_taper` 1, the lowest limbs longest) with limbs leaving at 65°
  and `upward` 0.15 reaches the lower sides, and costs fewer triangles.
- **Seen and left:** in winter the hornbeam is a row of bare stems with short twigs;
  the cut stubs are too fine to show the body, and a real one would keep its brown
  leaves. The voxel level is scattered cubes, as on every bush.
- **Age.** A hedge's `stems` and `stem_spread` do not age (a row is planted at once);
  its height goes from 0.35 to 1.1 of its own and `clip.width` from 0.5 to 1.2.
  These ranges are written into the bush presets that are clipped
  (`give_presets_growth`); a tree or bush clipped in the panel or a file keeps the
  ranges of its unclipped preset. A body shorter than it is wide is as long as wide.
- **Tests**: `a_hedge_is_clipped_to_one_body` (nothing but leaves outside the body,
  no leaf under the ground, lower levels' leaves within two cards of it, and leaves
  near the surface over 90% of 20 cm cells of both sides and the top),
  `a_young_hedge_is_lower_and_narrower`, `files_from_before_hedges_grow_what_they_did`,
  the unit tests in `hedge.rs`, and every test that walks the presets.

## Aspen to nettle

Nine more native species (eight new presets), appended so every old preset keeps its number: trees Aspen,
White willow, Goat willow; bushes Alder buckthorn, Guelder rose, Sea buckthorn,
Periwinkle; the flower Stinging nettle. Bracken was already a fern preset. The
`Willow` preset is a weeping willow and stays as it is.

- **`WoodyParams::leaf_flutter`** (default 1) multiplies the woody grower's
  `WindResponse::flutter` and nothing else: no mesh, no random number. `x * 1.0`
  keeps every old plant bit for bit. The aspen's is 2.5. Its trembling was not
  looked at in motion (screenshots are one moment); the float tests ran with it.
- **`FlowerParams::leaf_span`** (default 0.55) is the number that was written into
  `flower.rs`: stem leaves sit from 0.12 up to 0.12 + span of the stem. The same
  constant read from a field gives the same bits; the stored hashes of every old
  flower held. With 0.55 the nettle's top third was a bare pole; it uses 0.82.
- **Periwinkle is a bush** (an evergreen subshrub: 0.2 m, 20 stems spread 85°,
  limbs at 65° and `upward` -1.3, so the stems lie out flat as a mat), the nettle a
  flower (its flower heads are fine petals hanging, `cup` -1). For them the panel's
  bush sliders were widened (height from 0.1, trunk radius from 0.003, up to 20
  stems, stem spread to 85°) and the flower's cup to -1; widening a slider changes
  no preset.
- **Small bushes and lower levels.** A bush's leaves grow up to threefold at a
  lower level, with no cap. Periwinkle at 0.15 m with 0.06 m cards reached 0.37 m
  at level 5 (`levels_of_detail_are_the_same_plant_with_less` allows 1.25 × the
  height + 5 cm); at 0.2 m with 0.045 m cards it passes. The alder buckthorn's
  voxels were drawn out by p95 0.106 on seed 28 with the bushes' flexibility 1.5
  (berries weigh on its twigs); at 1.1 all 40 seeds pass.
- **The sea buckthorn's berries** at 0.012 m in clusters of 12 made its level 2 bark
  (seed 5, six levels) lose 1.008e-4 of its area when optimized again, over the
  1e-4 that `every_level_is_optimized_for_the_graphics_card` allows: a seam welded
  a second time. At 0.01 m in clusters of 10 it passes; the test was left as it is.
- **What the first versions looked like**, seen in close-ups, autumn, winter and
  level 3: the white willow was a narrow sapling of fishbone sprays (now 11 limbs
  from 0.2 of the trunk at 48°, `upward` 0.25, denser and darker silver leaves);
  the goat willow was sparse; the periwinkle a spider of upright whips.
- Checked over seeds 1-40 at six levels and six ages (floating, levels, cards,
  voxels, wind stretch, seasons, ages), and the default suite.
- **`LeafShape::Nettle`**: heart-shaped foot (a notch either side of the stalk,
  which runs into the blade past it), a long point, coarse teeth, three veins from
  the foot, and stinging hairs drawn into the texture (`stinging_hairs`, pale
  streaks pointing to the tip). Only the panel's list (`LEAVES`) has it, so random
  recipes draw what they did. `leaf()` adds the hairs to the colour and height only
  for this shape: an old leaf's texel is computed exactly as before.
- **Flower tassels and stinging hairs** (`FlowerParams::tassels`, `tassel_color`,
  `hairs`, all off by default). A tassel is a knotted tube from the stem's axis at
  the joint of an upper leaf (`t` ≥ 0.3), two to a leaf, out and then down, with the
  joint's sway and phase; the part `tassels` is in the flower group, so autumn takes
  it off like blossoms (the seasons test's blossom lists name it). Hairs are slivers
  (the part `hairs`, `organs::sliver`) from the stem's axis at every joint, as the
  woody fringe's bristles are. Both draw their numbers from the stem's generator
  after everything else of the stem, so a flower without them draws what it did.
- **A rim on a flower head** (`WoodyParams::flower_rim`, 0 by default: `umbel`
  returns through the old loop). Above 0 the florets beyond `RIM` (0.8 of the head's
  radius) are larger by that share, face up and out, and stay in `umbels` in the
  petal colour; the ones inside are smaller and go to the part `centres` (unused by
  woody plants until then, already in the flower group and the season lists), in the
  centre colour. No random number is drawn. The guelder rose uses 0.7.
- The periwinkle keeps the plain `Ovate` card: its leaves are smooth-edged in
  nature too.
- Seen and left: the goat willow carries no catkins (summer); the sea buckthorn's
  leaves in sprays of seven read a little like a pinnate leaf; stinging hairs on
  the stem are 2 to 4 mm and show only up close.

## Remains

`plant/remains.rs`. Off by default (`Remains::Standing`); a standing plant ignores
`cut`, `face`, `years` and `thinnest`, and no old plant changes.

- The plant grows standing, cards and voxels off, and is cut after simplify, glow
  and tint, while the tubes still say where every ring is (`MeshData::tube_layout`).
  `compact` and `optimize` forget them, so everything that needs rings (the crush,
  `Break`) runs before the split at the cut.
- `Pose` is worked out on the full level and handed to every lower one through
  `Plant.pose`: where the log lies, the standing height (lower levels grow their
  leaves as the standing plant does) and the remains' own height (the cleanup's
  touching distance). A lower level that worked out its own pose would lie elsewhere.
- The way it falls comes from its own generator (`REMAINS_SEED`); the roll is the one
  of twelve that brings the weight of the wood lowest.
- The trunk's foot is set for the coarsest ring, six faces, and the ground clip at
  `-bury` takes off what a finer ring has below that. Set for the true circle, a
  coarse level's foot stood above the ground and its whole log was taken away.
- `Crush` moves every vertex and ring centre of what falls into a layer on the ground
  by how thin its wood is. It moves nothing on a triangle that reaches below the cut,
  so a felled tree's stump is the stump on its own to the vertex.
- `Break` cuts thin wood between rings, where the radius crosses `thinnest`, so every
  level breaks a limb at the same place; cutting at the first thin ring made coarse
  levels a metre longer.
- The cleanup (`grounded`) is the tests' float test. Its touching distance goes by
  the height of what is left, so it runs again until nothing more goes; measured
  before taking things away, it kept a stub the tests found floating. Leaves rest on
  the stump only through twigs, not the trunk: a coarse willow's big leaves touch
  the stump from above.

## Recipes

`src/plant/recipe.rs`: the eighth kind, a plant described by data. A recipe is a list
of `AxisRule`s; each says how one stem grows and holds `Attach` rules for what grows on
it (a further axis rule, a leaf or an organ), where and how many. The first rule is the
stems'. A rule may name itself.

- **Its own grower.** It borrows `Load`, `Weight`, the wind and drag constants, organs,
  bark, flesh and strands from `woody.rs` and `organs.rs`, which made a few of their
  items `pub(super)`, and runs three passes (weights, swing, final). Nothing in
  `woody.rs` changed what it does.
- **Limits.** Counts are capped (`MOST_RULES`, `MOST_ATTACHMENTS`, `DEEPEST`,
  `MOST_STEMS`, `MOST_AXES`, `MOST_MEMBERS`, `MOST_AT_A_POINT`), and on top of them one
  budget, `MOST_COST`, about triangles at full detail. Axes, leaves, organs and skins
  (hairs, thorns, beards) draw on it in the order they are grown, at full detail's
  numbers whatever the level, so every level leaves out the same things. Skin density is
  cut to what is left. Without the budget, recipes with hairs on hundreds of twigs made
  millions of triangles and the random test ran for over ten hours.
- **One part name, several materials.** Each axis rule has its own bark colour.
  `Builder::split` (on for recipes only) keeps parts of one name and different
  materials apart, and the export finds a material by name and material. Off, a name
  keeps the material it was first given, as before.
- **Rules the float test forced:**
  - A leaf or organ whose far end stays inside the wood it grows from is not grown
    (`shows`, with `outer` and `ahead`).
  - No stretch between two joints is longer than `LONGEST_STEP` (0.1 m). The wind's
    lean depends on a vertex's height, so a part fixed between two far-apart joints
    drifted off them by about the square of the stretch.
  - A joint swings no further than its height above the ground (`GROUND_HOLD`). A
    runner heading into the ground trails along it, with the slope set on a unit
    heading: normalizing after setting the slope made the step steeper again.
  - A twig that stays wholly inside the wood it leaves, padded by how far what it
    carries reaches (`carried_reach`), is grown muted. Each child gets the parent's
    wood as an `Around` (rings of joint and radius, with balls at the joints and the
    cap cone), and `Around::holds` tests the child's path against it. The twigs around
    it held it at full detail; a lower level left them out and it hung inside the wood
    touching nothing. A twig with a skin or axes of its own is never sealed.
  - A bead is at least 3.5 times as wide as its string is thick
    (`organs.rs`, beards). A 3 cm string hid 3 cm beads, and the float test's `buried`
    rule only counts bark.
- **A glow needs a pattern.** `Glow::default()` has `pattern: Off`, so a colour and a
  strength alone light nothing. `lit()` in the presets sets `Whole`; the first four
  glowing recipe presets were dark at night until it did.
- **A crease in a turned shape is a point given twice** in its outline
  (`MeshData::lathe` draws no triangles between two equal rows). The cap's rim was
  smoothed over, and its sides' normals pointed down the stalk
  (`solid_parts_face_outwards`). No organ of an old preset has a repeated point.
- **Random recipes pick from the first nine skins** (`RANDOM_SKINS`): a skin added
  to `BarkStyle::ALL` later (`Fluted`, the hornbeam's) would change how many numbers
  a random recipe draws and with it every random recipe. Add new skins at the end of
  `ALL` and leave the count alone.
- **Random recipes** (`RecipeParams::random`, also the panel's "random recipe" button)
  are drawn from the panel's ranges. `random_recipes_hold_together` grows 20 of them
  (about 40 s) at two details, four levels, still air and two moments of wind.
  `VERDANT_RECIPES=n` grows more: 60 pass in 2.3 minutes. A failure names the recipe
  number; `probe` with `random K` shows it and `recipe_dump` with `RECIPE=K` writes it
  as a parameter file for `view --params`.
- **Tests**: `recipe_files_load_and_grow` (a hand-written file, its round trip, the
  float test), `random_recipes_hold_together`, and the eight presets in every test that
  goes through `all_plants` and in the stored hashes.

## Shaders

- The shadow and depth prepass has no vertex normals. `plant_prepass.wesl` must not
  require `VERTEX_NORMALS` for the wind, or shadows stop following the plants.
- The wind in `tests/generate.rs` (`wind_offset`) mirrors `assets/shaders/wind.wesl`.
  Change both together.
- The shader lowers a leaning stem so that it turns and does not stretch. With sway
  offsets of tens of centimetres that term pulled willow whips off their branches, so
  for plants with `WindResponse::limbs` it uses the lean alone. Grass and flowers need
  the whole offset there (seed heads came off without it), hence the per-plant switch
  (`wind.shape.x`).
- That lowering is an arc that keeps the stem's length: the offset over the height is
  the angle, up to `STEEPEST` (0.5, a stem leaning about 57° from upright), and the stem
  runs straight on from there. The first version lowered by offset²/2h without a limit:
  grass in wind 2.5 was pressed flat, drawn out to several times its length and pushed
  under the ground on some seeds. Any new formula must hold for an offset larger than
  the height.
- Limbs turn through the limb matrix (`meshdata::Limb`, attributes `_LIMB_DIAGONAL`
  and `_LIMB_ACROSS`, shader locations 10 and 11 added in `WindExtension::specialize`).
  The sway is `w·o − L·o`, linear in `w` and `L`, so a child that starts between two
  joints with the interpolated `w` and `L` stays on its parent. Anything attached must
  take the `Limb` of its joint (`Wind::with_limb`, `TubePoint::limb`), exactly as it
  takes the sway weight and phase; `leaf()` adds its own rows, `Limb::fill` a tube's.
  Kinds without `limbs` leave tubes at zero; their leaves still turn.
- `L·o` is a first-order turn: a stretch still lengthens by about (turn)²/2. For plants
  with `limbs` the sway grows past strength 1 only up to `1 + SWAY_ROOM` (0.6), which
  keeps that small. `limbs_are_not_drawn_out_in_wind` holds p95 under 0.12 and the
  most under 0.2 (measured 0.105 and 0.153, date palm dead fronds).
- WGSL cannot divide a matrix by a scalar; multiply by the reciprocal. Shader errors
  only show at run time: render once after any shader change.
- The wind's clock is `globals.time`, passed into `wind_offset` and `glow_now`. The
  forward pass has it as `bevy_pbr::render::mesh_view_bindings::globals` (binding 11);
  the prepass and shadow passes bind it at group 0 binding 1, which
  `plant_prepass.wesl` declares itself. `update_wind` must never write materials every
  frame: Bevy prepares a changed material again, and thousands of them cost more than
  drawing the plants (the forest ran at 3.6 fps instead of 6.4).

## The forest example

`examples/forest.rs` is one file, built to time levels of detail at scale. What it does
that isn't obvious:

- **Archetypes.** Up to 2000 plants each grow from their own seed; past that it grows
  128 (`--archetypes N`), shared out among the classes (`share`), and every other spot
  places a copy, turned and scaled, sharing meshes and materials. Growing 500 000 trees
  takes about 9 s.
- **Streaming.** `stream` re-spawns plants each time the camera crosses a `CELL`
  (32 m): each plant gets only the levels whose visibility ranges reach within two
  cells (one, or two while crossfading), and nothing past its last level or the haze
  (`Forest.reach`: the taiga draws to `FOG_VISIBILITY * FOG_REACH`, 1800 m, where the
  haze leaves under one 8-bit step of contrast). Bevy keeps at most 65 535 distinct
  `VisibilityRange`s, so ranges are shared per prototype and level, never per plant.
- **The far forest** (`--far M`, taiga 600 m by default, F toggles it). The ground is
  cut into `TILE` (64 m) squares. A tile wholly past `far` whose plants are all
  planted is drawn as one mesh of columns and its plants get no levels at all. A
  column is `FAR_CELL` (2 m) across, 4 m past twice `far`; each prototype keeps a
  `Profile` (1 m bins of the highest point and its colour), and `far_mesh` splats
  every plant's turned and scaled profile into a grid with `SPILL` (8 m) around the
  tile. A column's top is the mean of the tops that land in it, its colour that of the
  highest, times `CROWN_SHADE`; sides only where a neighbour is lower. Lit
  `StandardMaterial` with vertex colours, no shadows. With the highest top the band of
  columns near the horizon came out 14–20 levels darker than the voxel forest it
  replaces: a solid wall hides the bright haze that shows between crowns. Brightening
  the colour (`CROWN_SHADE` 1.0 or 1.4) changed it by under half a level; the mean top
  brings it within 4. Compare with `--at 0,45,700 --look-at 0,15,-500 --count 500000
  --screenshot` against `--far 0`.
- **Voxel bricks** (`src/bricks.rs`, the voxels mode's default; `B` and
  `--no-bricks` switch them off). The last level of every prototype with voxels is
  drawn without triangles or entities: compute passes trace its 4×4×4 bricks per
  pixel into a 64-bit buffer (depth above colour, `atomicMax`), and a full-screen pass
  writes colour and depth after the opaque meshes. The far columns are off while
  bricks are on. Traps:
  - Metal's 64-bit atomics are min and max only, with no return value: the buffer can't
    be read with `atomicLoad`. The occlusion pass binds it again, read-only, as pairs
    of words.
  - A buffer bound for writing in a dispatch can't also drive that dispatch: the
    counter is copied into a separate indirect buffer.
  - WGSL reserves `set`, `from` and `to` as names. Two entry points that call one
    function naming two textures both need both bound, so the occlusion pass has one
    entry point per depth texture kind.
  - Storage bindings need `*_sized(false, None)` layouts: the typed ones take the
    element type's size as the minimum binding size.
  - Without the occlusion bands the horizon was traced about a hundred times over.
    Coarser bricks (`--brick-detail 2`, `4`) were slower, not faster: one thread per
    brick walks every pixel the brick covers, and a few large bricks hold up their
    whole SIMD group.
  - Lighting copies Bevy's for the cubes (transmission 0.3, GGX at roughness 0.8,
    ambient reflection). Lambert alone was 10 levels too green.
- **Profiling.** `--profile` flies from the forest's edge into it for at most 600 m
  (`--seconds`, `--modes`). Each row adds `far MB` (the columns' vertex and index
  bytes), `p5 ms` and a line of plants and triangles in view per level and for the
  columns, averaged over the flight. The `tally` system counts them on every eighth
  frame: on every frame it took about 3 ms at 500 000 trees. Metal gives wgpu no
  timestamps, so there is no GPU time. `--frame-log PATH` writes every frame of every
  flight (flight, seconds into it, clock seconds, frame ms, triangles): repeat a mode
  in `--modes` to fly the same path again and see what drifts. A profile grows only
  the modes it flies and a picture only its own (`Config::modes`); a window and
  `--compare` grow all three.
- **A headless run waits for the GPU** (`wait_for_gpu`, before the render graph, for
  everything submitted so far). A window's swapchain holds the CPU back; without one
  nothing does, and when the GPU is the slower of the two the frames queue up to
  wgpu's limit of 4096 Metal command buffers. That queue was the "fixed 3.5 GB of
  graphics memory" this file used to list as unexplained (it appeared at about 800
  plants because that is where the GPU fell behind): 2 GB of pooled command buffer
  storage and 0.4 GB of `MTLResourceList`, growing over the first minutes. It also
  made the frame times those of the CPU, with hitches of 100 ms where the queue
  filled. With the wait the same flight is 6 ms shorter at the median and has no
  frame over 55 ms. `heap -s PID | grep CommandBuffer` shows the queue: about a
  hundred live buffers is right, thousands is this.
- **How steady it is** (taiga, 500 000 trees, voxels, 1920×1080, 4 samples, a quiet
  M5 Air): ten flights of 60 s over the same path gave p50 47.2 ms in the first
  minute and 50.3 to 52.3 after it (the Air has no fan), p99 51 to 62, the worst
  frame of the ten minutes 76 ms and none over twice the median. Memory
  (`phys_footprint`) was 3.5 GB for the first three minutes, then 2.53 GB, and rose
  16 MB over the next six with the last three flights level: nothing leaks. The drop
  is the allocator handing back what growing freed, when it chooses to.
- **Timing on a busy machine.** Other builds and Spotlight move p50 by a factor of two
  between runs. Compare `p5 ms` (the frames nothing got in the way of), from runs of
  the two versions taken in turn, several rounds, and take the best of each. Under a
  load average of 100 even that is good to about 2 ms. Shaders load at run time from
  this checkout's `assets/` by an absolute path, so `BEVY_ASSET_ROOT` changes nothing
  (a comparison made that way compared the new shaders with themselves). `--assets
  DIR` loads them from a copy instead: old shaders against new from the same binary.
- **One level at a time.** `--only N` draws only level N, in its own band of distance,
  with no columns; `--only none` draws no plants. `--msaa 1|2|4` sets the samples per
  pixel (4 by default).
- **Where the time goes** (taiga, 500 000 trees, voxels, M5 Air, 1920×1080): GPU-bound,
  the render thread waits on Metal's command buffer. 12.5M of 26.6M triangles come
  from about 1000 plants (levels 0 and 1). `--bias 0.25` runs at about 20 fps;
  `--archetypes 16` changes nothing. Best frames per level, in ms, with the 3 ms of
  counting still in them:

  | Level | Whole | No foliage quads | No bark | 1 sample |
  |---|---|---|---|---|
  | none | 5.9 | | | |
  | 0, full | 18.6 | 7.8 | 15.5 | 12.1 |
  | 1, plain | 27 | 7.9 | 25.7 | 21.4 |
  | 2, cards | 20.8 | 8.1 | 15.8 | 16.0 |
  | 3, bricks | 17.2 | | | |

  The needle and card quads are 60 to 80% of each mesh level, the bark 1 to 5 ms.
  Level 1 at 320×180 still takes 17.1 ms (7.8 without needles): about half of the
  needles' cost is per triangle and half is filling 4 samples. Of the bricks' 17.2 ms
  the trace is 11.7, the tree culling 0.6, the occlusion tiles 1.0 and the resolve
  1.2; without the occlusion bands it is 43.
- **What did not make the near levels faster** (each tried and measured at 500 000
  trees, none kept):
  - Unlit needles, opaque needles (no alpha test) and no wind: no change. The cost is
    not the shading, the texture or the wind's arithmetic.
  - Smaller vertices (normals, UVs, colours and indices packed to 16 bits): no change.
    Packing the positions too makes the trees vanish: Bevy 0.20.1's
    `Mesh::take_gpu_data` recomputes the bounds from the vertex values and gets none
    for packed positions, so a mesh kept only in the render world loses its bounds. A
    run that comes out three times faster has probably stopped drawing something:
    look at a picture before believing a number.
  - A depth prepass with the main pass drawn at equal depth: slower (level 1's best
    frames 27.1 → 45.6 ms, 21.4 → 43.1 at 1 sample). The needles are drawn twice and
    the GPU already hides what it can per tile. It also needs the same flutter in
    both passes (normals in the prepass, `@invariant` positions) or leaves show white
    holes, and opaque bark cannot dither in a prepass that has no fragment shader.
  - Bevy's occlusion culling of whole trees: slower.
- **Shadow proxies** (`--shadow-proxy`, H cycles off / every level / proxy). Every
  plant within `SHADOW_REACH` (the last cascade's 250 m, plus the streaming margin)
  gets a copy of its voxels mode's last level (a plain last level for kinds without
  voxels) on render layer `PROXY_LAYER`. The sun's `RenderLayers` hold layers 0 and 1
  and the camera's only 0, so Bevy draws the copy into the shadow maps and nowhere
  else; the levels drawn get `NotShadowCaster`. `PROXY_BIT` marks the variant grown
  for it and the plants that have one spawned. Things learnt:
  - A proxy where the crown is shades the crown: every needle inside a cube lies
    behind the cube's sunward face. The taiga came out 6 levels of 255 darker than
    with every level casting. `--proxy-push` (default `PROXY_PUSH`, 1 m) moves the
    copy along the sun's rays. Seen from the sun its shadow falls where it did, and
    the sunlit needles at the crown's edge come out in front of it. Errors against
    every level casting (2000 trees, as in "Measuring a switch", over the forest
    below the horizon; two runs of one setting differ by 0):

    | Shadows | Mean | RMS | Strong |
    |---|---|---|---|
    | none | +12.1 | 16.9 | 13.5% |
    | proxy, no push | −6.3 | 11.9 | 6.5% |
    | proxy, 0.5 m | −3.2 | 9.2 | 3.6% |
    | proxy, 1 m | −0.6 | 8.5 | 2.9% |
    | proxy, 2 m | +2.2 | 9.9 | 4.2% |

    Looking down at 45° into the gaps (`--at 0,40,60 --look-at 0,0,0`), 1 m gives
    −0.1, 11.1 and 5.7% against none's +21.5, 28.6 and 34.6%. Under a closed canopy
    both are equally dark.
  - Cost (taiga, 500 000 trees, voxels, a machine under a load of 50 to 185, so
    good to tens of milliseconds; best of three rounds taken in turn): p5 / p50 ms

    | Shadows | p5 | p50 |
    |---|---|---|
    | off | 61 | 84 |
    | every level | 210 | 395 |
    | proxy | 106 | 198 |
    | proxy, `--shadow-filter hardware` | 105 | 155 |
    | every level, hardware | 198 | 354 |

    About 18 000 proxies with 15M triangles are spawned. With `--only none` (no
    plants drawn) the proxies alone cost about 20 ms and no less with `--still`: the
    cost is their triangles, not the wind. The rest of what proxy shadows cost is
    receiving them: every needle fragment samples the cascades. The hardware 2×2
    filter moves the error by 0.1 to 0.2 RMS.
  - **Far proxies** (`--proxy-far`, default `PROXY_FAR` 60 m; `--proxy-copy`). Past
    the split a plant casts with a coarser copy of its bricks (`Bricks::levels`, cells
    2 or 4 times the voxels'), built by `brick_cubes` as still cubes (no wind) in one
    plain `StandardMaterial`; plants without bricks (the understory) cast nothing
    there. The push is scaled by the copy's cell size: with the 1 m push a copy 1
    split at 60 m came out 1.9 levels dark and copy 2 4.2, with it 0.7 and 1.7.
    Errors against every level casting, aerial view / looking down:

    | Split | RMS | Strong | RMS down | Strong down |
    |---|---|---|---|---|
    | none | 8.5 | 2.9% | 11.1 | 5.7% |
    | 30 m, copy 1 | 11.2 | 5.4% | 14.0 | 8.8% |
    | 60 m, copy 1 | 9.7 | 4.1% | 11.1 | 5.8% |
    | 60 m, copy 2 | 10.8 | 5.2% | 11.2 | 5.9% |

    Cost (500 000 trees, alpha to coverage on, load 40 to 155, best of three, p5 /
    p50 ms): no split 174 / 280 with 15M shadow triangles, copy 1 155 / 239 with 4M,
    copy 2 129 / 265 with 1.8M. Copy 1 is the default for its picture.
  - Not done: fewer or shorter cascades. Proxies have no crossfade and switch from
    near to far only when the camera crosses a `CELL`, so a shadow can change shape
    then.
- **Anti-aliasing of cut-outs.** 4× MSAA smooths triangle edges but not the edges a
  mask cuts out of a needle or card. The forest draws masked materials with alpha to
  coverage (`Grower::coverage`, on with `--msaa 2|4`, off with `--no-coverage`):
  `plant_fragment.wesl` sharpens the alpha to a pixel's width about the cutoff, so
  the covered samples follow the mask's edge (a mip level's blurred alpha would
  thin the needles with distance) and drops pixels it leaves uncovered. Brightness
  moves by 0.5 of 255 or less. It costs about 30 ms a frame at 500 000 trees (p5 74
  → 103, three rounds, the same in each), with or without the drop: the coverage
  itself is the cost on this GPU, not shading empty pixels. Bevy's FXAA on top of the
  samples (on by default, `--no-fxaa`) costs nothing measurable (p5 72.2 → 70.8, p50
  79 → 80). Both are on by default at the user's choice (2026-12-05), for the
  picture: of the four ways, coverage + FXAA came closest to a reference of 36
  samples a pixel (3× the size each way with 4 samples, shrunk in linear light)
  without the bright needle pixels FXAA alone leaves, though FXAA alone was within
  half a level of it in every measure. Luminance RMS against the reference over the
  forest, with the blurred part taken out ("fine"), and under a camera move of a
  third of a pixel in still air (the error in how the picture changes, and the
  share of pixels off by more than 24):

  | Way | Fine, aerial | Fine, looking down | Change error | Off by 24 |
  |---|---|---|---|---|
  | cut-outs | 11.6 | 12.4 | 16.9 | 10.0% |
  | coverage | 11.0 | 10.8 | 14.4 | 8.7% |
  | FXAA | 8.9 | 9.7 | 12.5 | 6.6% |
  | coverage + FXAA | 9.4 | 9.2 | 12.4 | 6.6% |

  Coverage alone also shows its fixed sample pattern as a cross-hatch when
  zoomed. Bevy's shadow prepass cuts an
  alpha-to-coverage material at alpha 0.05, not its cutoff: with `--shadows` the
  cut-outs cast slightly heavier shadows than before. The viewer still cuts.
- **Crossfades are not dithered.** The plant fragment shader never calls
  `visibility_range_dither`, so inside a crossfade band both levels are drawn whole.
  Fixing it changes the pictures in the bands and saves their double drawing.
- **Conifers are cards from level 1.** `grow()` in the example changes a conifer's
  levels (`near`): level 1 draws every branch as cards (`cards: 1`, `keep: 1`), level
  2 every ring (`rings: true`), level 3 stays voxel bricks. The needles were 60 to 80%
  of the plain levels. Triangles in view at 500 000 trees: level 1 from 7.2M to 2.5M,
  level 2 from 5.7M to 1.5M, the whole frame from 18.0M to 8.2M. The atlas is 512
  pixels (`--atlas-size`); 1024 changes the switch errors by under 3%. The whole frame,
  main against this on a quiet machine, both waiting for the GPU, three rounds taken
  in turn: p50 58.0, 59.0 and 67.0 ms before, 46.9, 49.5 and 52.0 after (17 fps to
  21 in the first round; later rounds are warmer). Each level alone was only timed
  under load: level 1 26.9 → 16.1 ms, level 2 15.7 → 12.4.
- **Level 2 is bound by fill now, not triangles.** With ring cards it draws 1.5M
  triangles and still takes two thirds of what 5.7M took. Leaving out the trunk's
  mesh (half of the entities) changes nothing; leaving out the upright view cards
  halves it. One view card per ring is cheaper and leaves rings bare from one side
  (the 1→2 error goes from 8.9 to 9.2, its strong share from 1.2 to 1.7%). Per-branch
  cards with view cards at level 2 give the lowest error (6.2) and are three times
  slower than rings (8.6M triangles).
- **Measuring a switch.** `--level N` draws every plant at level N whatever its
  distance. A grove (`--count 60`) is shot at the distance of a switch (FOV is 45°,
  so a level ends at height / (screen height × 0.828): 2.4, 6.0 and 15.1 tree heights)
  once at each of the two levels, and the pictures are compared over the pixels the
  trees cover: luminance difference after a Gaussian blur of 3 pixels, as RMS (which
  weighs strong changes) and as the share of pixels over 24 of 255 ("strong"). The
  eye catches a blob that changes brightness before it catches needle noise, so the
  blurred number is the one to watch. RMS and strong share:

  | Switch | Before | Now |
  |---|---|---|
  | 0→1 at 65 m | 16.2, 10.8% | 16.9, 13.2% |
  | 1→2 at 160 m | 11.4, 3.1% | 8.9, 1.2% |
  | 2→3 at 380 m | 7.5, 0% | 7.8, 0% |

  Before, the 0→1 error sat on the outlines against the sky (thinned needles change
  the silhouette); now it is inside the crowns, where the cards lack the glints of
  single needles. Ring cards are brighter than the bricks (mean +5 of 255 at 380 m)
  and cover a fifth more pixels there: the next thing to fix at 2→3.
- **Memory** (taiga, 500 000 trees and 250 000 small plants, a voxels profile): 2.55
  GB once the allocator has settled, 3.5 GB at most while growing. It was 7.0 and
  8.3 GB. Of the 2.55: 1.5 GB on the GPU (card atlases 613 MB, two of 512 pixels with
  their normals for each of about 110 plants; other textures 145 MB; meshes 273 MB;
  the rest targets and buffers), 0.5 GB of heap in use, and 0.4 GB the system counts
  as owned outside both, there with any forest and not looked into. What went:
  - the queue of frames (2.4 GB, above);
  - a spec in every spot: `Spot::spec` held 864 bytes for each of 750 000 spots and
    about 130 of them grow a plant. `spots()` lays the forest out twice now, the
    second time to write only those specs. Writing them all and dropping them (a box
    each) left the same gigabyte with the allocator;
  - the levels of modes the run can't draw (211 MB of meshes in a voxels profile).
  Tried and left: normal maps of two channels (Bevy rebuilds z) save 190 MB, but a
  card's normals can point away from the viewer and two channels can't say so: the
  1→2 switch error went from 8.93 to 9.10 and its strong share from 1.21 to 1.54%.
  A bounded channel from the growers changed nothing, and
  `malloc_zone_pressure_relief` gives back 0 bytes on macOS 27. To look again:
  `footprint -p PID` for the kinds of memory, `heap -s PID` for what is live, and
  `MallocStackLogging=lite` with `malloc_history PID -allBySize` for who asked.
  A forest of under 2000 plants shares nothing, so 1000 taiga trees are slower than
  20 000.

## Known gaps

- **Near conifers cost the most.** The taiga at 500 000 trees runs at 20–21 fps on the
  M5 Air at 1920×1080 with shadows off (the default) in 2.6 GB, 3.5 GB while it
  grows. The clearing's 31–34 fps and 7.2 GB were measured before headless runs
  waited for the GPU and aren't measured again. Shadows double the frame time and
  are off by default; shadow proxies take about two thirds off that (see "Shadow
  proxies" above, measured on a busy machine). `NANITE_PLAN.md` is the plan (opaque
  needles, shared parts, bone wind).
- **Grass, flowers, ferns and recipes don't age.** `PlantParams::growth` is `None`
  for them. Enums don't age either: a birch is white from its first year, and no
  range turns smooth bark into furrowed.
- **Ferns, grass, flowers and palms get no cards or voxels.** They return the plain
  level (`grow()`, `PlantKind::has_cards`).
- **A conifer's card level reads sparser than its plain level**: the cards show
  full-detail branches with thin needles, the plain level wider sprigs. Cards are
  also flatter lit: a texel averages many needles, so the glints are gone.
- **Limbs stretch a little in wind.** The limb matrix makes the stretch second order:
  at strength 2.5, 95% of a part's edges stay within about 7% of their length (11%
  for old palm fronds), 15% at most. A true rotation per stretch would remove
  the rest but needs the turn angle, not only the matrix.
- **Wind from size covers trees, bushes and palms.** Conifers, grass, flowers and ferns
  keep a `WindResponse` set per kind (`limbs: false`, `rate: 1.0`).
- **Palm fronds are too light.** One card at 0.6 kg/m² weighs a few kilograms, well under a real
  frond (not measured against a source), so the notional midrib is thin and every frond's swing sits at the `FURTHEST` cap.
  `Wood::reaction` never applied to palm fronds (they use `curvature`, not `sag`); the
  palm default is 0 only to say so.
- **Wind constants are judgement.** `LEAF_DRAG 0.1` was 0.5 at first and gave sways of
  metres; `FURTHEST` caps a swing at a quarter of the branch's length. Trees with stout
  trunks now lean by millimetres, far less than the old hand-set values. Every preset
  comes out at `rate` 1.0; only a whip (a sixth of the radius, 1.5 × the height,
  flexibility 10) is slower. The motion was checked on film strips (`--wind-time`, 16
  frames 0.1 s apart) of the meadow, willow, cypress, tulip and spruce, never in the
  live viewer.
- **Light is the plant's own shade.** No neighbours, no avoidance between branches, and
  `DENSEST` caps the crown at a leaf area index of 5 because bushes otherwise came out
  with a median light of 0.01 and shed nearly everything. Conifers and palms have no
  light competition.
- **Posture is one stress.** `Wood::reaction` is subtracted from the bending moment
  once; there is no growth over years. 2 MPa removes nearly all sag from conifer
  branches, so their sag test sets it to 0.
- **Five and six levels add little to small plants.** A flower runs out of parts to
  leave out: the last two of six levels of every flower preset are the same mesh. The
  levels test allows equal counts from the fourth pair on, never a heavier level. The
  last two switch distances are also close together (1.28% and 1% of the screen height).
- **Checked once, not by the default tests:** seeds 1 to 100 at six levels (2026-12-01,
  all tests pass), and a six-level file in Blender 5.2 and Babylon.js 9 (see the
  README). No game engine was tried.
- **Glow is shown, not cast.** No light falls from a glowing part onto the ground or
  the plant itself; a few point lights at the brightest clusters are in
  `FANTASY_PLAN.md` (milestone 5).
- **Glow checks that were made:** night, dusk and black light screenshots of the five
  glowing presets, their day shapes, the float and level tests over them at seeds 1, 7
  and 23, and two exports opened in Blender 5.2 run without a window (emission, strength,
  map and `_GLOW` all arrive). Not checked: the pulse in motion (screenshots are one
  moment), the glow controls in the panel, and a glowing file in Babylon.js.
- **Look checks that were made:** day screenshots of the seven presets with a look,
  night ones of the Glassleaf tree, the float, level and mesh tests over them at seeds
  1 to 25 and six levels, and three exports (Opal lily, Sunset palm, Glassleaf tree)
  opened in Blender 5.2 run without a window: thin film thickness and ior, `_TINT` and
  the material extras arrive; diffuse transmission is ignored by its importer, and the
  gradient along the plant is not drawn without a shader that reads `_TINT`. Not
  checked: any other glTF viewer, shaped leaves in moving wind beyond the float test,
  and the Look section of the panel.
- **Iridescence is not the extension's.** The viewer shifts the surface colour; the
  glTF extension tints reflections. A file looks tamer elsewhere than in Verdant.
- **Organ checks that were made:** day screenshots of the three presets with organs
  and of their trunks from close by; dusk, night and one moment of wind for the
  Lantern tree, night for the Finger tree; a sheet of six levels for each; the six
  other twig-end shapes on the Finger tree; every test over the three presets at seeds
  1 to 100 and six levels; and the Lantern and Thorn-moss trees opened in Blender 5.2
  run without a window (the parts and their emission arrive). Later the same day: the
  Organs and Trunk shape sections of the panel by scripted clicks and drags (all nine
  twig-end shapes from the list, every head slider, a colour, strands with twist and
  root flare; the plant and the weight follow); film strips of the Lantern and
  Thorn-moss trees (eight moments 0.2 s apart, wind 1.5: strings swing from where they
  hang, more at their free ends, and curls ride their twigs as one piece); the Finger
  tree's file in Blender 5.2 (bark, hairs and pods, emission and its maps arrive); and
  the Berry bush with thorns, beaded strings and bells, by eye at two levels and in
  wind, and with two more bushes in the float test (all 19 cases pass at seeds 1–40 and
  six levels). Not checked: any other glTF viewer, and the live
  viewer's motion (film strips are still pictures).
- **Seen in those checks and left as it is:** a curl is as thick as its size says,
  which on a thin twig end is thicker than the twig, with a step where it starts; a
  string hangs straight down through any branch below it; and the panel moves by a
  row when the weight line gains or loses its "leaves" part.
- **A strand trunk is a ridged trunk.** The strands overlap the core and one another.
  Separate stems with air between them would need each strand to carry branches,
  which the plan leaves to milestone 4.
- **The organ tests skip `leaves` when checking how low a part reaches.** Leaves that
  grow to cover for missing ones reach under the ground on weeping trees at lower
  levels, with or without organs; that is older than the organs.
- **Scales and the smooth skin have no preset.** Both are reachable from the bark type
  list only and were seen as swatches, not on a plant.
- **The panel was clicked through only in part.** With `--ui` and `--input`: the kind
  of twig end, the Organs and Trunk shape sliders, one colour button, scrolling. The
  Glow and Look sections, the lists of kind and preset, the seed buttons, export and
  parameter files from the panel were seen drawn and never worked. No one has used the
  panel in a window on this machine from an agent session.

## Commits

- Commits carry the author's identity only. Never add `Co-Authored-By` lines or any
  tool attribution to commits or pull requests.
- Commit and push only when asked.
- `exports/` and scratch files stay out of commits.
