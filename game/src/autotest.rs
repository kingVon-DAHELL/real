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
}

impl AutoTest {
    pub fn new() -> Self {
        let out_dir = base_dir().join("logs").join("autotest");
        let _ = std::fs::create_dir_all(&out_dir);
        Self { step: 0, t: 0.0, total: 0.0, out_dir, report: Report::default(), frame_ms: vec![], seg_name: None, shot_index: 0, exit_at: None }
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
    mut next_app: ResMut<NextState<AppState>>,
    mut next_play: ResMut<NextState<PlayState>>,
    mut input: ResMut<PlayerInput>,
    mut player: Query<(&mut Transform, &mut PlayerCtl, &mut Health), With<Player>>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut rig: ResMut<crate::camera::CameraRig>,
    mut tod: ResMut<crate::sky::TimeOfDay>,
    mut quest: ResMut<Quest>,
    mut groups: ResMut<Groups>,
    libs: Option<Res<crate::assets::Libraries>>,
    mut results: EventReader<HitResult>,
    mut struck: EventReader<crate::quest::DummyStruck>,
    enemies: Query<(&Health, &Enemy), Without<Player>>,
    all: Query<Entity>,
    windows: Query<&Window>,
    mut nav: ResMut<crate::ui::MenuNav>,
    mut exit: EventWriter<AppExit>,
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
) {
    let dt = real.delta_secs();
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
            if t < 0.6 {
                at.begin_segment("monastery_gameplay");
            }
            if t > 4.0 {
                at.shot(&mut commands, "monastery_start");
                advance!();
            }
        }
        9 => {
            // walk to Master Lin and talk
            if t < 0.1 {
                if let Some(terrain) = terrain.as_deref() {
                    teleport(&mut player, terrain, crate::story::NPC_LIN_POS + Vec2::new(0.0, 2.2), std::f32::consts::PI, &mut rig);
                }
            }
            if t > 1.0 && t < 1.2 {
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
            if t > 1.5 && t < 1.6 {
                at.shot(&mut commands, "dialogue");
            }
            // advance through dialogue
            let k = ((t * 10.0) as i32) % 6;
            scripted.confirm = t > 2.0 && k == 0;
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
            let i = (t / 2.2) as usize;
            if i < 4 {
                if t % 2.2 < 0.05 {
                    if let Some(terrain) = terrain.as_deref() {
                        let p = crate::story::DUMMY_POS[i];
                        teleport(&mut player, terrain, p + Vec2::new(0.0, 1.5), std::f32::consts::PI, &mut rig);
                    }
                }
                let k = ((t * 10.0) as i32) % 4;
                scripted.light = k == 0 && t % 2.2 > 0.3;
            } else {
                if quest.progress >= 4 || quest.objective >= 2 {
                    at.done("training posts struck (combo hits registered on dummies)");
                } else {
                    at.fail(&format!("training posts: only {} of 4 registered", quest.progress));
                }
                at.shot(&mut commands, "training_combo");
                advance!();
            }
            if (0.9..1.0).contains(&(t % 2.2)) && i == 2 {
                at.shot(&mut commands, "combo_attack");
            }
        }
        12 => {
            // heavy strike on the iron-wood post (after Lin's dialogue)
            if ps == Some(PlayState::Dialogue) {
                scripted.confirm = ((t * 10.0) as i32) % 5 == 0;
            } else {
                if t < 6.0 && (t % 2.0) < 0.05 {
                    if let Some(terrain) = terrain.as_deref() {
                        let p = crate::story::HEAVY_DUMMY_POS;
                        teleport(&mut player, terrain, p + Vec2::new(0.0, 1.6), std::f32::consts::PI, &mut rig);
                    }
                }
                scripted.heavy = ((t * 10.0) as i32) % 15 == 5;
            }
            if quest.objective >= 3 || quest.mission > 0 {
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
            if t < 0.6 {
                at.begin_segment("combat_2_wolves");
            }
            // lock on and attack; dodge sometimes; block a bit
            scripted.lock = t > 1.0 && t < 1.05;
            let phase = (t * 10.0) as i32 % 20;
            scripted.light = phase == 0 || phase == 3 || phase == 6;
            scripted.heavy = phase == 9;
            scripted.block = (12..15).contains(&phase);
            scripted.block_pressed = phase == 12;
            scripted.dodge = phase == 17 && (t as i32) % 3 == 0;
            // move toward enemies
            scripted.mv = Vec2::new(0.0, if phase > 15 { 0.6 } else { 0.0 });
            if t > 3.0 && t < 3.1 {
                at.shot(&mut commands, "combat");
            }
            let alive = enemies.iter().filter(|(h, e)| !h.dead && e.group == "roam_farms").count();
            if alive == 0 && t > 2.0 {
                at.done("defeated a wolf patrol in combat");
                at.shot(&mut commands, "combat_victory");
                advance!();
            } else if t > 45.0 {
                at.fail(&format!("combat: {alive} enemies still standing after 45 s"));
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
            if t < 0.6 {
                at.begin_segment("specials");
            }
            scripted.lock = t > 0.8 && t < 0.85;
            scripted.special1 = t > 1.5 && t < 1.55;
            scripted.special2 = t > 4.0 && t < 4.05;
            if t > 4.6 && t < 4.7 {
                at.shot(&mut commands, "thunder_palm");
            }
            let phase = (t * 10.0) as i32 % 8;
            scripted.light = t > 6.0 && (phase == 0 || phase == 3);
            if t > 2.0 && t < 2.1 {
                at.shot(&mut commands, "whirlwind_kick");
            }
            let alive = enemies.iter().filter(|(h, e)| !h.dead && e.group == "roam_road").count();
            if (alive == 0 && t > 5.0) || t > 40.0 {
                if alive == 0 {
                    at.done("specials + combat cleared a mixed patrol");
                } else {
                    at.fail(&format!("specials: {alive} left after 40 s"));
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
            if t < 0.05 {
                at.end_segment();
                if let Some(terrain) = terrain.as_deref() {
                    teleport(&mut player, terrain, p, yaw, &mut rig);
                }
                tod.t = time;
            }
            if t > 2.5 && at.seg_name.is_none() {
                at.begin_segment(name);
            }
            // walk forward for traversal/animation coverage
            scripted.mv = Vec2::new(0.0, if t > 1.0 && t < 4.5 { 1.0 } else { 0.0 });
            scripted.sprint = step % 2 == 0;
            if t > 5.0 {
                at.shot(&mut commands, name);
                at.end_segment();
                at.done(&format!("visited {name}"));
                advance!();
            }
        }
        27 => {
            if t < 0.05 {
                next_play.set(PlayState::Map);
            }
            if t > 1.5 {
                at.shot(&mut commands, "world_map");
                next_play.set(PlayState::Playing);
                advance!();
            }
        }
        28 => {
            if t > 1.0 && t < 1.05 {
                scripted.pause = true;
            }
            if t > 2.5 {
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
    if next {
        at.step += 1;
        at.t = 0.0;
    }
    input.scripted = Some(Box::new(scripted));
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
