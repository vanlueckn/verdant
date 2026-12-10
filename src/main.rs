//! Verdant: a viewer and exporter for procedurally generated plants.
//!
//! `verdant`          opens the viewer.
//! `verdant export`   writes `.glb` files without opening a window.
//! `verdant list`     prints the plant kinds and their presets.
//! `verdant describe` prints every parameter of a plant, for writing parameter files.
//! `verdant mcp`      serves all of that to an agent, as a Model Context Protocol server.

mod mcp;

use std::{cell::RefCell, f32::consts::FRAC_PI_4, path::PathBuf, process::ExitCode};

use bevy::{
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    light::{CascadeShadowConfigBuilder, NotShadowReceiver},
    post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    window::PrimaryWindow,
};
use bevy_egui::{
    EguiContexts, EguiInput, EguiPlugin, EguiPreUpdateSet, EguiPrimaryContextPass, egui,
    input::egui_wants_any_pointer_input,
};
use verdant::{
    export::{ExportOptions, write_glb, write_seasons},
    plant::{
        Along, Attach, AxisRule, ClipShape, Collision, CollisionOptions, ConeShape, ConiferHabit,
        ConiferParams, Face, FernParams, FlowerParams, GlowGroup, GlowPlace, GrassFlower,
        GrassParams, Grows, LeafHabit, LeafRule, Lod, Mass, OrganKind, Organs, PalmParams,
        Phyllotaxis, Place, Plant, PlantGlow, PlantKind, PlantLook, PlantParams, PlantSpec,
        RecipeParams, Remains, Season, Seasons, SeedHead, TipOrgan, Wood, WoodyParams, generate,
        impostor::{self, ImpostorOptions},
    },
    render,
    rng::Rng,
    texture::{self, BarkStyle, GlowPattern, LeafShape, Paint, Rgb, TextureSpec},
    wind::{GlowView, PlantMaterial, Wind, WindExtension, WindPlugin},
};

const HELP: &str = "\
verdant: procedural plants for games

USAGE
  verdant [OPTIONS]            open the viewer
  verdant export [OPTIONS]     write .glb files without a window
  verdant list                 print the plant kinds and presets
  verdant describe [OPTIONS]   print every parameter of a plant as JSON: its path in a
                               parameter file, type, value, meaning, the range of its
                               slider and the names an enum can take
  verdant mcp                  serve the above to an agent as tools (Model Context
                               Protocol, on stdin and stdout): list_presets, describe,
                               params, random_recipe, render and export

OPTIONS
  --kind <name>          grass, flower, bush, tree, conifer, palm, fern or recipe
  --preset <n|name>      preset number (from 0) or part of its name
  --seed <n>             random seed
  --detail <f>           mesh detail, 1 by default
  --params <file>        build the plant of a parameter file (.json) instead of a
                         preset; --kind, --preset, --seed and --detail are ignored
  --lods <n>             levels of detail, 1 to 6 (4); 1 is the full plant only
  --cards                draw the small branches of trees, bushes and conifers in the
                         last two levels as cards with a picture of them
  --voxels               draw the small branches of trees, bushes and conifers in the
                         last level as solid voxels (instead of cards there)
  --texture-size <n>     texture width and height in pixels (512)
  --crown-shade <f>      how much darker the inside of the crown is in the light from
                         the sky, 0 to 1 (the preset's or the file's value; 0 for
                         every preset); applies to --params too
  --json                 list and export print JSON instead of text

  wood of trees, bushes, conifers and palms (the preset's values by default)
  --density <kg/m3>      density of the wood
  --flexibility <f>      how easily it bends; 1 is ordinary green timber
  --strength <MPa>       bending stress it withstands
  --bark <cm>            bark thickness at the ground
  --bark-top <cm>        bark thickness at the top
  --bark-gradient <f>    1 thins evenly with height; more keeps thick bark low
  --reaction <MPa>       bending stress a branch offsets as it grows; 0 lets it hang
  --sink <m>             how far the trunk goes on below the ground
  --remains <what>       standing, stump, felled (the stump and the rest lying beside
                         it) or fallen (the trunk and thick limbs lying, bare); every
                         one is cut from the plant of the same seed. Applies to
                         --params too, as do the next four
  --cut <m>              how high the trunk is cut or broke (0.4)
  --face <how>           sawn (flat, the default) or broken (splintered, by wind
                         or age)
  --years <n>            how long ago it came down: in a year the wood greys and
                         the leaves are gone; from about five years on the bark
                         peels, moss grows, thin wood is gone and the heart rots (0)
  --thinnest <f>         the thinnest wood a fallen trunk keeps, as a share of the
                         trunk where it broke (0.15); more of it goes with the years

  trees and bushes (the preset's values by default)
  --light <f>            how strongly branches compete for light; 0 turns it off
  --shed <f>             twigs with less than this share of full light are shed
  --broken <f>           chance that a limb has broken off, leaving a stub
  --dead <f>             chance that a limb (a conifer's branch) has died: grey,
                         bare wood, more of them high in the crown
  --withered <f>         share of the leaves withered, yellowing then brown (a
                         conifer's sprigs rusty; a palm's extra yellowing fronds)

  trees, bushes, conifers and palms
  --age <f>              0 a sapling, 1 a very old plant; the preset is 0.7.
                         Applies to --params too

  every plant
  --season <name>        summer (the plant as it grows), autumn (leaves turned,
                         blossoms over) or winter (deciduous plants bare, herbs
                         withered, evergreens as they are). Only colours change and
                         parts go: what stays is the same mesh in every season.
                         Applies to --params too

  grass (the preset's values by default)
  --seed-head <type>     spike, bearded, panicle, oat, cattail or plume
  --seed-heads <f>       share of the stalks that carry a seed head, 0 to 1
  --grass-flower <type>  daisy, buttercup, bell or clover
  --flowers <f>          share of the stalks that carry a flower, 0 to 1

  viewer only
  --wind <f>             wind strength (1)
  --wind-time <s>        hold the wind at this moment, in seconds, so that screenshots
                         taken at a row of moments show how a plant moves
  --scene <name>         the light the plant stands in: day, dusk, night or blacklight (day)
  --glow <f>             show every glow this many times as bright as it is set (1)
  --yaw <deg>            camera angle around the plant (34)
  --pitch <deg>          camera angle above the horizon (11)
  --zoom <f>             1 frames the whole plant; larger is closer
  --look <f>             height the camera looks at, 0 (ground) to 1 (top) (0.5)
  --patch                show a patch of plants instead of one
  --weights              show the wind weights instead of the textures
  --no-ui                hide the control panel
  --screenshot <file>    save a 1600x900 PNG of the view after --frames frames and quit
  --headless             with --screenshot: open no window at all, so the picture is the
                         same whether or not the desktop shows it (or there is one)
  --frames <n>           frames to wait before the screenshot (120)
  --ui                   draw the control panel into the screenshot
  --input <steps>        work the panel before the screenshot, as a pointer would. Steps
                         are separated by ';', positions are pixels of the screenshot:
                         click X Y; drag X1 Y1 X2 Y2; scroll X Y DY; wait FRAMES
  --lod <n>              show level of detail n of --lods (0, the full plant)
  --show-collision       draw the collision shapes over the plant (see --collision)

  export only
  --out <path>           output file, or folder with --all (exports/)
  --all                  export every preset of every kind (or of --kind)
  --wind-as-color        store wind weights in COLOR_0 instead of _WIND
  --lod-files            write each level to its own file (name_lod1.glb, ...)
                         instead of all levels into one
  --seasons              write name_summer.gltf, name_autumn.gltf and
                         name_winter.gltf, which share one buffer name.bin, with
                         the textures as PNG files beside them; every level is in
                         each file (not with --lod-files). --season is ignored
  --save-params          also write the parameters next to the model (name.json)
  --collision            add collision shapes: capsules along the trunk and limbs
  --collision-leaves     add spheres over the foliage as well (implies --collision)
  --collision-thinnest <m>  the thinnest limb, by radius, that gets capsules (0.04)
  --impostor             add an octahedral impostor as the last level: a quad that a
                         renderer turns to the camera, showing the plant from the
                         nearest of frames² directions over the upper half of the sky
  --impostor-frames <n>  pictures along each side of its atlas (12; implies --impostor)
  --impostor-size <px>   width of one picture (128; implies --impostor)
";

#[derive(Clone, Debug)]
struct Args {
    command: String,
    kind: Option<PlantKind>,
    preset: usize,
    seed: u32,
    detail: f32,
    texture_size: u32,
    wind: f32,
    wind_time: Option<f32>,
    scene: Scene,
    glow: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    look: f32,
    patch: bool,
    weights: bool,
    no_ui: bool,
    screenshot: Option<PathBuf>,
    /// The screenshot is rendered with no window: no event loop, no desktop needed.
    headless: bool,
    frames: u32,
    /// The panel is drawn into the screenshot, and worked by these steps first.
    ui: bool,
    input: Vec<Step>,
    out: Option<PathBuf>,
    all: bool,
    wind_as_color: bool,
    /// The plant's crown shade, if given.
    crown_shade: Option<f32>,
    /// Collision shapes in the export, and shown in the viewer.
    collision: Option<CollisionOptions>,
    show_collision: bool,
    /// Changes to the preset's wood: density, flexibility, strength, bark at the
    /// ground and at the top (cm), bark gradient, reaction wood, sink (m).
    wood: [Option<f32>; 8],
    /// What is left of the plant, where it is cut and the thinnest wood a fallen trunk
    /// keeps; these apply to a parameter file too.
    remains: Option<Remains>,
    cut: Option<f32>,
    face: Option<Face>,
    years: Option<f32>,
    thinnest: Option<f32>,
    light: Option<f32>,
    shed: Option<f32>,
    broken: Option<f32>,
    dead: Option<f32>,
    withered: Option<f32>,
    /// The plant's age, if given.
    age: Option<f32>,
    /// The season it is shown in, if given.
    season: Option<Season>,
    /// Export a summer, an autumn and a winter file sharing one buffer.
    seasons: bool,
    seed_head: Option<SeedHead>,
    seed_heads: Option<f32>,
    grass_flower: Option<GrassFlower>,
    flowers: Option<f32>,
    params: Option<PathBuf>,
    /// The plant of `params`.
    loaded: Option<PlantSpec>,
    lods: usize,
    lod: usize,
    lod_files: bool,
    cards: bool,
    voxels: bool,
    /// The octahedral impostor added as the last level, if asked for.
    impostor: Option<ImpostorOptions>,
    save_params: bool,
    json: bool,
}

impl Args {
    /// Applies `--age` and `--season`.
    fn set_age(&self, spec: &mut PlantSpec) {
        if let (Some(age), Some(growth)) = (self.age, spec.params.growth_mut()) {
            growth.age = age.clamp(0.0, 1.0);
        }
        if let Some(season) = self.season {
            spec.params.seasons_mut().season = season;
        }
    }

    /// The preset with the options of the command line applied.
    fn spec(&self, kind: PlantKind, preset: usize) -> PlantSpec {
        if let Some(spec) = &self.loaded {
            let mut spec = spec.clone();
            if let Some(shade) = self.crown_shade {
                spec.params.look_mut().crown_shade = shade.clamp(0.0, 1.0);
            }
            self.set_age(&mut spec);
            self.cut_down(&mut spec);
            return spec;
        }
        let mut spec = PlantSpec::preset(kind, preset, self.seed);
        spec.detail = self.detail;
        if let Some(shade) = self.crown_shade {
            spec.params.look_mut().crown_shade = shade.clamp(0.0, 1.0);
        }
        self.set_age(&mut spec);
        if let PlantParams::Grass(p) = &mut spec.params {
            // Naming a type is asking to see it, so a preset without any gets some.
            if let Some(head) = self.seed_head {
                p.seed_head = head;
                p.seed_heads = p.seed_heads.max(0.25);
            }
            if let Some(flower) = self.grass_flower {
                p.flower = flower;
                p.flowers = p.flowers.max(0.15);
            }
            p.seed_heads = self.seed_heads.unwrap_or(p.seed_heads).clamp(0.0, 1.0);
            p.flowers = self.flowers.unwrap_or(p.flowers).clamp(0.0, 1.0);
        }
        if let PlantParams::Bush(p) | PlantParams::Tree(p) = &mut spec.params {
            p.light = self.light.unwrap_or(p.light).max(0.0);
            p.shed = self.shed.unwrap_or(p.shed).clamp(0.0, 1.0);
            p.broken = self.broken.unwrap_or(p.broken).clamp(0.0, 1.0);
            p.dead = self.dead.unwrap_or(p.dead).clamp(0.0, 1.0);
            p.withered = self.withered.unwrap_or(p.withered).clamp(0.0, 1.0);
        }
        if let PlantParams::Conifer(p) = &mut spec.params {
            p.dead = self.dead.unwrap_or(p.dead).clamp(0.0, 1.0);
            p.withered = self.withered.unwrap_or(p.withered).clamp(0.0, 1.0);
        }
        if let PlantParams::Palm(p) = &mut spec.params {
            p.withered = self.withered.unwrap_or(p.withered).clamp(0.0, 1.0);
        }
        let wood = match &mut spec.params {
            PlantParams::Bush(p) | PlantParams::Tree(p) => &mut p.wood,
            PlantParams::Conifer(p) => &mut p.wood,
            PlantParams::Palm(p) => &mut p.wood,
            PlantParams::Recipe(p) => &mut p.wood,
            _ => return spec,
        };
        let [
            density,
            flexibility,
            strength,
            bark_base,
            bark_top,
            bark_falloff,
            reaction,
            sink,
        ] = self.wood;
        wood.density = density.unwrap_or(wood.density);
        wood.flexibility = flexibility.unwrap_or(wood.flexibility);
        wood.strength = strength.unwrap_or(wood.strength);
        wood.bark_base = bark_base.map_or(wood.bark_base, |cm| cm / 100.0);
        wood.bark_top = bark_top.map_or(wood.bark_top, |cm| cm / 100.0);
        wood.bark_falloff = bark_falloff.unwrap_or(wood.bark_falloff);
        wood.reaction = reaction.unwrap_or(wood.reaction).max(0.0);
        wood.sink = sink.unwrap_or(wood.sink).max(0.0);
        self.cut_down(&mut spec);
        spec
    }

    /// Applies `--remains`, `--cut`, `--face`, `--years` and `--thinnest` to the
    /// plant, if it has wood.
    fn cut_down(&self, spec: &mut PlantSpec) {
        let wood = match &mut spec.params {
            PlantParams::Bush(p) | PlantParams::Tree(p) => &mut p.wood,
            PlantParams::Conifer(p) => &mut p.wood,
            PlantParams::Palm(p) => &mut p.wood,
            PlantParams::Recipe(p) => &mut p.wood,
            _ => return,
        };
        wood.remains = self.remains.unwrap_or(wood.remains);
        wood.cut = self.cut.unwrap_or(wood.cut).max(0.0);
        wood.thinnest = self.thinnest.unwrap_or(wood.thinnest).max(0.0);
        wood.face = self.face.unwrap_or(wood.face);
        wood.years = self.years.unwrap_or(wood.years).max(0.0);
    }
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        wood: [None; 8],
        remains: None,
        cut: None,
        face: None,
        years: None,
        thinnest: None,
        light: None,
        shed: None,
        broken: None,
        dead: None,
        withered: None,
        age: None,
        season: None,
        seasons: false,
        seed_head: None,
        seed_heads: None,
        grass_flower: None,
        flowers: None,
        command: "view".into(),
        kind: None,
        preset: 0,
        seed: 1,
        detail: 1.0,
        texture_size: 512,
        wind: 1.0,
        wind_time: None,
        scene: Scene::Day,
        glow: 1.0,
        yaw: 34.0,
        pitch: 11.0,
        zoom: 1.0,
        look: 0.5,
        patch: false,
        weights: false,
        no_ui: false,
        screenshot: None,
        headless: false,
        frames: 120,
        ui: false,
        input: Vec::new(),
        out: None,
        all: false,
        wind_as_color: false,
        crown_shade: None,
        collision: None,
        show_collision: false,
        params: None,
        loaded: None,
        lods: 4,
        lod: 0,
        lod_files: false,
        cards: false,
        voxels: false,
        impostor: None,
        save_params: false,
        json: false,
    };
    let mut preset: Option<String> = None;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        fn number<T: std::str::FromStr>(name: &str, text: String) -> Result<T, String> {
            text.parse()
                .map_err(|_| format!("{name}: '{text}' is not a valid number"))
        }
        match arg.as_str() {
            "export" | "list" | "view" | "describe" | "mcp" => args.command = arg,
            "-h" | "--help" | "help" => args.command = "help".into(),
            "--kind" => {
                let v = value("--kind")?;
                args.kind = Some(PlantKind::from_slug(&v).ok_or(format!("unknown kind '{v}'"))?);
            }
            "--preset" => preset = Some(value("--preset")?),
            "--seed" => args.seed = number("--seed", value("--seed")?)?,
            "--detail" => args.detail = number("--detail", value("--detail")?)?,
            "--texture-size" => {
                args.texture_size = number("--texture-size", value("--texture-size")?)?
            }
            "--density" => args.wood[0] = Some(number(&arg, value(&arg)?)?),
            "--flexibility" => args.wood[1] = Some(number(&arg, value(&arg)?)?),
            "--strength" => args.wood[2] = Some(number(&arg, value(&arg)?)?),
            "--bark" => args.wood[3] = Some(number(&arg, value(&arg)?)?),
            "--bark-top" => args.wood[4] = Some(number(&arg, value(&arg)?)?),
            "--bark-gradient" => args.wood[5] = Some(number(&arg, value(&arg)?)?),
            "--reaction" => args.wood[6] = Some(number(&arg, value(&arg)?)?),
            "--sink" => args.wood[7] = Some(number(&arg, value(&arg)?)?),
            "--light" => args.light = Some(number(&arg, value(&arg)?)?),
            "--shed" => args.shed = Some(number(&arg, value(&arg)?)?),
            "--broken" => args.broken = Some(number(&arg, value(&arg)?)?),
            "--dead" => args.dead = Some(number(&arg, value(&arg)?)?),
            "--withered" => args.withered = Some(number(&arg, value(&arg)?)?),
            "--age" => args.age = Some(number(&arg, value(&arg)?)?),
            "--season" => {
                let v = value(&arg)?;
                args.season = Some(
                    Season::from_slug(&v)
                        .ok_or(format!("unknown season '{v}': summer, autumn or winter"))?,
                );
            }
            "--seasons" => args.seasons = true,
            "--impostor" => {
                args.impostor.get_or_insert_with(ImpostorOptions::default);
            }
            "--impostor-frames" => {
                let frames = number("--impostor-frames", value(&arg)?)?;
                args.impostor
                    .get_or_insert_with(ImpostorOptions::default)
                    .frames = frames;
            }
            "--impostor-size" => {
                let size = number("--impostor-size", value(&arg)?)?;
                args.impostor
                    .get_or_insert_with(ImpostorOptions::default)
                    .frame_size = size;
            }
            "--seed-head" => {
                let v = value(&arg)?;
                args.seed_head =
                    Some(SeedHead::from_slug(&v).ok_or(format!("unknown seed head '{v}'"))?);
            }
            "--seed-heads" => args.seed_heads = Some(number(&arg, value(&arg)?)?),
            "--grass-flower" => {
                let v = value(&arg)?;
                args.grass_flower =
                    Some(GrassFlower::from_slug(&v).ok_or(format!("unknown flower '{v}'"))?);
            }
            "--flowers" => args.flowers = Some(number(&arg, value(&arg)?)?),
            "--remains" => {
                let v = value(&arg)?;
                args.remains = Some(Remains::from_slug(&v).ok_or(format!(
                    "unknown remains '{v}': standing, stump, felled or fallen"
                ))?);
            }
            "--cut" => args.cut = Some(number(&arg, value(&arg)?)?),
            "--thinnest" => args.thinnest = Some(number(&arg, value(&arg)?)?),
            "--face" => {
                let v = value(&arg)?;
                args.face =
                    Some(Face::from_slug(&v).ok_or(format!("unknown face '{v}': sawn or broken"))?);
            }
            "--years" => args.years = Some(number(&arg, value(&arg)?)?),
            "--wind" => args.wind = number("--wind", value("--wind")?)?,
            "--wind-time" => args.wind_time = Some(number("--wind-time", value("--wind-time")?)?),
            "--scene" => {
                let v = value(&arg)?;
                args.scene = Scene::from_slug(&v).ok_or(format!("unknown scene '{v}'"))?;
            }
            "--glow" => args.glow = number(&arg, value(&arg)?)?,
            "--yaw" => args.yaw = number("--yaw", value("--yaw")?)?,
            "--pitch" => args.pitch = number("--pitch", value("--pitch")?)?,
            "--zoom" => args.zoom = number("--zoom", value("--zoom")?)?,
            "--look" => args.look = number("--look", value("--look")?)?,
            "--frames" => args.frames = number("--frames", value("--frames")?)?,
            "--screenshot" => args.screenshot = Some(value("--screenshot")?.into()),
            "--headless" => args.headless = true,
            "--out" => args.out = Some(value("--out")?.into()),
            "--patch" => args.patch = true,
            "--weights" => args.weights = true,
            "--no-ui" => args.no_ui = true,
            "--ui" => args.ui = true,
            "--input" => {
                args.input = Step::parse(&value("--input")?)?;
                args.ui = true;
            }
            "--all" => args.all = true,
            "--wind-as-color" => args.wind_as_color = true,
            "--crown-shade" => args.crown_shade = Some(number(&arg, value(&arg)?)?),
            "--collision" => {
                args.collision.get_or_insert_with(CollisionOptions::default);
            }
            "--collision-leaves" => {
                args.collision
                    .get_or_insert_with(CollisionOptions::default)
                    .foliage = true;
            }
            "--collision-thinnest" => {
                let thinnest: f32 = number(&arg, value(&arg)?)?;
                args.collision
                    .get_or_insert_with(CollisionOptions::default)
                    .thinnest = thinnest.max(0.001);
            }
            "--show-collision" => args.show_collision = true,
            "--params" => args.params = Some(value("--params")?.into()),
            "--lods" => args.lods = number::<usize>("--lods", value("--lods")?)?.clamp(1, 6),
            "--lod" => args.lod = number("--lod", value("--lod")?)?,
            "--lod-files" => args.lod_files = true,
            "--cards" => args.cards = true,
            "--voxels" => args.voxels = true,
            "--save-params" => args.save_params = true,
            "--json" => args.json = true,
            other => return Err(format!("unknown argument '{other}' (try --help)")),
        }
    }
    if args.headless && args.screenshot.is_none() {
        return Err("--headless only takes a --screenshot: there is no window to look at".into());
    }
    if let Some(path) = &args.params {
        let spec = PlantSpec::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        args.kind = Some(spec.kind());
        args.loaded = Some(spec);
    } else if let Some(text) = preset {
        let names = args.kind.unwrap_or(PlantKind::Tree).presets();
        args.preset = match text.parse::<usize>() {
            Ok(n) if n < names.len() => n,
            Ok(n) => {
                return Err(format!(
                    "preset {n} does not exist (there are {})",
                    names.len()
                ));
            }
            Err(_) => names
                .iter()
                .position(|n| n.to_lowercase().contains(&text.to_lowercase()))
                .ok_or(format!("no preset matches '{text}': {}", names.join(", ")))?,
        };
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("verdant: {error}");
            return ExitCode::FAILURE;
        }
    };
    match args.command.as_str() {
        "help" => print!("{HELP}"),
        "mcp" => return mcp::serve(),
        "list" if args.json => {
            let kinds: Vec<_> = PlantKind::ALL
                .iter()
                .map(|kind| serde_json::json!({ "kind": kind.slug(), "presets": kind.presets() }))
                .collect();
            println!("{}", serde_json::Value::Array(kinds));
        }
        "describe" => {
            let text = serde_json::to_string_pretty(&describe(&args));
            println!("{}", text.expect("a description is plain data"));
        }
        "list" => {
            for kind in PlantKind::ALL {
                println!("{}", kind.slug());
                for (i, name) in kind.presets().iter().enumerate() {
                    println!("  {i}  {name}");
                }
            }
        }
        "export" => {
            if let Err(error) = export(&args) {
                eprintln!("verdant: {error}");
                return ExitCode::FAILURE;
            }
        }
        _ => view(args),
    }
    ExitCode::SUCCESS
}

fn slug(name: &str) -> String {
    let text: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    text.split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// A value as JSON, by way of its text: made straight from an `f32`, 0.24 would be
/// written 0.23999999463558197.
fn plain<T: serde::Serialize>(value: &T) -> serde_json::Value {
    let text = serde_json::to_string(value).expect("plain data");
    serde_json::from_str(&text).expect("JSON just written")
}

fn export_name(spec: &PlantSpec, preset: usize) -> String {
    let kind = spec.kind();
    format!(
        "{}_{}_{}.glb",
        kind.slug(),
        slug(kind.presets()[preset % kind.presets().len()]),
        spec.seed
    )
}

fn export(args: &Args) -> std::io::Result<()> {
    let options = ExportOptions {
        texture_size: args.texture_size,
        wind_as_color: args.wind_as_color,
        lods: args.lods,
        lod_files: args.lod_files,
        cards: args.cards,
        voxels: args.voxels,
        params_file: args.save_params,
        collision: args.collision,
        impostor: args.impostor.map(ImpostorOptions::clamped),
    };
    let mut jobs: Vec<(PlantKind, usize)> = Vec::new();
    if args.all && args.loaded.is_none() {
        for kind in PlantKind::ALL {
            if args.kind.is_none_or(|k| k == kind) {
                jobs.extend((0..kind.presets().len()).map(|i| (kind, i)));
            }
        }
    } else {
        jobs.push((args.kind.unwrap_or(PlantKind::Tree), args.preset));
    }
    let many = jobs.len() > 1 || (args.all && args.loaded.is_none());
    let mut report = Vec::new();
    for (kind, preset) in jobs {
        let mut spec = args.spec(kind, preset);
        // The files of the seasons share the summer plant's geometry: it is the one
        // told of, and the one a parameter file holds.
        if args.seasons {
            spec.params.seasons_mut().season = Season::Summer;
        }
        let plant = generate(&spec);
        // A parameter file gives its name to the model.
        let name = match &args.params {
            Some(file) => format!(
                "{}.glb",
                file.file_stem().unwrap_or_default().to_string_lossy()
            ),
            None => export_name(&spec, preset),
        };
        let path = match &args.out {
            Some(path) if !many => path.clone(),
            Some(dir) => dir.join(name),
            None => PathBuf::from("exports").join(name),
        };
        let written = if args.seasons {
            let dir = path
                .parent()
                .unwrap_or(std::path::Path::new(""))
                .to_path_buf();
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            write_seasons(&spec, &dir, &stem, &options)
        } else {
            write_glb(&plant, &path, &options)
        };
        let written = match written {
            Ok(written) => written,
            Err(error) => {
                // The files written before this one are still told.
                if args.json {
                    println!("{}", serde_json::Value::Array(report));
                }
                return Err(error);
            }
        };
        let lods = Lod::levels_for(options.lods, options.cards, options.voxels);
        // Where each level ends on the screen as the file says it: an impostor takes
        // the last level's end and the last level hands over sooner.
        let mut ends: Vec<f32> = lods.iter().map(|lod| lod.screen_height).collect();
        if options.impostor.is_some() {
            ends = impostor::handovers(&ends);
        }
        if args.json {
            let mut levels: Vec<_> = lods
                .iter()
                .zip(&ends)
                .map(|(lod, end)| {
                    let level = plant.at_lod(lod);
                    serde_json::json!({
                        "triangles": level.triangle_count(),
                        "vertices": level.vertex_count(),
                        "leaves_kept": plain(&lod.keep),
                        "screen_height": plain(end),
                    })
                })
                .collect();
            if let Some(o) = options.impostor {
                levels.push(serde_json::json!({
                    "triangles": 2,
                    "vertices": 4,
                    "screen_height": plain(&ends[lods.len()]),
                    "impostor": { "frames": o.frames, "frame_size": o.frame_size },
                }));
            }
            // A path need not be text, and one that is not would not go into JSON as it is.
            let files: Vec<_> = written.iter().map(|f| f.to_string_lossy()).collect();
            let mut entry = serde_json::json!({
                "files": files,
                "kind": kind.slug(),
                "seed": spec.seed,
                "parts": plant.parts.len(),
                "height_m": plain(&plant.height),
                "mass_kg": plain(&plant.mass),
                "lods": levels,
            });
            if args.loaded.is_none() {
                entry["preset"] = kind.presets()[preset % kind.presets().len()].into();
            }
            report.push(entry);
            continue;
        }
        println!(
            "{}  {} parts, {:.2} m tall, {}",
            written.first().unwrap_or(&path).display(),
            plant.parts.len(),
            plant.height,
            weight_summary(&plant.mass, ", ")
        );
        for (i, (lod, end)) in lods.iter().zip(&ends).enumerate() {
            let level = plant.at_lod(lod);
            println!(
                "  LOD{i}  {:>6} triangles  {:>6} vertices  {:>3.0}% of the leaves  shown down to {:.0}% of the screen height",
                level.triangle_count(),
                level.vertex_count(),
                lod.keep * 100.0,
                end * 100.0
            );
        }
        if let Some(o) = options.impostor {
            println!(
                "  LOD{}       2 triangles  octahedral impostor, {} × {} pictures of {} px  shown down to {:.0}% of the screen height",
                lods.len(),
                o.frames,
                o.frames,
                o.frame_size,
                ends[lods.len()] * 100.0
            );
        }
        for file in written.iter().skip(1) {
            println!("  + {}", file.display());
        }
    }
    if args.json {
        println!("{}", serde_json::Value::Array(report));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Describe
// ---------------------------------------------------------------------------------------

/// While `describe` goes through the panel: the control it wants moved, and what that
/// control said of itself.
struct Probe {
    target: usize,
    /// Which of its options a list is to take.
    option: usize,
    /// The labels of the controls so far, each as a number: the shape of the panel,
    /// which tells two panels apart.
    labels: Vec<u64>,
    hit: Option<Hit>,
}

struct Hit {
    label: String,
    /// The ends of a slider.
    range: Option<(f32, f32)>,
    /// How many options a list has.
    options: usize,
}

thread_local! {
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

/// Nothing unless `describe` is going through the panel, and then the control is not
/// drawn. For the one control `describe` wants moved it is the option to take: the
/// control changes its value, and the value that changed in the parameters is the one
/// it sets. So the ranges are told where the sliders are made and nowhere else.
fn probed(label: &str, range: Option<(f32, f32)>, options: usize) -> Option<Option<usize>> {
    PROBE.with_borrow_mut(|probe| {
        let probe = probe.as_mut()?;
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(label, &mut hasher);
        probe.labels.push(std::hash::Hasher::finish(&hasher));
        if probe.labels.len() - 1 != probe.target {
            return Some(None);
        }
        probe.hit = Some(Hit {
            label: label.to_string(),
            range,
            options,
        });
        Some(Some(probe.option))
    })
}

/// True while `describe` goes through the panel.
fn probing() -> bool {
    PROBE.with_borrow(Option::is_some)
}

/// Goes through the panel once with one control moved. The control, if there is one of
/// that number, and the shape of the panel: the label of every control it had.
fn probe(
    ui: &mut egui::Ui,
    params: &mut PlantParams,
    target: usize,
    option: usize,
) -> (Option<Hit>, Vec<u64>) {
    PROBE.set(Some(Probe {
        target,
        option,
        labels: Vec::new(),
        hit: None,
    }));
    plant_controls(ui, params, &GlowGroup::ALL);
    let probe = PROBE.take().expect("set above");
    (probe.hit, probe.labels)
}

/// The labels one shape has more of than another, and how many more (fewer, below
/// nought): what a move brought out and what it hid.
fn brought_out(before: &[u64], after: &[u64]) -> Vec<(u64, i32)> {
    let mut counts = std::collections::BTreeMap::new();
    for label in after {
        *counts.entry(*label).or_insert(0) += 1;
    }
    for label in before {
        *counts.entry(*label).or_insert(0) -= 1;
    }
    counts.into_iter().filter(|(_, n)| *n != 0).collect()
}

/// The values at which two sets of parameters differ, as their paths. A list of plain
/// numbers (a colour) is one value, and so is an enum that became another variant.
fn changes(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
    use serde_json::Value;
    let nested = |items: &[Value]| items.iter().any(|v| v.is_object() || v.is_array());
    match (a, b) {
        (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => {
            // A path is only written out for what differs: this is done for every move.
            for (key, value) in a.iter().filter(|(key, value)| **value != b[*key]) {
                changes(&format!("{path}.{key}"), value, &b[key], out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() && nested(a) => {
            for (i, (a, b)) in a.iter().zip(b).enumerate().filter(|(_, (a, b))| a != b) {
                changes(&format!("{path}[{i}]"), a, b, out);
            }
        }
        _ if a != b => out.push(path.to_string()),
        _ => {}
    }
}

/// Gives each field the label and range of the control that sets it in the panel. The
/// panel hides the controls of what is switched off, so wherever moving a control
/// brings others out, those are gone through as well, two moves deep.
///
/// Every pair of switches gives a panel of its own, and going through all of them takes
/// minutes for a recipe of a few rules. Two things keep it to the panels that can show
/// something new. The panel is read from the top, so what a control brings out stands
/// below it: in the panel a move made, only the controls below the moved one are moved,
/// and a pair is tried in one order. And a control that brings out in this panel just
/// what it brought out in another has nothing new behind it here.
fn label_fields(ui: &mut egui::Ui, spec: &PlantSpec, fields: &mut [verdant::describe::Field]) {
    const DEPTH: usize = 2;
    // The parameters, the moves that made them, and the first control still to move.
    let mut states = std::collections::VecDeque::from([(spec.params.clone(), 0, 0)]);
    let mut shapes = std::collections::HashSet::new();
    shapes.insert(probe(ui, &mut spec.params.clone(), usize::MAX, 0).1);
    // What a control brought out the first time it did: by its label, the option it
    // took and the values it changed.
    let mut moves = std::collections::HashMap::new();
    while let Some((mut state, depth, first)) = states.pop_front() {
        // The panel may set a plant right as it is gone through (a recipe without a rule
        // gets one), so a move is told from what an unmoved pass leaves.
        let (_, shape) = probe(ui, &mut state, usize::MAX, 0);
        let before = serde_json::to_value(&state).unwrap();
        for target in first..shape.len() {
            let mut option = 0;
            loop {
                let mut params = state.clone();
                let (Some(hit), moved) = probe(ui, &mut params, target, option) else {
                    break;
                };
                let mut changed = Vec::new();
                let after = serde_json::to_value(&params).unwrap();
                changes("params", &before, &after, &mut changed);
                // A control that moves several values (or none) is not the slider of one.
                if let [path] = &changed[..]
                    && let Some(field) = fields.iter_mut().find(|f| f.path == *path)
                    && field.label.is_none()
                {
                    // The ends of a whole number are whole, as a parameter file wants it.
                    let whole = !matches!(field.ty.as_str(), "f32" | "f64");
                    let end = |end: f32| match whole {
                        true => serde_json::Value::from(end as i64),
                        false => plain(&end),
                    };
                    field.label = Some(hit.label.clone());
                    field.min = hit.range.map(|(min, _)| end(min));
                    field.max = hit.range.map(|(_, max)| end(max));
                }
                if depth < DEPTH && moved != shape {
                    let brought = brought_out(&shape, &moved);
                    let new = match moves.entry((hit.label, option, changed)) {
                        std::collections::hash_map::Entry::Vacant(first) => {
                            first.insert(brought);
                            true
                        }
                        std::collections::hash_map::Entry::Occupied(known) => {
                            *known.get() != brought
                        }
                    };
                    if new && shapes.insert(moved) {
                        states.push_back((params, depth + 1, target + 1));
                    }
                }
                option += 1;
                if option >= hit.options {
                    break;
                }
            }
        }
    }
}

/// Every parameter of the plant the command line names, with the label and range of
/// the control that sets it in the panel.
fn describe(args: &Args) -> serde_json::Value {
    let kind = args.kind.unwrap_or(PlantKind::Tree);
    let spec = args.spec(kind, args.preset);
    let (mut fields, lost) = verdant::describe::fields(&spec);
    let mut labelled = false;
    let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
        // egui may ask for the pass again; the panel is gone through once.
        if !std::mem::replace(&mut labelled, true) {
            label_fields(ui, &spec, &mut fields);
        }
    });
    let mut out = serde_json::json!({
        "kind": kind.slug(),
        "about": "spec is a complete parameter file for this plant. fields lists its \
                  values in order: path in the file, type, value, doc (the note in the \
                  source), options (the names an enum takes), and label, min and max of \
                  the value's slider in the viewer; values beyond a slider's ends are \
                  not refused, but untried. A parameter file may leave values out; they \
                  then take the defaults of the kind, which are not those of this preset.",
        "spec": plain(&spec),
        "fields": fields,
    });
    if args.loaded.is_none() {
        out["preset"] = kind.presets()[args.preset % kind.presets().len()].into();
    }
    if !lost.is_empty() {
        out["undescribed"] = lost.into();
    }
    out
}

// ---------------------------------------------------------------------------------------
// Viewer
// ---------------------------------------------------------------------------------------

#[derive(Resource)]
struct Viewer {
    preset: usize,
    spec: PlantSpec,
    /// The plant must be rebuilt.
    dirty: bool,
    /// The camera should move to show the whole plant.
    reframe: bool,
    texture_size: u32,
    ground: bool,
    patch: bool,
    weights: bool,
    wind_as_color: bool,
    hide_ui: bool,
    /// Width of the control panel, logical pixels.
    panel_width: f32,
    stats: String,
    message: String,
    plant: Option<Plant>,
    screenshot: Option<PathBuf>,
    frames: u32,
    zoom: f32,
    look: f32,
    /// Levels of detail to export, and the one on show.
    lods: usize,
    lod: usize,
    lod_files: bool,
    /// Cards in the last two levels, see [`Lod::levels_with`].
    cards: bool,
    /// Voxels in the last level, see [`Lod::levels_for`].
    voxels: bool,
    save_params: bool,
    /// Collision shapes in the export.
    collision: bool,
    collision_leaves: bool,
    /// The thinnest limb that gets capsules, metres of radius.
    collision_thinnest: f32,
    /// Draw the collision shapes over the plant.
    show_collision: bool,
    /// Parameter file to save to and load from.
    params_path: String,
}

impl Viewer {
    fn set(&mut self, kind: PlantKind, preset: usize) {
        self.preset = preset;
        self.spec.params = kind.preset(preset);
        self.dirty = true;
        self.reframe = true;
    }
}

#[derive(Resource)]
struct Orbit {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// Images already rendered, so that moving a shape slider doesn't redraw the textures.
#[derive(Resource, Default)]
struct TextureCache {
    surfaces: Vec<(TextureSpec, Paint, u32, Handle<Image>, Handle<Image>)>,
    glows: Vec<(TextureSpec, Paint, GlowPattern, u32, Handle<Image>)>,
}

impl TextureCache {
    fn get(
        &mut self,
        spec: &TextureSpec,
        paint: &Paint,
        size: u32,
        images: &mut Assets<Image>,
    ) -> (Handle<Image>, Handle<Image>) {
        if let Some((.., color, normal)) = self
            .surfaces
            .iter()
            .find(|(s, p, z, ..)| s == spec && p == paint && *z == size)
        {
            return (color.clone(), normal.clone());
        }
        let (color, normal) = render::images(&texture::render_with(spec, paint, size));
        let handles = (images.add(color), images.add(normal));
        // Card atlases and voxel palettes are pictures of one plant, so a changed plant
        // never asks for them again, and an atlas is many times a texture's size: only
        // the last few are kept.
        let stand_in =
            |s: &TextureSpec| matches!(s, TextureSpec::Cards(_) | TextureSpec::Voxels(_));
        if stand_in(spec) {
            let kept: Vec<usize> = (0..self.surfaces.len())
                .filter(|&i| stand_in(&self.surfaces[i].0))
                .collect();
            if kept.len() >= 4 {
                self.surfaces.remove(kept[0]);
            }
        }
        if self.surfaces.len() >= 48 {
            self.surfaces.remove(0);
        }
        self.surfaces.push((
            spec.clone(),
            *paint,
            size,
            handles.0.clone(),
            handles.1.clone(),
        ));
        handles
    }

    /// The glow map of a surface, for a pattern that has one.
    fn glow(
        &mut self,
        spec: &TextureSpec,
        paint: &Paint,
        pattern: GlowPattern,
        size: u32,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if let Some((.., image)) = self
            .glows
            .iter()
            .find(|(s, c, p, z, _)| s == spec && c == paint && *p == pattern && *z == size)
        {
            return Some(image.clone());
        }
        let rgba = texture::render_glow(spec, paint, pattern, size)?;
        let tiles = spec.tiles();
        let image = images.add(render::glow_image(&rgba, size, tiles));
        if self.glows.len() >= 48 {
            self.glows.remove(0);
        }
        self.glows
            .push((spec.clone(), *paint, pattern, size, image.clone()));
        Some(image)
    }
}

/// The light the plant stands in. Glow can only be judged in the dark, shape only by
/// day, so the viewer has both and two steps between.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Scene {
    #[default]
    Day,
    Dusk,
    Night,
    BlackLight,
}

/// What a [`Scene`] sets.
struct Lighting {
    sky: Color,
    sun: Color,
    /// Lux.
    sunlight: f32,
    ambient: Color,
    ambience: f32,
    /// How bright a pixel must be to spill light around itself; 1 is display white.
    spill_from: f32,
}

impl Scene {
    const ALL: [Scene; 4] = [Scene::Day, Scene::Dusk, Scene::Night, Scene::BlackLight];

    fn label(self) -> &'static str {
        match self {
            Scene::Day => "Day",
            Scene::Dusk => "Dusk",
            Scene::Night => "Night",
            Scene::BlackLight => "Black light",
        }
    }

    fn from_slug(slug: &str) -> Option<Scene> {
        Some(match slug.to_ascii_lowercase().as_str() {
            "day" => Scene::Day,
            "dusk" => Scene::Dusk,
            "night" => Scene::Night,
            "blacklight" | "black-light" => Scene::BlackLight,
            _ => return None,
        })
    }

    /// The camera's exposure stays the same in every scene, and a glow is not scaled
    /// by exposure at all: a darker scene is less light, never a brighter glow.
    fn lighting(self) -> Lighting {
        match self {
            Scene::Day => Lighting {
                // The sky is tone mapped like everything else; this comes out as
                // sRGB (0.6, 0.74, 0.9).
                sky: Color::linear_rgb(0.3188, 0.7216, 1.8618),
                sun: Color::WHITE,
                sunlight: 11_000.0,
                ambient: Color::srgb(0.78, 0.86, 1.0),
                ambience: 700.0,
                // Above the sky and anything the sun lights: by day only a glow spills.
                spill_from: 3.0,
            },
            Scene::Dusk => Lighting {
                sky: Color::srgb(0.2, 0.17, 0.3),
                sun: Color::srgb(1.0, 0.62, 0.42),
                sunlight: 3_000.0,
                ambient: Color::srgb(0.55, 0.55, 0.95),
                ambience: 350.0,
                spill_from: 1.2,
            },
            Scene::Night => Lighting {
                sky: Color::srgb(0.012, 0.018, 0.04),
                sun: Color::srgb(0.6, 0.72, 1.0),
                sunlight: 1_300.0,
                ambient: Color::srgb(0.4, 0.5, 1.0),
                ambience: 170.0,
                spill_from: 1.0,
            },
            Scene::BlackLight => Lighting {
                sky: Color::srgb(0.006, 0.0, 0.02),
                sun: Color::srgb(0.5, 0.3, 1.0),
                sunlight: 90.0,
                ambient: Color::srgb(0.45, 0.2, 1.0),
                ambience: 25.0,
                spill_from: 1.0,
            },
        }
    }
}

/// What spills from anything brighter than `from`, which is what makes a glow read as
/// light.
fn bloom(from: f32) -> Bloom {
    Bloom {
        intensity: 0.3,
        prefilter: BloomPrefilter {
            threshold: from,
            threshold_softness: 0.3,
        },
        composite_mode: BloomCompositeMode::Additive,
        ..Bloom::NATURAL
    }
}

fn apply_scene(
    scene: Res<Scene>,
    mut sky: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun: Single<&mut DirectionalLight>,
    mut spill: Single<&mut Bloom, With<MainCamera>>,
) {
    if !scene.is_changed() {
        return;
    }
    let lighting = scene.lighting();
    sky.0 = lighting.sky;
    ambient.color = lighting.ambient;
    ambient.brightness = lighting.ambience;
    sun.color = lighting.sun;
    sun.illuminance = lighting.sunlight;
    **spill = bloom(lighting.spill_from);
}

#[derive(Component)]
struct MainCamera;

#[derive(Component)]
struct Ground;

#[derive(Component)]
struct PlantPart;

fn view(args: Args) {
    let kind = args.kind.unwrap_or(PlantKind::Tree);
    let spec = args.spec(kind, args.preset);
    let viewer = Viewer {
        preset: args.preset,
        spec,
        dirty: true,
        reframe: true,
        texture_size: args.texture_size.clamp(64, 2048),
        ground: true,
        patch: args.patch,
        weights: args.weights,
        wind_as_color: args.wind_as_color,
        hide_ui: args.no_ui || (args.screenshot.is_some() && !args.ui),
        panel_width: 0.0,
        stats: String::new(),
        message: String::new(),
        plant: None,
        screenshot: args.screenshot,
        frames: args.frames,
        zoom: args.zoom.max(0.05),
        look: args.look,
        lods: args.lods,
        lod: args.lod.min(args.lods - 1),
        lod_files: args.lod_files,
        cards: args.cards,
        voxels: args.voxels,
        save_params: args.save_params,
        collision: args.collision.is_some(),
        collision_leaves: args.collision.is_some_and(|c| c.foliage),
        collision_thinnest: args
            .collision
            .map_or(CollisionOptions::default().thinnest, |c| c.thinnest),
        show_collision: args.show_collision,
        params_path: match &args.params {
            Some(path) => path.display().to_string(),
            None => "exports/plant.json".into(),
        },
    };
    let mut app = App::new();
    if args.headless {
        // No window and no winit event loop: Bevy's own runner drives the frames, and the
        // camera draws into the screenshot's image only. A window the desktop hides or
        // never shows slows down or stops drawing; this doesn't.
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>(),
        )
        .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
    } else {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Verdant".into(),
                ..default()
            }),
            ..default()
        }));
    }
    app.insert_resource(ClearColor(Color::srgb(0.6, 0.74, 0.9)))
        .add_plugins(EguiPlugin::default())
        .add_plugins(WindPlugin)
        .insert_resource(viewer)
        .insert_resource(args.scene)
        .insert_resource(GlowView {
            gain: args.glow.max(0.0),
        })
        .insert_resource(Wind {
            strength: args.wind,
            moment: args.wind_time,
            ..default()
        })
        .insert_resource(Orbit {
            target: Vec3::ZERO,
            yaw: args.yaw.to_radians(),
            pitch: args.pitch.to_radians().clamp(-1.5, 1.5),
            distance: 10.0,
        })
        .init_resource::<TextureCache>()
        .init_resource::<Shot>()
        .insert_resource(Script {
            steps: args.input,
            ..default()
        })
        .add_systems(Startup, setup)
        .add_systems(
            PreUpdate,
            play_script
                .after(EguiPreUpdateSet::ProcessInput)
                .before(EguiPreUpdateSet::BeginPass),
        )
        .add_systems(EguiPrimaryContextPass, ui)
        .add_systems(
            Update,
            (
                apply_scene,
                regenerate,
                orbit_input.run_if(not(egui_wants_any_pointer_input)),
                place_camera,
                draw_collision,
                screenshot,
            )
                .chain(),
        )
        .run();
}

impl Viewer {
    /// The collision shapes the panel asks for, if any.
    fn collision_options(&self) -> Option<CollisionOptions> {
        self.collision.then_some(CollisionOptions {
            thinnest: self.collision_thinnest,
            foliage: self.collision_leaves,
        })
    }
}

/// Draws the collision shapes of the plant on show as lines over it.
fn draw_collision(
    viewer: Res<Viewer>,
    mut gizmos: Gizmos,
    // The shapes last drawn, and the plant and options they were made for: fitting
    // the spheres walks every leaf, too much to do every frame.
    mut shown: Local<Option<(PlantSpec, CollisionOptions, Collision)>>,
) {
    if !viewer.show_collision || viewer.patch {
        return;
    }
    let Some(plant) = &viewer.plant else {
        return;
    };
    let options = viewer.collision_options().unwrap_or(CollisionOptions {
        foliage: viewer.collision_leaves,
        ..CollisionOptions::default()
    });
    if !matches!(&*shown, Some((spec, o, _)) if *spec == plant.spec && *o == options) {
        *shown = Some((plant.spec.clone(), options, plant.collision(&options)));
    }
    let Some((.., shapes)) = &*shown else {
        return;
    };
    let wood = Color::srgb(1.0, 0.35, 0.1);
    for c in &shapes.capsules {
        let axis = c.b - c.a;
        let rotation = Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y));
        gizmos.primitive_3d(
            &Capsule3d::new(c.radius, axis.length()),
            Isometry3d::new((c.a + c.b) * 0.5, rotation),
            wood,
        );
    }
    for s in &shapes.spheres {
        gizmos.sphere(
            Isometry3d::from_translation(s.centre),
            s.radius,
            Color::srgb(0.2, 0.8, 1.0),
        );
    }
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    viewer: Res<Viewer>,
    mut shot: ResMut<Shot>,
) {
    let mut camera = commands.spawn((
        Camera3d::default(),
        Hdr,
        Tonemapping::AcesFitted,
        bloom(Scene::Day.lighting().spill_from),
        MainCamera,
    ));
    if viewer.screenshot.is_some() {
        // Screenshots are rendered off screen, so they don't depend on the window being visible.
        let target = images.add(Image::new_target_texture(
            SHOT_SIZE.x,
            SHOT_SIZE.y,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        ));
        camera.insert(bevy::camera::RenderTarget::Image(target.clone().into()));
        shot.target = Some(target);
    }
    commands.spawn((
        DirectionalLight {
            illuminance: 11_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 2.3, -0.85, 0.0)),
        CascadeShadowConfigBuilder {
            maximum_distance: 80.0,
            first_cascade_far_bound: 8.0,
            ..default()
        }
        .build(),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.78, 0.86, 1.0),
        brightness: 700.0,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.36, 0.2),
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        })),
        Ground,
    ));
}

/// Where the plants stand: one at the origin, or a jittered grid of them.
fn instances(viewer: &Viewer, plant: &Plant) -> Vec<Transform> {
    if !viewer.patch {
        return vec![Transform::IDENTITY];
    }
    let mut rng = Rng::new(77);
    let n = 5;
    let spacing = (plant.radius * 1.5).max(0.12);
    let mut out = Vec::new();
    for x in 0..n {
        for z in 0..n {
            let offset = Vec3::new(
                (x as f32 - (n - 1) as f32 * 0.5 + rng.signed() * 0.35) * spacing,
                0.0,
                (z as f32 - (n - 1) as f32 * 0.5 + rng.signed() * 0.35) * spacing,
            );
            out.push(
                Transform::from_translation(offset)
                    .with_rotation(Quat::from_rotation_y(rng.f32() * std::f32::consts::TAU))
                    .with_scale(Vec3::splat(rng.range(0.75, 1.2))),
            );
        }
    }
    out
}

fn regenerate(
    mut commands: Commands,
    mut viewer: ResMut<Viewer>,
    mut orbit: ResMut<Orbit>,
    mut cache: ResMut<TextureCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut plant_materials: ResMut<Assets<PlantMaterial>>,
    mut plain_materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<PlantPart>>,
    mut ground: Query<&mut Visibility, With<Ground>>,
) {
    for mut visibility in &mut ground {
        *visibility = if viewer.ground {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if !viewer.dirty {
        return;
    }
    viewer.dirty = false;
    for entity in &old {
        commands.entity(entity).despawn();
    }

    let full = generate(&viewer.spec);
    let level = Lod::levels_for(viewer.lods, viewer.cards, viewer.voxels)
        [viewer.lod.min(viewer.lods.clamp(1, 6) - 1)];
    let plant = full.at_lod(&level);
    let transforms = instances(&viewer, &plant);
    // Wind weights are stored as vertex colours, which an unlit plain material shows as they are.
    let weights = viewer.weights.then(|| {
        plain_materials.add(StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        })
    });
    for part in &plant.parts {
        let mesh = meshes.add(render::mesh(&part.mesh));
        if let Some(material) = &weights {
            for transform in &transforms {
                commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    *transform,
                    PlantPart,
                ));
            }
        } else {
            let paint = part.material.paint();
            let (color, normal) = cache.get(
                &part.material.texture,
                &paint,
                viewer.texture_size,
                &mut images,
            );
            let voxels = matches!(part.material.texture, TextureSpec::Voxels(_));
            let glow = part.material.glow;
            let glow_map = glow.is_on().then(|| {
                cache.glow(
                    &part.material.texture,
                    &paint,
                    glow.pattern,
                    viewer.texture_size,
                    &mut images,
                )
            });
            let material = plant_materials.add(PlantMaterial {
                base: render::standard_material(&part.material, color, normal, glow_map.flatten()),
                extension: WindExtension::new(plant.wind, plant.height)
                    .with_pulse(viewer.spec.params.glow().pulse)
                    .with_look(&part.material),
            });
            for transform in &transforms {
                let mut entity = commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    *transform,
                    PlantPart,
                ));
                // A voxel crown would shadow itself: the far side of every cube lies in the
                // shadow of its own near side, light through the leaves is lost, and the
                // crown comes out a third darker than the leaves it stands for. It still
                // casts its shadow on the ground and the wood.
                if voxels {
                    entity.insert(NotShadowReceiver);
                }
            }
        }
    }

    viewer.stats = format!(
        "{} triangles, {} vertices, {} materials\n{:.2} m tall, {:.2} m across\n{}",
        plant.triangle_count(),
        plant.vertex_count(),
        plant.parts.len(),
        plant.height,
        plant.radius * 2.0,
        weight_summary(&plant.mass, "\n")
    );
    if viewer.reframe {
        viewer.reframe = false;
        let spread = if viewer.patch {
            (plant.radius * 1.5).max(0.12) * 2.5
        } else {
            0.0
        };
        let mut size = plant.height.max(plant.radius * 2.0).max(spread * 1.6);
        orbit.target = Vec3::Y * plant.height * viewer.look;
        // What is felled or fallen lies off to one side: look at the middle of it.
        if plant.spec.params.remains() != Remains::Standing && !viewer.patch {
            let bounds = plant.parts.iter().filter_map(|p| p.mesh.bounds());
            if let Some((lo, hi)) = bounds.reduce(|(a, b), (c, d)| (a.min(c), b.max(d))) {
                let middle = (lo + hi) * 0.5;
                orbit.target += Vec3::new(middle.x, 0.0, middle.z);
                size = plant.height.max((hi - lo).x).max((hi - lo).z);
            }
        }
        orbit.distance = (size * 1.5 + 0.1) / viewer.zoom;
    }
    viewer.plant = Some(full);
}

fn orbit_input(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    viewer: Res<Viewer>,
    mut orbit: ResMut<Orbit>,
) {
    // The panel covers the left of the window. Without a window nothing moves the view.
    if window
        .and_then(|w| w.cursor_position())
        .is_none_or(|p| p.x < viewer.panel_width)
    {
        return;
    }
    if buttons.pressed(MouseButton::Left) {
        orbit.yaw -= motion.delta.x * 0.006;
        orbit.pitch = (orbit.pitch + motion.delta.y * 0.006).clamp(-0.2, 1.5);
    }
    if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
        let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
        let pan = rotation * Vec3::new(-motion.delta.x, motion.delta.y, 0.0);
        let step = orbit.distance * 0.0015;
        orbit.target += pan * step;
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y * 0.02,
    };
    orbit.distance = (orbit.distance * (-lines * 0.12).exp()).clamp(0.05, 300.0);
}

fn place_camera(
    orbit: Res<Orbit>,
    viewer: Res<Viewer>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
) {
    let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0);
    // A screenshot is framed in its own picture, whatever size the window is.
    let (width, height) = match window {
        Some(window) if viewer.screenshot.is_none() => (window.width(), window.height()),
        _ => (SHOT_SIZE.x as f32, SHOT_SIZE.y as f32),
    };
    // Shift the view so the plant sits in the middle of what the panel leaves free.
    let covered = (viewer.panel_width / width.max(1.0)).clamp(0.0, 0.9);
    let half_width = orbit.distance * (FRAC_PI_4 * 0.5).tan() * width / height.max(1.0);
    let shift = rotation * Vec3::X * half_width * covered;
    camera.translation = orbit.target + rotation * Vec3::Z * orbit.distance - shift;
    camera.rotation = rotation;
}

/// Width and height of a `--screenshot`, pixels.
const SHOT_SIZE: UVec2 = UVec2::new(1600, 900);

/// Progress of the `--screenshot` capture.
#[derive(Resource, Default)]
struct Shot {
    frame: u32,
    /// Frame at which the next capture is requested.
    next: u32,
    retries: u32,
    saved_at: Option<u32>,
    target: Option<Handle<Image>>,
}

/// One step of `--input`: what a pointer does to the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Click(egui::Pos2),
    Drag(egui::Pos2, egui::Pos2),
    /// Positive moves the content down, as a wheel turned away from you does.
    Scroll(egui::Pos2, f32),
    Wait(u32),
}

impl Step {
    fn parse(text: &str) -> Result<Vec<Step>, String> {
        let mut steps = Vec::new();
        for step in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let mut words = step.split_whitespace();
            let name = words.next().unwrap_or_default();
            let numbers: Vec<f32> = words
                .map(|w| {
                    w.parse()
                        .map_err(|_| format!("--input: '{w}' in '{step}' is not a number"))
                })
                .collect::<Result<_, _>>()?;
            let at = |i: usize| egui::pos2(numbers[i], numbers[i + 1]);
            steps.push(match (name, numbers.len()) {
                ("click", 2) => Step::Click(at(0)),
                ("drag", 4) => Step::Drag(at(0), at(2)),
                ("scroll", 3) => Step::Scroll(at(0), numbers[2]),
                ("wait", 1) => Step::Wait(numbers[0].max(0.0) as u32),
                _ => {
                    return Err(format!(
                        "--input: '{step}' is not click X Y, drag X1 Y1 X2 Y2, scroll X Y DY \
                         or wait FRAMES"
                    ));
                }
            });
        }
        Ok(steps)
    }

    /// Frames a step takes, with a few at its end for the panel to settle.
    fn frames(self) -> u32 {
        match self {
            Step::Click(_) => 8,
            Step::Drag(..) => 4 + Script::DRAGGED,
            Step::Scroll(..) => 12,
            Step::Wait(frames) => frames,
        }
    }
}

/// The steps of `--input` and how far they have been played.
#[derive(Resource, Default)]
struct Script {
    steps: Vec<Step>,
    at: usize,
    /// Frames into the step at `at`.
    frame: u32,
    /// Frames since the start, to let the first plant and the panel appear.
    waited: u32,
}

impl Script {
    const LEAD: u32 = 30;
    /// Frames over which a drag moves.
    const DRAGGED: u32 = 10;
    /// The most one wheel event turns, in points. egui takes less than 8 at once.
    const NOTCH: f32 = 6.0;

    fn done(&self) -> bool {
        self.at >= self.steps.len()
    }
}

/// Feeds the next frame of the script to the panel, as pointer events.
fn play_script(mut script: ResMut<Script>, mut inputs: Query<&mut EguiInput>) {
    if script.done() {
        return;
    }
    if script.waited < Script::LEAD {
        script.waited += 1;
        return;
    }
    let Ok(mut input) = inputs.single_mut() else {
        return;
    };
    let frame = script.frame;
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let step = script.steps[script.at];
    match step {
        Step::Click(at) => match frame {
            0 => input.events.push(egui::Event::PointerMoved(at)),
            1 => input.events.push(button(at, true)),
            2 => input.events.push(button(at, false)),
            _ => {}
        },
        Step::Drag(from, to) => {
            let last = Script::DRAGGED + 1;
            match frame {
                0 => input.events.push(egui::Event::PointerMoved(from)),
                1 => input.events.push(button(from, true)),
                f if f < last => {
                    let k = (f - 1) as f32 / (last - 2) as f32;
                    input
                        .events
                        .push(egui::Event::PointerMoved(from.lerp(to, k)));
                }
                f if f == last => input.events.push(button(to, false)),
                _ => {}
            }
        }
        Step::Scroll(at, by) => match frame {
            0 => input.events.push(egui::Event::PointerMoved(at)),
            // In notches too small for egui to spread over time: a larger one is eased
            // in over a tenth of a second, and frames here are not of one length.
            1 => {
                let notches = (by.abs() / Script::NOTCH).ceil().max(1.0);
                for _ in 0..notches as u32 {
                    input.events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, by / notches),
                        phase: egui::TouchPhase::Move,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            _ => {}
        },
        Step::Wait(_) => {}
    }
    script.frame += 1;
    if script.frame >= step.frames() {
        script.frame = 0;
        script.at += 1;
    }
}

fn screenshot(
    mut commands: Commands,
    viewer: Res<Viewer>,
    mut shot: ResMut<Shot>,
    script: Res<Script>,
) {
    let Some(path) = viewer.screenshot.clone() else {
        return;
    };
    // The frames before the picture count from the end of the script.
    if !script.done() {
        return;
    }
    shot.frame += 1;
    if let Some(saved_at) = shot.saved_at {
        if shot.frame >= saved_at + 30 {
            // The picture is on disk. Leaving through `AppExit` can hang for good: the
            // render thread closes the window and waits for the main thread, which is
            // waiting for the render thread. A save that failed has logged why; the
            // status tells scripts.
            std::process::exit(if path.is_file() { 0 } else { 1 });
        }
    } else if shot.frame >= shot.next.max(viewer.frames) {
        shot.next = u32::MAX;
        let Some(target) = shot.target.clone() else {
            return;
        };
        // The exit status tells whether this run saved the picture, not an earlier one.
        if let Err(error) = std::fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            error!("can't replace {}: {error}", path.display());
            std::process::exit(1);
        }
        commands.spawn(Screenshot::image(target)).observe(
            move |captured: On<ScreenshotCaptured>, mut shot: ResMut<Shot>| {
                // Nothing drawn yet: try again.
                let blank = captured
                    .image
                    .data
                    .as_ref()
                    .is_none_or(|d| d.chunks(4).all(|p| p[..3] == [0, 0, 0]));
                if blank && shot.retries < 8 {
                    shot.retries += 1;
                    shot.next = shot.frame + 20;
                    return;
                }
                if blank {
                    warn!("the screenshot is black");
                }
                save_to_disk(path.clone())(captured);
                shot.saved_at = Some(shot.frame);
            },
        );
    }
}

// ---------------------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------------------

/// Draws labelled controls and remembers whether any value changed.
struct Editor<'a> {
    ui: &'a mut egui::Ui,
    changed: bool,
}

/// A slider that leaves a value outside its range alone until it is dragged. By default
/// egui pulls such a value into the range when the slider is drawn, and a preset or a
/// parameter file would then be another plant for having been looked at.
fn slider<'a, N: egui::emath::Numeric>(
    value: &'a mut N,
    range: std::ops::RangeInclusive<N>,
    label: &str,
) -> egui::Slider<'a> {
    egui::Slider::new(value, range)
        .clamping(egui::SliderClamping::Edits)
        .text(label)
}

impl Editor<'_> {
    fn f(&mut self, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
        let (min, max) = (*range.start(), *range.end());
        if let Some(moved) = probed(label, Some((min, max)), 1) {
            if moved.is_some() {
                *value = if *value == max { min } else { max };
            }
            return;
        }
        self.changed |= self.ui.add(slider(value, range, label)).changed();
    }

    fn u(&mut self, label: &str, value: &mut u32, range: std::ops::RangeInclusive<u32>) {
        let (min, max) = (*range.start(), *range.end());
        if let Some(moved) = probed(label, Some((min as f32, max as f32)), 1) {
            if moved.is_some() {
                *value = if *value == max { min } else { max };
            }
            return;
        }
        self.changed |= self.ui.add(slider(value, range, label)).changed();
    }

    fn check(&mut self, label: &str, value: &mut bool) {
        if let Some(moved) = probed(label, None, 1) {
            *value ^= moved.is_some();
            return;
        }
        self.changed |= self.ui.checkbox(value, label).changed();
    }

    fn color(&mut self, label: &str, value: &mut Rgb) {
        if let Some(moved) = probed(label, None, 1) {
            if moved.is_some() {
                *value = if *value == [0.0; 3] {
                    [1.0; 3]
                } else {
                    [0.0; 3]
                };
            }
            return;
        }
        let mut srgb = value.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        self.ui.horizontal(|ui| {
            if ui.color_edit_button_srgb(&mut srgb).changed() {
                *value = srgb.map(|v| v as f32 / 255.0);
                self.changed = true;
            }
            ui.label(label);
        });
    }

    fn pick<T: Copy + PartialEq>(
        &mut self,
        label: &str,
        value: &mut T,
        options: &[T],
        name: fn(T) -> &'static str,
    ) {
        if let Some(moved) = probed(label, None, options.len()) {
            if let Some(option) = moved.and_then(|i| options.get(i)) {
                *value = *option;
            }
            return;
        }
        egui::ComboBox::from_label(label)
            .selected_text(name(*value))
            .show_ui(self.ui, |ui| {
                for option in options {
                    self.changed |= ui.selectable_value(value, *option, name(*option)).changed();
                }
            });
    }

    /// A slider in centimetres for a value kept in metres.
    fn cm(&mut self, label: &str, metres: &mut f32, range: std::ops::RangeInclusive<f32>) {
        // `describe` gives ranges in the unit of the file, which is metres.
        let (min, max) = (*range.start() / 100.0, *range.end() / 100.0);
        if let Some(moved) = probed(&label.replace("(cm)", "(m)"), Some((min, max)), 1) {
            if moved.is_some() {
                *metres = if *metres == max { min } else { max };
            }
            return;
        }
        let mut cm = *metres * 100.0;
        if self.ui.add(slider(&mut cm, range, label)).changed() {
            *metres = cm / 100.0;
            self.changed = true;
        }
    }

    /// Controls under an id of their own, for a group that appears several times.
    fn scope(&mut self, id: &str, body: impl FnOnce(&mut Editor)) {
        if probing() {
            return body(self);
        }
        let changed = self
            .ui
            .push_id(id, |ui| {
                let mut inner = Editor { ui, changed: false };
                body(&mut inner);
                inner.changed
            })
            .inner;
        self.changed |= changed;
    }

    /// Controls that belong to the one above them, set in from it.
    fn under(&mut self, body: impl FnOnce(&mut Editor)) {
        self.indent("under", body);
    }

    fn indent(&mut self, id: &str, body: impl FnOnce(&mut Editor)) {
        if probing() {
            return body(self);
        }
        let changed = self
            .ui
            .indent(id, |ui| {
                let mut inner = Editor { ui, changed: false };
                body(&mut inner);
                inner.changed
            })
            .inner;
        self.changed |= changed;
    }

    /// A button: true when it was pressed. What is not a control is left out while
    /// `describe` goes through the panel, which makes it thousands of times.
    fn button(&mut self, label: &str) -> bool {
        !probing() && self.ui.button(label).clicked()
    }

    /// A line of text between the controls.
    fn note(&mut self, text: &str) {
        if !probing() {
            self.ui.label(text);
        }
    }

    fn separator(&mut self) {
        if !probing() {
            self.ui.separator();
        }
    }

    fn section(&mut self, title: &str, body: impl FnOnce(&mut Editor)) {
        if probing() {
            return body(self);
        }
        let changed = egui::CollapsingHeader::new(title)
            .default_open(true)
            .show(self.ui, |ui| {
                let mut inner = Editor { ui, changed: false };
                body(&mut inner);
                inner.changed
            })
            .body_returned
            .unwrap_or(false);
        self.changed |= changed;
    }
}

fn grass_controls(e: &mut Editor, p: &mut GrassParams) {
    e.section("Blades", |e| {
        e.u("blades", &mut p.blades, 3..=200);
        e.f("height (m)", &mut p.height, 0.05..=2.5);
        e.f("height variation", &mut p.height_variation, 0.0..=0.9);
        e.f("width (m)", &mut p.width, 0.004..=0.08);
        e.f("curl", &mut p.curl, 0.0..=2.5);
        e.f("spread (m)", &mut p.spread, 0.02..=0.6);
        e.f("lean", &mut p.lean, 0.0..=1.3);
    });
    e.section("Colours", |e| {
        e.color("base", &mut p.base_color);
        e.color("tip", &mut p.tip_color);
        e.f("dry blades", &mut p.dry, 0.0..=1.0);
        e.color("dry", &mut p.dry_color);
    });
    e.section("Seed heads", |e| {
        e.f("share of stalks", &mut p.seed_heads, 0.0..=0.8);
        e.pick("type", &mut p.seed_head, &SeedHead::ALL, SeedHead::label);
        e.f("size", &mut p.seed_size, 0.3..=2.5);
        e.color("seeds", &mut p.seed_color);
    });
    e.section("Flowers", |e| {
        e.f("share of stalks", &mut p.flowers, 0.0..=0.6);
        e.pick(
            "flower",
            &mut p.flower,
            &GrassFlower::ALL,
            GrassFlower::label,
        );
        e.cm("width (cm)", &mut p.flower_size, 0.5..=12.0);
        e.color("petals", &mut p.flower_color);
        e.color("centre", &mut p.flower_centre);
    });
}

fn flower_controls(e: &mut Editor, p: &mut FlowerParams) {
    e.section("Stems", |e| {
        e.u("stems", &mut p.stems, 1..=20);
        e.f("height (m)", &mut p.height, 0.08..=2.5);
        e.f("height variation", &mut p.height_variation, 0.0..=0.8);
        e.f("stem radius (m)", &mut p.stem_radius, 0.001..=0.03);
        e.f("stem curve", &mut p.stem_curve, 0.0..=1.5);
        e.f("spread (m)", &mut p.spread, 0.0..=0.4);
        e.color("stem", &mut p.stem_color);
    });
    e.section("Leaves", |e| {
        e.u("leaves per stem", &mut p.leaves, 0..=16);
        e.u("leaves at the ground", &mut p.basal_leaves, 0..=24);
        e.f("leaf size (m)", &mut p.leaf_size, 0.02..=0.5);
        e.f("leaves reach up", &mut p.leaf_span, 0.2..=0.85);
        e.pick(
            "leaf shape",
            &mut p.leaf_shape,
            &LeafShape::LEAVES,
            LeafShape::label,
        );
        e.color("leaf", &mut p.leaf_color);
    });
    e.section("Flower heads", |e| {
        e.u("heads per stem", &mut p.heads, 1..=12);
        e.u("petals", &mut p.petals, 3..=40);
        e.u("petal layers", &mut p.petal_layers, 1..=4);
        e.f("petal length (m)", &mut p.petal_length, 0.005..=0.2);
        e.f("petal width (m)", &mut p.petal_width, 0.003..=0.12);
        e.f("cup", &mut p.cup, -1.0..=1.0);
        e.f("curl", &mut p.curl, -1.5..=1.5);
        e.f("pointed", &mut p.pointed, 0.0..=1.0);
        e.color("petal", &mut p.petal_color);
        e.color("petal base", &mut p.petal_inner);
        e.f("centre size (m)", &mut p.centre_size, 0.002..=0.15);
        e.color("centre", &mut p.centre_color);
        e.f("nod", &mut p.nod, 0.0..=2.2);
    });
    e.section("Tassels and hairs", |e| {
        e.f("tassel length (m)", &mut p.tassels, 0.0..=0.2);
        e.color("tassel", &mut p.tassel_color);
        e.u("stinging hairs per joint", &mut p.hairs, 0..=12);
    });
}

/// A weight in the unit that suits its size.
fn weight(kg: f32) -> String {
    if kg >= 1000.0 {
        format!("{:.2} t", kg / 1000.0)
    } else if kg >= 10.0 {
        format!("{kg:.0} kg")
    } else if kg >= 1.0 {
        format!("{kg:.1} kg")
    } else {
        format!("{:.0} g", kg * 1000.0)
    }
}

/// The estimated weight of a plant and of its kinds of parts.
fn weight_summary(mass: &Mass, separator: &str) -> String {
    let mut text = format!("weighs about {}", weight(mass.total()));
    let parts = [
        ("wood and stems", mass.wood),
        ("leaves", mass.leaves),
        ("flowers", mass.flowers),
        ("fruits", mass.fruits),
    ];
    let parts: Vec<String> = parts
        .iter()
        .filter(|(_, kg)| *kg > 0.0)
        .map(|(name, kg)| format!("{name} {}", weight(*kg)))
        .collect();
    if parts.len() > 1 {
        text += separator;
        text += &parts.join(", ");
    }
    text
}

/// The wood itself: what branches weigh and how they carry it, and the bark.
fn wood_controls(e: &mut Editor, wood: &mut Wood) {
    e.section("Wood properties", |e| {
        e.f("density (kg/m³)", &mut wood.density, 100.0..=1300.0);
        e.f("flexibility", &mut wood.flexibility, 0.2..=10.0);
        e.f("strength (MPa)", &mut wood.strength, 5.0..=150.0);
        e.f("posture control (MPa)", &mut wood.reaction, 0.0..=30.0);
        e.cm("bark at the ground (cm)", &mut wood.bark_base, 0.0..=12.0);
        e.cm("bark at the top (cm)", &mut wood.bark_top, 0.0..=3.0);
        e.f("bark gradient", &mut wood.bark_falloff, 0.3..=4.0);
        e.f("sink into the ground (m)", &mut wood.sink, 0.0..=2.0);
        e.pick("remains", &mut wood.remains, &Remains::ALL, Remains::label);
        if wood.remains != Remains::Standing {
            e.f("cut at (m)", &mut wood.cut, 0.0..=3.0);
            e.pick("face", &mut wood.face, &Face::ALL, Face::label);
            e.f("years since", &mut wood.years, 0.0..=30.0);
        }
        if wood.remains == Remains::Fallen || (wood.remains == Remains::Felled && wood.years > 1.0)
        {
            e.f("thinnest wood kept", &mut wood.thinnest, 0.05..=1.0);
        }
    });
}

fn woody_controls(e: &mut Editor, p: &mut WoodyParams, bush: bool) {
    e.section("Wood", |e| {
        e.f(
            "height (m)",
            &mut p.height,
            0.1..=if bush { 4.0 } else { 20.0 },
        );
        e.f("trunk radius (m)", &mut p.trunk_radius, 0.003..=0.8);
        e.u("stems", &mut p.stems, 1..=20);
        e.f("stem spread (°)", &mut p.stem_spread, 0.0..=85.0);
        e.u("branching levels", &mut p.levels, 1..=4);
        e.u("branches", &mut p.branches, 2..=14);
        e.f("bare trunk", &mut p.branch_start, 0.02..=0.8);
        e.f("branch angle (°)", &mut p.branch_angle, 10.0..=90.0);
        e.pick(
            "arrangement",
            &mut p.arrangement,
            &Phyllotaxis::ALL,
            Phyllotaxis::label,
        );
        e.f("branch length", &mut p.branch_length, 0.2..=1.0);
        e.f("gnarl", &mut p.gnarl, 0.0..=1.5);
        e.f("upward / weeping", &mut p.upward, -1.5..=1.5);
        e.f("competition for light", &mut p.light, 0.0..=2.0);
        e.f("shed below light", &mut p.shed, 0.0..=0.6);
        e.f("side branches", &mut p.ramify, 0.3..=3.0);
        e.f("broken limbs", &mut p.broken, 0.0..=0.6);
        e.f("dead limbs", &mut p.dead, 0.0..=0.6);
        e.f("crown taper", &mut p.crown_taper, 0.0..=1.0);
        e.pick("bark", &mut p.bark, &BarkStyle::ALL, BarkStyle::label);
        e.color("bark colour", &mut p.bark_color);
    });
    e.section("Clipping", |e| {
        let clip = &mut p.clip;
        e.pick(
            "clipped to",
            &mut clip.shape,
            &ClipShape::ALL,
            ClipShape::label,
        );
        if !clip.on() {
            return;
        }
        e.under(|e| {
            e.f("length (m)", &mut clip.length, 0.5..=30.0);
            e.f("width (m)", &mut clip.width, 0.2..=4.0);
            e.f("batter", &mut clip.batter, 0.0..=0.8);
            e.f("rounded edges", &mut clip.round, 0.0..=1.0);
        });
    });
    wood_controls(e, &mut p.wood);
    e.section("Leaves", |e| {
        e.check("leaves", &mut p.leaves);
        e.pick(
            "leaf shape",
            &mut p.leaf_shape,
            &LeafShape::LEAVES,
            LeafShape::label,
        );
        e.u("leaves per card", &mut p.leaf_spray, 1..=9);
        e.f("card size (m)", &mut p.leaf_size, 0.04..=1.2);
        e.f("density (per m)", &mut p.leaf_density, 1.0..=24.0);
        e.f("droop", &mut p.leaf_droop, 0.0..=2.0);
        e.f("flutter", &mut p.leaf_flutter, 0.0..=4.0);
        e.color("leaf", &mut p.leaf_color);
        e.color("leaf edge", &mut p.leaf_accent);
        e.f("withered leaves", &mut p.withered, 0.0..=1.0);
    });
    e.section("Flowers", |e| {
        e.check("flowers", &mut p.flowers);
        e.f("density", &mut p.flower_density, 0.0..=4.0);
        e.f("size (m)", &mut p.flower_size, 0.01..=0.4);
        e.u("petals", &mut p.flower_petals, 3..=12);
        e.u("blossoms per head", &mut p.flower_head, 1..=40);
        e.f("rim of large florets", &mut p.flower_rim, 0.0..=1.5);
        e.color("petal", &mut p.flower_color);
        e.color("centre", &mut p.flower_centre);
    });
    e.section(if bush { "Berries" } else { "Fruits" }, |e| {
        e.check(if bush { "berries" } else { "fruits" }, &mut p.fruits);
        e.f("density", &mut p.fruit_density, 0.0..=1.0);
        e.f("size (m)", &mut p.fruit_size, 0.004..=0.25);
        e.u("per cluster", &mut p.fruit_cluster, 1..=12);
        e.f("hang (m)", &mut p.fruit_hang, 0.0..=0.4);
        e.color("colour", &mut p.fruit_color);
        e.color("blush", &mut p.fruit_blush);
    });
    organ_controls(e, &mut p.organs);
}

/// What a woody plant carries beside leaves, flowers and fruit, and how its wood is drawn.
fn organ_controls(e: &mut Editor, o: &mut Organs) {
    e.section("Organs", |e| {
        e.scope("tip", |e| {
            let tip = &mut o.tip;
            e.pick(
                "at twig ends",
                &mut tip.kind,
                &OrganKind::ALL,
                OrganKind::label,
            );
            if tip.kind == OrganKind::None {
                return;
            }
            e.under(|e| {
                e.f("share of twigs", &mut tip.share, 0.0..=1.0);
                organ_shape_controls(e, tip);
            });
        });
        e.scope("beard", |e| {
            let beard = &mut o.beard;
            e.f("beards (per m)", &mut beard.density, 0.0..=6.0);
            if beard.density <= 0.0 {
                return;
            }
            e.under(|e| {
                e.f("length (m)", &mut beard.length, 0.1..=4.0);
                e.cm("thickness (cm)", &mut beard.thickness, 0.1..=3.0);
                e.color("string", &mut beard.color);
                e.u("beads", &mut beard.beads, 0..=12);
                e.cm("bead size (cm)", &mut beard.bead_size, 0.5..=20.0);
                e.color("bead", &mut beard.bead_color);
                e.u("moss tufts", &mut beard.fuzz, 0..=12);
                e.cm("tuft size (cm)", &mut beard.fuzz_size, 1.0..=30.0);
                e.color("moss", &mut beard.fuzz_color);
            });
        });
        e.scope("fringe", |e| {
            let fringe = &mut o.fringe;
            e.f("hairs (per m)", &mut fringe.density, 0.0..=400.0);
            if fringe.density <= 0.0 {
                return;
            }
            e.under(|e| {
                e.cm("length (cm)", &mut fringe.length, 1.0..=60.0);
                e.cm("width (cm)", &mut fringe.width, 0.2..=6.0);
                e.u("out to branch level", &mut fringe.levels, 0..=4);
                e.color("hair base", &mut fringe.base);
                e.color("hair tip", &mut fringe.tip);
            });
        });
        e.scope("thorns", |e| {
            let thorns = &mut o.thorns;
            e.f("thorns (per m)", &mut thorns.density, 0.0..=40.0);
            if thorns.density <= 0.0 {
                return;
            }
            e.under(|e| {
                e.cm("length (cm)", &mut thorns.length, 1.0..=40.0);
                e.cm("width (cm)", &mut thorns.width, 0.3..=8.0);
                e.u("out to branch level", &mut thorns.levels, 0..=4);
                e.color("thorn", &mut thorns.color);
            });
        });
    });
    e.section("Trunk shape", |e| {
        e.f("swollen base", &mut o.flesh.base, 0.0..=2.0);
        e.f("belly", &mut o.flesh.belly, 0.0..=2.0);
        e.f("belly height", &mut o.flesh.belly_at, 0.05..=0.9);
        e.f("club ends", &mut o.flesh.club, 0.0..=3.0);
        e.f("flesh density (kg/m³)", &mut o.flesh.density, 50.0..=1200.0);
        e.u("strands", &mut o.strands.count, 0..=9);
        if o.strands.count > 0 {
            e.under(|e| {
                e.f("twist", &mut o.strands.twist, 0.0..=2.0);
                e.f("root flare", &mut o.strands.roots, 0.0..=1.5);
            });
        }
    });
}

/// The shape and colours of an organ.
fn organ_shape_controls(e: &mut Editor, tip: &mut TipOrgan) {
    e.f("size (m)", &mut tip.size, 0.03..=1.5);
    match tip.kind {
        OrganKind::Curl => {
            e.f("thickness", &mut tip.width, 0.1..=2.0);
            e.f("turns", &mut tip.turns, 0.5..=4.0);
        }
        OrganKind::Blossom => {
            e.u("petals", &mut tip.petals, 3..=16);
            e.u("petal rings", &mut tip.petal_layers, 1..=5);
            e.f("cup", &mut tip.cup, 0.0..=1.0);
            e.color("petal", &mut tip.color);
            e.color("petal base", &mut tip.blush);
            e.color("centre", &mut tip.centre);
        }
        _ => {
            e.f("width", &mut tip.width, 0.1..=2.5);
            e.u("ribs", &mut tip.ribs, 0..=14);
            e.f("rib depth", &mut tip.rib_depth, 0.0..=0.6);
            e.f("bend", &mut tip.bend, 0.0..=1.0);
            e.f("hang (m)", &mut tip.hang, 0.0..=1.5);
            e.color("far end", &mut tip.color);
            e.color("at the twig", &mut tip.blush);
        }
    }
}

/// A plant from a recipe: the stems, then every axis rule with what grows on it.
fn recipe_controls(e: &mut Editor, p: &mut RecipeParams) {
    e.section("Recipe", |e| {
        e.u("stems", &mut p.stems, 1..=64);
        e.f("ground patch (m)", &mut p.patch, 0.0..=1.5);
        e.f("stem spread (°)", &mut p.spread, 0.0..=60.0);
        if e.button("random recipe") {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            let glow = p.glow;
            let look = p.look;
            *p = RecipeParams::random(&mut Rng::new(nanos));
            p.glow = glow;
            p.look = look;
            e.changed = true;
        }
    });
    wood_controls(e, &mut p.wood);
    if p.rules.is_empty() {
        p.rules.push(AxisRule::default());
        e.changed = true;
    }
    let count = p.rules.len();
    let mut remove = None;
    for (i, rule) in p.rules.iter_mut().enumerate() {
        let title = if i == 0 {
            "Axis 0 (stems)".to_string()
        } else {
            format!("Axis {i}")
        };
        e.scope(&title, |e| {
            e.section(&title, |e| {
                axis_controls(e, rule, count);
                if i > 0 && e.button("remove this axis rule") {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(gone) = remove {
        p.rules.remove(gone);
        // What grew by the rule goes with it; later rules move down one place.
        for rule in &mut p.rules {
            rule.grows.retain(|a| a.grows != Grows::Axis(gone));
            for a in &mut rule.grows {
                if let Grows::Axis(i) = &mut a.grows
                    && *i > gone
                {
                    *i -= 1;
                }
            }
        }
        e.changed = true;
    }
    if p.rules.len() < verdant::plant::recipe::MOST_RULES && e.button("add an axis rule") {
        p.rules.push(added_rule());
        e.changed = true;
    }
}

/// The rule "add an axis rule" makes: a twig, where the first rule is a stem.
fn added_rule() -> AxisRule {
    AxisRule {
        length: 0.4,
        radius: 0.008,
        ..AxisRule::default()
    }
}

/// What an attachment grows once the list of the panel is set to `what`, in a recipe
/// of so many rules.
fn picked(what: &str, rules: usize) -> Grows {
    match what {
        "Axis" => Grows::Axis(rules.min(2).saturating_sub(1)),
        "Organ" => Grows::Organ(TipOrgan {
            kind: OrganKind::Orb,
            size: 0.1,
            ..TipOrgan::default()
        }),
        _ => Grows::Leaf(LeafRule::default()),
    }
}

fn axis_controls(e: &mut Editor, rule: &mut AxisRule, rules: usize) {
    e.f("length (m)", &mut rule.length, 0.02..=6.0);
    e.f("length variation", &mut rule.vary, 0.0..=0.9);
    e.cm("radius (cm)", &mut rule.radius, 0.1..=25.0);
    e.f("tip / foot", &mut rule.tip, 0.02..=1.5);
    e.u("joints", &mut rule.segments, 2..=24);
    e.f("upward / hanging", &mut rule.upward, -3.0..=3.0);
    e.f("curve", &mut rule.curve, -6.0..=6.0);
    e.f("twist", &mut rule.twist, -3.0..=3.0);
    e.f("wander", &mut rule.wander, 0.0..=2.0);
    e.pick("skin", &mut rule.bark, &BarkStyle::ALL, BarkStyle::label);
    e.color("skin colour", &mut rule.color);
    e.f("swollen base", &mut rule.flesh.base, 0.0..=2.0);
    e.f("belly", &mut rule.flesh.belly, 0.0..=2.0);
    if rule.flesh.belly > 0.0 {
        e.under(|e| e.f("belly height", &mut rule.flesh.belly_at, 0.05..=0.9));
    }
    e.f("club end", &mut rule.flesh.club, 0.0..=3.0);
    e.u("strands", &mut rule.strands.count, 0..=9);
    if rule.strands.count > 0 {
        e.under(|e| {
            e.f("twist", &mut rule.strands.twist, 0.0..=2.0);
            e.f("root flare", &mut rule.strands.roots, 0.0..=1.5);
        });
    }
    e.scope("thorns", |e| {
        let thorns = &mut rule.thorns;
        e.f("thorns (per m)", &mut thorns.density, 0.0..=40.0);
        if thorns.density > 0.0 {
            e.under(|e| {
                e.cm("length (cm)", &mut thorns.length, 1.0..=40.0);
                e.cm("width (cm)", &mut thorns.width, 0.3..=8.0);
                e.color("thorn", &mut thorns.color);
            });
        }
    });
    e.scope("fringe", |e| {
        let fringe = &mut rule.fringe;
        e.f("hairs (per m)", &mut fringe.density, 0.0..=400.0);
        if fringe.density > 0.0 {
            e.under(|e| {
                e.cm("length (cm)", &mut fringe.length, 1.0..=60.0);
                e.cm("width (cm)", &mut fringe.width, 0.2..=6.0);
                e.color("hair base", &mut fringe.base);
                e.color("hair tip", &mut fringe.tip);
            });
        }
    });
    e.scope("beard", |e| {
        let beard = &mut rule.beard;
        e.f("beards (per m)", &mut beard.density, 0.0..=6.0);
        if beard.density > 0.0 {
            e.under(|e| {
                e.f("length (m)", &mut beard.length, 0.1..=4.0);
                e.cm("thickness (cm)", &mut beard.thickness, 0.1..=3.0);
                e.color("string", &mut beard.color);
                e.u("beads", &mut beard.beads, 0..=12);
                e.cm("bead size (cm)", &mut beard.bead_size, 0.5..=20.0);
                e.color("bead", &mut beard.bead_color);
                e.u("moss tufts", &mut beard.fuzz, 0..=12);
                e.cm("tuft size (cm)", &mut beard.fuzz_size, 1.0..=30.0);
                e.color("moss", &mut beard.fuzz_color);
            });
        }
    });
    e.note("grows on it:");
    let mut remove = None;
    for (j, attach) in rule.grows.iter_mut().enumerate() {
        e.scope(&format!("attach {j}"), |e| {
            e.separator();
            attach_controls(e, attach, rules);
            if e.button("remove") {
                remove = Some(j);
            }
        });
    }
    if let Some(j) = remove {
        rule.grows.remove(j);
        e.changed = true;
    }
    if rule.grows.len() < verdant::plant::recipe::MOST_ATTACHMENTS && e.button("add what grows") {
        rule.grows.push(Attach::default());
        e.changed = true;
    }
}

fn attach_controls(e: &mut Editor, a: &mut Attach, rules: usize) {
    let mut what = a.grows.label();
    e.pick("grows", &mut what, &["Leaf", "Organ", "Axis"], |name| name);
    if what != a.grows.label() {
        a.grows = picked(what, rules);
        e.changed = true;
    }
    match &mut a.grows {
        Grows::Axis(i) => {
            let mut rule = *i as u32;
            e.u("by axis rule", &mut rule, 0..=rules as u32 - 1);
            *i = rule as usize;
        }
        Grows::Organ(organ) => {
            let mut kinds = OrganKind::ALL;
            kinds.rotate_left(1);
            e.pick(
                "organ",
                &mut organ.kind,
                &kinds[..kinds.len() - 1],
                OrganKind::label,
            );
            e.under(|e| organ_shape_controls(e, organ));
        }
        Grows::Leaf(leaf) => {
            e.pick(
                "leaf shape",
                &mut leaf.shape,
                &LeafShape::LEAVES,
                LeafShape::label,
            );
            e.u("leaves per card", &mut leaf.spray, 1..=9);
            e.f("size (m)", &mut leaf.size, 0.02..=1.5);
            e.f("droop", &mut leaf.droop, -1.0..=1.5);
            e.color("leaf", &mut leaf.color);
            e.color("leaf edge", &mut leaf.accent);
        }
    }
    e.pick("where", &mut a.place, &Place::ALL, Place::label);
    e.u(
        if a.place == Place::Rings {
            "rings"
        } else {
            "how many"
        },
        &mut a.count,
        0..=32,
    );
    if a.place == Place::Rings {
        e.u("in each ring", &mut a.per_ring, 1..=12);
    }
    if matches!(a.place, Place::Along | Place::Rings) {
        e.f("from", &mut a.from, 0.0..=1.0);
        e.f("to", &mut a.to, 0.0..=1.0);
        e.f("shrink further out", &mut a.shrink, 0.0..=1.0);
    }
    e.f("angle (°)", &mut a.angle, 0.0..=180.0);
    e.f("size", &mut a.scale, 0.1..=1.5);
    e.f("chance", &mut a.share, 0.0..=1.0);
}

fn conifer_controls(e: &mut Editor, p: &mut ConiferParams) {
    e.section("Wood", |e| {
        e.pick(
            "crown",
            &mut p.habit,
            &ConiferHabit::ALL,
            ConiferHabit::label,
        );
        e.f("height (m)", &mut p.height, 1.0..=30.0);
        e.f("trunk radius (m)", &mut p.trunk_radius, 0.03..=0.8);
        e.f("bare trunk", &mut p.crown_start, 0.0..=0.8);
        e.u("rings of branches", &mut p.whorls, 3..=36);
        e.u("branches per ring", &mut p.branches_per_whorl, 3..=10);
        e.f("branch length", &mut p.branch_length, 0.04..=0.5);
        e.f("droop (°)", &mut p.droop, -75.0..=45.0);
        e.f("crown shape", &mut p.crown_shape, 0.2..=2.0);
        e.f("lost and dead branches", &mut p.gaps, 0.0..=1.0);
        e.u("stubs on the trunk", &mut p.stubs, 0..=30);
        e.f("dead branches", &mut p.dead, 0.0..=0.6);
        e.f("withered sprigs", &mut p.withered, 0.0..=1.0);
        e.pick("bark", &mut p.bark, &BarkStyle::ALL, BarkStyle::label);
        e.color("bark colour", &mut p.bark_color);
    });
    wood_controls(e, &mut p.wood);
    e.section("Needles", |e| {
        e.f("sprig size (m)", &mut p.sprig_size, 0.1..=1.5);
        e.f("density (per m)", &mut p.sprig_density, 0.5..=8.0);
        e.f("hanging", &mut p.hang, 0.0..=1.0);
        e.pick(
            "picture",
            &mut p.needle_shape,
            &[LeafShape::Needles, LeafShape::Shoot, LeafShape::Tuft],
            LeafShape::label,
        );
        e.check("single needles up close (pines)", &mut p.real_needles);
        e.color("needles", &mut p.needle_color);
        e.color("new growth", &mut p.needle_accent);
    });
    e.section("Cones", |e| {
        e.check("cones", &mut p.cones);
        e.f("density", &mut p.cone_density, 0.0..=1.0);
        e.f("size (m)", &mut p.cone_size, 0.02..=0.3);
        e.pick(
            "shape",
            &mut p.cone_shape,
            &ConeShape::ALL,
            ConeShape::label,
        );
        e.color("colour", &mut p.cone_color);
    });
}

fn palm_controls(e: &mut Editor, p: &mut PalmParams) {
    e.section("Trunk", |e| {
        e.f("height (m)", &mut p.height, 0.2..=20.0);
        e.f("radius (m)", &mut p.trunk_radius, 0.04..=0.6);
        e.f("curve", &mut p.trunk_curve, 0.0..=0.6);
        e.color("bark colour", &mut p.bark_color);
    });
    wood_controls(e, &mut p.wood);
    e.section("Fronds", |e| {
        e.u("fronds", &mut p.fronds, 3..=50);
        e.f("length (m)", &mut p.frond_length, 0.4..=6.0);
        e.f("droop", &mut p.frond_droop, 0.0..=2.6);
        e.u("dead fronds kept", &mut p.dead_fronds, 0..=30);
        e.f("yellowing fronds", &mut p.withered, 0.0..=0.8);
        e.color("frond", &mut p.frond_color);
        e.color("frond tips", &mut p.frond_accent);
    });
    e.section("Fruits", |e| {
        e.u("coconuts / dates", &mut p.coconuts, 0..=40);
        e.f("size (m)", &mut p.coconut_size, 0.02..=0.3);
        e.color("colour", &mut p.coconut_color);
    });
}

fn fern_controls(e: &mut Editor, p: &mut FernParams) {
    e.section("Fronds", |e| {
        e.u("fronds", &mut p.fronds, 3..=40);
        e.f("length (m)", &mut p.frond_length, 0.15..=3.0);
        e.f("length variation", &mut p.length_variation, 0.0..=0.8);
        e.f("rise (°)", &mut p.rise, 10.0..=88.0);
        e.f("droop", &mut p.droop, 0.0..=2.6);
        e.color("frond", &mut p.frond_color);
        e.color("frond tips", &mut p.frond_accent);
    });
}

/// The light each group of parts gives off; only the groups the plant has are shown.
fn glow_controls(e: &mut Editor, glow: &mut PlantGlow, groups: &[GlowGroup]) {
    e.section("Glow", |e| {
        for group in groups {
            let part = glow.group_mut(*group);
            e.scope(group.label(), |e| {
                e.pick(
                    group.label(),
                    &mut part.pattern,
                    &GlowPattern::ALL,
                    GlowPattern::label,
                );
                if part.pattern == GlowPattern::Off {
                    return;
                }
                e.indent("glow", |e| {
                    e.color("colour", &mut part.color);
                    e.f("strength", &mut part.strength, 0.0..=20.0);
                    e.pick(
                        "strongest",
                        &mut part.place,
                        &GlowPlace::ALL,
                        GlowPlace::label,
                    );
                    if part.place != GlowPlace::Even {
                        e.f("reach", &mut part.reach, 0.05..=1.0);
                    }
                });
            });
        }
        if glow.is_on() {
            e.note("Pulse");
            e.f("depth", &mut glow.pulse.depth, 0.0..=1.0);
            e.f("breaths per second", &mut glow.pulse.rate, 0.0..=3.0);
            e.f("waves up the plant", &mut glow.pulse.travel, 0.0..=6.0);
            e.f("limbs out of step", &mut glow.pulse.scatter, 0.0..=1.0);
        }
    });
}

/// The season shown and how the plant goes through the year.
fn season_controls(e: &mut Editor, seasons: &mut Seasons) {
    e.section("Season", |e| {
        e.pick("season", &mut seasons.season, &Season::ALL, Season::label);
        e.pick(
            "leaves over the year",
            &mut seasons.habit,
            &LeafHabit::ALL,
            LeafHabit::label,
        );
        e.f("turned in autumn", &mut seasons.turned, 0.0..=1.0);
        e.color("autumn leaves", &mut seasons.autumn);
        e.color("autumn edges", &mut seasons.autumn_edge);
        e.color("withered in winter", &mut seasons.winter);
        e.check("fruit stays in winter", &mut seasons.fruit_stays);
    });
}

/// Colour gradients, sheen, translucency and leaf shaping of each group of parts; only
/// the groups the plant has are shown.
fn look_controls(e: &mut Editor, look: &mut PlantLook, groups: &[GlowGroup]) {
    e.section("Look", |e| {
        e.f("crown shade", &mut look.crown_shade, 0.0..=1.0);
        for group in groups {
            let part = look.group_mut(*group);
            let thin = matches!(group, GlowGroup::Leaves | GlowGroup::Flowers);
            e.note(group.label());
            e.scope(group.label(), |e| {
                e.indent("look", |e| {
                    e.f("gradient", &mut part.gradient.amount, 0.0..=1.0);
                    if part.gradient.is_on() {
                        e.color("towards", &mut part.gradient.color);
                        e.pick("runs", &mut part.gradient.along, &Along::ALL, Along::label);
                        e.f("reach", &mut part.gradient.reach, 0.05..=1.0);
                    }
                    e.f("iridescence", &mut part.iridescence, 0.0..=1.0);
                    if part.iridescence > 0.0 {
                        e.f("film, nm", &mut part.film, 150.0..=700.0);
                    }
                    if thin {
                        e.f("light through", &mut part.translucency, 0.0..=1.0);
                        if *group == GlowGroup::Leaves {
                            e.f("cells between veins", &mut part.cells, 0.0..=24.0);
                        }
                        e.f("twist", &mut part.form.twist, -3.0..=3.0);
                        e.f("rolled tip", &mut part.form.roll, -4.0..=4.0);
                        e.f("wavy edge", &mut part.form.wave, 0.0..=0.6);
                        if part.form.wave != 0.0 {
                            e.f("waves", &mut part.form.waves, 0.0..=5.0);
                        }
                        if !part.form.is_plain() {
                            e.u("columns (0: as needed)", &mut part.form.columns, 0..=16);
                        }
                    }
                });
            });
        }
    });
}

fn ui(
    mut contexts: EguiContexts,
    mut viewer: ResMut<Viewer>,
    mut wind: ResMut<Wind>,
    mut scene: ResMut<Scene>,
    mut glow: ResMut<GlowView>,
    script: Res<Script>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if viewer.hide_ui {
        return Ok(());
    }
    if !script.steps.is_empty() {
        // A script counts frames, and frames are not of one length: nothing may ease in.
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
    }
    let mut root = egui::Ui::new(
        ctx.clone(),
        "viewport".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let viewer = &mut *viewer;
    let width = egui::Panel::left("controls")
        .resizable(false)
        .exact_size(340.0)
        .show(&mut root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let (mut shown, mut gain) = (*scene, glow.gain);
                controls(ui, viewer, &mut wind, &mut shown, &mut gain);
                // Written only on a change, so that the lights are not set every frame.
                if shown != *scene {
                    *scene = shown;
                }
                if gain != glow.gain {
                    glow.gain = gain;
                }
            });
        })
        .response
        .rect
        .width();
    viewer.panel_width = width;
    Ok(())
}

/// The controls of one plant's parameters. True when one of them was changed.
fn plant_controls(ui: &mut egui::Ui, params: &mut PlantParams, groups: &[GlowGroup]) -> bool {
    let mut editor = Editor { ui, changed: false };
    if let Some(growth) = params.growth_mut().filter(|g| !g.ranges.is_empty()) {
        growth_controls(&mut editor, growth);
    }
    match params {
        PlantParams::Grass(p) => grass_controls(&mut editor, p),
        PlantParams::Flower(p) => flower_controls(&mut editor, p),
        PlantParams::Bush(p) => woody_controls(&mut editor, p, true),
        PlantParams::Tree(p) => woody_controls(&mut editor, p, false),
        PlantParams::Conifer(p) => conifer_controls(&mut editor, p),
        PlantParams::Palm(p) => palm_controls(&mut editor, p),
        PlantParams::Fern(p) => fern_controls(&mut editor, p),
        PlantParams::Recipe(p) => recipe_controls(&mut editor, p),
    }
    season_controls(&mut editor, params.seasons_mut());
    look_controls(&mut editor, params.look_mut(), groups);
    glow_controls(&mut editor, params.glow_mut(), groups);
    editor.changed
}

/// The age slider: the other controls are the plant at the age its preset describes.
fn growth_controls(e: &mut Editor, growth: &mut verdant::plant::Growth) {
    e.f("age", &mut growth.age, 0.0..=1.0);
    e.note(&format!(
        "{}; the controls below are the plant at {:.2}",
        verdant::plant::age::stage(growth.age),
        growth.mature
    ));
    e.separator();
}

fn controls(
    ui: &mut egui::Ui,
    viewer: &mut Viewer,
    wind: &mut Wind,
    scene: &mut Scene,
    glow_gain: &mut f32,
) {
    ui.heading("Verdant");
    ui.label("Drag to orbit, right-drag to pan, scroll to zoom.");
    ui.separator();

    let kind = viewer.spec.kind();
    let mut new_kind = kind;
    egui::ComboBox::from_label("kind")
        .selected_text(kind.label())
        .show_ui(ui, |ui| {
            for k in PlantKind::ALL {
                ui.selectable_value(&mut new_kind, k, k.label());
            }
        });
    if new_kind != kind {
        viewer.set(new_kind, 0);
    }
    let kind = new_kind;
    let presets = kind.presets();
    let mut preset = viewer.preset % presets.len();
    egui::ComboBox::from_label("preset")
        .selected_text(presets[preset])
        .show_ui(ui, |ui| {
            for (i, name) in presets.iter().enumerate() {
                ui.selectable_value(&mut preset, i, *name);
            }
        });
    if preset != viewer.preset {
        viewer.set(kind, preset);
    }
    ui.horizontal(|ui| {
        if ui
            .add(egui::DragValue::new(&mut viewer.spec.seed).prefix("seed "))
            .changed()
        {
            viewer.dirty = true;
        }
        if ui.button("Random").clicked() {
            viewer.spec.seed = viewer
                .spec
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223)
                % 100_000;
            viewer.dirty = true;
        }
        if ui.button("Reset").clicked() {
            viewer.set(kind, preset);
        }
    });
    if ui
        .add(egui::Slider::new(&mut viewer.spec.detail, 0.3..=2.0).text("mesh detail"))
        .changed()
    {
        viewer.dirty = true;
    }
    ui.label(&viewer.stats);
    ui.separator();

    let groups: Vec<GlowGroup> = GlowGroup::ALL
        .into_iter()
        .filter(|group| {
            // What the season took off is still the plant's: its controls stay.
            viewer.plant.as_ref().is_none_or(|plant| {
                plant
                    .parts
                    .iter()
                    .map(|part| part.name)
                    .chain(plant.season_took.iter().copied())
                    .any(|name| GlowGroup::of(name) == Some(*group))
            })
        })
        .collect();
    viewer.dirty |= plant_controls(ui, &mut viewer.spec.params, &groups);

    egui::CollapsingHeader::new("Wind")
        .default_open(true)
        .show(ui, |ui| {
            ui.add(egui::Slider::new(&mut wind.strength, 0.0..=4.0).text("strength"));
            let mut degrees = wind.direction.to_degrees();
            if ui
                .add(egui::Slider::new(&mut degrees, 0.0..=360.0).text("direction (°)"))
                .changed()
            {
                wind.direction = degrees.to_radians();
            }
            ui.add(egui::Slider::new(&mut wind.gust, 0.0..=1.0).text("gusts"));
            ui.add(egui::Slider::new(&mut wind.gust_scale, 0.05..=2.0).text("gust size"));
            ui.add(egui::Slider::new(&mut wind.gust_speed, 0.0..=5.0).text("gust speed"));
        });

    egui::CollapsingHeader::new("View")
        .default_open(true)
        .show(ui, |ui| {
            egui::ComboBox::from_label("scene")
                .selected_text(scene.label())
                .show_ui(ui, |ui| {
                    for option in Scene::ALL {
                        ui.selectable_value(scene, option, option.label());
                    }
                });
            ui.add(egui::Slider::new(glow_gain, 0.0..=4.0).text("glow shown ×"));
            ui.checkbox(&mut viewer.ground, "ground");
            if ui.checkbox(&mut viewer.patch, "patch of plants").changed() {
                viewer.dirty = true;
                viewer.reframe = true;
            }
            if ui
                .checkbox(
                    &mut viewer.weights,
                    "show wind weights (bend, sway, flutter as RGB)",
                )
                .changed()
            {
                viewer.dirty = true;
            }
            let mut size = viewer.texture_size;
            egui::ComboBox::from_label("texture size")
                .selected_text(size.to_string())
                .show_ui(ui, |ui| {
                    for option in [128, 256, 512, 1024] {
                        ui.selectable_value(&mut size, option, option.to_string());
                    }
                });
            if size != viewer.texture_size {
                viewer.texture_size = size;
                viewer.dirty = true;
            }
            if ui.button("Frame plant").clicked() {
                viewer.reframe = true;
                viewer.dirty = true;
            }
        });

    egui::CollapsingHeader::new("Export")
        .default_open(true)
        .show(ui, |ui| {
            ui.checkbox(
                &mut viewer.wind_as_color,
                "wind weights in COLOR_0 (default: _WIND)",
            );
            let (mut lods, mut lod) = (viewer.lods, viewer.lod);
            ui.add(egui::Slider::new(&mut lods, 1..=6).text("levels of detail"));
            lod = lod.min(lods - 1);
            if lods > 1 {
                ui.add(egui::Slider::new(&mut lod, 0..=lods - 1).text("level on show"));
            }
            let mut cards = viewer.cards;
            ui.checkbox(
                &mut cards,
                "cards for small branches in the last two levels",
            );
            let mut voxels = viewer.voxels;
            ui.checkbox(
                &mut voxels,
                "solid voxels for small branches in the last level",
            );
            if (lods, lod, cards, voxels) != (viewer.lods, viewer.lod, viewer.cards, viewer.voxels)
            {
                (viewer.lods, viewer.lod, viewer.cards, viewer.voxels) = (lods, lod, cards, voxels);
                viewer.dirty = true;
            }
            ui.checkbox(
                &mut viewer.lod_files,
                "a file per level (name_lod1.glb, ...)",
            );
            ui.checkbox(
                &mut viewer.save_params,
                "save the parameters too (name.json)",
            );
            ui.checkbox(&mut viewer.collision, "collision shapes: limbs as capsules");
            if viewer.collision {
                ui.indent("collision", |ui| {
                    ui.checkbox(&mut viewer.collision_leaves, "spheres over the foliage");
                    ui.add(
                        egui::Slider::new(&mut viewer.collision_thinnest, 0.005..=0.3)
                            .text("thinnest limb, m"),
                    );
                });
            }
            ui.checkbox(&mut viewer.show_collision, "show the collision shapes");
            if ui.button("Export .glb").clicked()
                && let Some(plant) = &viewer.plant
            {
                let path = PathBuf::from("exports").join(export_name(&plant.spec, viewer.preset));
                let options = ExportOptions {
                    texture_size: viewer.texture_size,
                    wind_as_color: viewer.wind_as_color,
                    lods: viewer.lods,
                    lod_files: viewer.lod_files,
                    cards: viewer.cards,
                    voxels: viewer.voxels,
                    params_file: viewer.save_params,
                    collision: viewer.collision_options(),
                    impostor: None,
                };
                viewer.message = match write_glb(plant, &path, &options) {
                    Ok(files) if files.len() > 1 => {
                        format!("Saved {} and {} more", path.display(), files.len() - 1)
                    }
                    Ok(_) => format!("Saved {}", path.display()),
                    Err(error) => format!("Export failed: {error}"),
                };
            }
            ui.separator();
            ui.label("Parameter file");
            ui.text_edit_singleline(&mut viewer.params_path);
            ui.horizontal(|ui| {
                let path = PathBuf::from(viewer.params_path.trim());
                if ui.button("Save parameters").clicked() {
                    viewer.message = match viewer.spec.save(&path) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(error) => format!("Saving failed: {error}"),
                    };
                }
                if ui.button("Load parameters").clicked() {
                    match PlantSpec::load(&path) {
                        Ok(spec) => {
                            viewer.spec = spec;
                            viewer.dirty = true;
                            viewer.reframe = true;
                            viewer.message = format!("Loaded {}", path.display());
                        }
                        Err(error) => viewer.message = format!("Loading failed: {error}"),
                    }
                }
            });
            if !viewer.message.is_empty() {
                ui.label(&viewer.message);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The values at which two parameter sets differ, as `path: before -> after`.
    fn differences(
        path: &str,
        a: &serde_json::Value,
        b: &serde_json::Value,
        out: &mut Vec<String>,
    ) {
        match (a, b) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
                for (key, value) in a {
                    let other = b.get(key).unwrap_or(&serde_json::Value::Null);
                    differences(&format!("{path}.{key}"), value, other, out);
                }
            }
            _ if a != b => out.push(format!("{path}: {a} -> {b}")),
            _ => {}
        }
    }

    /// A slider pulls a value outside its range into it as soon as it is drawn. A preset
    /// with such a value would be another plant in the viewer than on the command line.
    #[test]
    fn drawing_the_panel_changes_no_preset() {
        let mut changed = Vec::new();
        for kind in PlantKind::ALL {
            for (index, name) in kind.presets().iter().enumerate() {
                let before = kind.preset(index);
                let mut after = before.clone();
                let ctx = egui::Context::default();
                let mut touched = false;
                // The font atlas the frame asks for is never uploaded here: egui asserts that
                // unapplied texture updates are cleared, not dropped.
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    touched |= plant_controls(ui, &mut after, &GlowGroup::ALL);
                })
                .textures_delta
                .clear();
                if touched || after != before {
                    let (a, b) = (
                        serde_json::to_value(&before).unwrap(),
                        serde_json::to_value(&after).unwrap(),
                    );
                    let mut found = Vec::new();
                    differences("", &a, &b, &mut found);
                    changed.push(format!("{name}: {}", found.join(", ")));
                }
            }
        }
        assert!(
            changed.is_empty(),
            "the panel changed:\n{}",
            changed.join("\n")
        );
    }

    /// A value beyond its slider is one a parameter file may hold, and looking at the
    /// plant must not change it. No preset has such a value, so one is made: thorns on
    /// more branch levels than their slider goes to, which a plain `egui::Slider` pulls
    /// into its range as it is drawn.
    #[test]
    fn a_value_beyond_its_slider_is_left_alone() {
        let mut before = PlantKind::Tree.preset(0);
        let PlantParams::Tree(tree) = &mut before else {
            unreachable!("a tree was asked for");
        };
        tree.organs.thorns.density = 5.0;
        tree.organs.thorns.levels = 8;
        tree.wood.density = 40.0;
        let mut after = before.clone();
        let mut touched = false;
        let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            touched |= plant_controls(ui, &mut after, &GlowGroup::ALL);
        });
        assert!(!touched && after == before, "the panel changed the plant");
    }

    /// Switching an organ on shows its other controls, which must take the values they
    /// find. The thorns' default, then 8 branch levels, was pulled to the slider's 3.
    #[test]
    fn controls_that_appear_change_nothing() {
        let switches: [(&str, fn(&mut WoodyParams)); 6] = [
            ("thorns", |p| p.organs.thorns.density = 5.0),
            ("hairs", |p| p.organs.fringe.density = 50.0),
            ("beards", |p| p.organs.beard.density = 1.0),
            ("strands", |p| p.organs.strands.count = 3),
            ("twig ends", |p| p.organs.tip.kind = OrganKind::Orb),
            ("clipping", |p| p.clip.shape = ClipShape::Hedge),
        ];
        let mut changed = Vec::new();
        for kind in [PlantKind::Tree, PlantKind::Bush] {
            for (index, name) in kind.presets().iter().enumerate() {
                for (switch, on) in switches {
                    let mut before = kind.preset(index);
                    match &mut before {
                        PlantParams::Tree(p) | PlantParams::Bush(p) => on(p),
                        _ => unreachable!(),
                    }
                    let mut after = before.clone();
                    let ctx = egui::Context::default();
                    // The font atlas the frame asks for is never uploaded here: egui asserts that
                    // unapplied texture updates are cleared, not dropped.
                    ctx.run_ui(egui::RawInput::default(), |ui| {
                        plant_controls(ui, &mut after, &GlowGroup::ALL);
                    })
                    .textures_delta
                    .clear();
                    if after != before {
                        let (a, b) = (
                            serde_json::to_value(&before).unwrap(),
                            serde_json::to_value(&after).unwrap(),
                        );
                        let mut found = Vec::new();
                        differences("", &a, &b, &mut found);
                        changed.push(format!("{name}, {switch}: {}", found.join(", ")));
                    }
                }
            }
        }
        assert!(
            changed.is_empty(),
            "the panel changed:\n{}",
            changed.join("\n")
        );
    }

    /// `describe` learns the ranges from the panel: of the controls it shows and of
    /// those that only come out when something is switched on.
    #[test]
    fn describe_tells_the_ranges_of_the_panel() {
        // A palm: its panel is gone through in a fraction of the time a tree's takes.
        let spec = PlantSpec::preset(PlantKind::Palm, 0, 1);
        let (mut fields, lost) = verdant::describe::fields(&spec);
        assert_eq!(lost, Vec::<String>::new());
        let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            label_fields(ui, &spec, &mut fields);
        });
        let field = |path: &str| fields.iter().find(|f| f.path == path).expect(path);
        let height = field("params.Palm.height");
        assert_eq!(height.label.as_deref(), Some("height (m)"));
        let ends = |f: &verdant::describe::Field| (f.min.clone().unwrap(), f.max.clone().unwrap());
        assert_eq!(ends(height), (json!(0.2), json!(20.0)));
        // A slider in centimetres is told in the metres of the file.
        let bark = field("params.Palm.wood.bark_base");
        assert_eq!(bark.label.as_deref(), Some("bark at the ground (m)"));
        assert_eq!(ends(bark), (json!(0.0), json!(0.12)));
        let age = field("params.Palm.growth.age");
        assert_eq!(
            (age.label.as_deref(), ends(age)),
            (Some("age"), (json!(0.0), json!(1.0)))
        );
        // The palm does not glow, and the controls of a glow are hidden: the reach
        // comes out two moves deep, with the glow on and its place not even.
        assert_eq!(field("params.Palm.glow.leaves.reach").max, Some(json!(1.0)));
        // The age ranges are data a file carries; no slider sets them.
        let shown = || fields.iter().filter(|f| !f.path.contains(".growth.ranges"));
        let labelled = shown().filter(|f| f.label.is_some()).count();
        let values = shown().filter(|f| f.value.is_some()).count();
        assert!(labelled * 5 > values * 4, "{labelled} of {values}");
        // Going through the panel left no probe behind to silence the real one.
        assert!(PROBE.with_borrow(Option::is_none));
    }

    /// The numbers of a spec that lie beyond the ends of their sliders, as
    /// `path: value is not in min..max`.
    fn beyond_sliders(spec: &PlantSpec) -> Vec<String> {
        let (mut fields, _) = verdant::describe::fields(spec);
        let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            label_fields(ui, spec, &mut fields);
        });
        let number = |v: &Option<serde_json::Value>| v.as_ref().and_then(|v| v.as_f64());
        fields
            .iter()
            .filter_map(|f| {
                let (value, min, max) = (number(&f.value)?, number(&f.min)?, number(&f.max)?);
                (value < min || value > max)
                    .then(|| format!("{}: {value} is not in {min}..{max}", f.path))
            })
            .collect()
    }

    /// The same for the controls a spec shows as it is, each tried once and none moved
    /// to bring out more. That takes a few milliseconds where `beyond_sliders` takes a
    /// fifth of a second, so it is the one for many plants.
    fn shown_beyond_sliders(spec: &PlantSpec) -> Vec<String> {
        let (fields, _) = verdant::describe::fields(spec);
        let mut beyond = Vec::new();
        let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            let mut shown = spec.params.clone();
            let (_, shape) = probe(ui, &mut shown, usize::MAX, 0);
            let before = serde_json::to_value(&shown).unwrap();
            for target in 0..shape.len() {
                let mut moved = shown.clone();
                let (Some(hit), _) = probe(ui, &mut moved, target, 0) else {
                    continue;
                };
                let Some((min, max)) = hit.range else {
                    continue;
                };
                let mut changed = Vec::new();
                let after = serde_json::to_value(&moved).unwrap();
                changes("params", &before, &after, &mut changed);
                let [path] = &changed[..] else {
                    continue;
                };
                let field = fields.iter().find(|f| f.path == *path);
                let Some(value) = field.and_then(|f| f.value.as_ref()?.as_f64()) else {
                    continue;
                };
                // As `describe` writes them, so that 0.1 is 0.1 and not the nearest f32.
                let end = |end: f32| plain(&end).as_f64().expect("a number");
                if value < end(min) || value > end(max) {
                    beyond.push(format!(
                        "{path}: {value} is not in {}..{}",
                        end(min),
                        end(max)
                    ));
                }
            }
        });
        beyond
    }

    /// A preset is a plant somebody looked at, so every number of it is one its slider
    /// can be set to: `describe` says that values beyond a slider are untried, and the
    /// thorns' default of 8 branch levels stood beside a slider that ended at 4. The
    /// same holds for what the recipe panel makes: a rule, each thing a rule grows, and
    /// the random recipes of its button. Of those it takes 200, by the controls they
    /// show: wood lighter than its slider began with was 16 of them, and a curl
    /// thinner than its slider 2.
    #[test]
    fn presets_stay_within_their_sliders() {
        let mut beyond = Vec::new();
        for kind in PlantKind::ALL {
            for (index, name) in kind.presets().iter().enumerate() {
                let spec = PlantSpec::preset(kind, index, 1);
                beyond.extend(
                    beyond_sliders(&spec)
                        .into_iter()
                        .map(|b| format!("{name}: {b}")),
                );
            }
        }
        let recipe = |recipe: RecipeParams| PlantSpec {
            params: PlantParams::Recipe(recipe),
            ..PlantSpec::preset(PlantKind::Recipe, 0, 1)
        };
        for what in ["Leaf", "Organ", "Axis"] {
            let mut rule = added_rule();
            rule.grows = vec![Attach {
                grows: picked(what, 2),
                ..Attach::default()
            }];
            let spec = recipe(RecipeParams {
                rules: vec![AxisRule::default(), rule],
                ..RecipeParams::default()
            });
            beyond.extend(
                beyond_sliders(&spec)
                    .into_iter()
                    .map(|b| format!("an added rule that grows {what}: {b}")),
            );
        }
        for seed in 1..=200 {
            let spec = recipe(RecipeParams::random(&mut Rng::new(seed * 7919)));
            beyond.extend(
                shown_beyond_sliders(&spec)
                    .into_iter()
                    .map(|b| format!("random recipe {seed}: {b}")),
            );
        }
        assert!(
            beyond.is_empty(),
            "beyond their sliders:\n{}",
            beyond.join("\n")
        );
    }

    #[test]
    fn describe_labels_a_recipe_the_panel_completes() {
        // A recipe without a rule gets one as its panel is gone through. That is not
        // taken for the doing of whichever control was moved.
        let mut spec = PlantSpec::preset(PlantKind::Recipe, 0, 1);
        let PlantParams::Recipe(recipe) = &mut spec.params else {
            unreachable!("a recipe was asked for");
        };
        recipe.rules.clear();
        let (mut fields, _) = verdant::describe::fields(&spec);
        let _ = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
            label_fields(ui, &spec, &mut fields);
        });
        let field = |path: &str| fields.iter().find(|f| f.path == path).expect(path);
        let stems = field("params.Recipe.stems");
        assert_eq!(stems.label.as_deref(), Some("stems"));
        // The ends of a whole number are whole: 64.0 in a file would not be read as one.
        assert_eq!(
            (&stems.min, &stems.max),
            (&Some(json!(1)), &Some(json!(64)))
        );
        assert_eq!(field("params.Recipe.rules").label, None);
    }

    #[test]
    fn input_steps_are_read() {
        let steps = Step::parse("click 10 20; drag 1 2 3 4 ;scroll 5 6 -40; wait 7;").unwrap();
        assert_eq!(
            steps,
            [
                Step::Click(egui::pos2(10.0, 20.0)),
                Step::Drag(egui::pos2(1.0, 2.0), egui::pos2(3.0, 4.0)),
                Step::Scroll(egui::pos2(5.0, 6.0), -40.0),
                Step::Wait(7),
            ]
        );
        assert!(Step::parse("click 10").is_err());
        assert!(Step::parse("press 1 2").is_err());
        assert!(Step::parse("click a b").is_err());
    }
}
