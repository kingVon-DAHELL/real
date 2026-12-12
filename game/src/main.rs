//! Bamboo Fist: Legend of the Misty Valley - an original open-world kung-fu action adventure.
//!
//! App wiring: states, system sets, the staged loading flow, session setup/teardown, defeat/retry,
//! command-line options, file logging and the crash hook. Gameplay lives in the modules below.

#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod anim;
mod assets;
mod audio;
mod autotest;
mod camera;
mod combat;
mod config;
mod dialogue;
mod enemy;
mod graphics;
mod layout;
mod npc;
mod physics;
mod player;
mod quest;
mod sky;
mod story;
mod terrain;
mod ui;
mod vfx;
mod world;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::gltf::{Gltf, GltfMesh, GltfNode};
use bevy::log::{BoxedLayer, LogPlugin};
use bevy::pbr::DirectionalLightShadowMap;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{PresentMode, WindowMode, WindowResolution};
use config::{base_dir, Quality, Settings};
use std::sync::Mutex;
use std::thread::JoinHandle;

// ----------------------------------------------------------------------------------------- states
#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[states(scoped_entities)]
pub enum AppState {
    #[default]
    Loading,
    MainMenu,
    InGame,
}

#[derive(SubStates, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
#[states(scoped_entities)]
pub enum PlayState {
    #[default]
    Playing,
    Paused,
    Dialogue,
    Cutscene,
    Map,
    GameOver,
}

/// Frame order inside `Update`: input-driven control -> AI -> hit resolution -> physics -> animation -> camera -> UI.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameSet {
    Control,
    Ai,
    Combat,
    Physics,
    Animate,
    Camera,
    Ui,
}

#[derive(Resource, Default)]
pub struct LoadProgress {
    pub frac: f32,
    pub message: String,
}

/// Command-line options (also used by Play.bat).
#[derive(Resource, Clone, Debug, Default)]
pub struct LaunchOptions {
    pub autotest: bool,
    pub skip_intro: bool,
    pub new_game: bool,
    pub windowed: bool,
    pub res: Option<(u32, u32)>,
    pub preset: Option<Quality>,
    pub shots: Option<String>,
}

impl LaunchOptions {
    fn from_args() -> Self {
        let mut o = Self::default();
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--autotest" => o.autotest = true,
                "--skip-intro" => o.skip_intro = true,
                "--new-game" => o.new_game = true,
                "--windowed" => o.windowed = true,
                "--shots" => {
                    o.shots = args.get(i + 1).cloned();
                    o.skip_intro = true;
                    i += 1;
                }
                "--res" => {
                    if let Some(v) = args.get(i + 1) {
                        let p: Vec<_> = v.split('x').filter_map(|s| s.parse::<u32>().ok()).collect();
                        if p.len() == 2 && p[0] >= 320 && p[1] >= 240 {
                            o.res = Some((p[0], p[1]));
                        }
                        i += 1;
                    }
                }
                "--preset" => {
                    if let Some(v) = args.get(i + 1) {
                        o.preset = match v.to_ascii_lowercase().as_str() {
                            "low" => Some(Quality::Low),
                            "medium" => Some(Quality::Medium),
                            "high" => Some(Quality::High),
                            "ultra" => Some(Quality::Ultra),
                            _ => None,
                        };
                        i += 1;
                    }
                }
                other => eprintln!("ignoring unknown argument {other}"),
            }
            i += 1;
        }
        o
    }
}

// ----------------------------------------------------------------------------------------- logging + crash hook
fn file_log_layer(_app: &mut App) -> Option<BoxedLayer> {
    use bevy::log::tracing_subscriber::{self, Layer};
    let dir = base_dir().join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let file = std::fs::File::create(dir.join("game.log")).ok()?;
    Some(
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_target(true)
            .with_writer(Mutex::new(file))
            .with_filter(tracing_subscriber::filter::LevelFilter::INFO)
            .boxed(),
    )
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let dir = base_dir().join("logs");
        let _ = std::fs::create_dir_all(&dir);
        let bt = std::backtrace::Backtrace::force_capture();
        let msg = format!(
            "Bamboo Fist crashed.\n\n{info}\n\nPlease attach this file and logs/game.log when reporting the problem.\n\nBacktrace:\n{bt}\n"
        );
        let _ = std::fs::write(dir.join("crash.log"), &msg);
        default_hook(info);
        // A crash is fatal for the game. End the process here: unwinding can leave render/audio threads
        // waiting forever (seen under Wine), which would keep Play.bat from showing the error.
        std::process::exit(101);
    }));
}

/// Fail early with a readable message when the game folder is incomplete.
fn verify_install() -> Result<(), String> {
    let base = base_dir();
    let needed = ["assets/models/characters/bao.glb", "assets/models/env/colliders.json", "assets/audio/music/menu.ogg", "assets/fonts/body.ttf"];
    let missing: Vec<_> = needed.iter().filter(|p| !base.join(p).exists()).collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "The game data folder is incomplete. Looked in: {}\nMissing: {}\nRe-extract the full ZIP so that the 'assets' folder sits next to the executable.",
            base.display(),
            missing.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")
        ))
    }
}

// ----------------------------------------------------------------------------------------- main
fn main() {
    install_panic_hook();
    let opts = LaunchOptions::from_args();
    if let Err(e) = verify_install() {
        let dir = base_dir().join("logs");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("startup_error.txt"), &e);
        eprintln!("{e}");
        std::process::exit(2);
    }

    let mut settings = Settings::load();
    if let Some(p) = opts.preset {
        settings.apply_preset(p);
    }
    // developer toggles for render debugging, e.g. BF_DEBUG=noshadow,nossao,nobloom
    if let Ok(dbg) = std::env::var("BF_DEBUG") {
        if dbg.contains("noshadow") {
            settings.shadows = 0;
        }
        if dbg.contains("nossao") {
            settings.ssao = false;
        }
        if dbg.contains("nobloom") {
            settings.bloom = false;
        }
        if dbg.contains("noaa") {
            settings.aa = config::AntiAlias::Off;
        }
    }
    let tooling = opts.autotest || opts.shots.is_some();
    if opts.windowed || tooling {
        settings.fullscreen = false;
    }
    if tooling {
        settings.vsync = false;
    }
    let (w, h) = opts.res.unwrap_or(if tooling { (1280, 720) } else { (1600, 900) });
    let window = Window {
        title: "Bamboo Fist: Legend of the Misty Valley".into(),
        resolution: WindowResolution::new(w as f32, h as f32),
        present_mode: if settings.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync },
        mode: if settings.fullscreen { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) } else { WindowMode::Windowed },
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: Some(window), ..default() })
            .set(AssetPlugin { file_path: base_dir().join("assets").to_string_lossy().into_owned(), ..default() })
            .set(LogPlugin {
                filter: "wgpu=error,naga=warn,bevy_render=info,bevy_gltf=warn,offset_allocator=warn,bamboo_fist=info".into(),
                custom_layer: file_log_layer,
                ..default()
            }),
    )
    .add_plugins(FrameTimeDiagnosticsPlugin::default())
    .add_plugins((anim::AnimPlugin, player::PlayerPlugin, audio::AudioPlugin2))
    .init_state::<AppState>()
    .add_sub_state::<PlayState>()
    .insert_resource(settings)
    .insert_resource(opts.clone())
    .insert_resource(ClearColor(Color::srgb(0.62, 0.74, 0.86)))
    .insert_resource(AmbientLight { color: Color::WHITE, brightness: 400.0, ..default() })
    .insert_resource(DirectionalLightShadowMap { size: 2048 })
    .init_resource::<LoadProgress>()
    .init_resource::<physics::CollisionWorld>()
    .init_resource::<combat::TimeFx>()
    .init_resource::<enemy::AttackTokens>()
    .init_resource::<enemy::Groups>()
    .init_resource::<enemy::BossBar>()
    .init_resource::<quest::Quest>()
    .init_resource::<quest::InteractPrompt>()
    .init_resource::<world::GrassState>()
    .init_resource::<sky::TimeOfDay>()
    .init_resource::<ui::MenuNav>()
    .init_resource::<ui::map::MapCursor>()
    .init_resource::<ui::hud::HudState>()
    .init_resource::<ui::ShowCredits>()
    .add_event::<combat::HitEvent>()
    .add_event::<combat::HitResult>()
    .add_event::<combat::Shake>()
    .add_event::<vfx::VfxEvent>()
    .add_event::<quest::Notify>()
    .add_event::<quest::StoryRequest>()
    .add_event::<quest::StoryFinished>()
    .add_event::<quest::DummyStruck>()
    .add_event::<quest::RequestSave>()
    .add_event::<enemy::SpawnGroupRequest>()
    .add_event::<ui::MenuEvent>()
    .add_event::<ui::RetryEvent>()
    .configure_sets(
        Update,
        (GameSet::Control, GameSet::Ai, GameSet::Combat, GameSet::Physics, GameSet::Animate, GameSet::Camera, GameSet::Ui).chain(),
    );

    if opts.autotest {
        app.insert_resource(autotest::AutoTest::new())
            .add_systems(PreUpdate, autotest::autotest_driver.before(player::gather_input).run_if(resource_exists::<world::WorldReady>));
    }

    if let Some(path) = &opts.shots {
        match autotest::ShotRunner::load(path) {
            Ok(r) => {
                app.insert_resource(r).add_systems(Update, autotest::shots_driver.after(GameSet::Ui).run_if(resource_exists::<world::WorldReady>));
            }
            Err(e) => {
                eprintln!("--shots: {e}");
                std::process::exit(2);
            }
        }
    }

    // ------------------------------------------------------------------ startup + loading
    app.add_systems(Startup, (graphics::spawn_camera, sky::setup_sky, vfx::setup_vfx, ui::spawn_loading_ui, begin_loading).chain())
        .add_systems(Update, (loading_tick, ui::update_loading_ui).chain().run_if(in_state(AppState::Loading)))
        .add_systems(OnEnter(AppState::MainMenu), enter_main_menu)
        .add_systems(Update, menu_flyover.run_if(in_state(AppState::MainMenu)));

    // ------------------------------------------------------------------ session
    app.add_systems(
        OnEnter(AppState::InGame),
        (enter_game, dialogue::setup_cinema_ui, ui::hud::spawn_hud).chain(),
    )
    .add_systems(OnExit(AppState::InGame), exit_game)
    .add_systems(OnEnter(PlayState::Paused), pause_time)
    .add_systems(OnExit(PlayState::Paused), resume_time)
    .add_systems(OnEnter(PlayState::Map), (pause_time, ui::map::open_map))
    .add_systems(OnExit(PlayState::Map), resume_time)
    .add_systems(OnEnter(PlayState::GameOver), pause_time)
    .add_systems(OnExit(PlayState::GameOver), resume_time);

    let in_game = in_state(AppState::InGame);
    let playing = in_state(PlayState::Playing);
    app.add_systems(PreUpdate, combat::apply_time_fx)
        .add_systems(
            Update,
            (
                enemy::enemy_ai.run_if(playing.clone()),
                npc::npc_behavior,
                npc::tick_barks,
                enemy::manage_groups,
            )
                .in_set(GameSet::Ai)
                .run_if(in_game.clone()),
        )
        .add_systems(
            Update,
            (combat::process_hits, combat::parry_stagger, combat::update_projectiles, world::dummy_hits, quest::count_kills)
                .chain()
                .in_set(GameSet::Combat)
                .run_if(in_game.clone()),
        )
        .add_systems(Update, physics::integrate_bodies.in_set(GameSet::Physics).run_if(in_game.clone()))
        .add_systems(
            Update,
            (camera::update_camera, graphics::dof_focus, camera::foliage_occlusion)
                .chain()
                .in_set(GameSet::Camera)
                .run_if(resource_exists::<world::WorldReady>),
        )
        .add_systems(
            Update,
            (
                quest::run_quest,
                quest::interactions,
                quest::pickups,
                quest::discovery,
                quest::save_on_request,
                world::story_props,
                dialogue::start_story,
                dialogue::run_dialogue,
                dialogue::run_cutscene,
                dialogue::cinema_ui,
                watch_player_death,
                handle_retry,
            )
                .chain()
                .after(GameSet::Combat)
                .before(GameSet::Physics)
                .run_if(in_game.clone()),
        )
        .add_systems(
            Update,
            (
                ui::pause_toggle,
                ui::hud::update_hud,
                ui::hud::compass_text_fix,
                ui::hud::notifications,
                ui::hud::world_space_ui,
                ui::map::map_input.run_if(in_state(PlayState::Map)),
            )
                .in_set(GameSet::Ui)
                .run_if(in_game.clone()),
        )
        .add_systems(
            Update,
            (ui::rebuild_screen, ui::menu_navigation, ui::menu_actions)
                .chain()
                .in_set(GameSet::Ui)
                .run_if(resource_exists::<world::WorldReady>),
        )
        .add_systems(
            Update,
            (
                sky::update_sky,
                terrain::animate_water,
                world::stream_grass,
                world::lantern_lights,
                vfx::spawn_vfx,
                vfx::update_particles,
                vfx::ambient_particles,
                graphics::apply_graphics,
            )
                .after(GameSet::Camera)
                .run_if(resource_exists::<world::WorldReady>),
        );

    app.run();
}

// ----------------------------------------------------------------------------------------- loading flow
#[derive(Resource)]
struct TerrainJob(Mutex<Option<JoinHandle<terrain::Terrain>>>);

#[derive(Default)]
struct LoadStage {
    stage: u8,
    t0: Option<std::time::Instant>,
}

fn begin_loading(mut commands: Commands, server: Res<AssetServer>) {
    let assets = assets::start_loading(&server);
    for e in &assets.errors {
        error!("asset metadata error: {e}");
    }
    commands.insert_resource(assets);
    // The heightfield is pure CPU work: generate it on a worker thread while the GPU assets stream in.
    let job = std::thread::Builder::new().name("terrain".into()).spawn(terrain::Terrain::generate).expect("spawn terrain thread");
    commands.insert_resource(TerrainJob(Mutex::new(Some(job))));
}

#[allow(clippy::too_many_arguments)]
fn loading_tick(
    mut commands: Commands,
    server: Res<AssetServer>,
    game_assets: Res<assets::GameAssets>,
    job: Res<TerrainJob>,
    mut progress: ResMut<LoadProgress>,
    mut st: Local<LoadStage>,
    (gltfs, gltf_meshes, gltf_nodes): (Res<Assets<Gltf>>, Res<Assets<GltfMesh>>, Res<Assets<GltfNode>>),
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut coll: ResMut<physics::CollisionWorld>,
    (settings, quest): (Res<Settings>, Res<quest::Quest>),
    libs: Option<Res<assets::Libraries>>,
    terrain: Option<Res<terrain::Terrain>>,
    mut next: ResMut<NextState<AppState>>,
) {
    let t0 = *st.t0.get_or_insert_with(std::time::Instant::now);
    match st.stage {
        0 => {
            let (done, total, failed) = assets::progress(&server, &game_assets);
            progress.frac = 0.65 * done as f32 / total.max(1) as f32;
            progress.message = format!("Loading models, animations and sound  ({done}/{total})");
            if !failed.is_empty() || !game_assets.errors.is_empty() {
                let mut all = failed.clone();
                all.extend(game_assets.errors.iter().cloned());
                progress.message = format!("Could not load {} file(s): {}  (see logs/game.log)", all.len(), all[0]);
                if done == total {
                    for f in &all {
                        error!("load failure: {f}");
                    }
                    st.stage = 250;
                }
                return;
            }
            if done == total {
                info!("assets loaded in {:.2}s", t0.elapsed().as_secs_f32());
                st.stage = 1;
                progress.message = "Preparing characters and animation graphs...".into();
            }
        }
        1 => {
            let libs = assets::build_libraries(&game_assets, &gltfs, &gltf_meshes, &gltf_nodes, &mut graphs, &mut materials);
            info!("libraries: {} characters, {} environment assets", libs.chars.len(), libs.env.len());
            commands.insert_resource(libs);
            progress.frac = 0.72;
            progress.message = "Shaping the valley...".into();
            st.stage = 2;
        }
        2 => {
            let finished = job.0.lock().unwrap().as_ref().map(|j| j.is_finished()).unwrap_or(false);
            if finished {
                let handle = job.0.lock().unwrap().take().unwrap();
                match handle.join() {
                    Ok(t) => {
                        commands.insert_resource(t);
                        st.stage = 3;
                        progress.frac = 0.8;
                        progress.message = "Building terrain meshes...".into();
                    }
                    Err(_) => {
                        progress.message = "Terrain generation failed (see logs/crash.log)".into();
                        st.stage = 250;
                    }
                }
            }
        }
        3 => {
            let Some(terrain) = terrain else { return };
            let tm = terrain::spawn_terrain(&mut commands, &terrain, &mut meshes, &mut materials, &mut images, settings.view_mult());
            commands.insert_resource(tm);
            // parchment world map for the map screen
            let size = 768usize;
            let rgba = terrain.map_image_rgba(size);
            let img = Image::new(
                Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 },
                TextureDimension::D2,
                rgba,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            commands.insert_resource(ui::map::MapImage(images.add(img)));
            progress.frac = 0.9;
            progress.message = "Raising villages, temples and forests...".into();
            st.stage = 4;
        }
        4 => {
            let (Some(terrain), Some(libs)) = (terrain, libs) else { return };
            coll.clear();
            let spots = world::build_world(&mut commands, &libs, &game_assets, &terrain, &mut coll, &mut meshes, &mut materials, &settings, &quest);
            info!("world built: {} collision shapes, {} lantern spots, {:.2}s since start", coll.shapes.len(), spots.0.len(), t0.elapsed().as_secs_f32());
            commands.insert_resource(spots);
            progress.frac = 1.0;
            progress.message = "Ready".into();
            st.stage = 5;
        }
        5 => {
            // one more frame so the last spawns are applied before the menu appears
            commands.insert_resource(world::WorldReady);
            next.set(AppState::MainMenu);
            st.stage = 6;
        }
        _ => {}
    }
}

fn enter_main_menu(mut nav: ResMut<ui::MenuNav>, mut rig: ResMut<camera::CameraRig>, mut tod: ResMut<sky::TimeOfDay>, opts: Res<LaunchOptions>, mut commands: Commands) {
    nav.replace(ui::Screen::Main);
    rig.initialized = false;
    tod.t = 0.37;
    if opts.new_game && !opts.autotest {
        // --new-game: jump straight in (used by Play.bat -NewGame and for quick testing)
        commands.insert_resource(ui::StartRequest { save: None });
        nav.close();
    }
}

/// Slow drifting orbit around Willowbrook with the monastery peak behind, kept well above the terrain.
fn menu_flyover(
    real: Res<Time<Real>>,
    terrain: Option<Res<terrain::Terrain>>,
    mut rig: ResMut<camera::CameraRig>,
    start: Option<Res<ui::StartRequest>>,
    mut next: ResMut<NextState<AppState>>,
    opts: Res<LaunchOptions>,
    mut done: Local<bool>,
) {
    let t = 0.9 + real.elapsed_secs() * 0.02;
    let village = Vec2::new(20.0, 60.0);
    let a = 0.35 * t.sin() + 1.35; // swing back and forth on the south side, facing north to the monastery
    let ex = village + Vec2::new(a.cos(), a.sin()) * 165.0;
    let ground = terrain.as_ref().map(|tr| tr.height(ex.x, ex.y)).unwrap_or(10.0);
    let eye = Vec3::new(ex.x, ground.max(9.0) + 62.0 + 6.0 * (t * 1.3).sin(), ex.y);
    let look = Vec3::new(24.0, 34.0, -120.0);
    rig.cinematic = Some((eye, look, 50f32.to_radians()));
    if opts.new_game && !opts.autotest && start.is_some() && !*done {
        *done = true;
        next.set(AppState::InGame);
    }
}

// ----------------------------------------------------------------------------------------- session setup
#[allow(clippy::too_many_arguments)]
fn enter_game(
    mut commands: Commands,
    libs: Res<assets::Libraries>,
    terrain: Res<terrain::Terrain>,
    start: Option<Res<ui::StartRequest>>,
    opts: Res<LaunchOptions>,
    mut groups: ResMut<enemy::Groups>,
    mut tokens: ResMut<enemy::AttackTokens>,
    mut boss: ResMut<enemy::BossBar>,
    mut rig: ResMut<camera::CameraRig>,
    mut tod: ResMut<sky::TimeOfDay>,
    mut music: ResMut<audio::MusicOverride>,
    mut prompt: ResMut<quest::InteractPrompt>,
) {
    *groups = enemy::Groups::default();
    *tokens = enemy::AttackTokens::default();
    *boss = enemy::BossBar::default();
    *prompt = quest::InteractPrompt::default();
    music.0 = None;
    rig.cinematic = None;
    rig.initialized = false;

    let save = start.and_then(|s| s.save.clone());
    let mut stats = player::PlayerStats::default();
    let (mut q, pos, yaw, hp_max) = match &save {
        Some(s) => {
            let q = quest::Quest::from_save(s);
            stats.spin_unlocked = s.unlocked_spin;
            stats.blast_unlocked = s.unlocked_blast;
            tod.t = s.time_of_day;
            let p = Vec3::from_array(s.player_pos);
            let p = Vec3::new(p.x, p.y.max(terrain.height(p.x, p.z)) + 0.3, p.z);
            info!("continuing saved game: mission {} objective {}", s.mission, s.objective);
            (q, p, s.player_yaw, s.health_max.max(100.0))
        }
        None => {
            tod.t = 0.35;
            let p = Vec2::new(32.0, -318.0);
            let to_lin = story::NPC_LIN_POS - p;
            info!("starting a new game");
            (quest::Quest::default(), Vec3::new(p.x, terrain.height(p.x, p.y) + 0.3, p.y), to_lin.x.atan2(to_lin.y), 100.0)
        }
    };
    if save.is_none() && !opts.skip_intro {
        q.queue.push_back(story::Trig::Cutscene("intro"));
    }
    stats.checkpoint = pos;
    stats.checkpoint_yaw = yaw;
    rig.yaw = yaw + std::f32::consts::PI;
    player::spawn_player(&mut commands, &libs, pos, yaw, hp_max);
    npc::spawn_npcs(&mut commands, &libs, &terrain);
    world::spawn_collectibles(&mut commands, &libs, &terrain, &q);
    commands.insert_resource(q);
    commands.insert_resource(stats);
    commands.remove_resource::<ui::StartRequest>();
}

fn exit_game(mut commands: Commands, mut rig: ResMut<camera::CameraRig>, mut virt: ResMut<Time<Virtual>>, mut grass: ResMut<world::GrassState>) {
    commands.remove_resource::<dialogue::DialogueRunner>();
    commands.remove_resource::<dialogue::CutsceneRunner>();
    rig.cinematic = None;
    virt.unpause();
    let _ = &mut grass;
}

fn pause_time(mut virt: ResMut<Time<Virtual>>) {
    virt.pause();
}

fn resume_time(mut virt: ResMut<Time<Virtual>>) {
    virt.unpause();
}

/// After the hero falls, wait for the knockdown to play out, then show the defeat screen.
fn watch_player_death(
    real: Res<Time<Real>>,
    state: Res<State<PlayState>>,
    mut next: ResMut<NextState<PlayState>>,
    mut nav: ResMut<ui::MenuNav>,
    player: Query<&combat::Health, With<player::Player>>,
    mut since: Local<Option<f32>>,
) {
    let Ok(h) = player.single() else { return };
    if !h.dead || *state.get() != PlayState::Playing {
        *since = None;
        return;
    }
    let now = real.elapsed_secs();
    let t = *since.get_or_insert(now);
    if now - t > 2.4 {
        next.set(PlayState::GameOver);
        nav.replace(ui::Screen::GameOver);
        *since = None;
    }
}

#[allow(clippy::type_complexity)]
fn handle_retry(
    mut commands: Commands,
    mut ev: EventReader<ui::RetryEvent>,
    mut quest: ResMut<quest::Quest>,
    mut groups: ResMut<enemy::Groups>,
    stats: Res<player::PlayerStats>,
    mut player: Query<
        (&mut Transform, &mut combat::Health, &mut combat::Fighter, &mut physics::Body, &mut player::PlayerCtl, &mut anim::Animator),
        With<player::Player>,
    >,
    enemies: Query<(Entity, &enemy::Enemy)>,
    mut rig: ResMut<camera::CameraRig>,
) {
    if ev.read().count() == 0 {
        return;
    }
    quest::retry_from_checkpoint(&mut commands, &mut quest, &mut groups, &stats, &mut player, &enemies);
    rig.initialized = false;
    rig.yaw = stats.checkpoint_yaw + std::f32::consts::PI;
}
