//! Mission runtime: objective tracking, trigger queue (spawns, dialogue, cutscenes, checkpoints), interactions,
//! pickups/collectibles, shrines, location discovery, save/load glue.

use crate::assets::Libraries;
use crate::audio::{MusicOverride, Sfx, SfxEvent};
use crate::combat::{Fighter, Health};
use crate::config::SaveGame;
use crate::enemy::{spawn_group, Groups};
use crate::layout::*;
use crate::player::{Player, PlayerCtl, PlayerInput, PlayerStats};
use crate::story::*;
use crate::terrain::Terrain;
use crate::world::{Interactable, InteractKind, Pickup, PickupKind};
use crate::{AppState, PlayState};
use bevy::prelude::*;
use std::collections::{HashSet, VecDeque};

#[derive(Resource, Default, Debug, Clone)]
pub struct Quest {
    pub mission: usize,
    pub objective: usize,
    pub started: bool,
    pub progress: u32,
    pub dummies: Vec<Entity>,
    pub heavy_dummy: bool,
    pub ambush_wave: u8,
    pub scrolls: [bool; 3],
    pub lotuses: HashSet<u32>,
    pub shrines: HashSet<u32>,
    pub discovered: HashSet<String>,
    pub queue: VecDeque<Trig>,
    pub talked: Option<&'static str>,
    pub interacted: Option<String>,
    pub all_done: bool,
    pub play_seconds: f64,
    pub enemies_defeated: u32,
    pub hint: Option<(String, f32)>,
    pub has_bell: bool,
}

impl Quest {
    pub fn current(&self) -> Option<&'static ObjectiveDef> {
        MISSIONS.get(self.mission).and_then(|m| m.objectives.get(self.objective))
    }
    pub fn mission_def(&self) -> Option<&'static MissionDef> {
        MISSIONS.get(self.mission)
    }
    pub fn objective_text(&self) -> String {
        let Some(o) = self.current() else {
            return format!("Free roam - Jade Lotuses {}/24", self.lotuses.len());
        };
        match o.obj {
            Obj::Dummies(n) => format!("{} ({}/{})", o.text, self.progress.min(n), n),
            Obj::Scrolls => format!("{} ({}/3)", o.text, self.scrolls.iter().filter(|s| **s).count()),
            Obj::Ambush => format!("{} (wave {}/3)", o.text, self.ambush_wave.clamp(1, 3)),
            _ => o.text.to_string(),
        }
    }
    /// World-space markers for the compass/map.
    pub fn markers(&self) -> Vec<Vec2> {
        let Some(o) = self.current() else { return vec![] };
        match o.obj {
            Obj::Scrolls => SCROLLS.iter().enumerate().filter(|(i, _)| !self.scrolls[*i]).map(|(_, s)| s.0).collect(),
            _ => o.marker.into_iter().collect(),
        }
    }
    pub fn to_save(&self, stats: &PlayerStats, pos: Vec3, yaw: f32, hp_max: f32, tod: f32) -> SaveGame {
        SaveGame {
            version: 1,
            mission: self.mission,
            objective: self.objective,
            objective_progress: self.progress,
            player_pos: pos.to_array(),
            player_yaw: yaw,
            health_max: hp_max,
            collectibles: self.lotuses.iter().copied().collect(),
            shrines: self.shrines.iter().copied().collect(),
            discovered: self.discovered.iter().cloned().collect(),
            unlocked_spin: stats.spin_unlocked,
            unlocked_blast: stats.blast_unlocked,
            time_of_day: tod,
            play_seconds: self.play_seconds,
            enemies_defeated: self.enemies_defeated,
        }
    }
    pub fn from_save(s: &SaveGame) -> Self {
        let mut q = Quest { mission: s.mission, objective: s.objective, ..default() };
        q.lotuses = s.collectibles.iter().copied().collect();
        q.shrines = s.shrines.iter().copied().collect();
        q.discovered = s.discovered.iter().cloned().collect();
        q.play_seconds = s.play_seconds;
        q.enemies_defeated = s.enemies_defeated;
        q.scrolls = [s.unlocked_spin, s.unlocked_blast, s.health_max >= 125.0];
        if s.mission > 2 {
            q.scrolls = [true; 3];
        }
        q.has_bell = s.mission >= 6 || (s.mission == 5 && s.objective >= 4);
        q.all_done = s.mission >= MISSIONS.len();
        q
    }
}

#[derive(Event, Clone, Debug)]
pub struct Notify {
    pub title: String,
    pub body: String,
    pub kind: NotifyKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyKind {
    Mission,
    Objective,
    Item,
    Discovery,
    Info,
}

impl Notify {
    pub fn new(kind: NotifyKind, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self { title: title.into(), body: body.into(), kind }
    }
}

/// Request to start dialogue / cutscene (consumed by their runners).
#[derive(Event, Clone, Debug)]
pub enum StoryRequest {
    Dialogue(&'static str, Option<Entity>),
    Cutscene(&'static str),
}

#[derive(Event, Clone, Debug)]
pub struct StoryFinished(pub &'static str);

#[derive(Resource, Default)]
pub struct InteractPrompt(pub Option<(String, Vec3)>);

#[derive(Event, Clone, Copy)]
pub struct DummyStruck {
    pub dummy: Entity,
    pub heavy: bool,
}

#[derive(Event, Clone, Copy)]
pub struct RequestSave;

#[allow(clippy::too_many_arguments)]
pub fn run_quest(
    mut commands: Commands,
    time: Res<Time>,
    libs: Res<Libraries>,
    terrain: Option<Res<Terrain>>,
    mut quest: ResMut<Quest>,
    mut groups: ResMut<Groups>,
    mut notify: EventWriter<Notify>,
    mut story: EventWriter<StoryRequest>,
    mut sfx: EventWriter<SfxEvent>,
    mut music: ResMut<MusicOverride>,
    mut stats: ResMut<PlayerStats>,
    mut save_req: EventWriter<RequestSave>,
    mut dummies: EventReader<DummyStruck>,
    state: Res<State<PlayState>>,
    player: Query<&Transform, With<Player>>,
) {
    let Some(terrain) = terrain else { return };
    quest.play_seconds += time.delta_secs_f64();
    if let Some((_, t)) = &mut quest.hint {
        *t -= time.delta_secs();
        if *t <= 0.0 {
            quest.hint = None;
        }
    }
    for d in dummies.read() {
        if d.heavy {
            quest.heavy_dummy = true;
        }
        if !quest.dummies.contains(&d.dummy) {
            quest.dummies.push(d.dummy);
            quest.progress = quest.dummies.len() as u32;
        }
    }
    if *state.get() != PlayState::Playing {
        return;
    }
    // drain triggers until something takes over the screen
    while let Some(t) = quest.queue.pop_front() {
        match t {
            Trig::Spawn(g) => {
                if let Some(gd) = group(g) {
                    if !groups.is_active(g) {
                        spawn_group(&mut commands, &libs, &terrain, &mut groups, gd, g == "village_raid" || g.starts_with("ambush") || g == "boss");
                    }
                }
            }
            Trig::Dialogue(d) => {
                story.write(StoryRequest::Dialogue(d, None));
                return;
            }
            Trig::Cutscene(c) => {
                story.write(StoryRequest::Cutscene(c));
                return;
            }
            Trig::Checkpoint(p, yaw) => {
                stats.checkpoint = Vec3::new(p.x, terrain.height(p.x, p.y) + 0.2, p.y);
                stats.checkpoint_yaw = yaw;
            }
            Trig::Hint(h) => {
                quest.hint = Some((h.to_string(), 14.0));
            }
            Trig::Music(m) => {
                music.0 = if m.is_empty() { None } else { Some(m.to_string()) };
            }
        }
    }
    let Some(o) = quest.current() else {
        if !quest.all_done {
            quest.all_done = true;
            music.0 = None;
            notify.write(Notify::new(NotifyKind::Mission, "Story complete", "Thank you for playing! The valley is yours to explore."));
            save_req.write(RequestSave);
        }
        return;
    };
    if !quest.started {
        quest.started = true;
        quest.progress = 0;
        quest.dummies.clear();
        quest.heavy_dummy = false;
        quest.talked = None;
        quest.interacted = None;
        if quest.objective == 0 {
            let m = quest.mission_def().unwrap();
            notify.write(Notify::new(NotifyKind::Mission, format!("New mission: {}", m.title), m.summary));
            sfx.write(SfxEvent::ui(Sfx::QuestStart));
        } else {
            notify.write(Notify::new(NotifyKind::Objective, "Objective", o.text));
        }
        for t in o.on_start {
            quest.queue.push_back(*t);
        }
        if matches!(o.obj, Obj::Ambush) {
            quest.ambush_wave = 1;
            quest.queue.push_back(Trig::Spawn("ambush_1"));
        }
        return;
    }
    let Ok(ptf) = player.single() else { return };
    let pp = Vec2::new(ptf.translation.x, ptf.translation.z);
    let done = match o.obj {
        Obj::TalkTo(npc) => quest.talked == Some(npc),
        Obj::GoTo(p, r) => pp.distance(p) < r,
        Obj::Dummies(n) => quest.progress >= n,
        Obj::HeavyDummy => quest.heavy_dummy,
        Obj::Defeat(g) => groups.cleared.contains(g) && !groups.is_active(g),
        Obj::Scrolls => quest.scrolls.iter().all(|s| *s),
        Obj::Ambush => {
            let wave_id = match quest.ambush_wave {
                1 => "ambush_1",
                2 => "ambush_2",
                _ => "ambush_3",
            };
            if groups.cleared.contains(wave_id) && !groups.is_active(wave_id) {
                if quest.ambush_wave >= 3 {
                    true
                } else {
                    quest.ambush_wave += 1;
                    let next = if quest.ambush_wave == 2 { "ambush_2" } else { "ambush_3" };
                    quest.queue.push_back(Trig::Spawn(next));
                    notify.write(Notify::new(NotifyKind::Objective, "More bandits!", format!("Wave {}/3", quest.ambush_wave)));
                    false
                }
            } else {
                false
            }
        }
        Obj::Interact(id) => quest.interacted.as_deref() == Some(id),
        Obj::Cutscene(_) => true,
    };
    if done {
        sfx.write(SfxEvent::ui(Sfx::Pickup));
        for t in o.on_done {
            quest.queue.push_back(*t);
        }
        if let Obj::Interact("boss_bell") = o.obj {
            quest.has_bell = true;
            notify.write(Notify::new(NotifyKind::Item, "Lotus Bell recovered", "Bring it home to Cloudstep Monastery."));
        }
        quest.objective += 1;
        quest.started = false;
        let m = MISSIONS.get(quest.mission).unwrap();
        if quest.objective >= m.objectives.len() {
            notify.write(Notify::new(NotifyKind::Mission, "Mission complete", m.title));
            sfx.write(SfxEvent::ui(Sfx::QuestComplete));
            quest.mission += 1;
            quest.objective = 0;
            save_req.write(RequestSave);
        }
    }
}

/// Interaction prompt + handling for NPCs, shrines and story objects.
#[allow(clippy::too_many_arguments)]
pub fn interactions(
    input: Res<PlayerInput>,
    mut prompt: ResMut<InteractPrompt>,
    mut quest: ResMut<Quest>,
    state: Res<State<PlayState>>,
    mut player: Query<(&Transform, &mut Health, &mut Fighter, &mut crate::anim::Animator), With<Player>>,
    things: Query<(Entity, &GlobalTransform, &Interactable)>,
    mut story: EventWriter<StoryRequest>,
    mut notify: EventWriter<Notify>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<crate::vfx::VfxEvent>,
    mut stats: ResMut<PlayerStats>,
    mut save_req: EventWriter<RequestSave>,
) {
    prompt.0 = None;
    if *state.get() != PlayState::Playing {
        return;
    }
    let Ok((ptf, mut hp, mut f, mut an)) = player.single_mut() else { return };
    if f.busy() {
        return;
    }
    let pp = ptf.translation;
    let cur = quest.current().map(|o| o.obj);
    let mut best: Option<(f32, Entity, &Interactable, Vec3)> = None;
    for (e, gt, it) in things.iter() {
        let d = gt.translation().distance(pp);
        if d > it.radius {
            continue;
        }
        let active = match &it.kind {
            InteractKind::Npc(_, _) => true,
            InteractKind::Shrine(_) => true,
            InteractKind::Story(id) => matches!(cur, Some(Obj::Interact(x)) if x == id.as_str()),
        };
        if active && best.as_ref().map_or(true, |b| d < b.0) {
            best = Some((d, e, it, gt.translation()));
        }
    }
    let Some((_, e, it, ipos)) = best else { return };
    prompt.0 = Some((it.label.clone(), ipos));
    if !input.interact {
        return;
    }
    match &it.kind {
        InteractKind::Npc(id, idle) => {
            if matches!(cur, Some(Obj::TalkTo(x)) if x == id.as_str()) {
                quest.talked = Some(crate::story::NPCS.iter().find(|n| n.0 == id.as_str()).map(|n| n.0).unwrap_or("lin"));
            } else if let Some(d) = crate::story::dialogue(idle) {
                let d = if id == "lin" && quest.all_done { "lin_free" } else { d.id };
                story.write(StoryRequest::Dialogue(crate::story::dialogue(d).map(|d| d.id).unwrap_or("lin_idle"), Some(e)));
            }
        }
        InteractKind::Shrine(i) => {
            f.set(crate::combat::Action::Interact);
            an.restart("interact", 0.15);
            hp.hp = hp.max;
            stats.chi = stats.chi.max(100.0);
            sfx.write(SfxEvent::ui(Sfx::Bell));
            vfx.write(crate::vfx::VfxEvent { kind: crate::vfx::VfxKind::ChiBurst, pos: ipos, dir: Vec3::Z, scale: 1.0 });
            if quest.shrines.insert(*i) {
                hp.max += 10.0;
                hp.hp = hp.max;
                notify.write(Notify::new(NotifyKind::Item, SHRINES[*i as usize].1, "Meditation: Vitality +10. Fast travel unlocked."));
            } else {
                notify.write(Notify::new(NotifyKind::Info, SHRINES[*i as usize].1, "You feel rested. Game saved."));
            }
            stats.checkpoint = pp;
            save_req.write(RequestSave);
        }
        InteractKind::Story(id) => {
            f.set(crate::combat::Action::Interact);
            an.restart("interact", 0.15);
            if id == "ring_bell" {
                sfx.write(SfxEvent::ui(Sfx::Bell));
            } else {
                sfx.write(SfxEvent::ui(Sfx::Pickup));
            }
            quest.interacted = Some(id.clone());
        }
    }
}

/// Pickups: lotuses, scrolls, dumplings.
#[allow(clippy::too_many_arguments)]
pub fn pickups(
    mut commands: Commands,
    time: Res<Time>,
    mut quest: ResMut<Quest>,
    mut stats: ResMut<PlayerStats>,
    mut player: Query<(&Transform, &mut Health), With<Player>>,
    mut items: Query<(Entity, &mut Transform, &Pickup), Without<Player>>,
    mut notify: EventWriter<Notify>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<crate::vfx::VfxEvent>,
    mut story: Local<Vec<&'static str>>,
) {
    let Ok((ptf, mut hp)) = player.single_mut() else { return };
    let t = time.elapsed_secs();
    for (e, mut tf, p) in items.iter_mut() {
        tf.rotate_y(time.delta_secs() * 1.6);
        let base = tf.translation;
        tf.translation.y = base.y + (t * 2.0 + p.id as f32).sin() * 0.003;
        let d = Vec3::new(base.x - ptf.translation.x, (base.y - ptf.translation.y - 0.8) * 0.5, base.z - ptf.translation.z).length();
        if d > 1.4 {
            continue;
        }
        match p.kind {
            PickupKind::Lotus => {
                quest.lotuses.insert(p.id);
                let n = quest.lotuses.len();
                sfx.write(SfxEvent::ui(Sfx::Lotus));
                let mut body = format!("{n}/24 found");
                if n % 8 == 0 {
                    hp.max += 10.0;
                    body.push_str(" - Vitality +10!");
                }
                hp.hp = (hp.hp + 15.0).min(hp.max);
                notify.write(Notify::new(NotifyKind::Item, "Jade Lotus", body));
            }
            PickupKind::Scroll => {
                let i = p.id as usize;
                quest.scrolls[i] = true;
                sfx.write(SfxEvent::ui(Sfx::Scroll));
                let (title, body, d) = match i {
                    0 => {
                        stats.spin_unlocked = true;
                        ("Technique learned: Whirlwind Kick", "Q / Right Trigger - costs 1 chi bar. Hits everything around you.", "scroll_wind")
                    }
                    1 => {
                        stats.blast_unlocked = true;
                        ("Technique learned: Thunder Palm", "R / Left Trigger - costs 2 chi bars. A devastating shockwave.", "scroll_thunder")
                    }
                    _ => {
                        hp.max += 25.0;
                        ("Scroll of the Mountain", "Vitality +25 and your chi is fully restored.", "scroll_mountain")
                    }
                };
                stats.chi = stats.chi_max;
                hp.hp = hp.max;
                notify.write(Notify::new(NotifyKind::Item, title, body));
                story.push(d);
                quest.queue.push_back(Trig::Dialogue(d));
            }
            PickupKind::Dumpling => {
                hp.hp = (hp.hp + 30.0).min(hp.max);
                sfx.write(SfxEvent::ui(Sfx::Pickup));
            }
        }
        vfx.write(crate::vfx::VfxEvent { kind: crate::vfx::VfxKind::Sparkle, pos: base, dir: Vec3::Y, scale: 1.0 });
        commands.entity(e).despawn();
    }
}

/// Location discovery banners.
pub fn discovery(
    mut quest: ResMut<Quest>,
    player: Query<&Transform, With<Player>>,
    mut notify: EventWriter<Notify>,
    mut sfx: EventWriter<SfxEvent>,
    state: Res<State<PlayState>>,
) {
    if *state.get() != PlayState::Playing {
        return;
    }
    let Ok(ptf) = player.single() else { return };
    let pp = Vec2::new(ptf.translation.x, ptf.translation.z);
    for s in SITES.iter() {
        if pp.distance(s.pos) < s.radius * 0.8 && !quest.discovered.contains(s.id) {
            quest.discovered.insert(s.id.to_string());
            notify.write(Notify::new(NotifyKind::Discovery, "Discovered", s.name));
            sfx.write(SfxEvent::ui(Sfx::Discover));
        }
    }
}

pub fn count_kills(mut results: EventReader<crate::combat::HitResult>, mut quest: ResMut<Quest>) {
    for r in results.read() {
        if r.killed && r.victim_team == crate::combat::Team::Enemy {
            quest.enemies_defeated += 1;
        }
    }
}

/// Persist on request.
pub fn save_on_request(
    mut reqs: EventReader<RequestSave>,
    quest: Res<Quest>,
    stats: Res<PlayerStats>,
    player: Query<(&Transform, &Health, &PlayerCtl), With<Player>>,
    tod: Res<crate::sky::TimeOfDay>,
    mut notify: EventWriter<Notify>,
    autotest: Option<Res<crate::autotest::AutoTest>>,
) {
    if reqs.read().count() == 0 {
        return;
    }
    if autotest.is_some() {
        return; // never overwrite the player's save during automated tests
    }
    let Ok((tf, hp, ctl)) = player.single() else { return };
    let s = quest.to_save(&stats, tf.translation, ctl.yaw, hp.max, tod.t);
    if s.write() {
        info!("game saved to {:?}", SaveGame::path());
    } else {
        notify.write(Notify::new(NotifyKind::Info, "Save failed", "Could not write the saves folder."));
    }
}

/// Retry after defeat: restore the player at the checkpoint and reset the current objective.
pub fn retry_from_checkpoint(
    commands: &mut Commands,
    quest: &mut Quest,
    groups: &mut Groups,
    stats: &PlayerStats,
    player: &mut Query<(&mut Transform, &mut Health, &mut Fighter, &mut crate::physics::Body, &mut PlayerCtl, &mut crate::anim::Animator), With<Player>>,
    enemies: &Query<(Entity, &crate::enemy::Enemy)>,
) {
    if let Ok((mut tf, mut hp, mut f, mut b, mut ctl, mut an)) = player.single_mut() {
        tf.translation = stats.checkpoint;
        ctl.yaw = stats.checkpoint_yaw;
        hp.hp = hp.max;
        hp.dead = false;
        f.set(crate::combat::Action::None);
        f.invuln = 2.0;
        b.vel = Vec3::ZERO;
        b.impulse = Vec3::ZERO;
        an.restart("idle", 0.1);
    }
    // reset scripted encounters of the current objective
    for (e, en) in enemies.iter() {
        if group(&en.group).map(|g| g.scripted).unwrap_or(false) {
            commands.entity(e).despawn();
        }
    }
    let scripted: Vec<String> = groups.alive.keys().filter(|k| group(k).map(|g| g.scripted).unwrap_or(false)).cloned().collect();
    for k in scripted {
        groups.alive.remove(&k);
    }
    if let Some(o) = quest.current() {
        if let Obj::Defeat(g) = o.obj {
            groups.cleared.remove(g);
        }
        if matches!(o.obj, Obj::Ambush) {
            for w in ["ambush_1", "ambush_2", "ambush_3"] {
                groups.cleared.remove(w);
            }
        }
        if matches!(o.obj, Obj::Scrolls) {
            // guards of scrolls not yet taken
            for (i, g) in ["bamboo_guard", "stone_guard", "tower_guard"].iter().enumerate() {
                if !quest.scrolls[i] {
                    quest.queue.push_back(Trig::Spawn(g));
                }
            }
        }
    }
    // re-run spawns of the objective (only spawn triggers)
    if let Some(o) = quest.current() {
        for t in o.on_start {
            if let Trig::Spawn(_) = t {
                quest.queue.push_back(*t);
            }
        }
        if matches!(o.obj, Obj::Ambush) {
            quest.ambush_wave = 1;
            quest.queue.push_back(Trig::Spawn("ambush_1"));
        }
        // boss fight: the boss spawns on the previous objective's completion
        if let Obj::Defeat("boss") = o.obj {
            quest.queue.push_back(Trig::Spawn("boss"));
        }
    }
    let _ = AppState::InGame;
}
