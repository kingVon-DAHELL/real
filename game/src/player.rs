//! Bao, the playable hero: input mapping (keyboard/mouse/gamepad), third-person locomotion, combo/heavy/air
//! attacks, block & parry, dodge roll with i-frames, chi specials, interaction.

use crate::anim::{Animator, FootIk, LookAt, Rig};
use crate::assets::Libraries;
use crate::audio::{Sfx, SfxEvent};
use crate::camera::CameraRig;
use crate::combat::*;
use crate::config::Settings;
use crate::physics::Body;
use crate::vfx::{VfxEvent, VfxKind};
use crate::{GameSet, PlayState};
use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

#[derive(Component)]
pub struct Player;

#[derive(Resource, Debug, Clone)]
pub struct PlayerStats {
    pub chi: f32,
    pub chi_max: f32,
    pub spin_unlocked: bool,
    pub blast_unlocked: bool,
    pub combo_count: u32,
    pub combo_timer: f32,
    pub best_combo: u32,
    pub checkpoint: Vec3,
    pub checkpoint_yaw: f32,
}

impl Default for PlayerStats {
    fn default() -> Self {
        Self {
            chi: 50.0,
            chi_max: 300.0,
            spin_unlocked: false,
            blast_unlocked: false,
            combo_count: 0,
            combo_timer: 0.0,
            best_combo: 0,
            checkpoint: Vec3::ZERO,
            checkpoint_yaw: 0.0,
        }
    }
}

pub const SPIN_COST: f32 = 100.0;
pub const BLAST_COST: f32 = 200.0;

/// Unified per-frame input state.
#[derive(Resource, Default, Debug, Clone)]
pub struct PlayerInput {
    pub mv: Vec2,
    pub look: Vec2,
    pub zoom: f32,
    pub jump: bool,
    pub light: bool,
    pub heavy: bool,
    pub dodge: bool,
    pub block: bool,
    pub block_pressed: bool,
    pub special1: bool,
    pub special2: bool,
    pub interact: bool,
    pub lock: bool,
    pub sprint: bool,
    pub walk: bool,
    pub taunt: bool,
    pub map: bool,
    pub pause: bool,
    pub confirm: bool,
    pub back: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub skip_held: bool,
    pub any_gamepad: bool,
    /// Scripted input (autotest) overrides everything when set.
    pub scripted: Option<Box<PlayerInput>>,
}

pub fn gather_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    pads: Query<&Gamepad>,
    settings: Res<Settings>,
    windows: Query<&Window>,
    mut input: ResMut<PlayerInput>,
) {
    if let Some(s) = input.scripted.clone() {
        let mut s = *s;
        s.scripted = input.scripted.take();
        *input = s;
        return;
    }
    let focused = windows.iter().any(|w| w.focused);
    let mut i = PlayerInput::default();
    let k = |c: KeyCode| keys.pressed(c);
    let jp = |c: KeyCode| keys.just_pressed(c);
    let mut mv = Vec2::ZERO;
    if k(KeyCode::KeyW) || k(KeyCode::ArrowUp) {
        mv.y += 1.0;
    }
    if k(KeyCode::KeyS) || k(KeyCode::ArrowDown) {
        mv.y -= 1.0;
    }
    if k(KeyCode::KeyA) || k(KeyCode::ArrowLeft) {
        mv.x -= 1.0;
    }
    if k(KeyCode::KeyD) || k(KeyCode::ArrowRight) {
        mv.x += 1.0;
    }
    let sens = settings.mouse_sensitivity * 0.0022;
    let mut look = if focused { motion.delta * sens } else { Vec2::ZERO };
    i.zoom = -scroll.delta.y;
    i.jump = jp(KeyCode::Space);
    i.light = mouse.just_pressed(MouseButton::Left) || jp(KeyCode::KeyJ);
    i.heavy = mouse.just_pressed(MouseButton::Right) || jp(KeyCode::KeyK);
    i.dodge = jp(KeyCode::ControlLeft) || jp(KeyCode::KeyC) || jp(KeyCode::AltLeft);
    i.block = k(KeyCode::KeyF) || mouse.pressed(MouseButton::Middle) || k(KeyCode::KeyL);
    i.block_pressed = jp(KeyCode::KeyF) || mouse.just_pressed(MouseButton::Middle) || jp(KeyCode::KeyL);
    i.special1 = jp(KeyCode::KeyQ);
    i.special2 = jp(KeyCode::KeyR);
    i.interact = jp(KeyCode::KeyE);
    i.lock = jp(KeyCode::Tab) || mouse.just_pressed(MouseButton::Back);
    i.sprint = k(KeyCode::ShiftLeft) || k(KeyCode::ShiftRight);
    i.walk = k(KeyCode::KeyX);
    i.taunt = jp(KeyCode::KeyT);
    i.map = jp(KeyCode::KeyM);
    i.pause = jp(KeyCode::Escape) || jp(KeyCode::KeyP);
    i.confirm = jp(KeyCode::Enter) || jp(KeyCode::NumpadEnter) || jp(KeyCode::Space);
    i.back = jp(KeyCode::Escape) || jp(KeyCode::Backspace);
    i.up = jp(KeyCode::ArrowUp) || jp(KeyCode::KeyW);
    i.down = jp(KeyCode::ArrowDown) || jp(KeyCode::KeyS);
    i.left = jp(KeyCode::ArrowLeft) || jp(KeyCode::KeyA);
    i.right = jp(KeyCode::ArrowRight) || jp(KeyCode::KeyD);
    i.skip_held = k(KeyCode::Space) || k(KeyCode::Enter) || k(KeyCode::Escape);

    for pad in pads.iter() {
        i.any_gamepad = true;
        let ls = pad.left_stick();
        if ls.length() > 0.18 {
            mv += ls;
        }
        let rx = pad.get(GamepadAxis::RightStickX).unwrap_or(0.0);
        let ry = pad.get(GamepadAxis::RightStickY).unwrap_or(0.0);
        let rs = Vec2::new(rx, -ry);
        if rs.length() > 0.15 {
            look += rs * 0.045 * settings.mouse_sensitivity;
        }
        let jpb = |b: GamepadButton| pad.just_pressed(b);
        let pb = |b: GamepadButton| pad.pressed(b);
        i.jump |= jpb(GamepadButton::South);
        i.dodge |= jpb(GamepadButton::East);
        i.light |= jpb(GamepadButton::West);
        i.heavy |= jpb(GamepadButton::North);
        i.block |= pb(GamepadButton::RightTrigger);
        i.block_pressed |= jpb(GamepadButton::RightTrigger);
        i.lock |= jpb(GamepadButton::LeftTrigger) || jpb(GamepadButton::RightThumb);
        i.special1 |= jpb(GamepadButton::RightTrigger2);
        i.special2 |= jpb(GamepadButton::LeftTrigger2);
        i.interact |= jpb(GamepadButton::DPadUp);
        i.taunt |= jpb(GamepadButton::DPadDown);
        i.sprint |= pb(GamepadButton::LeftThumb);
        i.map |= jpb(GamepadButton::Select);
        i.pause |= jpb(GamepadButton::Start);
        i.confirm |= jpb(GamepadButton::South);
        i.back |= jpb(GamepadButton::East);
        i.up |= jpb(GamepadButton::DPadUp);
        i.down |= jpb(GamepadButton::DPadDown);
        i.left |= jpb(GamepadButton::DPadLeft);
        i.right |= jpb(GamepadButton::DPadRight);
        i.skip_held |= pb(GamepadButton::South) || pb(GamepadButton::Start);
        if pb(GamepadButton::LeftTrigger2) && pb(GamepadButton::RightTrigger2) {
            i.special2 = false;
        }
    }
    if mv.length() > 1.0 {
        mv = mv.normalize();
    }
    i.mv = mv;
    if settings.invert_y {
        look.y = -look.y;
    }
    i.look = look;
    *input = i;
}

#[derive(Component, Default)]
pub struct PlayerCtl {
    pub yaw: f32,
    pub buffer: Option<(Queued, f32)>,
    pub jump_buffer: f32,
    pub coyote: f32,
    pub air_attack: bool,
    pub last_ground_y: f32,
    pub lock_target: Option<Entity>,
    pub step_timer: f32,
    pub in_combat: f32,
    pub taunt_ok: bool,
    pub was_grounded: bool,
}

pub fn spawn_player(commands: &mut Commands, libs: &Libraries, pos: Vec3, yaw: f32, hp_max: f32) -> Entity {
    let e = commands
        .spawn((
            Name::new("Bao"),
            Player,
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            Body::new(0.42, 1.6, 2.0),
            Health::new(hp_max),
            Fighter::new(40.0),
            Team::Player,
            Animator::new("bao"),
            PlayerCtl { yaw, ..default() },
            LookAt::default(),
            FootIk { pelvis_offset: 0.0 },
            StateScoped(crate::AppState::InGame),
        ))
        .id();
    crate::anim::spawn_model(commands, libs, e, "bao", 1.0);
    e
}

fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn player_control(
    time: Res<Time>,
    input: Res<PlayerInput>,
    cam: Res<CameraRig>,
    mut stats: ResMut<PlayerStats>,
    mut q: Query<(Entity, &mut Transform, &mut Body, &mut Fighter, &mut Animator, &mut PlayerCtl, &Health, Option<&Rig>, &mut LookAt), With<Player>>,
    enemies: Query<(Entity, &Transform, &Health, &crate::enemy::Enemy), Without<Player>>,
    globals: Query<&GlobalTransform>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<VfxEvent>,
    mut hits: EventWriter<HitEvent>,
    targets_q: Query<(Entity, &Transform, &Body, &Team, &Health), Without<Player>>,
    state: Res<State<PlayState>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let Ok((me, mut tf, mut body, mut f, mut an, mut ctl, hp, rig, mut look)) = q.single_mut() else { return };
    let playing = *state.get() == PlayState::Playing;
    let inp = if playing { input.clone() } else { PlayerInput::default() };

    // ---- timers
    f.t += dt;
    f.invuln = (f.invuln - dt).max(0.0);
    ctl.jump_buffer = (ctl.jump_buffer - dt).max(0.0);
    ctl.coyote = if body.grounded { 0.12 } else { (ctl.coyote - dt).max(0.0) };
    ctl.in_combat = (ctl.in_combat - dt).max(0.0);
    stats.combo_timer -= dt;
    if stats.combo_timer <= 0.0 {
        stats.combo_count = 0;
    }
    if let Some((_, t)) = &mut ctl.buffer {
        *t -= dt;
        if *t <= 0.0 {
            ctl.buffer = None;
        }
    }
    if hp.dead {
        body.vel.x = 0.0;
        body.vel.z = 0.0;
        return;
    }

    // ---- nearby enemies (lock-on, soft targeting, combat stance)
    let my_pos = tf.translation;
    let mut nearest: Option<(Entity, Vec3, f32)> = None;
    for (e, etf, eh, _) in enemies.iter() {
        if eh.dead {
            continue;
        }
        let d = etf.translation.distance(my_pos);
        if d < 14.0 {
            ctl.in_combat = ctl.in_combat.max(2.0);
        }
        if d < 22.0 && nearest.map_or(true, |n| d < n.2) {
            nearest = Some((e, etf.translation, d));
        }
    }
    if inp.lock {
        if ctl.lock_target.is_some() {
            ctl.lock_target = None;
        } else if let Some((e, _, _)) = nearest {
            ctl.lock_target = Some(e);
        }
    }
    let lock_pos = ctl.lock_target.and_then(|e| enemies.get(e).ok()).filter(|(_, t, h, _)| !h.dead && t.translation.distance(my_pos) < 30.0).map(|(_, t, _, _)| t.translation);
    if ctl.lock_target.is_some() && lock_pos.is_none() {
        // auto-switch to next target when the locked enemy dies
        ctl.lock_target = nearest.map(|n| n.0);
    }
    look.target = lock_pos.or(nearest.filter(|n| n.2 < 8.0).map(|n| n.1)).map(|p| p + Vec3::Y * 1.3);

    // ---- camera-relative move direction
    let cam_fwd = Vec3::new(-cam.yaw.sin(), 0.0, -cam.yaw.cos());
    let cam_right = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin());
    let wish = cam_right * inp.mv.x + cam_fwd * inp.mv.y;
    let wish_len = wish.length().min(1.0);
    let wish_dir = wish.normalize_or_zero();

    // ---- buffered inputs
    if inp.light {
        ctl.buffer = Some((Queued::Light, 0.35));
    }
    if inp.heavy {
        ctl.buffer = Some((Queued::Heavy, 0.35));
    }
    if inp.dodge {
        ctl.buffer = Some((Queued::Dodge, 0.25));
    }
    if inp.jump {
        ctl.jump_buffer = 0.15;
    }
    if inp.block_pressed {
        f.block_time = time.elapsed_secs();
    }

    // Helper: face toward a soft target in the input direction (or lock target).
    let face_target = |ctl: &PlayerCtl| -> Option<f32> {
        if let Some(p) = lock_pos {
            let d = p - my_pos;
            return Some(d.x.atan2(d.z));
        }
        let mut best: Option<(f32, f32)> = None;
        for (_, etf, eh, _) in enemies.iter() {
            if eh.dead {
                continue;
            }
            let d = etf.translation - my_pos;
            let dist = d.length();
            if dist > 4.5 {
                continue;
            }
            let dir = Vec3::new(d.x, 0.0, d.z).normalize_or_zero();
            let pref = if wish_dir != Vec3::ZERO { wish_dir } else { Vec3::new(ctl.yaw.sin(), 0.0, ctl.yaw.cos()) };
            let score = dist - dir.dot(pref) * 3.0;
            if best.map_or(true, |b| score < b.0) {
                best = Some((score, dir.x.atan2(dir.z)));
            }
        }
        best.map(|b| b.1).or(if wish_dir != Vec3::ZERO { Some(wish_dir.x.atan2(wish_dir.z)) } else { None })
    };

    // ---- action state machine
    let fwd = Vec3::new(ctl.yaw.sin(), 0.0, ctl.yaw.cos());
    let mut move_speed_mult = 1.0;
    let mut can_turn = true;
    let mut allow_move = true;

    // start a new attack helper
    let mut start_attack = |f: &mut Fighter, an: &mut Animator, ctl: &mut PlayerCtl, a: AttackDef, sfx: &mut EventWriter<SfxEvent>| {
        if let Some(y) = face_target(ctl) {
            ctl.yaw = y;
        }
        f.set(Action::Attack(a));
        an.restart(a.clip, 0.08);
        let _ = sfx;
    };

    match f.action {
        Action::None => {
            f.blocking = inp.block && body.grounded;
            // specials
            if inp.special1 && body.grounded {
                if stats.spin_unlocked && stats.chi >= SPIN_COST {
                    stats.chi -= SPIN_COST;
                    start_attack(&mut f, &mut an, &mut ctl, PLAYER_SPIN, &mut sfx);
                    sfx.write(SfxEvent::at(Sfx::ChiCharge, my_pos));
                    vfx.write(VfxEvent { kind: VfxKind::ChiBurst, pos: my_pos + Vec3::Y, dir: fwd, scale: 1.0 });
                } else {
                    sfx.write(SfxEvent::ui(Sfx::UiBack));
                }
            } else if inp.special2 && body.grounded {
                if stats.blast_unlocked && stats.chi >= BLAST_COST {
                    stats.chi -= BLAST_COST;
                    start_attack(&mut f, &mut an, &mut ctl, PLAYER_BLAST, &mut sfx);
                    sfx.write(SfxEvent::at(Sfx::ChiCharge, my_pos));
                    vfx.write(VfxEvent { kind: VfxKind::ChiCharge, pos: my_pos + Vec3::Y, dir: fwd, scale: 1.0 });
                } else {
                    sfx.write(SfxEvent::ui(Sfx::UiBack));
                }
            } else if let Some((q, _)) = ctl.buffer {
                match q {
                    Queued::Light if !body.grounded && !ctl.air_attack && body.vel.y < 4.0 => {
                        ctl.buffer = None;
                        ctl.air_attack = true;
                        f.set(Action::Attack(PLAYER_SLAM));
                        an.restart("air_slam", 0.06);
                        body.vel.y = 3.5;
                        sfx.write(SfxEvent::at(Sfx::WhooshHeavy, my_pos));
                    }
                    Queued::Light if body.grounded => {
                        ctl.buffer = None;
                        f.combo = 0;
                        start_attack(&mut f, &mut an, &mut ctl, PLAYER_COMBO[0], &mut sfx);
                    }
                    Queued::Heavy if body.grounded => {
                        ctl.buffer = None;
                        start_attack(&mut f, &mut an, &mut ctl, PLAYER_HEAVY, &mut sfx);
                    }
                    Queued::Dodge if body.grounded => {
                        ctl.buffer = None;
                        if wish_dir != Vec3::ZERO {
                            ctl.yaw = wish_dir.x.atan2(wish_dir.z);
                        }
                        f.set(Action::Dodge);
                        f.invuln = 0.38;
                        f.blocking = false;
                        an.restart("dodge", 0.05);
                        sfx.write(SfxEvent::at(Sfx::Dodge, my_pos));
                        vfx.write(VfxEvent { kind: VfxKind::Dust, pos: my_pos, dir: fwd, scale: 0.8 });
                    }
                    _ => {}
                }
            }
            if matches!(f.action, Action::None) {
                if ctl.jump_buffer > 0.0 && ctl.coyote > 0.0 && !f.blocking {
                    ctl.jump_buffer = 0.0;
                    ctl.coyote = 0.0;
                    body.vel.y = 9.6;
                    body.grounded = false;
                    body.fall_start = my_pos.y;
                    an.restart("jump_start", 0.05);
                    sfx.write(SfxEvent::at(Sfx::Jump, my_pos));
                    vfx.write(VfxEvent { kind: VfxKind::Dust, pos: my_pos, dir: fwd, scale: 0.6 });
                } else if inp.taunt && body.grounded {
                    f.set(Action::Taunt);
                    ctl.taunt_ok = true;
                    an.restart("taunt", 0.1);
                } else if inp.interact {
                    // handled by the interaction system (it checks PlayerInput.interact); play the clip there
                }
            }
            if f.blocking {
                move_speed_mult = 0.35;
            }
        }
        Action::Attack(a) => {
            allow_move = false;
            can_turn = false;
            f.blocking = false;
            // lunge (root-motion style forward drive)
            let (t0, t1, sp) = a.lunge;
            if f.t >= t0 && f.t <= t1 && sp > 0.0 {
                let mut speed = sp;
                if let Some(p) = lock_pos.or(nearest.map(|n| n.1)) {
                    let d = (p - my_pos).length();
                    if d < 1.3 {
                        speed = 0.0; // don't push through the target
                    }
                }
                body.vel.x = fwd.x * speed;
                body.vel.z = fwd.z * speed;
            } else {
                body.vel.x *= 0.7;
                body.vel.z *= 0.7;
            }
            // air slam: dive until landing
            if a.id == "air_slam" {
                if an.current == "air_slam" {
                    if f.t > 0.12 {
                        body.vel.y = -24.0;
                    }
                    if body.grounded {
                        an.restart("slam_land", 0.02);
                        f.t = 0.0;
                        f.hit_list.clear();
                    }
                } else if an.finished || f.t > 0.75 {
                    f.set(Action::None);
                }
            }
            // hit events from the animation
            for ev in an.fired.clone() {
                match ev.kind.as_str() {
                    "hit" | "blast" => {
                        let bone_pos = bone_world(rig, &ev.bone, &globals);
                        let targets: Vec<(Entity, Vec3, f32, Team, bool)> =
                            targets_q.iter().map(|(e, t, b, team, h)| (e, t.translation, b.radius, *team, h.dead)).collect();
                        let hs = sweep_attack(me, my_pos, fwd, bone_pos, &a, Team::Player, &targets, &f.hit_list);
                        for h in hs {
                            f.hit_list.push(h.victim);
                            f.hits_in_swing += 1;
                            stats.combo_count += 1;
                            stats.combo_timer = 2.2;
                            stats.best_combo = stats.best_combo.max(stats.combo_count);
                            hits.write(h);
                        }
                        if a.id == "whirlwind" {
                            f.hit_list.clear(); // each spin rotation can hit again
                        }
                        if ev.kind == "blast" {
                            vfx.write(VfxEvent { kind: VfxKind::Blast, pos: my_pos + fwd * 1.5 + Vec3::Y, dir: fwd, scale: 1.0 });
                            sfx.write(SfxEvent::at(Sfx::Blast, my_pos));
                        } else if a.shape == Shape::Around {
                            vfx.write(VfxEvent { kind: VfxKind::Shockwave, pos: my_pos + Vec3::Y * 0.1, dir: fwd, scale: a.radius / 3.0 });
                            if a.id != "whirlwind" {
                                sfx.write(SfxEvent::at(Sfx::Slam, my_pos));
                            }
                        }
                    }
                    "whoosh" => {
                        sfx.write(SfxEvent::at(if a.kind == HitKind::Light { Sfx::WhooshLight } else { Sfx::WhooshHeavy }, my_pos));
                        if a.id == "whirlwind" {
                            sfx.write(SfxEvent::at(Sfx::Spin, my_pos));
                        }
                        if let Some(b) = bone_world(rig, &Some(if a.clip == "attack1" { "hand.L".into() } else { "hand.R".into() }), &globals) {
                            vfx.write(VfxEvent { kind: VfxKind::Trail, pos: b, dir: fwd, scale: 1.0 });
                        }
                    }
                    _ => {}
                }
            }
            if a.id != "air_slam" {
                let prog = an.progress();
                let combo_idx = PLAYER_COMBO.iter().position(|c| c.id == a.id);
                // combo chaining
                if prog >= a.cancel && an.is(a.clip) {
                    if let Some((q, _)) = ctl.buffer {
                        match q {
                            Queued::Light => {
                                if let Some(ci) = combo_idx {
                                    if ci + 1 < PLAYER_COMBO.len() {
                                        ctl.buffer = None;
                                        f.combo = ci + 1;
                                        start_attack(&mut f, &mut an, &mut ctl, PLAYER_COMBO[ci + 1], &mut sfx);
                                    }
                                } else if a.id == "mountain_palm" {
                                    ctl.buffer = None;
                                    start_attack(&mut f, &mut an, &mut ctl, PLAYER_COMBO[0], &mut sfx);
                                }
                            }
                            Queued::Heavy => {
                                if combo_idx.is_some() {
                                    ctl.buffer = None;
                                    start_attack(&mut f, &mut an, &mut ctl, PLAYER_HEAVY, &mut sfx);
                                }
                            }
                            Queued::Dodge => {
                                ctl.buffer = None;
                                if wish_dir != Vec3::ZERO {
                                    ctl.yaw = wish_dir.x.atan2(wish_dir.z);
                                }
                                f.set(Action::Dodge);
                                f.invuln = 0.38;
                                an.restart("dodge", 0.05);
                                sfx.write(SfxEvent::at(Sfx::Dodge, my_pos));
                            }
                        }
                    }
                }
                if matches!(f.action, Action::Attack(b) if b.id == a.id) && (an.finished || (prog > 0.92 && an.is(a.clip))) {
                    f.set(Action::None);
                }
                // allow movement to cancel the recovery
                if matches!(f.action, Action::Attack(b) if b.id == a.id) && prog > a.cancel + 0.18 && wish_len > 0.3 {
                    f.set(Action::None);
                }
            }
        }
        Action::Dodge => {
            allow_move = false;
            can_turn = false;
            f.blocking = false;
            let speed = if f.t < 0.36 { 9.5 } else { 9.5 * (1.0 - (f.t - 0.36) / 0.3).max(0.0) };
            body.vel.x = fwd.x * speed;
            body.vel.z = fwd.z * speed;
            if f.t > 0.55 || an.finished {
                f.set(Action::None);
            }
        }
        Action::Hurt => {
            allow_move = false;
            can_turn = false;
            body.vel.x *= 0.8;
            body.vel.z *= 0.8;
            if f.t > 0.42 {
                f.set(Action::None);
            }
        }
        Action::Knockdown => {
            allow_move = false;
            can_turn = false;
            body.vel.x *= 0.85;
            body.vel.z *= 0.85;
            if f.t < 1.4 {
                f.invuln = f.invuln.max(0.1);
            }
            if an.finished || f.t > 2.0 {
                f.set(Action::None);
                f.invuln = 0.6;
            }
        }
        Action::Taunt => {
            allow_move = false;
            body.vel.x = 0.0;
            body.vel.z = 0.0;
            for ev in an.fired.clone() {
                if ev.kind == "drum" {
                    sfx.write(SfxEvent::at(Sfx::Drum, my_pos));
                    stats.chi = (stats.chi + 4.0).min(stats.chi_max);
                }
            }
            if wish_len > 0.3 || ctl.buffer.is_some() {
                f.set(Action::None);
            } else if an.finished {
                if ctl.taunt_ok {
                    stats.chi = (stats.chi + 10.0).min(stats.chi_max);
                }
                f.set(Action::None);
            }
        }
        Action::Interact => {
            allow_move = false;
            body.vel.x = 0.0;
            body.vel.z = 0.0;
            if an.finished || f.t > 0.9 {
                f.set(Action::None);
            }
        }
        Action::Land => {
            move_speed_mult = 0.4;
            if f.t > 0.18 || wish_len > 0.5 && f.t > 0.08 {
                f.set(Action::None);
            }
        }
        Action::Dead | Action::Charge => {
            allow_move = false;
        }
    }

    // ---- locomotion
    let in_water = body.water_depth > 0.4;
    if allow_move {
        let mut speed = if inp.walk {
            2.0
        } else if inp.sprint && !f.blocking {
            8.2
        } else {
            5.6
        };
        speed *= move_speed_mult * if in_water { 0.55 } else { 1.0 };
        let target = wish_dir * wish_len * speed;
        let accel = if body.grounded { 14.0 } else { 4.0 };
        let k = 1.0 - (-accel * dt).exp();
        body.vel.x += (target.x - body.vel.x) * k;
        body.vel.z += (target.z - body.vel.z) * k;
        if can_turn && wish_len > 0.1 {
            let desired = if f.blocking && lock_pos.is_some() {
                let d = lock_pos.unwrap() - my_pos;
                d.x.atan2(d.z)
            } else {
                wish_dir.x.atan2(wish_dir.z)
            };
            let diff = wrap(desired - ctl.yaw);
            let rate = if body.grounded { 14.0 } else { 6.0 };
            ctl.yaw = wrap(ctl.yaw + diff * (1.0 - (-rate * dt).exp()));
        } else if can_turn && f.blocking {
            if let Some(p) = lock_pos {
                let d = p - my_pos;
                let diff = wrap(d.x.atan2(d.z) - ctl.yaw);
                ctl.yaw = wrap(ctl.yaw + diff * (1.0 - (-10.0 * dt).exp()));
            }
        }
    }
    tf.rotation = Quat::from_rotation_y(ctl.yaw);

    // ---- landing
    if body.grounded && !ctl.was_grounded {
        let fall = body.fall_start - my_pos.y;
        ctl.air_attack = false;
        if matches!(f.action, Action::None) && fall > 2.2 {
            f.set(Action::Land);
            an.restart("land", 0.05);
            sfx.write(SfxEvent::at(Sfx::Land, my_pos));
            vfx.write(VfxEvent { kind: VfxKind::Dust, pos: my_pos, dir: fwd, scale: 1.0 });
        } else if fall > 0.5 {
            sfx.write(SfxEvent::at(Sfx::Land, my_pos).vol(0.5));
        }
        if in_water {
            sfx.write(SfxEvent::at(Sfx::Splash, my_pos));
            vfx.write(VfxEvent { kind: VfxKind::Splash, pos: my_pos, dir: fwd, scale: 1.0 });
        }
    }
    ctl.was_grounded = body.grounded;

    // ---- locomotion animation
    let hspeed = Vec2::new(body.vel.x, body.vel.z).length();
    if matches!(f.action, Action::None) {
        if !body.grounded {
            if body.vel.y > 1.0 {
                if !an.is("jump_start") || an.finished {
                    an.play("jump_air", 0.15);
                }
            } else {
                an.play("fall", 0.25);
            }
            an.speed = 1.0;
        } else if f.blocking {
            an.play("block", 0.1);
            an.speed = 1.0;
        } else if hspeed < 0.35 {
            an.play(if ctl.in_combat > 0.0 { "guard" } else { "idle" }, 0.25);
            an.speed = 1.0;
        } else if hspeed < 3.2 {
            an.play("walk", 0.2);
            an.speed = (hspeed / 2.0).clamp(0.6, 1.6);
        } else {
            an.play("run", 0.18);
            an.speed = (hspeed / 5.6).clamp(0.75, 1.5);
        }
    } else if matches!(f.action, Action::Land) {
        an.speed = 1.0;
    } else {
        an.speed = 1.0;
    }

    // ---- footsteps & water
    for ev in an.fired.clone() {
        if ev.kind == "step" && body.grounded {
            let s = if in_water {
                Sfx::Splash
            } else if body.on_structure || crate::terrain::stair_param(Vec2::new(my_pos.x, my_pos.z)).2 < 3.5 {
                Sfx::StepStone
            } else {
                Sfx::StepDirt
            };
            sfx.write(SfxEvent::at(s, my_pos).vol(if an.current == "run" { 0.55 } else { 0.35 }));
            if an.current == "run" && !in_water {
                vfx.write(VfxEvent { kind: VfxKind::Footstep, pos: my_pos, dir: fwd, scale: 0.5 });
            }
        }
        if ev.kind == "land" && an.current == "dodge" {
            vfx.write(VfxEvent { kind: VfxKind::Dust, pos: my_pos, dir: fwd, scale: 0.6 });
        }
    }

    // gentle chi regen out of combat
    if ctl.in_combat <= 0.0 && stats.chi < 50.0 {
        stats.chi = (stats.chi + 4.0 * dt).min(50.0);
    }
}

pub struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerInput>()
            .init_resource::<PlayerStats>()
            .add_systems(PreUpdate, gather_input.after(bevy::input::InputSystem))
            .add_systems(Update, player_control.in_set(GameSet::Control).run_if(in_state(crate::AppState::InGame)));
    }
}
