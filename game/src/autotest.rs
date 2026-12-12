//! `--autotest`: a scripted play-through used for real verification. It drives menus, the intro, dialogue,
//! training, combat and traversal; captures screenshots; measures frame times per segment; and writes
//! `logs/autotest_report.json`. Nothing here is faked: values come from the running game.

use crate::combat::{Health, HitResult, Team};
use crate::config::base_dir;
use crate::enemy::{Enemy, Groups};
use crate::player::{Player, PlayerCtl, PlayerInput};
use crate::quest::Quest;
use crate::{AppState, PlayState};
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize, Clone, Default)]
pub struct Segment {
    pub name: String,
    pub frames: u32,
    pub avg_fps: f32,
    pub min_fps: f32,
    pub avg_ms: f32,
    pub p95_ms: f32,
}

#[derive(Serialize, Clone, Default)]
pub struct Report {
    pub ok: bool,
    pub steps_completed: Vec<String>,
    pub failures: Vec<String>,
    pub segments: Vec<Segment>,
    pub screenshots: Vec<String>,
    pub hits_dealt: u32,
    pub hits_taken: u32,
    pub enemies_killed: u32,
    pub dummies_struck: u32,
    pub quest_mission: usize,
    pub quest_objective: usize,
    pub entity_count: usize,
    pub window: String,
    pub adapter: String,
    pub total_seconds: f32,
}

#[derive(Resource)]
pub struct AutoTest {
    pub step: usize,
    pub t: f32,
    pub total: f32,
    pub out_dir: PathBuf,
    pub report: Report,
    pub frame_ms: Vec<f32>,
    pub seg_name: Option<String>,
    pub shot_index: u32,
    pub exit_at: Option<f32>,
    /// frames since the current step started (robust against very low frame rates)
    pub frame: u32,
    pub t_prev: f32,
    pub sub: usize,
    pub frame_mark: u32,
}

impl AutoTest {
    pub fn new() -> Self {
        let out_dir = base_dir().join("logs").join("autotest");
        let _ = std::fs::create_dir_all(&out_dir);
        Self { step: 0, t: 0.0, total: 0.0, out_dir, report: Report::default(), frame_ms: vec![], seg_name: None, shot_index: 0, exit_at: None, frame: 0, t_prev: 0.0, sub: usize::MAX, frame_mark: 0 }
    }
    fn begin_segment(&mut self, name: &str) {
        self.end_segment();
        self.seg_name = Some(name.to_string());
        self.frame_ms.clear();
    }
    fn end_segment(&mut self) {
        if let Some(name) = self.seg_name.take() {
            let mut v = self.frame_ms.clone();
            if v.len() > 3 {
                v.remove(0); // first frame after a teleport/state change includes setup work
            }
            if v.is_empty() {
                return;
            }
            let avg = v.iter().sum::<f32>() / v.len() as f32;
            let mut s = v.clone();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p95 = s[((s.len() as f32 * 0.95) as usize).min(s.len() - 1)];
            let max = *s.last().unwrap();
            self.report.segments.push(Segment { name, frames: v.len() as u32, avg_fps: 1000.0 / avg, min_fps: 1000.0 / max, avg_ms: avg, p95_ms: p95 });
        }
    }
    fn shot(&mut self, commands: &mut Commands, name: &str) {
        self.shot_index += 1;
        let file = format!("{:02}_{}.png", self.shot_index, name);
        let path = self.out_dir.join(&file);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        self.report.screenshots.push(file);
    }
    fn done(&mut self, s: &str) {
        info!("autotest step ok: {s}");
        self.report.steps_completed.push(s.to_string());
    }
    fn fail(&mut self, s: &str) {
        warn!("autotest step FAILED: {s}");
        self.report.failures.push(s.to_string());
    }
}

fn teleport(player: &mut Query<(&mut Transform, &mut PlayerCtl, &mut Health), With<Player>>, terrain: &crate::terrain::Terrain, p: Vec2, yaw: f32, rig: &mut crate::camera::CameraRig) {
    if let Ok((mut tf, mut ctl, _)) = player.single_mut() {
        tf.translation = Vec3::new(p.x, terrain.height(p.x, p.y) + 0.2, p.y);
        ctl.yaw = yaw;
        rig.initialized = false;
        rig.yaw = yaw + std::f32::consts::PI;
        rig.pitch = -0.25;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn autotest_driver(
    mut commands: Commands,
    real: Res<Time<Real>>,
    mut at: ResMut<AutoTest>,
    app_state: Res<State<AppState>>,
    play_state: Option<Res<State<PlayState>>>,
    (mut next_app, mut next_play): (ResMut<NextState<AppState>>, ResMut<NextState<PlayState>>),
    mut input: ResMut<PlayerInput>,
    mut player: Query<(&mut Transform, &mut PlayerCtl, &mut Health), With<Player>>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut rig: ResMut<crate::camera::CameraRig>,
    (mut tod, mut quest, mut groups): (ResMut<crate::sky::TimeOfDay>, ResMut<Quest>, ResMut<Groups>),
    libs: Option<Res<crate::assets::Libraries>>,
    (mut results, mut struck): (EventReader<HitResult>, EventReader<crate::quest::DummyStruck>),
    (enemies, all, windows): (Query<(&Transform, &Health, &Enemy), Without<Player>>, Query<Entity>, Query<&Window>),
    mut nav: ResMut<crate::ui::MenuNav>,
    (mut exit, adapter): (EventWriter<AppExit>, Option<Res<bevy::render::renderer::RenderAdapterInfo>>),
) {
    let dt = real.delta_secs();
    at.t_prev = at.t;
    at.t += dt;
    at.total += dt;
    if at.seg_name.is_some() {
        at.frame_ms.push(dt * 1000.0);
    }
    for r in results.read() {
        if r.victim_team == Team::Enemy && r.damage > 0.0 {
            at.report.hits_dealt += 1;
        }
        if r.victim_team == Team::Player && r.damage > 0.0 {
            at.report.hits_taken += 1;
        }
        if r.killed && r.victim_team == Team::Enemy {
            at.report.enemies_killed += 1;
        }
    }
    at.report.dummies_struck += struck.read().count() as u32;
    // keep the hero alive during the automated run (we test systems, not player skill)
    if let Ok((_, _, mut h)) = player.single_mut() {
        if h.hp < h.max * 0.5 && !h.dead {
            h.hp = h.max;
        }
    }
    if let Some(e) = at.exit_at {
        if at.total >= e {
            exit.write(AppExit::Success);
        }
        return;
    }
    if at.total > 600.0 {
        at.fail("global timeout (600 s)");
        finish(&mut at, &all, &windows, &quest, adapter.as_deref());
        return;
    }
    let mut scripted = PlayerInput::default();
    let step = at.step;
    let t = at.t;
    let first = at.frame == 0;
    let fr = at.frame;
    let mut next = false;
    let ps = play_state.as_ref().map(|s| *s.get());
    macro_rules! advance {
        () => {{
            next = true;
        }};
    }
    match step {
        0 => {
            if *app_state.get() == AppState::MainMenu && t > 4.0 {
                at.done("loading finished -> main menu");
                at.begin_segment("main_menu");
                advance!();
            } else if t > 240.0 {
                at.fail("main menu never reached");
                advance!();
            }
        }
        1 => {
            if t > 3.0 {
                at.shot(&mut commands, "main_menu");
                advance!();
            }
        }
        2 => {
            if t > 1.0 {
                nav.open(crate::ui::Screen::Settings);
                advance!();
            }
        }
        3 => {
            if t > 1.5 {
                at.shot(&mut commands, "settings_menu");
                nav.replace(crate::ui::Screen::Main);
                advance!();
            }
        }
        4 => {
            if t > 1.0 {
                at.end_segment();
                commands.insert_resource(crate::ui::StartRequest { save: None });
                nav.close();
                next_app.set(AppState::InGame);
                advance!();
            }
        }
        5 => {
            // intro cutscene should start by itself
            if ps == Some(PlayState::Cutscene) {
                at.done("intro cutscene started");
                at.begin_segment("intro_cutscene");
                advance!();
            } else if t > 20.0 {
                at.fail("intro cutscene did not start");
                advance!();
            }
        }
        6 => {
            if t > 4.0 {
                at.shot(&mut commands, "intro_cutscene");
                advance!();
            }
        }
        7 => {
            if t < 8.5 {
                scripted.skip_held = t > 7.0;
            } else if t > 22.0 {
                at.fail("intro did not finish");
                advance!();
            }
            if ps == Some(PlayState::Playing) && t > 7.5 {
                at.end_segment();
                at.done("intro skipped / finished");
                advance!();
            }
        }
        8 => {
            if first {
                at.begin_segment("monastery_gameplay");
            }
            if t > 4.0 {
                at.shot(&mut commands, "monastery_start");
                advance!();
            }
        }
        9 => {
            // walk to Master Lin and talk
            if first {
                if let Some(terrain) = terrain.as_deref() {
                    teleport(&mut player, terrain, crate::story::NPC_LIN_POS + Vec2::new(0.0, 2.2), std::f32::consts::PI, &mut rig);
                }
            }
            if fr >= 3 && fr % 3 == 0 {
                scripted.interact = true;
            }
            if ps == Some(PlayState::Dialogue) {
                at.done("talked to Master Lin (dialogue opened)");
                advance!();
            } else if t > 6.0 {
                at.fail("dialogue with Master Lin did not open");
                advance!();
            }
        }
        10 => {
            if fr == 3 {
                at.shot(&mut commands, "dialogue");
            }
            // advance through dialogue
            scripted.confirm = fr > 4 && fr % 2 == 0;
            if ps == Some(PlayState::Playing) && t > 2.0 {
                at.done("dialogue completed");
                advance!();
            } else if t > 40.0 {
                at.fail("dialogue did not complete");
                advance!();
            }
        }
        11 => {
            // strike training posts: teleport in front of each and punch
            let i = (fr / 16) as usize;
            if i < 4 {
                if at.sub != i {
                    at.sub = i;
                    if let Some(terrain) = terrain.as_deref() {
                        let p = crate::story::DUMMY_POS[i];
                        teleport(&mut player, terrain, p + Vec2::new(0.0, 1.5), std::f32::consts::PI, &mut rig);
                    }
                }
                scripted.light = fr % 16 > 2 && fr % 2 == 0;
            } else {
                if quest.progress >= 4 || quest.objective >= 2 {
                    at.done("training posts struck (combo hits registered on dummies)");
                } else {
                    at.fail(&format!("training posts: only {} of 4 registered", quest.progress));
                }
                at.shot(&mut commands, "training_combo");
                advance!();
            }
            if fr == 2 * 16 + 7 {
                at.shot(&mut commands, "combo_attack");
            }
        }
        12 => {
            // heavy strike on the iron-wood post (after Lin's dialogue)
            if ps == Some(PlayState::Dialogue) {
                scripted.confirm = ((t * 10.0) as i32) % 5 == 0;
            } else {
                if at.sub != 100 {
                    at.sub = 100;
                    if let Some(terrain) = terrain.as_deref() {
                        let p = crate::story::HEAVY_DUMMY_POS;
                        teleport(&mut player, terrain, p + Vec2::new(0.0, 1.6), std::f32::consts::PI, &mut rig);
                    }
                }
                scripted.heavy = fr % 6 == 3;
            }
            if quest.heavy_dummy || quest.objective >= 3 || quest.mission > 0 {
                at.done("heavy attack registered on iron-wood post");
                advance!();
            } else if t > 20.0 {
                at.fail("heavy attack objective not completed");
                advance!();
            }
        }
        13 => {
            at.end_segment();
            // combat test against a live group in the farmland
            if let (Some(terrain), Some(libs)) = (terrain.as_deref(), libs.as_deref()) {
                teleport(&mut player, terrain, Vec2::new(186.0, 118.0), 0.6, &mut rig);
                if let Some(g) = crate::layout::group("roam_farms") {
                    crate::enemy::spawn_group(&mut commands, libs, terrain, &mut groups, g, true);
                }
            }
            tod.t = 0.45;
            advance!();
        }
        14 => {
            if first {
                at.begin_segment("combat_2_wolves");
            }
            fight(&mut scripted, fr, &player, &enemies, "roam_farms", &mut rig);
            if fr == 12 {
                at.shot(&mut commands, "combat");
            }
            let alive = enemies.iter().filter(|(_, h, e)| !h.dead && e.group == "roam_farms").count();
            if alive == 0 && t > 2.0 {
                at.done("defeated a wolf patrol in combat");
                at.shot(&mut commands, "combat_victory");
                advance!();
            } else if t > 90.0 {
                at.fail(&format!("combat: {alive} enemies still standing after 90 s"));
                advance!();
            }
        }
        15 => {
            at.end_segment();
            // special moves
            quest.scrolls = [true, true, false];
            commands.insert_resource(crate::player::PlayerStats { spin_unlocked: true, blast_unlocked: true, chi: 300.0, ..default() });
            if let (Some(terrain), Some(libs)) = (terrain.as_deref(), libs.as_deref()) {
                teleport(&mut player, terrain, Vec2::new(-186.0, 246.0), 0.8, &mut rig);
                if let Some(g) = crate::layout::group("roam_road") {
                    crate::enemy::spawn_group(&mut commands, libs, terrain, &mut groups, g, true);
                }
            }
            advance!();
        }
        16 => {
            if first {
                at.begin_segment("specials");
            }
            fight(&mut scripted, fr, &player, &enemies, "roam_road", &mut rig);
            // specials once the enemies are close
            let near = nearest_enemy(&player, &enemies, "roam_road").map(|(_, d)| d).unwrap_or(99.0);
            if near < 4.0 && at.sub != 200 && at.sub != 201 {
                at.sub = 200;
                at.frame_mark = fr;
                scripted.special1 = true;
                at.done("whirlwind kick triggered");
            } else if near < 6.0 && at.sub == 200 && fr > at.frame_mark + 14 {
                at.sub = 201;
                at.frame_mark = fr;
                scripted.special2 = true;
                at.done("thunder palm triggered");
            }
            if at.sub == 200 && fr == at.frame_mark + 2 {
                at.shot(&mut commands, "whirlwind_kick");
            }
            if at.sub == 201 && fr == at.frame_mark + 3 {
                at.shot(&mut commands, "thunder_palm");
            }
            let alive = enemies.iter().filter(|(_, h, e)| !h.dead && e.group == "roam_road").count();
            if (alive == 0 && fr > 10) || t > 90.0 {
                if alive == 0 {
                    at.done("specials + combat cleared a mixed patrol");
                } else {
                    at.fail(&format!("specials: {alive} left after 90 s"));
                }
                advance!();
            }
        }
        // ---------------------------------------------------------------- scenic traversal + perf
        17..=26 => {
            let spots: [(&str, Vec2, f32, f32); 10] = [
                ("village_day", Vec2::new(20.0, 104.0), std::f32::consts::PI, 0.42),
                ("village_square", Vec2::new(8.0, 72.0), 2.4, 0.5),
                ("cloudstep_stairs", Vec2::new(24.0, -60.0), std::f32::consts::PI, 0.36),
                ("monastery_yard", Vec2::new(30.0, -318.0), std::f32::consts::PI, 0.55),
                ("bamboo_forest", Vec2::new(-280.0, 40.0), -1.2, 0.5),
                ("stone_bridge", Vec2::new(-60.0, 66.0), -1.57, 0.62),
                ("mirror_lake_sunset", Vec2::new(40.0, 250.0), 2.5, 0.735),
                ("stone_forest", Vec2::new(-300.0, 300.0), -2.4, 0.58),
                ("ridge_camp_night", Vec2::new(300.0, -30.0), 1.57, 0.92),
                ("tuskgate_fortress", Vec2::new(262.0, 328.0), 1.57, 0.66),
            ];
            let (name, p, yaw, time) = spots[step - 17];
            if first {
                at.end_segment();
                if let Some(terrain) = terrain.as_deref() {
                    teleport(&mut player, terrain, p, yaw, &mut rig);
                }
                tod.t = time;
            }
            if fr == 4 {
                at.begin_segment(name);
            }
            // walk forward for traversal/animation coverage
            scripted.mv = Vec2::new(0.0, if (2..10).contains(&fr) { 1.0 } else { 0.0 });
            scripted.sprint = step % 2 == 0;
            if fr >= 14 {
                at.shot(&mut commands, name);
                at.end_segment();
                at.done(&format!("visited {name}"));
                advance!();
            }
        }
        27 => {
            if first {
                next_play.set(PlayState::Map);
            }
            if fr == 6 {
                at.shot(&mut commands, "world_map");
            }
            if fr == 12 {
                if ps == Some(PlayState::Map) {
                    at.done("world map opens");
                } else {
                    at.fail("world map did not open");
                }
                next_play.set(PlayState::Playing);
                advance!();
            }
        }
        28 => {
            if fr == 2 {
                scripted.pause = true;
            }
            if fr == 6 {
                if ps == Some(PlayState::Paused) {
                    at.done("pause menu opens");
                } else {
                    at.fail("pause menu did not open");
                }
                at.shot(&mut commands, "pause_menu");
                advance!();
            }
        }
        29 => {
            if t > 1.0 {
                nav.close();
                next_play.set(PlayState::Playing);
                at.report.quest_mission = quest.mission;
                at.report.quest_objective = quest.objective;
                finish(&mut at, &all, &windows, &quest, adapter.as_deref());
            }
        }
        _ => {}
    }
    at.frame += 1;
    if next {
        at.step += 1;
        at.t = 0.0;
        at.t_prev = 0.0;
        at.frame = 0;
    }
    input.scripted = Some(Box::new(scripted));
}

fn nearest_enemy(player: &Query<(&mut Transform, &mut PlayerCtl, &mut Health), With<Player>>, enemies: &Query<(&Transform, &Health, &Enemy), Without<Player>>, group: &str) -> Option<(Vec3, f32)> {
    let p = player.single().ok()?.0.translation;
    enemies
        .iter()
        .filter(|(_, h, e)| !h.dead && e.group == group)
        .map(|(t, _, _)| (t.translation, t.translation.distance(p)))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
}

/// Scripted brawler: turn the camera toward the nearest living enemy of `group`, walk in, then mix
/// light/heavy attacks with blocks and the odd dodge. Frame-based so it behaves the same at 2 or 200 FPS.
fn fight(
    s: &mut PlayerInput,
    fr: u32,
    player: &Query<(&mut Transform, &mut PlayerCtl, &mut Health), With<Player>>,
    enemies: &Query<(&Transform, &Health, &Enemy), Without<Player>>,
    group: &str,
    rig: &mut crate::camera::CameraRig,
) {
    let Ok((ptf, _, _)) = player.single() else { return };
    let Some((epos, d)) = nearest_enemy(player, enemies, group) else { return };
    let v = epos - ptf.translation;
    rig.yaw = (-v.x).atan2(-v.z);
    if d > 2.2 {
        s.mv = Vec2::new(0.0, 1.0);
        s.sprint = d > 8.0;
    } else {
        let ph = fr % 12;
        s.light = ph == 0 || ph == 2 || ph == 4 || ph == 6;
        s.heavy = ph == 9;
        s.block = ph == 10 || ph == 11;
        s.block_pressed = ph == 10;
        s.dodge = fr % 47 == 46;
    }
    s.lock = fr == 1;
}

fn finish(at: &mut AutoTest, all: &Query<Entity>, windows: &Query<&Window>, quest: &Quest, adapter: Option<&bevy::render::renderer::RenderAdapterInfo>) {
    at.end_segment();
    at.report.entity_count = all.iter().count();
    at.report.window = windows.single().map(|w| format!("{}x{}", w.physical_width(), w.physical_height())).unwrap_or_default();
    at.report.adapter = adapter.map(|a| format!("{} ({:?}, {:?})", a.name, a.device_type, a.backend)).unwrap_or_default();
    at.report.total_seconds = at.total;
    at.report.ok = at.report.failures.is_empty();
    let _ = quest;
    let path = at.out_dir.join("autotest_report.json");
    if let Ok(s) = serde_json::to_string_pretty(&at.report) {
        let _ = std::fs::write(&path, s);
    }
    info!("autotest finished: ok={} report={:?}", at.report.ok, path);
    at.exit_at = Some(at.total + 2.0);
}

// ----------------------------------------------------------------------------------------- --shots <file.json>
/// One camera shot for visual review: eye/look in world space (y values are metres above the terrain at that
/// x/z when `relative` is true), time of day, and optionally the hero standing at the look point.
#[derive(serde::Deserialize, Clone)]
pub struct ShotSpec {
    pub name: String,
    pub eye: [f32; 3],
    pub look: [f32; 3],
    #[serde(default = "default_tod")]
    pub tod: f32,
    #[serde(default = "yes")]
    pub relative: bool,
    #[serde(default)]
    pub hero: bool,
    #[serde(default = "default_fov")]
    pub fov: f32,
}
fn default_tod() -> f32 {
    0.42
}
fn yes() -> bool {
    true
}
fn default_fov() -> f32 {
    55.0
}

#[derive(Resource)]
pub struct ShotRunner {
    pub shots: Vec<ShotSpec>,
    pub idx: usize,
    pub frame: u32,
    pub out_dir: PathBuf,
    pub started: bool,
    pub exit_frames: Option<u32>,
}

impl ShotRunner {
    pub fn load(path: &str) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let shots: Vec<ShotSpec> = serde_json::from_str(&s).map_err(|e| format!("{path}: {e}"))?;
        let out_dir = base_dir().join("logs").join("shots");
        let _ = std::fs::create_dir_all(&out_dir);
        Ok(Self { shots, idx: 0, frame: 0, out_dir, started: false, exit_frames: None })
    }
}

#[allow(clippy::too_many_arguments)]
pub fn shots_driver(
    mut commands: Commands,
    mut run: ResMut<ShotRunner>,
    app_state: Res<State<AppState>>,
    mut next_app: ResMut<NextState<AppState>>,
    mut nav: ResMut<crate::ui::MenuNav>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut rig: ResMut<crate::camera::CameraRig>,
    mut tod: ResMut<crate::sky::TimeOfDay>,
    mut player: Query<(&mut Transform, &mut PlayerCtl), With<Player>>,
    mut exit: EventWriter<AppExit>,
) {
    if let Some(n) = run.exit_frames.as_mut() {
        if *n == 0 {
            exit.write(AppExit::Success);
        } else {
            *n -= 1;
        }
        return;
    }
    if !run.started {
        if *app_state.get() == AppState::MainMenu {
            run.started = true;
            commands.insert_resource(crate::ui::StartRequest { save: None });
            nav.close();
            next_app.set(AppState::InGame);
        }
        return;
    }
    if *app_state.get() != AppState::InGame {
        return;
    }
    let Some(terrain) = terrain else { return };
    let Some(spec) = run.shots.get(run.idx).cloned() else {
        info!("shots finished: {} images in {:?}", run.shots.len(), run.out_dir);
        run.exit_frames = Some(3);
        return;
    };
    let h = |p: [f32; 3]| if spec.relative { terrain.height(p[0], p[2]) + p[1] } else { p[1] };
    let eye = Vec3::new(spec.eye[0], h(spec.eye), spec.eye[2]);
    let look = Vec3::new(spec.look[0], h(spec.look), spec.look[2]);
    if run.frame == 0 {
        tod.t = spec.tod;
        tod.paused = true;
        if let Ok((mut tf, mut ctl)) = player.single_mut() {
            let p = if spec.hero { Vec3::new(look.x, terrain.height(look.x, look.z) + 0.05, look.z) } else { Vec3::new(eye.x, terrain.height(eye.x, eye.z) + 0.05, eye.z) };
            tf.translation = p;
            let d = eye - look;
            ctl.yaw = d.x.atan2(d.z);
        }
    }
    rig.cinematic = Some((eye, look, spec.fov.to_radians()));
    run.frame += 1;
    // the first shot waits longer: render pipelines are compiled asynchronously on first use
    let wait = if run.idx == 0 { 60 } else { 10 };
    if run.frame == wait {
        let path = run.out_dir.join(format!("{}.png", spec.name));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if run.frame >= wait + 3 {
        run.frame = 0;
        run.idx += 1;
    }
}
