//! In-game HUD: health & chi, abilities, objective tracker with distance, compass with markers, interaction
//! prompt, notifications, combo counter, boss bar, enemy health bars, lock-on reticle, villager barks,
//! tutorial hints, damage vignette, clock and an FPS readout (F3).

use super::*;
use crate::camera::{CameraRig, MainCamera};
use crate::combat::{Health, HitResult, Team};
use crate::enemy::{BossBar, Enemy};
use crate::npc::Bark;
use crate::player::{Player, PlayerCtl, PlayerStats, BLAST_COST, SPIN_COST};
use crate::quest::{InteractPrompt, Notify, NotifyKind, Quest};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};

#[derive(Component)]
pub struct HudRoot;
#[derive(Component)]
pub struct HpFill;
#[derive(Component)]
pub struct HpText;
#[derive(Component)]
pub struct ChiSeg(pub usize);
#[derive(Component)]
pub struct AbilityBox(pub usize);
#[derive(Component)]
pub struct ObjTitle;
#[derive(Component)]
pub struct ObjText;
#[derive(Component)]
pub struct CompassStrip;
#[derive(Component)]
pub struct CompassMark(pub usize);
#[derive(Component)]
pub struct PromptText;
#[derive(Component)]
pub struct NotifyStack;
#[derive(Component)]
pub struct NotifyItem {
    pub ttl: f32,
}
#[derive(Component)]
pub struct ComboText;
#[derive(Component)]
pub struct BossRoot;
#[derive(Component)]
pub struct BossFill;
#[derive(Component)]
pub struct BossName;
#[derive(Component)]
pub struct EnemyBar(pub usize);
#[derive(Component)]
pub struct EnemyBarFill(pub usize);
#[derive(Component)]
pub struct Reticle;
#[derive(Component)]
pub struct BarkBubble(pub usize);
#[derive(Component)]
pub struct HintBox;
#[derive(Component)]
pub struct Vignette;
#[derive(Component)]
pub struct ClockText;
#[derive(Component)]
pub struct FpsText;

#[derive(Resource, Default)]
pub struct HudState {
    pub damage_flash: f32,
    pub show_fps: bool,
    pub hp_shown: f32,
}

const COMPASS_W: f32 = 560.0;
const N_ENEMY_BARS: usize = 8;
const N_BARKS: usize = 4;
const N_COMPASS: usize = 16;

pub fn spawn_hud(mut commands: Commands, assets: Res<GameAssets>) {
    let a = &*assets;
    let root = commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
            HudRoot,
            GlobalZIndex(10),
            StateScoped(AppState::InGame),
        ))
        .id();
    commands.entity(root).with_children(|p| {
        // vignette
        p.spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), border: UiRect::all(Val::Px(70.0)), ..default() },
            BorderColor(Color::srgba(0.7, 0.0, 0.0, 0.0)),
            Vignette,
        ));
        // health / chi (top-left)
        p.spawn(Node { position_type: PositionType::Absolute, left: Val::Px(26.0), top: Val::Px(22.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() })
            .with_children(|c| {
                c.spawn(Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(|r| {
                    r.spawn(title_text(a, "BAO", 30.0, GOLD));
                    r.spawn((body_text(a, "100 / 100", 15.0, PAPER), HpText));
                });
                c.spawn((
                    Node { width: Val::Px(300.0), height: Val::Px(16.0), border: UiRect::all(Val::Px(2.0)), ..default() },
                    BorderColor(Color::srgba(0.1, 0.05, 0.02, 0.9)),
                    BorderRadius::all(Val::Px(8.0)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                ))
                .with_children(|b| {
                    b.spawn((Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(Color::srgb(0.85, 0.2, 0.15)), BorderRadius::all(Val::Px(6.0)), HpFill));
                });
                c.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(4.0), ..default() }).with_children(|r| {
                    for i in 0..3 {
                        r.spawn((
                            Node { width: Val::Px(96.0), height: Val::Px(10.0), border: UiRect::all(Val::Px(1.5)), ..default() },
                            BorderColor(Color::srgba(0.3, 0.8, 1.0, 0.6)),
                            BorderRadius::all(Val::Px(5.0)),
                            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                        ))
                        .with_children(|b| {
                            b.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(Color::srgb(0.35, 0.85, 1.0)), BorderRadius::all(Val::Px(4.0)), ChiSeg(i)));
                        });
                    }
                });
            });
        // abilities (bottom-right)
        p.spawn(Node { position_type: PositionType::Absolute, right: Val::Px(26.0), bottom: Val::Px(24.0), flex_direction: FlexDirection::Row, column_gap: Val::Px(10.0), ..default() })
            .with_children(|r| {
                for (i, (key, name)) in [("Q", "Whirlwind\nKick"), ("R", "Thunder\nPalm")].iter().enumerate() {
                    r.spawn((
                        Node { width: Val::Px(92.0), height: Val::Px(92.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(Val::Px(3.0)), ..default() },
                        BorderColor(GOLD),
                        BorderRadius::all(Val::Px(46.0)),
                        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.6)),
                        AbilityBox(i),
                    ))
                    .with_children(|b| {
                        b.spawn(title_text(a, key, 24.0, GOLD));
                        b.spawn((body_text(a, name, 12.0, PAPER), TextLayout::new_with_justify(JustifyText::Center)));
                    });
                }
            });
        // objective (top-right)
        p.spawn(Node {
            position_type: PositionType::Absolute,
            right: Val::Px(26.0),
            top: Val::Px(22.0),
            max_width: Val::Px(420.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|c| {
            c.spawn((title_text(a, "", 24.0, GOLD), ObjTitle));
            c.spawn((body_text(a, "", 17.0, PAPER), TextLayout::new_with_justify(JustifyText::Right), ObjText));
        });
        // compass (top-centre)
        p.spawn(Node { position_type: PositionType::Absolute, top: Val::Px(16.0), left: Val::Percent(50.0), margin: UiRect::left(Val::Px(-COMPASS_W / 2.0)), width: Val::Px(COMPASS_W), height: Val::Px(30.0), ..default() })
            .with_children(|c| {
                c.spawn((
                    Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), border: UiRect::bottom(Val::Px(2.0)), overflow: Overflow::clip(), ..default() },
                    BorderColor(Color::srgba(0.98, 0.8, 0.4, 0.6)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                    CompassStrip,
                ))
                .with_children(|s| {
                    for i in 0..N_COMPASS {
                        s.spawn((Node { position_type: PositionType::Absolute, top: Val::Px(2.0), ..default() }, body_text(a, "", 17.0, PAPER), Visibility::Hidden, CompassMark(i)));
                    }
                });
                c.spawn((Node { position_type: PositionType::Absolute, top: Val::Px(34.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() }, body_text(a, "", 14.0, PAPER), ClockText));
            });
        // prompt
        p.spawn(Node { position_type: PositionType::Absolute, bottom: Val::Percent(22.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() })
            .with_children(|c| {
                c.spawn((body_text(a, "", 22.0, PAPER), PromptText));
            });
        // notifications (left-middle)
        p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(26.0), top: Val::Percent(28.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), width: Val::Px(380.0), ..default() }, NotifyStack));
        // combo
        p.spawn(Node { position_type: PositionType::Absolute, right: Val::Px(40.0), top: Val::Percent(40.0), ..default() }).with_children(|c| {
            c.spawn((title_text(a, "", 42.0, GOLD), ComboText));
        });
        // boss bar
        p.spawn((
            Node { position_type: PositionType::Absolute, bottom: Val::Px(40.0), left: Val::Percent(20.0), width: Val::Percent(60.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(4.0), ..default() },
            Visibility::Hidden,
            BossRoot,
        ))
        .with_children(|c| {
            c.spawn((title_text(a, "", 24.0, PAPER), BossName));
            c.spawn((Node { width: Val::Percent(100.0), height: Val::Px(14.0), border: UiRect::all(Val::Px(2.0)), ..default() }, BorderColor(GOLD), BorderRadius::all(Val::Px(7.0)), BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6))))
                .with_children(|b| {
                    b.spawn((Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(CRIMSON), BorderRadius::all(Val::Px(5.0)), BossFill));
                });
        });
        // enemy bars pool
        for i in 0..N_ENEMY_BARS {
            p.spawn((
                Node { position_type: PositionType::Absolute, width: Val::Px(64.0), height: Val::Px(7.0), border: UiRect::all(Val::Px(1.0)), ..default() },
                BorderColor(Color::srgba(0.0, 0.0, 0.0, 0.8)),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                Visibility::Hidden,
                EnemyBar(i),
            ))
            .with_children(|b| {
                b.spawn((Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(Color::srgb(0.9, 0.25, 0.15)), EnemyBarFill(i)));
            });
        }
        // barks
        for i in 0..N_BARKS {
            p.spawn((
                Node { position_type: PositionType::Absolute, padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)), max_width: Val::Px(260.0), ..default() },
                BackgroundColor(Color::srgba(0.98, 0.95, 0.88, 0.9)),
                BorderRadius::all(Val::Px(10.0)),
                Visibility::Hidden,
                BarkBubble(i),
            ))
            .with_children(|b| {
                b.spawn(body_text(a, "", 15.0, INK));
            });
        }
        // reticle
        p.spawn((Node { position_type: PositionType::Absolute, ..default() }, title_text(a, "( )", 30.0, Color::srgba(1.0, 0.35, 0.25, 0.9)), Visibility::Hidden, Reticle));
        // hints
        p.spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(26.0), bottom: Val::Px(24.0), max_width: Val::Px(520.0), padding: UiRect::all(Val::Px(12.0)), ..default() },
            BackgroundColor(Color::srgba(0.05, 0.03, 0.02, 0.6)),
            BorderRadius::all(Val::Px(8.0)),
            Visibility::Hidden,
            HintBox,
        ))
        .with_children(|b| {
            b.spawn(body_text(a, "", 16.0, PAPER));
        });
        // fps
        p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(8.0), bottom: Val::Px(4.0), ..default() }, body_text(a, "", 13.0, Color::srgb(0.6, 1.0, 0.6)), FpsText));
    });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_hud(
    real: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut hud: ResMut<HudState>,
    stats: Res<PlayerStats>,
    quest: Res<Quest>,
    prompt: Res<InteractPrompt>,
    boss: Res<BossBar>,
    tod: Res<crate::sky::TimeOfDay>,
    diag: Res<DiagnosticsStore>,
    play: Res<State<PlayState>>,
    player: Query<(&Transform, &Health, &PlayerCtl), With<Player>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<HpText>>,
        Query<&mut Text, With<ObjTitle>>,
        Query<&mut Text, With<ObjText>>,
        Query<&mut Text, With<PromptText>>,
        Query<(&mut Text, &mut TextColor), With<ComboText>>,
        Query<&mut Text, With<BossName>>,
        Query<&mut Text, With<ClockText>>,
        Query<&mut Text, With<FpsText>>,
    )>,
    mut nodes: ParamSet<(
        Query<(&mut Node, &mut BackgroundColor), With<HpFill>>,
        Query<(&mut Node, &ChiSeg)>,
        Query<&mut Node, With<BossFill>>,
    )>,
    mut abil: Query<(&AbilityBox, &mut BackgroundColor, &mut BorderColor), (Without<HpFill>, Without<Vignette>)>,
    mut boss_root: Query<&mut Visibility, (With<BossRoot>, Without<CompassMark>, Without<HudRoot>)>,
    mut vignette: Query<&mut BorderColor, (With<Vignette>, Without<AbilityBox>)>,
    mut hud_root: Query<&mut Visibility, (With<HudRoot>, Without<BossRoot>, Without<CompassMark>)>,
    mut results: EventReader<HitResult>,
) {
    let dt = real.delta_secs();
    if keys.just_pressed(KeyCode::F3) {
        hud.show_fps = !hud.show_fps;
    }
    let Ok((ptf, hp, _ctl)) = player.single() else { return };
    for r in results.read() {
        if r.victim_team == Team::Player && r.damage > 0.5 {
            hud.damage_flash = 1.0;
        }
    }
    hud.damage_flash = (hud.damage_flash - dt * 1.8).max(0.0);
    if let Ok(mut v) = hud_root.single_mut() {
        *v = if matches!(play.get(), PlayState::Playing | PlayState::Paused) { Visibility::Inherited } else { Visibility::Hidden };
    }
    hud.hp_shown += (hp.hp - hud.hp_shown) * (1.0 - (-8.0 * dt).exp());
    if let Ok(mut t) = texts.p0().single_mut() {
        **t = format!("{:.0} / {:.0}", hp.hp.max(0.0), hp.max);
    }
    if let Ok((mut n, mut bg)) = nodes.p0().single_mut() {
        let f = (hud.hp_shown / hp.max).clamp(0.0, 1.0);
        n.width = Val::Percent(f * 100.0);
        bg.0 = Color::srgb(0.9 - 0.5 * f, 0.2 + 0.6 * f, 0.15 + 0.3 * f);
    }
    for (mut n, seg) in nodes.p1().iter_mut() {
        let v = ((stats.chi - seg.0 as f32 * 100.0) / 100.0).clamp(0.0, 1.0);
        n.width = Val::Percent(v * 100.0);
    }
    for (ab, mut bg, mut border) in abil.iter_mut() {
        let (unlocked, cost) = if ab.0 == 0 { (stats.spin_unlocked, SPIN_COST) } else { (stats.blast_unlocked, BLAST_COST) };
        let ready = unlocked && stats.chi >= cost;
        bg.0 = if !unlocked { Color::srgba(0.1, 0.1, 0.1, 0.5) } else if ready { Color::srgba(0.1, 0.35, 0.5, 0.8) } else { Color::srgba(0.05, 0.05, 0.08, 0.6) };
        border.0 = if !unlocked { Color::srgba(0.5, 0.5, 0.5, 0.4) } else if ready { Color::srgb(0.5, 0.95, 1.0) } else { GOLD };
    }
    // objective
    let mission_title = quest.mission_def().map(|m| m.title.to_string()).unwrap_or_else(|| "Free Roam".into());
    let markers = quest.markers();
    let pp2 = Vec2::new(ptf.translation.x, ptf.translation.z);
    let dist = markers.iter().map(|m| m.distance(pp2)).fold(f32::MAX, f32::min);
    if let Ok(mut t) = texts.p1().single_mut() {
        **t = mission_title;
    }
    if let Ok(mut t) = texts.p2().single_mut() {
        let d = if dist < f32::MAX { format!("  [{:.0} m]", dist) } else { String::new() };
        **t = format!("{}{}", quest.objective_text(), d);
    }
    if let Ok(mut t) = texts.p3().single_mut() {
        **t = prompt.0.as_ref().map(|(l, _)| format!("[E] {l}")).unwrap_or_default();
    }
    if let Ok((mut t, mut c)) = texts.p4().single_mut() {
        if stats.combo_count >= 3 {
            **t = format!("{} HITS", stats.combo_count);
            c.0 = Color::srgba(0.98, 0.8, 0.4, (stats.combo_timer / 0.5).clamp(0.0, 1.0));
        } else {
            **t = String::new();
        }
    }
    // boss
    if let Ok(mut v) = boss_root.single_mut() {
        *v = if boss.entity.is_some() { Visibility::Inherited } else { Visibility::Hidden };
    }
    if let Ok(mut t) = texts.p5().single_mut() {
        **t = format!("{}{}", boss.name, if boss.phase >= 3 { "  - ENRAGED" } else { "" });
    }
    if let Ok(mut n) = nodes.p2().single_mut() {
        n.width = Val::Percent(boss.frac * 100.0);
    }
    if let Ok(mut t) = texts.p6().single_mut() {
        **t = tod.clock();
    }
    if let Ok(mut t) = texts.p7().single_mut() {
        **t = if hud.show_fps {
            let fps = diag.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
            let ms = diag.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.smoothed()).unwrap_or(0.0);
            format!("{fps:.0} FPS  ({ms:.1} ms)")
        } else {
            String::new()
        };
    }
    if let Ok(mut b) = vignette.single_mut() {
        let low = (1.0 - hp.frac() / 0.3).clamp(0.0, 1.0) * (0.25 + 0.1 * (real.elapsed_secs() * 4.0).sin());
        b.0 = Color::srgba(0.6, 0.0, 0.0, (hud.damage_flash * 0.45).max(low));
    }
}

/// Compass marks carry their own Text; set it directly.
pub fn compass_text_fix(rig: Res<CameraRig>, quest: Res<Quest>, player: Query<&Transform, With<Player>>, mut marks: Query<(&CompassMark, &mut Node, &mut Visibility, &mut Text, &mut TextColor)>) {
    let Ok(ptf) = player.single() else { return };
    let pp2 = Vec2::new(ptf.translation.x, ptf.translation.z);
    let yaw = rig.yaw;
    let cam_heading = (-yaw.sin()).atan2(-yaw.cos());
    let mut entries: Vec<(f32, &str, Color)> = vec![
        (std::f32::consts::PI, "N", GOLD),
        (std::f32::consts::FRAC_PI_2, "E", PAPER),
        (0.0, "S", PAPER),
        (-std::f32::consts::FRAC_PI_2, "W", PAPER),
        (std::f32::consts::PI * 0.75, "NE", Color::srgba(0.96, 0.92, 0.82, 0.5)),
        (std::f32::consts::PI * 0.25, "SE", Color::srgba(0.96, 0.92, 0.82, 0.5)),
        (-std::f32::consts::PI * 0.25, "SW", Color::srgba(0.96, 0.92, 0.82, 0.5)),
        (-std::f32::consts::PI * 0.75, "NW", Color::srgba(0.96, 0.92, 0.82, 0.5)),
    ];
    for m in quest.markers() {
        let d = m - pp2;
        entries.push((d.x.atan2(d.y), "V", Color::srgb(1.0, 0.35, 0.25)));
    }
    for (i, (s, _)) in crate::layout::SHRINES.iter().enumerate() {
        if s.distance(pp2) < 180.0 {
            let d = *s - pp2;
            entries.push((d.x.atan2(d.y), if quest.shrines.contains(&(i as u32)) { "+" } else { "o" }, JADE));
        }
    }
    for (cm, mut n, mut v, mut t, mut c) in marks.iter_mut() {
        let Some((ang, label, col)) = entries.get(cm.0) else {
            *v = Visibility::Hidden;
            continue;
        };
        let mut rel = ang - cam_heading;
        while rel > std::f32::consts::PI {
            rel -= std::f32::consts::TAU;
        }
        while rel < -std::f32::consts::PI {
            rel += std::f32::consts::TAU;
        }
        let x = rel / (std::f32::consts::PI * 0.5) * (COMPASS_W * 0.5);
        if x.abs() < COMPASS_W * 0.5 - 12.0 {
            n.left = Val::Px(COMPASS_W * 0.5 + x - 6.0 * label.len() as f32);
            *v = Visibility::Inherited;
            **t = label.to_string();
            c.0 = *col;
        } else {
            *v = Visibility::Hidden;
        }
    }
}

pub fn notifications(
    mut commands: Commands,
    real: Res<Time<Real>>,
    assets: Res<GameAssets>,
    mut events: EventReader<Notify>,
    stack: Query<Entity, With<NotifyStack>>,
    mut items: Query<(Entity, &mut NotifyItem, &mut BackgroundColor)>,
) {
    let Ok(stack) = stack.single() else { return };
    for n in events.read() {
        let (accent, ttl) = match n.kind {
            NotifyKind::Mission => (GOLD, 6.0),
            NotifyKind::Objective => (PAPER, 4.5),
            NotifyKind::Item => (JADE, 5.0),
            NotifyKind::Discovery => (Color::srgb(0.6, 0.8, 1.0), 4.5),
            NotifyKind::Info => (PAPER, 3.5),
        };
        let e = commands
            .spawn((
                Node { flex_direction: FlexDirection::Column, padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)), border: UiRect::left(Val::Px(4.0)), ..default() },
                BorderColor(accent),
                BackgroundColor(Color::srgba(0.05, 0.03, 0.02, 0.72)),
                NotifyItem { ttl },
            ))
            .with_children(|c| {
                c.spawn(title_text(&assets, &n.title, 20.0, accent));
                if !n.body.is_empty() {
                    c.spawn(body_text(&assets, &n.body, 15.0, PAPER));
                }
            })
            .id();
        commands.entity(stack).add_child(e);
    }
    let dt = real.delta_secs();
    for (e, mut it, mut bg) in items.iter_mut() {
        it.ttl -= dt;
        bg.0 = Color::srgba(0.05, 0.03, 0.02, 0.72 * it.ttl.clamp(0.0, 1.0));
        if it.ttl <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

#[allow(clippy::type_complexity)]
pub fn world_space_ui(
    cam: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    player: Query<(&Transform, &PlayerCtl), With<Player>>,
    enemies: Query<(Entity, &GlobalTransform, &Health, &Enemy)>,
    barks: Query<(&GlobalTransform, &Bark)>,
    quest: Res<Quest>,
    play: Res<State<PlayState>>,
    mut bars: Query<(&EnemyBar, &mut Node, &mut Visibility), (Without<BarkBubble>, Without<Reticle>, Without<HintBox>)>,
    mut fills: Query<(&EnemyBarFill, &mut Node), (Without<EnemyBar>, Without<BarkBubble>, Without<Reticle>, Without<HintBox>)>,
    mut bubbles: Query<(&BarkBubble, &mut Node, &mut Visibility, &Children), (Without<EnemyBar>, Without<Reticle>, Without<HintBox>)>,
    mut reticle: Query<(&mut Node, &mut Visibility), (With<Reticle>, Without<EnemyBar>, Without<BarkBubble>, Without<HintBox>)>,
    mut hint: Query<(&mut Visibility, &Children), (With<HintBox>, Without<EnemyBar>, Without<BarkBubble>, Without<Reticle>)>,
    mut texts: Query<&mut Text>,
    time: Res<Time>,
) {
    let Ok((camera, ctf)) = cam.single() else { return };
    let Ok((ptf, ctl)) = player.single() else { return };
    let playing = *play.get() == PlayState::Playing;
    let now = time.elapsed_secs();
    // enemy bars
    let mut list: Vec<(Entity, Vec3, f32, f32)> = enemies
        .iter()
        .filter(|(_, g, h, en)| !h.dead && en.kind != crate::layout::EnemyKind::IronTusk && (h.hp < h.max || en.aggro) && g.translation().distance(ptf.translation) < 28.0)
        .map(|(e, g, h, en)| (e, g.translation() + Vec3::Y * if en.kind == crate::layout::EnemyKind::Boar { 2.6 } else { 2.25 }, h.frac(), now - h.last_hit))
        .collect();
    list.sort_by(|a, b| a.1.distance(ptf.translation).partial_cmp(&b.1.distance(ptf.translation)).unwrap());
    for (bar, mut n, mut v) in bars.iter_mut() {
        if let (true, Some((_, p, frac, _))) = (playing, list.get(bar.0)) {
            if let Ok(sp) = camera.world_to_viewport(ctf, *p) {
                n.left = Val::Px(sp.x - 32.0);
                n.top = Val::Px(sp.y);
                *v = Visibility::Inherited;
                for (f, mut fnode) in fills.iter_mut() {
                    if f.0 == bar.0 {
                        fnode.width = Val::Percent(frac * 100.0);
                    }
                }
                continue;
            }
        }
        *v = Visibility::Hidden;
    }
    // lock-on reticle
    if let Ok((mut n, mut v)) = reticle.single_mut() {
        let target = ctl.lock_target.and_then(|e| enemies.get(e).ok()).filter(|(_, _, h, _)| !h.dead);
        if let (true, Some((_, g, _, en))) = (playing, target) {
            let h = if en.kind == crate::layout::EnemyKind::IronTusk { 1.7 } else { 1.1 };
            if let Ok(sp) = camera.world_to_viewport(ctf, g.translation() + Vec3::Y * h) {
                n.left = Val::Px(sp.x - 18.0);
                n.top = Val::Px(sp.y - 18.0);
                *v = Visibility::Inherited;
            } else {
                *v = Visibility::Hidden;
            }
        } else {
            *v = Visibility::Hidden;
        }
    }
    // barks
    let mut bl: Vec<(Vec3, String)> = barks.iter().filter(|(g, _)| g.translation().distance(ptf.translation) < 14.0).map(|(g, b)| (g.translation() + Vec3::Y * 2.1, b.text.clone())).collect();
    bl.truncate(N_BARKS);
    for (bb, mut n, mut v, children) in bubbles.iter_mut() {
        if let (true, Some((p, text))) = (playing, bl.get(bb.0)) {
            if let Ok(sp) = camera.world_to_viewport(ctf, *p) {
                n.left = Val::Px(sp.x - 60.0);
                n.top = Val::Px(sp.y - 30.0);
                *v = Visibility::Inherited;
                for c in children.iter() {
                    if let Ok(mut t) = texts.get_mut(c) {
                        **t = text.clone();
                    }
                }
                continue;
            }
        }
        *v = Visibility::Hidden;
    }
    // tutorial hint
    if let Ok((mut v, children)) = hint.single_mut() {
        if let (true, Some((h, _))) = (playing, quest.hint.as_ref()) {
            *v = Visibility::Inherited;
            for c in children.iter() {
                if let Ok(mut t) = texts.get_mut(c) {
                    **t = h.clone();
                }
            }
        } else {
            *v = Visibility::Hidden;
        }
    }
}
