//! Conversations (typewriter text, voice babble, over-the-shoulder camera) and scripted cutscenes
//! (spline camera shots, letterbox, subtitles, title cards, hold-to-skip).

use crate::anim::Animator;
use crate::assets::GameAssets;
use crate::audio::{Sfx, SfxEvent};
use crate::camera::CameraRig;
use crate::config::Settings;
use crate::enemy::Enemy;
use crate::layout::EnemyKind;
use crate::npc::Npc;
use crate::player::{Player, PlayerInput};
use crate::quest::{StoryFinished, StoryRequest};
use crate::story::{cutscene, dialogue};
use crate::{AppState, PlayState};
use bevy::prelude::*;

#[derive(Resource)]
pub struct DialogueRunner {
    pub id: &'static str,
    pub idx: usize,
    pub shown: f32,
    pub speaker_entity: Option<Entity>,
    pub partner: Option<Entity>,
    pub blip: f32,
    pub cam_from: Option<(Vec3, Vec3)>,
    pub cam_t: f32,
}

#[derive(Resource)]
pub struct CutsceneRunner {
    pub id: &'static str,
    pub shot: usize,
    pub t: f32,
    pub skip_hold: f32,
    pub total: f32,
}

#[derive(Component)]
pub struct LetterboxBar(pub bool);
#[derive(Component)]
pub struct SubtitleBox;
#[derive(Component)]
pub struct SubtitleName;
#[derive(Component)]
pub struct SubtitleText;
#[derive(Component)]
pub struct SubtitleHint;
#[derive(Component)]
pub struct TitleCard;

fn voice_for(who: &str) -> (Sfx, f32) {
    match who {
        "Bao" => (Sfx::Voice0, 1.0),
        "Master Lin" => (Sfx::Voice1, 0.8),
        "Elder Wen" => (Sfx::Voice2, 1.15),
        "Iron Tusk" => (Sfx::Voice3, 0.62),
        "Pip" => (Sfx::Voice4, 1.5),
        "Auntie Hu" => (Sfx::Voice2, 0.95),
        "Ferryman Tao" => (Sfx::Voice4, 1.05),
        "Farmer Mei" => (Sfx::Voice2, 1.25),
        _ => (Sfx::Voice3, 0.85),
    }
}

pub fn setup_cinema_ui(mut commands: Commands, assets: Res<GameAssets>) {
    for top in [true, false] {
        let mut node = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Px(0.0), ..default() };
        if top {
            node.top = Val::Px(0.0);
        } else {
            node.bottom = Val::Px(0.0);
        }
        commands.spawn((node, BackgroundColor(Color::BLACK), LetterboxBar(top), GlobalZIndex(50), StateScoped(AppState::InGame)));
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Percent(4.0),
                left: Val::Percent(18.0),
                width: Val::Percent(64.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(24.0), Val::Px(14.0)),
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.03, 0.02, 0.0)),
            BorderRadius::all(Val::Px(10.0)),
            Visibility::Hidden,
            SubtitleBox,
            GlobalZIndex(51),
            StateScoped(AppState::InGame),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                TextFont { font: assets.font_title.clone(), font_size: 26.0, ..default() },
                TextColor(Color::srgb(0.98, 0.78, 0.36)),
                SubtitleName,
            ));
            p.spawn((
                Text::new(""),
                TextFont { font: assets.font_body.clone(), font_size: 24.0, ..default() },
                TextColor(Color::srgb(0.97, 0.95, 0.9)),
                TextLayout::new_with_justify(JustifyText::Center),
                SubtitleText,
            ));
            p.spawn((
                Text::new(""),
                TextFont { font: assets.font_body.clone(), font_size: 15.0, ..default() },
                TextColor(Color::srgba(0.95, 0.9, 0.8, 0.7)),
                SubtitleHint,
            ));
        });
    commands.spawn((
        Node { position_type: PositionType::Absolute, top: Val::Percent(34.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() },
        Text::new(""),
        TextFont { font: assets.font_title.clone(), font_size: 78.0, ..default() },
        TextColor(Color::srgba(0.98, 0.86, 0.55, 0.0)),
        TextLayout::new_with_justify(JustifyText::Center),
        TitleCard,
        GlobalZIndex(52),
        StateScoped(AppState::InGame),
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn start_story(
    mut commands: Commands,
    mut reqs: EventReader<StoryRequest>,
    mut next: ResMut<NextState<PlayState>>,
    npcs: Query<(Entity, &Npc)>,
    player: Query<Entity, With<Player>>,
    enemies: Query<(Entity, &Enemy, &Transform)>,
    mut tod: ResMut<crate::sky::TimeOfDay>,
    running_d: Option<Res<DialogueRunner>>,
    running_c: Option<Res<CutsceneRunner>>,
) {
    for r in reqs.read() {
        if running_d.is_some() || running_c.is_some() {
            continue;
        }
        match r {
            StoryRequest::Dialogue(id, partner) => {
                let Some(d) = dialogue(id) else { continue };
                let partner = partner.or_else(|| {
                    d.lines.iter().find(|l| l.who != "Bao").and_then(|l| find_speaker(l.who, &npcs, &player, &enemies))
                });
                commands.insert_resource(DialogueRunner { id: d.id, idx: 0, shown: 0.0, speaker_entity: None, partner, blip: 0.0, cam_from: None, cam_t: 0.0 });
                next.set(PlayState::Dialogue);
            }
            StoryRequest::Cutscene(id) => {
                let Some(c) = cutscene(id) else { continue };
                if let Some(t) = c.time_of_day {
                    tod.t = t;
                }
                let total = c.shots.iter().map(|s| s.dur).sum();
                commands.insert_resource(CutsceneRunner { id: c.id, shot: 0, t: 0.0, skip_hold: 0.0, total });
                next.set(PlayState::Cutscene);
            }
        }
    }
}

fn find_speaker(who: &str, npcs: &Query<(Entity, &Npc)>, player: &Query<Entity, With<Player>>, enemies: &Query<(Entity, &Enemy, &Transform)>) -> Option<Entity> {
    if who == "Bao" {
        return player.single().ok();
    }
    if let Some((e, _)) = npcs.iter().find(|(_, n)| n.name == who) {
        return Some(e);
    }
    let kind = match who {
        "Iron Tusk" => Some(EnemyKind::IronTusk),
        "Wolf Bandit" | "Wolf Captain" => Some(EnemyKind::Wolf),
        _ => None,
    };
    kind.and_then(|k| enemies.iter().find(|(_, en, _)| en.kind == k && en.ai != crate::enemy::Ai::Dead).map(|(e, _, _)| e))
}

#[allow(clippy::too_many_arguments)]
pub fn run_dialogue(
    mut commands: Commands,
    real: Res<Time<Real>>,
    input: Res<PlayerInput>,
    runner: Option<ResMut<DialogueRunner>>,
    mut next: ResMut<NextState<PlayState>>,
    mut rig: ResMut<CameraRig>,
    mut finished: EventWriter<StoryFinished>,
    mut sfx: EventWriter<SfxEvent>,
    npcs: Query<(Entity, &Npc)>,
    player: Query<Entity, With<Player>>,
    enemies: Query<(Entity, &Enemy, &Transform)>,
    tfs: Query<&GlobalTransform>,
    mut anims: Query<&mut Animator>,
    mut name_q: Query<&mut Text, (With<SubtitleName>, Without<SubtitleText>, Without<SubtitleHint>)>,
    mut text_q: Query<&mut Text, (With<SubtitleText>, Without<SubtitleName>, Without<SubtitleHint>)>,
    mut hint_q: Query<&mut Text, (With<SubtitleHint>, Without<SubtitleName>, Without<SubtitleText>)>,
) {
    let Some(mut r) = runner else { return };
    let Some(d) = dialogue(r.id) else { return };
    let dt = real.delta_secs();
    let line = &d.lines[r.idx.min(d.lines.len() - 1)];
    let speaker = find_speaker(line.who, &npcs, &player, &enemies);
    r.speaker_entity = speaker;
    let total_chars = line.text.chars().count() as f32;
    let before = r.shown as usize;
    r.shown = (r.shown + dt * 48.0).min(total_chars);
    let typing = r.shown < total_chars;
    // voice babble
    if typing && (r.shown as usize) / 4 != before / 4 {
        let (v, pitch) = voice_for(line.who);
        let jitter = 1.0 + ((r.shown as u32 * 2654435761u32) % 100) as f32 / 100.0 * 0.18 - 0.09;
        sfx.write(SfxEvent::ui(v).pitch(pitch * jitter).vol(0.55));
    }
    // talk animation on the speaker
    if let Some(s) = speaker {
        if let Ok(mut an) = anims.get_mut(s) {
            if typing {
                an.play("talk", 0.2);
            } else if an.current == "talk" {
                an.play("idle", 0.3);
            }
        }
    }
    if let Ok(mut t) = name_q.single_mut() {
        **t = line.who.to_string();
    }
    if let Ok(mut t) = text_q.single_mut() {
        **t = line.text.chars().take(r.shown as usize).collect();
    }
    if let Ok(mut t) = hint_q.single_mut() {
        **t = if typing { String::new() } else if input.any_gamepad { "(A) Continue".into() } else { "[Space / Enter / E] Continue".into() };
    }
    // camera framing
    let pe = player.single().ok();
    let ppos = pe.and_then(|e| tfs.get(e).ok()).map(|g| g.translation());
    let other = r.partner.and_then(|e| tfs.get(e).ok()).map(|g| g.translation());
    if let Some(pp) = ppos {
        let (eye, look) = if let Some(op) = other {
            let mid = (pp + op) * 0.5;
            let axis = (op - pp).normalize_or_zero();
            let side = Vec3::new(-axis.z, 0.0, axis.x);
            let bao_speaking = line.who == "Bao";
            let height_o = if r.partner.and_then(|e| enemies.get(e).ok()).map(|(_, en, _)| en.kind == EnemyKind::IronTusk).unwrap_or(false) { 2.4 } else { 1.45 };
            let _ = mid;
            if bao_speaking {
                // over the partner's shoulder, looking at Bao
                (op + axis * 1.5 + side * 1.0 + Vec3::Y * (height_o + 0.2), pp + Vec3::Y * 1.35)
            } else {
                // over Bao's shoulder, looking at the partner
                (pp - axis * 1.6 + side * 1.0 + Vec3::Y * 1.75, op + Vec3::Y * height_o * 0.95)
            }
        } else {
            let fwd = pe.and_then(|e| tfs.get(e).ok()).map(|g| g.forward().as_vec3() * -1.0).unwrap_or(Vec3::Z);
            (pp + fwd * 2.6 + Vec3::Y * 1.6 + Vec3::new(-fwd.z, 0.0, fwd.x) * 0.7, pp + Vec3::Y * 1.35)
        };
        let cur = rig.cinematic.map(|c| (c.0, c.1)).unwrap_or((eye, look));
        r.cam_t = (r.cam_t + dt * 2.5).min(1.0);
        let k = 1.0 - (-5.0 * dt).exp();
        let e2 = cur.0.lerp(eye, k);
        let l2 = cur.1.lerp(look, k);
        rig.cinematic = Some((e2, l2, 0.7));
    }
    let advance = input.confirm || input.interact || input.light;
    if advance {
        if typing {
            r.shown = total_chars;
        } else if r.idx + 1 < d.lines.len() {
            r.idx += 1;
            r.shown = 0.0;
            sfx.write(SfxEvent::ui(Sfx::UiMove).vol(0.4));
        } else {
            finished.write(StoryFinished(d.id));
            commands.remove_resource::<DialogueRunner>();
            rig.cinematic = None;
            next.set(PlayState::Playing);
            if let Some(s) = speaker {
                if let Ok(mut an) = anims.get_mut(s) {
                    an.play("idle", 0.3);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_cutscene(
    mut commands: Commands,
    real: Res<Time<Real>>,
    input: Res<PlayerInput>,
    runner: Option<ResMut<CutsceneRunner>>,
    mut next: ResMut<NextState<PlayState>>,
    mut rig: ResMut<CameraRig>,
    mut finished: EventWriter<StoryFinished>,
    mut name_q: Query<&mut Text, (With<SubtitleName>, Without<SubtitleText>, Without<SubtitleHint>, Without<TitleCard>)>,
    mut text_q: Query<&mut Text, (With<SubtitleText>, Without<SubtitleName>, Without<SubtitleHint>, Without<TitleCard>)>,
    mut hint_q: Query<&mut Text, (With<SubtitleHint>, Without<SubtitleName>, Without<SubtitleText>, Without<TitleCard>)>,
    mut title_q: Query<(&mut Text, &mut TextColor), (With<TitleCard>, Without<SubtitleName>, Without<SubtitleText>, Without<SubtitleHint>)>,
    mut sfx: EventWriter<SfxEvent>,
    mut last_text: Local<Option<&'static str>>,
) {
    let Some(mut r) = runner else { return };
    let Some(c) = cutscene(r.id) else { return };
    let dt = real.delta_secs();
    r.t += dt;
    if input.skip_held {
        r.skip_hold += dt;
    } else {
        r.skip_hold = 0.0;
    }
    let mut shot = &c.shots[r.shot.min(c.shots.len() - 1)];
    if r.t > shot.dur {
        r.t -= shot.dur;
        r.shot += 1;
        if r.shot < c.shots.len() {
            shot = &c.shots[r.shot];
        }
    }
    let done = r.shot >= c.shots.len() || r.skip_hold > 0.9;
    if done {
        finished.write(StoryFinished(c.id));
        commands.remove_resource::<CutsceneRunner>();
        rig.cinematic = None;
        rig.initialized = false;
        next.set(PlayState::Playing);
        if let Ok((mut t, _)) = title_q.single_mut() {
            **t = String::new();
        }
        *last_text = None;
        return;
    }
    let u = (r.t / shot.dur).clamp(0.0, 1.0);
    let e = u * u * (3.0 - 2.0 * u);
    let eye = shot.eye0.lerp(shot.eye1, e);
    let look = shot.look0.lerp(shot.look1, e);
    rig.cinematic = Some((eye, look, shot.fov));
    let (who, text) = shot.text.unwrap_or(("", ""));
    if shot.text.map(|t| t.1) != *last_text {
        *last_text = shot.text.map(|t| t.1);
        if !text.is_empty() && !who.is_empty() {
            let (v, p) = voice_for(who);
            for k in 0..3 {
                sfx.write(SfxEvent::ui(v).pitch(p * (1.0 + 0.06 * k as f32)).vol(0.4).delay(k as f32 * 0.12));
            }
        }
        if text == "DONG..." {
            sfx.write(SfxEvent::ui(Sfx::Bell));
        }
    }
    if let Ok(mut t) = name_q.single_mut() {
        **t = who.to_string();
    }
    if let Ok(mut t) = text_q.single_mut() {
        let n = ((r.t * 55.0) as usize).min(text.chars().count());
        **t = text.chars().take(n).collect();
    }
    if let Ok(mut t) = hint_q.single_mut() {
        **t = if r.skip_hold > 0.0 { format!("Skipping... {:.0}%", (r.skip_hold / 0.9 * 100.0).min(100.0)) } else { "Hold [Space] / (A) to skip".into() };
    }
    if let Ok((mut t, mut col)) = title_q.single_mut() {
        if let Some(title) = shot.title {
            **t = title.to_string();
            let a = (u * 3.0).min(1.0) * ((1.0 - u) * 4.0).min(1.0);
            col.0 = Color::srgba(0.98, 0.86, 0.55, a);
        } else {
            **t = String::new();
        }
    }
}

/// Letterbox + subtitle box visibility.
pub fn cinema_ui(
    real: Res<Time<Real>>,
    state: Res<State<PlayState>>,
    settings: Res<Settings>,
    mut bars: Query<(&mut Node, &LetterboxBar)>,
    mut boxq: Query<(&mut Visibility, &mut BackgroundColor), With<SubtitleBox>>,
    mut amount: Local<f32>,
) {
    let cine = matches!(state.get(), PlayState::Cutscene | PlayState::Dialogue);
    let goal = if cine { 1.0 } else { 0.0 };
    *amount += (goal - *amount) * (1.0 - (-8.0 * real.delta_secs()).exp());
    for (mut n, _) in bars.iter_mut() {
        n.height = Val::Percent(11.0 * *amount);
    }
    if let Ok((mut v, mut bg)) = boxq.single_mut() {
        *v = if cine && (settings.subtitles || *state.get() == PlayState::Dialogue) { Visibility::Visible } else { Visibility::Hidden };
        bg.0 = Color::srgba(0.05, 0.03, 0.02, 0.55 * *amount);
    }
}
