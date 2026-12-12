//! Enemy AI: wolf bandits (melee), wolf scouts (knife throwers that keep distance), boar brutes (armoured,
//! unblockable stomp) and the Iron Tusk boss with three phases. Attack tokens keep fights readable.

use crate::anim::{Animator, LookAt, Rig};
use crate::assets::Libraries;
use crate::audio::{Sfx, SfxEvent};
use crate::combat::*;
use crate::layout::{EnemyKind, SpawnGroup};
use crate::physics::Body;
use crate::player::Player;
use crate::terrain::Terrain;
use crate::vfx::{VfxEvent, VfxKind};
use bevy::prelude::*;
use rand::{rngs::SmallRng, Rng, SeedableRng};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ai {
    Idle,
    Alert,
    Approach,
    Circle,
    Attack,
    Recover,
    Retreat,
    Roar,
    Dead,
}

#[derive(Component, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub group: String,
    pub ai: Ai,
    pub t: f32,
    pub home: Vec3,
    pub yaw: f32,
    pub aggro: bool,
    pub token: bool,
    pub cooldown: f32,
    pub strafe: f32,
    pub phase: u8,
    pub dead_time: f32,
    pub telegraphed: bool,
    pub charge_dir: Vec3,
    pub rng_seed: u64,
}

#[derive(Resource, Default)]
pub struct AttackTokens {
    pub holders: Vec<Entity>,
}

#[derive(Resource, Default)]
pub struct Groups {
    pub alive: HashMap<String, Vec<Entity>>,
    pub cleared: HashSet<String>,
    pub cleared_at: HashMap<String, f32>,
    pub spawned_roaming: HashSet<String>,
}

impl Groups {
    pub fn remaining(&self, id: &str) -> usize {
        self.alive.get(id).map(|v| v.len()).unwrap_or(0)
    }
    pub fn is_active(&self, id: &str) -> bool {
        self.alive.get(id).map(|v| !v.is_empty()).unwrap_or(false)
    }
}

/// Boss state for the HUD.
#[derive(Resource, Default)]
pub struct BossBar {
    pub entity: Option<Entity>,
    pub name: String,
    pub frac: f32,
    pub phase: u8,
}

struct Profile {
    hp: f32,
    poise: f32,
    armour: bool,
    radius: f32,
    height: f32,
    mass: f32,
    walk: f32,
    run: f32,
    sight: f32,
    keep: f32,
    attacks: &'static [AttackDef],
    cooldown: (f32, f32),
}

fn profile(k: EnemyKind) -> Profile {
    match k {
        EnemyKind::Wolf => Profile {
            hp: 46.0,
            poise: 20.0,
            armour: false,
            radius: 0.42,
            height: 1.8,
            mass: 1.5,
            walk: 2.2,
            run: 5.4,
            sight: 22.0,
            keep: 3.4,
            attacks: &[WOLF_SLASH, WOLF_LUNGE],
            cooldown: (0.9, 2.2),
        },
        EnemyKind::Scout => Profile {
            hp: 32.0,
            poise: 14.0,
            armour: false,
            radius: 0.4,
            height: 1.75,
            mass: 1.2,
            walk: 2.4,
            run: 5.8,
            sight: 28.0,
            keep: 8.0,
            attacks: &[SCOUT_THROW, SCOUT_STAB],
            cooldown: (1.4, 2.8),
        },
        EnemyKind::Boar => Profile {
            hp: 115.0,
            poise: 60.0,
            armour: true,
            radius: 0.7,
            height: 2.0,
            mass: 5.0,
            walk: 1.8,
            run: 4.0,
            sight: 20.0,
            keep: 3.8,
            attacks: &[BOAR_SMASH, BOAR_SWEEP, BOAR_STOMP],
            cooldown: (1.4, 2.8),
        },
        EnemyKind::IronTusk => Profile {
            hp: 620.0,
            poise: 140.0,
            armour: true,
            radius: 1.0,
            height: 2.8,
            mass: 12.0,
            walk: 2.2,
            run: 5.0,
            sight: 40.0,
            keep: 4.6,
            attacks: &[BOSS_SMASH, BOSS_SWEEP, BOSS_STOMP],
            cooldown: (0.8, 1.8),
        },
    }
}

pub fn spawn_enemy(commands: &mut Commands, libs: &Libraries, kind: EnemyKind, group: &str, pos: Vec3, yaw: f32, seed: u64) -> Entity {
    let p = profile(kind);
    let mut f = Fighter::new(p.poise);
    f.armour = p.armour;
    let e = commands
        .spawn((
            Name::new(format!("{} ({group})", kind.display())),
            Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::default(),
            Body::new(p.radius, p.height, p.mass),
            Health::new(p.hp),
            f,
            Team::Enemy,
            Animator::new(kind.model()),
            LookAt::default(),
            Enemy {
                kind,
                group: group.to_string(),
                ai: Ai::Idle,
                t: 0.0,
                home: pos,
                yaw,
                aggro: false,
                token: false,
                cooldown: 1.0,
                strafe: if seed % 2 == 0 { 1.0 } else { -1.0 },
                phase: 1,
                dead_time: 0.0,
                telegraphed: false,
                charge_dir: Vec3::Z,
                rng_seed: seed,
            },
            StateScoped(crate::AppState::InGame),
        ))
        .id();
    crate::anim::spawn_model(commands, libs, e, kind.model(), 1.0);
    e
}

pub fn spawn_group(commands: &mut Commands, libs: &Libraries, terrain: &Terrain, groups: &mut Groups, g: &SpawnGroup, aggro: bool) {
    let mut ents = vec![];
    let n = g.members.len();
    for (i, &k) in g.members.iter().enumerate() {
        let a = i as f32 / n as f32 * std::f32::consts::TAU + 0.4;
        let r = if n == 1 { 0.0 } else { g.spread * (0.6 + 0.4 * ((i * 7) % 3) as f32 / 2.0) };
        let x = g.center.x + a.cos() * r;
        let z = g.center.y + a.sin() * r;
        let y = terrain.height(x, z);
        let yaw = (-(a.cos())).atan2(-(a.sin()));
        let e = spawn_enemy(commands, libs, k, g.id, Vec3::new(x, y + 0.05, z), yaw, (i as u64 + 1) * 7919 + g.id.len() as u64);
        if aggro {
            commands.entity(e).entry::<Enemy>().and_modify(|mut en| en.aggro = true);
        }
        ents.push(e);
    }
    groups.alive.insert(g.id.to_string(), ents);
    groups.cleared.remove(g.id);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn enemy_ai(
    mut commands: Commands,
    time: Res<Time>,
    mut tokens: ResMut<AttackTokens>,
    mut q: Query<(Entity, &mut Transform, &mut Body, &mut Fighter, &mut Animator, &mut Enemy, &mut Health, &mut LookAt, Option<&Rig>), Without<Player>>,
    player: Query<(Entity, &Transform, &Health, &Fighter), With<Player>>,
    globals: Query<&GlobalTransform>,
    mut hits: EventWriter<HitEvent>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<VfxEvent>,
    mut boss: ResMut<BossBar>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut spawn_req: EventWriter<SpawnGroupRequest>,
    state: Res<State<crate::PlayState>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let Ok((pe, ptf, ph, pf)) = player.single() else { return };
    let ppos = ptf.translation;
    let player_alive = !ph.dead;
    let cutscene = *state.get() != crate::PlayState::Playing;
    tokens.holders.retain(|h| q.get(*h).map(|x| !x.6.dead && x.5.token).unwrap_or(false));
    // count engaged for group alerting
    let mut alert_groups: HashSet<String> = HashSet::new();
    for (_, _, _, _, _, en, h, _, _) in q.iter() {
        if en.aggro && !h.dead {
            alert_groups.insert(en.group.clone());
        }
    }

    for (e, mut tf, mut body, mut f, mut an, mut en, mut hp, mut look, rig) in q.iter_mut() {
        let p = profile(en.kind);
        let mut rng = SmallRng::seed_from_u64(en.rng_seed.wrapping_add((time.elapsed_secs() * 10.0) as u64));
        en.t += dt;
        f.t += dt;
        f.invuln = (f.invuln - dt).max(0.0);
        en.cooldown -= dt;
        let pos = tf.translation;
        let to = ppos - pos;
        let dist = Vec3::new(to.x, 0.0, to.z).length();
        let dir = Vec3::new(to.x, 0.0, to.z).normalize_or_zero();

        if hp.dead {
            if en.ai != Ai::Dead {
                en.ai = Ai::Dead;
                en.dead_time = 0.0;
                if en.token {
                    en.token = false;
                }
                look.target = None;
                if rng.gen_bool(0.35) || en.kind == EnemyKind::Boar {
                    // health dumpling drop
                    let m = meshes.add(Sphere::new(0.22).mesh().ico(2).unwrap());
                    let mat = mats.add(StandardMaterial { base_color: Color::srgb(0.97, 0.93, 0.82), perceptual_roughness: 0.6, ..default() });
                    commands.spawn((
                        Name::new("Dumpling"),
                        Mesh3d(m),
                        MeshMaterial3d(mat),
                        Transform::from_translation(pos + Vec3::Y * 0.4),
                        crate::world::Pickup { kind: crate::world::PickupKind::Dumpling, id: 0 },
                        StateScoped(crate::AppState::InGame),
                    ));
                }
            }
            en.dead_time += dt;
            body.vel.x *= 0.9;
            body.vel.z *= 0.9;
            if en.dead_time > 4.0 {
                tf.translation.y -= dt * 0.5;
                body.gravity = 0.0;
            }
            if en.dead_time > 7.0 {
                commands.entity(e).despawn();
            }
            continue;
        }

        if cutscene {
            body.vel.x = 0.0;
            body.vel.z = 0.0;
            if matches!(f.action, Action::None) {
                an.play("guard", 0.3);
            }
            continue;
        }

        // perception
        if !en.aggro && player_alive && (dist < p.sight * 0.6 || (dist < p.sight && dir.dot(tf.rotation * Vec3::Z) > 0.2) || alert_groups.contains(&en.group) || hp.hp < hp.max) {
            en.aggro = true;
            en.ai = Ai::Alert;
            en.t = 0.0;
            match en.kind {
                EnemyKind::Wolf | EnemyKind::Scout => {
                    an.restart("taunt", 0.15);
                    sfx.write(SfxEvent::at(Sfx::Howl, pos));
                }
                EnemyKind::Boar => {
                    an.restart("taunt", 0.15);
                    sfx.write(SfxEvent::at(Sfx::Roar, pos));
                }
                EnemyKind::IronTusk => {
                    an.restart("taunt", 0.15);
                    sfx.write(SfxEvent::at(Sfx::Roar, pos));
                }
            }
        }
        if en.aggro && (!player_alive || dist > p.sight * 2.6) && en.kind != EnemyKind::IronTusk {
            en.aggro = false;
            en.ai = Ai::Idle;
            if en.token {
                en.token = false;
            }
        }
        look.target = if en.aggro { Some(ppos + Vec3::Y * 1.2) } else { None };

        // reactions own the body
        match f.action {
            Action::Hurt => {
                body.vel.x *= 0.8;
                body.vel.z *= 0.8;
                if f.t > 0.5 {
                    f.set(Action::None);
                    en.ai = Ai::Recover;
                    en.t = 0.0;
                }
                continue;
            }
            Action::Knockdown => {
                body.vel.x *= 0.85;
                body.vel.z *= 0.85;
                if en.token {
                    en.token = false;
                }
                if an.finished || f.t > 2.2 {
                    f.set(Action::None);
                    f.invuln = 0.4;
                    en.ai = Ai::Recover;
                    en.t = 0.0;
                }
                continue;
            }
            _ => {}
        }

        // boss phase changes
        if en.kind == EnemyKind::IronTusk {
            boss.entity = Some(e);
            boss.name = "IRON TUSK, Warlord of Tuskgate".into();
            boss.frac = hp.frac();
            boss.phase = en.phase;
            let frac = hp.frac();
            if (en.phase == 1 && frac < 0.6) || (en.phase == 2 && frac < 0.28) {
                en.phase += 1;
                en.ai = Ai::Roar;
                en.t = 0.0;
                f.set(Action::Taunt);
                f.invuln = 2.2;
                an.restart("taunt", 0.1);
                sfx.write(SfxEvent::at(Sfx::Roar, pos));
                vfx.write(VfxEvent { kind: VfxKind::Shockwave, pos: pos + Vec3::Y * 0.1, dir: Vec3::Z, scale: 3.0 });
                if en.phase == 2 {
                    spawn_req.write(SpawnGroupRequest("boss_adds".into()));
                }
                if en.phase == 3 {
                    an.speed = 1.15;
                    hp.hp = hp.hp.max(hp.max * 0.2);
                }
            }
        }

        let speed_mult = if en.kind == EnemyKind::IronTusk && en.phase >= 3 { 1.25 } else { 1.0 };
        let mut desired_vel = Vec3::ZERO;
        let mut face = dir;
        match en.ai {
            Ai::Idle => {
                // idle at home, small wander
                let home = en.home - pos;
                if Vec3::new(home.x, 0.0, home.z).length() > 4.0 {
                    desired_vel = Vec3::new(home.x, 0.0, home.z).normalize() * p.walk;
                    face = desired_vel.normalize();
                    an.play("walk", 0.25);
                } else {
                    an.play("idle", 0.3);
                    face = tf.rotation * Vec3::Z;
                }
            }
            Ai::Alert => {
                face = dir;
                if en.t > 1.2 || an.finished {
                    en.ai = Ai::Approach;
                }
            }
            Ai::Roar => {
                face = dir;
                if en.t > 1.6 {
                    f.set(Action::None);
                    en.ai = Ai::Approach;
                    en.cooldown = 0.3;
                }
            }
            Ai::Approach | Ai::Circle | Ai::Retreat => {
                // decide desire for a token
                let can_attack = en.cooldown <= 0.0 && player_alive && !matches!(pf.action, Action::Dead);
                let wants = can_attack && (en.kind == EnemyKind::IronTusk || en.token || tokens.holders.len() < 2);
                if wants && !en.token && en.kind != EnemyKind::IronTusk {
                    en.token = true;
                    tokens.holders.push(e);
                }
                let has_token = en.token || en.kind == EnemyKind::IronTusk;
                if en.kind == EnemyKind::Scout {
                    // ranged kiting
                    if dist < 5.0 {
                        desired_vel = -dir * p.run * 0.8;
                        an.play("run", 0.2);
                    } else if dist > 13.0 {
                        desired_vel = dir * p.run;
                        an.play("run", 0.2);
                    } else {
                        let side = Vec3::new(-dir.z, 0.0, dir.x) * en.strafe;
                        desired_vel = side * p.walk;
                        an.play("walk", 0.25);
                    }
                    if has_token && can_attack && dist < 16.0 && dist > 3.5 {
                        let a = SCOUT_THROW;
                        f.set(Action::Attack(a));
                        an.restart(a.clip, 0.1);
                        en.ai = Ai::Attack;
                        en.telegraphed = false;
                    } else if has_token && can_attack && dist <= 3.5 {
                        let a = SCOUT_STAB;
                        f.set(Action::Attack(a));
                        an.restart(a.clip, 0.1);
                        en.ai = Ai::Attack;
                        en.telegraphed = false;
                    }
                } else if has_token && can_attack {
                    // close in and attack
                    let a = choose_attack(en.kind, en.phase, dist, &mut rng);
                    let need = if a.shape == Shape::Around { a.radius * 0.7 } else { a.reach + 0.3 };
                    if en.kind == EnemyKind::IronTusk && en.phase >= 2 && dist > 9.0 && rng.gen_bool(0.02) {
                        // charge!
                        f.set(Action::Charge);
                        en.ai = Ai::Attack;
                        en.charge_dir = dir;
                        an.restart("run", 0.1);
                        an.speed = 1.35;
                        sfx.write(SfxEvent::at(Sfx::Roar, pos));
                        vfx.write(VfxEvent { kind: VfxKind::Telegraph, pos: pos + Vec3::Y * 3.0, dir, scale: 1.4 });
                    } else if dist > need {
                        desired_vel = dir * p.run * speed_mult;
                        an.play("run", 0.2);
                        an.speed = speed_mult;
                    } else {
                        f.set(Action::Attack(a));
                        an.restart(a.clip, 0.1);
                        an.speed = speed_mult;
                        en.ai = Ai::Attack;
                        en.telegraphed = false;
                    }
                } else {
                    // circle at a respectful distance
                    let keep = p.keep + 1.5;
                    let radial = if dist < keep - 0.8 {
                        -dir
                    } else if dist > keep + 2.0 {
                        dir
                    } else {
                        Vec3::ZERO
                    };
                    let side = Vec3::new(-dir.z, 0.0, dir.x) * en.strafe;
                    let v = radial * p.run * 0.7 + side * p.walk * 0.8;
                    desired_vel = v;
                    if v.length() > 3.0 {
                        an.play("run", 0.25);
                    } else if v.length() > 0.2 {
                        an.play("walk", 0.25);
                    } else {
                        an.play("guard", 0.3);
                    }
                    if rng.gen_bool((0.4 * dt as f64).min(1.0)) {
                        en.strafe = -en.strafe;
                    }
                }
            }
            Ai::Attack => {
                if let Action::Charge = f.action {
                    // boss charge: run along charge_dir, hit on contact
                    desired_vel = en.charge_dir * 13.0;
                    face = en.charge_dir;
                    if f.t > 0.5 && dist < 2.2 && !f.hit_list.contains(&pe) {
                        f.hit_list.push(pe);
                        hits.write(HitEvent { attacker: e, victim: pe, attack: BOSS_CHARGE, point: ppos + Vec3::Y, dir: en.charge_dir });
                    }
                    if f.t > 1.9 {
                        f.set(Action::None);
                        an.speed = speed_mult;
                        en.ai = Ai::Recover;
                        en.t = 0.0;
                        en.cooldown = 1.2;
                    }
                } else if let Action::Attack(a) = f.action {
                    // turn only during the wind-up
                    face = if f.t < a.telegraph * 0.8 { dir } else { tf.rotation * Vec3::Z };
                    if !en.telegraphed {
                        en.telegraphed = true;
                        vfx.write(VfxEvent {
                            kind: if a.kind == HitKind::Unblockable { VfxKind::TelegraphRed } else { VfxKind::Telegraph },
                            pos: pos + Vec3::Y * (p.height + 0.4),
                            dir,
                            scale: 1.0,
                        });
                        sfx.write(SfxEvent::at(Sfx::Telegraph, pos).vol(if a.kind == HitKind::Unblockable { 1.0 } else { 0.5 }));
                    }
                    let (t0, t1, sp) = a.lunge;
                    if f.t >= t0 && f.t <= t1 && sp > 0.0 && dist > 1.4 {
                        desired_vel = (tf.rotation * Vec3::Z) * sp;
                    }
                    let fwd = tf.rotation * Vec3::Z;
                    for ev in an.fired.clone() {
                        match ev.kind.as_str() {
                            "hit" => {
                                let bone_pos = bone_world(rig, &ev.bone, &globals);
                                let targets = vec![(pe, ppos, 0.42, Team::Player, ph.dead)];
                                for h in sweep_attack(e, pos, fwd, bone_pos, &a, Team::Enemy, &targets, &f.hit_list) {
                                    f.hit_list.push(h.victim);
                                    hits.write(h);
                                }
                                if a.shape == Shape::Around {
                                    vfx.write(VfxEvent { kind: VfxKind::Shockwave, pos: pos + Vec3::Y * 0.1, dir: fwd, scale: a.radius / 3.0 });
                                    sfx.write(SfxEvent::at(Sfx::Stomp, pos));
                                }
                            }
                            "stomp" | "shake" => {}
                            "throw" => {
                                spawn_knife(&mut commands, &mut meshes, &mut mats, e, pos + Vec3::Y * 1.4 + fwd * 0.5, ppos + Vec3::Y * 1.0, a);
                                sfx.write(SfxEvent::at(Sfx::Throw, pos));
                            }
                            "whoosh" => {
                                sfx.write(SfxEvent::at(Sfx::WhooshHeavy, pos).vol(0.7));
                            }
                            _ => {}
                        }
                    }
                    if an.finished || (f.t > 0.4 && !an.pending() && an.progress() > 0.95) {
                        f.set(Action::None);
                        an.speed = speed_mult;
                        en.ai = Ai::Recover;
                        en.t = 0.0;
                        let (lo, hi) = p.cooldown;
                        en.cooldown = rng.gen_range(lo..hi) / speed_mult;
                    }
                } else {
                    en.ai = Ai::Recover;
                }
            }
            Ai::Recover => {
                an.play("guard", 0.3);
                if en.t > 0.5 {
                    if en.token {
                        en.token = false;
                        tokens.holders.retain(|h| *h != e);
                    }
                    en.ai = Ai::Circle;
                }
            }
            Ai::Dead => {}
        }

        // integrate desired velocity & facing
        let k = 1.0 - (-10.0 * dt).exp();
        if matches!(f.action, Action::Attack(_)) && desired_vel == Vec3::ZERO {
            body.vel.x *= 0.8;
            body.vel.z *= 0.8;
        } else {
            body.vel.x += (desired_vel.x - body.vel.x) * k;
            body.vel.z += (desired_vel.z - body.vel.z) * k;
        }
        // blend facing toward target while strafing to avoid moonwalking
        let mv = Vec3::new(body.vel.x, 0.0, body.vel.z);
        let face = if en.ai == Ai::Circle && mv.length() > 0.5 { (face * 0.6 + mv.normalize() * 0.4).normalize_or_zero() } else { face };
        if face != Vec3::ZERO {
            let desired = face.x.atan2(face.z);
            let mut diff = desired - en.yaw;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            let rate = if en.kind == EnemyKind::IronTusk || en.kind == EnemyKind::Boar { 4.0 } else { 8.0 };
            en.yaw += diff * (1.0 - (-rate * dt).exp());
            tf.rotation = Quat::from_rotation_y(en.yaw);
        }
        if matches!(en.ai, Ai::Approach | Ai::Circle | Ai::Retreat) && matches!(f.action, Action::None) {
            let hs = mv.length();
            if an.current == "walk" {
                an.speed = (hs / p.walk).clamp(0.6, 1.5);
            } else if an.current == "run" {
                an.speed = (hs / p.run).clamp(0.7, 1.4) * speed_mult;
            }
        }
        // footsteps for heavies
        for ev in an.fired.clone() {
            if ev.kind == "step" && (en.kind == EnemyKind::Boar || en.kind == EnemyKind::IronTusk) && dist < 25.0 {
                sfx.write(SfxEvent::at(Sfx::Stomp, pos).vol(0.25));
            }
        }
    }
}

fn choose_attack(kind: EnemyKind, phase: u8, dist: f32, rng: &mut SmallRng) -> AttackDef {
    let p = profile(kind);
    match kind {
        EnemyKind::Wolf => {
            if dist > 3.0 || rng.gen_bool(0.35) {
                WOLF_LUNGE
            } else {
                WOLF_SLASH
            }
        }
        EnemyKind::Boar => {
            let r: f32 = rng.gen();
            if r < 0.25 {
                BOAR_STOMP
            } else if r < 0.6 {
                BOAR_SWEEP
            } else {
                BOAR_SMASH
            }
        }
        EnemyKind::IronTusk => {
            let r: f32 = rng.gen();
            let stomp_chance = if phase >= 3 { 0.35 } else { 0.2 };
            if r < stomp_chance {
                BOSS_STOMP
            } else if r < 0.6 {
                BOSS_SWEEP
            } else {
                BOSS_SMASH
            }
        }
        _ => p.attacks[0],
    }
}

fn spawn_knife(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, owner: Entity, from: Vec3, to: Vec3, a: AttackDef) {
    let d = to - from;
    let flat = Vec3::new(d.x, 0.0, d.z).length();
    let speed = 18.0;
    let tflight = flat / speed;
    let vel = Vec3::new(d.x / tflight.max(0.05), d.y / tflight.max(0.05) + 2.0 * tflight, d.z / tflight.max(0.05));
    let mesh = meshes.add(Cuboid::new(0.05, 0.05, 0.42));
    let mat = mats.add(StandardMaterial { base_color: Color::srgb(0.75, 0.78, 0.8), metallic: 0.9, perceptual_roughness: 0.25, emissive: LinearRgba::rgb(0.6, 0.5, 0.2), ..default() });
    commands.spawn((
        Name::new("Thrown knife"),
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(from).looking_to(vel.normalize_or_zero(), Vec3::Y),
        Projectile { owner, team: Team::Enemy, vel, life: 2.5, attack: a, radius: 0.3, spin: 0.0 },
        StateScoped(crate::AppState::InGame),
    ));
}

#[derive(Event, Clone)]
pub struct SpawnGroupRequest(pub String);

/// Book-keeping: remove dead from groups, mark cleared, spawn requests, roaming spawns/despawns.
#[allow(clippy::too_many_arguments)]
pub fn manage_groups(
    mut commands: Commands,
    time: Res<Time>,
    libs: Res<Libraries>,
    terrain: Option<Res<Terrain>>,
    mut groups: ResMut<Groups>,
    mut reqs: EventReader<SpawnGroupRequest>,
    q: Query<(&Health, &Enemy)>,
    player: Query<&Transform, With<Player>>,
    mut boss: ResMut<BossBar>,
) {
    let Some(terrain) = terrain else { return };
    for r in reqs.read() {
        if let Some(g) = crate::layout::group(&r.0) {
            spawn_group(&mut commands, &libs, &terrain, &mut groups, g, true);
        }
    }
    let now = time.elapsed_secs();
    let mut newly_cleared = vec![];
    for (id, ents) in groups.alive.iter_mut() {
        let before = ents.len();
        ents.retain(|e| q.get(*e).map(|(h, _)| !h.dead).unwrap_or(false));
        if before > 0 && ents.is_empty() {
            newly_cleared.push(id.clone());
        }
    }
    for id in newly_cleared {
        groups.cleared.insert(id.clone());
        groups.cleared_at.insert(id.clone(), now);
        if id == "boss" {
            boss.entity = None;
        }
    }
    if let Some(be) = boss.entity {
        if q.get(be).map(|(h, _)| h.dead).unwrap_or(true) {
            boss.entity = None;
        }
    }
    // roaming patrols
    let Ok(ptf) = player.single() else { return };
    let pp = Vec2::new(ptf.translation.x, ptf.translation.z);
    for g in crate::layout::GROUPS.iter().filter(|g| !g.scripted) {
        let d = pp.distance(g.center);
        let active = groups.is_active(g.id);
        let since = groups.cleared_at.get(g.id).map(|t| now - t).unwrap_or(f32::MAX);
        if !active && d < 110.0 && d > 45.0 && since > 240.0 {
            spawn_group(&mut commands, &libs, &terrain, &mut groups, g, false);
            groups.spawned_roaming.insert(g.id.to_string());
        } else if active && d > 220.0 {
            // despawn idle roaming groups far away
            let ents = groups.alive.get(g.id).cloned().unwrap_or_default();
            if ents.iter().all(|e| q.get(*e).map(|(_, en)| !en.aggro).unwrap_or(true)) {
                for e in ents {
                    commands.entity(e).despawn();
                }
                groups.alive.remove(g.id);
            }
        }
    }
}
