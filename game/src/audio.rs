//! Audio: adaptive music director with cross-fades, positional-ish one-shot SFX with distance attenuation and
//! pitch variation, voice babble, and layered ambience (wind, birds, crickets, river, village, fire).

use crate::assets::GameAssets;
use crate::config::Settings;
use crate::layout::*;
use bevy::audio::{AudioSinkPlayback, PlaybackMode, Volume};
use bevy::prelude::*;
use rand::{rngs::SmallRng, Rng, SeedableRng};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    WhooshLight,
    WhooshHeavy,
    HitLight,
    HitHeavy,
    HitWood,
    Block,
    Parry,
    StepDirt,
    StepStone,
    Land,
    Jump,
    Dodge,
    ChiCharge,
    Spin,
    Blast,
    Stomp,
    Slam,
    Drum,
    Howl,
    Roar,
    Throw,
    KnifeHit,
    UiMove,
    UiSelect,
    UiBack,
    Pickup,
    Lotus,
    Scroll,
    QuestStart,
    QuestComplete,
    Discover,
    LevelUp,
    Bell,
    Gong,
    Hurt,
    EnemyHurt,
    Ko,
    Splash,
    Telegraph,
    Voice0,
    Voice1,
    Voice2,
    Voice3,
    Voice4,
}

impl Sfx {
    pub fn file(self) -> &'static str {
        use Sfx::*;
        match self {
            WhooshLight => "whoosh_light",
            WhooshHeavy => "whoosh_heavy",
            HitLight => "hit_light",
            HitHeavy => "hit_heavy",
            HitWood => "hit_wood",
            Block => "block",
            Parry => "parry",
            StepDirt => "step_dirt",
            StepStone => "step_stone",
            Land => "land",
            Jump => "jump",
            Dodge => "dodge",
            ChiCharge => "chi_charge",
            Spin => "spin",
            Blast => "blast",
            Stomp => "stomp",
            Slam => "slam",
            Drum => "drum",
            Howl => "howl",
            Roar => "roar",
            Throw => "throw",
            KnifeHit => "knife_hit",
            UiMove => "ui_move",
            UiSelect => "ui_select",
            UiBack => "ui_back",
            Pickup => "pickup",
            Lotus => "lotus",
            Scroll => "scroll",
            QuestStart => "quest_start",
            QuestComplete => "quest_complete",
            Discover => "discover",
            LevelUp => "levelup",
            Bell => "bell",
            Gong => "gong",
            Hurt => "hurt",
            EnemyHurt => "enemy_hurt",
            Ko => "ko",
            Splash => "splash",
            Telegraph => "telegraph",
            Voice0 => "voice_0",
            Voice1 => "voice_1",
            Voice2 => "voice_2",
            Voice3 => "voice_3",
            Voice4 => "voice_4",
        }
    }
    fn is_voice(self) -> bool {
        matches!(self, Sfx::Voice0 | Sfx::Voice1 | Sfx::Voice2 | Sfx::Voice3 | Sfx::Voice4)
    }
    fn is_ui(self) -> bool {
        matches!(self, Sfx::UiMove | Sfx::UiSelect | Sfx::UiBack)
    }
}

#[derive(Event, Clone, Copy, Debug)]
pub struct SfxEvent {
    pub sfx: Sfx,
    pub pos: Option<Vec3>,
    pub vol: f32,
    pub pitch: f32,
    pub delay: f32,
}

impl SfxEvent {
    pub fn at(sfx: Sfx, pos: Vec3) -> Self {
        Self { sfx, pos: Some(pos), vol: 1.0, pitch: 0.0, delay: 0.0 }
    }
    pub fn ui(sfx: Sfx) -> Self {
        Self { sfx, pos: None, vol: 1.0, pitch: 0.0, delay: 0.0 }
    }
    pub fn vol(mut self, v: f32) -> Self {
        self.vol = v;
        self
    }
    pub fn pitch(mut self, p: f32) -> Self {
        self.pitch = p;
        self
    }
    pub fn delay(mut self, d: f32) -> Self {
        self.delay = d;
        self
    }
}

#[derive(Resource, Default)]
pub struct SfxQueue(pub Vec<(f32, SfxEvent)>);

#[derive(Component)]
pub struct Listener;

#[derive(Resource)]
pub struct AudioRng(pub SmallRng);
impl Default for AudioRng {
    fn default() -> Self {
        Self(SmallRng::seed_from_u64(5))
    }
}

pub fn play_sfx(
    mut commands: Commands,
    real: Res<Time<Real>>,
    assets: Option<Res<GameAssets>>,
    settings: Res<Settings>,
    mut events: EventReader<SfxEvent>,
    mut queue: ResMut<SfxQueue>,
    listener: Query<&GlobalTransform, With<Listener>>,
    mut rng: Local<AudioRng>,
    mut recent: Local<Vec<(Sfx, f64)>>,
) {
    let Some(assets) = assets else {
        events.clear();
        return;
    };
    let now = real.elapsed_secs_f64();
    let dt = real.delta_secs();
    let mut ready: Vec<SfxEvent> = vec![];
    for ev in events.read() {
        if ev.delay > 0.0 {
            queue.0.push((ev.delay, *ev));
        } else {
            ready.push(*ev);
        }
    }
    queue.0.retain_mut(|(t, ev)| {
        *t -= dt;
        if *t <= 0.0 {
            ready.push(SfxEvent { delay: 0.0, ..*ev });
            false
        } else {
            true
        }
    });
    let lpos = listener.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    recent.retain(|(_, t)| now - t < 0.05);
    for ev in ready {
        // de-duplicate bursts of identical sounds within 50 ms
        if !ev.sfx.is_voice() && recent.iter().any(|(s, _)| *s == ev.sfx) {
            continue;
        }
        recent.push((ev.sfx, now));
        let Some(h) = assets.sfx(ev.sfx.file()) else { continue };
        let mut vol = settings.master_volume * ev.vol;
        vol *= if ev.sfx.is_voice() { settings.voice_volume } else { settings.sfx_volume };
        if let Some(p) = ev.pos {
            let d = p.distance(lpos);
            vol *= 1.0 / (1.0 + (d / 9.0).powi(2));
            if d > 70.0 {
                continue;
            }
        }
        if vol < 0.01 {
            continue;
        }
        let pitch = if ev.pitch > 0.0 { ev.pitch } else if ev.sfx.is_ui() { 1.0 } else { rng.0.gen_range(0.92..1.08) };
        commands.spawn((AudioPlayer(h), PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(vol), speed: pitch, ..default() }));
    }
}

// ----------------------------------------------------------------------------------------- music
#[derive(Resource, Default)]
pub struct MusicOverride(pub Option<String>);

#[derive(Component)]
pub struct MusicTrack {
    pub name: String,
    pub vol: f32,
    pub target: f32,
}

#[derive(Resource, Default)]
pub struct MusicDirector {
    pub current: Option<String>,
    pub combat_timer: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn music_director(
    mut commands: Commands,
    real: Res<Time<Real>>,
    assets: Option<Res<GameAssets>>,
    settings: Res<Settings>,
    app_state: Res<State<crate::AppState>>,
    play_state: Option<Res<State<crate::PlayState>>>,
    over: Res<MusicOverride>,
    mut dir: ResMut<MusicDirector>,
    boss: Option<Res<crate::enemy::BossBar>>,
    tod: Option<Res<crate::sky::TimeOfDay>>,
    player: Query<&Transform, With<crate::player::Player>>,
    enemies: Query<(&Transform, &crate::enemy::Enemy, &crate::combat::Health)>,
    mut tracks: Query<(Entity, &mut MusicTrack, Option<&mut AudioSink>)>,
) {
    let Some(assets) = assets else { return };
    let dt = real.delta_secs();
    let want: Option<String> = match app_state.get() {
        crate::AppState::MainMenu => Some("menu".into()),
        crate::AppState::InGame => {
            let paused = play_state.as_ref().map(|s| *s.get() == crate::PlayState::GameOver).unwrap_or(false);
            if paused {
                None
            } else if boss.as_ref().map(|b| b.entity.is_some()).unwrap_or(false) {
                Some("boss".into())
            } else {
                let ppos = player.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);
                let fighting = enemies.iter().any(|(t, e, h)| !h.dead && e.aggro && t.translation.distance(ppos) < 30.0);
                if fighting {
                    dir.combat_timer = 6.0;
                } else {
                    dir.combat_timer -= dt;
                }
                if dir.combat_timer > 0.0 {
                    Some("combat".into())
                } else if let Some(o) = over.0.clone() {
                    Some(o)
                } else {
                    let p2 = Vec2::new(ppos.x, ppos.z);
                    let night = tod.as_ref().map(|t| t.night_factor()).unwrap_or(0.0);
                    if p2.distance(MONASTERY.pos) < MONASTERY.radius * 1.6 {
                        Some("monastery".into())
                    } else if night > 0.6 {
                        Some("night".into())
                    } else if p2.distance(VILLAGE.pos) < VILLAGE.radius * 1.2 {
                        Some("village".into())
                    } else {
                        Some("explore".into())
                    }
                }
            }
        }
        _ => None,
    };
    if want != dir.current {
        // fade out all, start new
        for (_, mut t, _) in tracks.iter_mut() {
            t.target = 0.0;
        }
        if let Some(name) = &want {
            if let Some(h) = assets.audio.get(&format!("music_{name}")) {
                let mode = if name == "victory" { PlaybackMode::Once } else { PlaybackMode::Loop };
                commands.spawn((AudioPlayer(h.clone()), PlaybackSettings { mode, volume: Volume::Linear(0.0), ..default() }, MusicTrack { name: name.clone(), vol: 0.0, target: 1.0 }));
            }
        }
        dir.current = want;
    }
    let master = settings.master_volume * settings.music_volume;
    for (e, mut t, sink) in tracks.iter_mut() {
        let rate = if t.target > t.vol { 0.6 } else { 0.5 };
        if t.vol < t.target {
            t.vol = (t.vol + dt * rate).min(t.target);
        } else {
            t.vol = (t.vol - dt * rate).max(t.target);
        }
        if let Some(mut s) = sink {
            s.set_volume(Volume::Linear(t.vol * master * 0.7));
        }
        if t.target == 0.0 && t.vol <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

// ----------------------------------------------------------------------------------------- ambience
#[derive(Component)]
pub struct AmbientLoop(pub &'static str);

pub fn ambience(
    mut commands: Commands,
    assets: Option<Res<GameAssets>>,
    settings: Res<Settings>,
    app_state: Res<State<crate::AppState>>,
    tod: Option<Res<crate::sky::TimeOfDay>>,
    listener: Query<&GlobalTransform, With<Listener>>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut loops: Query<(&AmbientLoop, Option<&mut AudioSink>)>,
) {
    let Some(assets) = assets else { return };
    if loops.iter().count() == 0 {
        for name in crate::assets::AMBIENT {
            if let Some(h) = assets.audio.get(&format!("amb_{name}")) {
                commands.spawn((AudioPlayer(h.clone()), PlaybackSettings { mode: PlaybackMode::Loop, volume: Volume::Linear(0.0), ..default() }, AmbientLoop(name)));
            }
        }
        return;
    }
    let in_game = *app_state.get() == crate::AppState::InGame;
    let menu = *app_state.get() == crate::AppState::MainMenu;
    let p = listener.single().map(|g| g.translation()).unwrap_or(Vec3::ZERO);
    let p2 = Vec2::new(p.x, p.z);
    let night = tod.as_ref().map(|t| t.night_factor()).unwrap_or(0.0);
    let base = settings.master_volume * settings.ambience_volume;
    let river_d = polyline_dist(p2, &RIVER).0.min((p2.distance(LAKE.pos) - LAKE.radius * 0.7).max(0.0));
    let alt = terrain.as_ref().map(|t| p.y - t.height(p.x, p.z)).unwrap_or(0.0);
    let fire_d = [CAMP.pos, FORTRESS.pos + Vec2::new(-22.0, 20.0), FORTRESS.pos + Vec2::new(20.0, -20.0)].iter().map(|f| f.distance(p2)).fold(f32::MAX, f32::min);
    for (l, sink) in loops.iter_mut() {
        let Some(mut sink) = sink else { continue };
        let v = if !(in_game || menu) {
            0.0
        } else {
            match l.0 {
                "wind" => 0.25 + (p.y / 160.0).clamp(0.0, 0.6) + (alt / 80.0).clamp(0.0, 0.3),
                "birds" => (1.0 - night) * 0.5 * (1.0 - (p.y / 120.0).clamp(0.0, 1.0)),
                "crickets" => night * 0.55,
                "river" => 0.8 / (1.0 + (river_d / 12.0).powi(2)),
                "village" => (1.0 - night * 0.8) * 0.55 / (1.0 + (p2.distance(VILLAGE.pos) / 40.0).powi(2)),
                "fire" => 0.7 / (1.0 + (fire_d / 8.0).powi(2)),
                _ => 0.0,
            }
        };
        sink.set_volume(Volume::Linear(v * base));
    }
}

pub struct AudioPlugin2;
impl Plugin for AudioPlugin2 {
    fn build(&self, app: &mut App) {
        app.add_event::<SfxEvent>()
            .init_resource::<SfxQueue>()
            .init_resource::<MusicOverride>()
            .init_resource::<MusicDirector>()
            .add_systems(PostUpdate, (play_sfx, music_director, ambience).run_if(resource_exists::<GameAssets>));
    }
}
