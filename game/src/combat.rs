//! Shared combat model: health, teams, attack table, hit resolution (block / parry / armour / knockdown),
//! hitstop + slow-motion time effects, projectiles.

use crate::anim::{Animator, Rig};
use crate::audio::{Sfx, SfxEvent};
use crate::physics::Body;
use crate::vfx::{VfxEvent, VfxKind};
use bevy::prelude::*;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Team {
    Player,
    Enemy,
}

#[derive(Component, Debug)]
pub struct Health {
    pub hp: f32,
    pub max: f32,
    pub dead: bool,
    pub last_hit: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self { hp: max, max, dead: false, last_hit: -100.0 }
    }
    pub fn frac(&self) -> f32 {
        (self.hp / self.max).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitKind {
    Light,
    Heavy,
    Knockdown,
    /// Cannot be blocked or parried (red telegraph).
    Unblockable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Sphere in front of the attacker (or at the event bone, whichever is closer to the target).
    Front,
    /// Ring around the attacker.
    Around,
    /// Cone in front.
    Cone,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackDef {
    pub id: &'static str,
    pub clip: &'static str,
    pub damage: f32,
    pub reach: f32,
    pub radius: f32,
    pub arc_deg: f32,
    pub shape: Shape,
    pub kind: HitKind,
    pub knock: f32,
    pub launch: f32,
    pub hitstop: f32,
    pub shake: f32,
    /// Forward lunge: (start s, end s, speed m/s).
    pub lunge: (f32, f32, f32),
    /// When (fraction of clip) the next combo input may cancel this attack.
    pub cancel: f32,
    pub chi_gain: f32,
    pub telegraph: f32,
}

const fn atk(id: &'static str, clip: &'static str, damage: f32, reach: f32, radius: f32, kind: HitKind) -> AttackDef {
    AttackDef {
        id,
        clip,
        damage,
        reach,
        radius,
        arc_deg: 100.0,
        shape: Shape::Front,
        kind,
        knock: 2.5,
        launch: 0.0,
        hitstop: 0.05,
        shake: 0.12,
        lunge: (0.0, 0.0, 0.0),
        cancel: 0.55,
        chi_gain: 8.0,
        telegraph: 0.0,
    }
}

pub const PLAYER_COMBO: [AttackDef; 4] = [
    AttackDef { lunge: (0.05, 0.2, 3.5), cancel: 0.45, ..atk("jab", "attack1", 9.0, 1.5, 1.1, HitKind::Light) },
    AttackDef { lunge: (0.08, 0.26, 3.5), cancel: 0.48, ..atk("cross", "attack2", 10.0, 1.6, 1.1, HitKind::Light) },
    AttackDef { lunge: (0.1, 0.33, 5.0), cancel: 0.52, knock: 5.0, hitstop: 0.07, chi_gain: 10.0, ..atk("belly", "attack3", 13.0, 1.5, 1.4, HitKind::Light) },
    AttackDef {
        lunge: (0.12, 0.5, 6.0),
        cancel: 0.7,
        knock: 7.0,
        launch: 3.0,
        hitstop: 0.11,
        shake: 0.35,
        shape: Shape::Around,
        chi_gain: 14.0,
        ..atk("palm_slam", "attack4", 18.0, 1.4, 2.8, HitKind::Knockdown)
    },
];
pub const PLAYER_HEAVY: AttackDef = AttackDef {
    lunge: (0.3, 0.53, 5.0),
    cancel: 0.72,
    knock: 10.0,
    launch: 2.0,
    hitstop: 0.12,
    shake: 0.4,
    arc_deg: 120.0,
    chi_gain: 14.0,
    ..atk("mountain_palm", "heavy", 24.0, 1.9, 1.6, HitKind::Heavy)
};
pub const PLAYER_SLAM: AttackDef =
    AttackDef { shape: Shape::Around, knock: 8.0, launch: 4.0, hitstop: 0.1, shake: 0.5, cancel: 0.6, chi_gain: 12.0, ..atk("air_slam", "slam_land", 16.0, 0.0, 3.4, HitKind::Knockdown) };
pub const PLAYER_SPIN: AttackDef = AttackDef {
    shape: Shape::Around,
    knock: 4.5,
    hitstop: 0.06,
    shake: 0.2,
    cancel: 0.85,
    chi_gain: 0.0,
    lunge: (0.2, 0.8, 2.0),
    ..atk("whirlwind", "special_spin", 11.0, 0.0, 3.0, HitKind::Heavy)
};
pub const PLAYER_BLAST: AttackDef = AttackDef {
    shape: Shape::Cone,
    arc_deg: 70.0,
    knock: 16.0,
    launch: 5.0,
    hitstop: 0.16,
    shake: 0.8,
    cancel: 0.85,
    chi_gain: 0.0,
    ..atk("thunder_palm", "special_blast", 42.0, 8.0, 1.0, HitKind::Knockdown)
};

pub const WOLF_SLASH: AttackDef = AttackDef { telegraph: 0.45, lunge: (0.35, 0.55, 3.0), ..atk("slash", "attack1", 9.0, 1.9, 1.1, HitKind::Light) };
pub const WOLF_LUNGE: AttackDef = AttackDef { telegraph: 0.4, lunge: (0.25, 0.5, 9.0), knock: 4.0, ..atk("lunge", "attack2", 11.0, 2.0, 1.1, HitKind::Light) };
pub const SCOUT_STAB: AttackDef = AttackDef { telegraph: 0.35, lunge: (0.3, 0.5, 4.0), ..atk("stab", "attack1", 7.0, 1.7, 1.0, HitKind::Light) };
pub const SCOUT_THROW: AttackDef = AttackDef { telegraph: 0.3, ..atk("throw", "throw", 7.0, 0.0, 0.0, HitKind::Light) };
pub const BOAR_SMASH: AttackDef = AttackDef { telegraph: 0.7, knock: 7.0, shake: 0.4, hitstop: 0.09, lunge: (0.55, 0.75, 3.0), ..atk("smash", "attack1", 17.0, 2.3, 1.5, HitKind::Knockdown) };
pub const BOAR_SWEEP: AttackDef = AttackDef { telegraph: 0.55, arc_deg: 170.0, knock: 5.0, ..atk("sweep", "attack2", 13.0, 2.5, 1.6, HitKind::Heavy) };
pub const BOAR_STOMP: AttackDef = AttackDef { telegraph: 0.8, shape: Shape::Around, knock: 6.0, launch: 3.0, shake: 0.5, ..atk("stomp", "stomp", 14.0, 0.0, 4.0, HitKind::Unblockable) };
pub const BOSS_SMASH: AttackDef = AttackDef { telegraph: 0.65, knock: 9.0, shake: 0.6, hitstop: 0.12, lunge: (0.55, 0.78, 4.0), ..atk("hammer", "attack1", 22.0, 3.1, 2.0, HitKind::Knockdown) };
pub const BOSS_SWEEP: AttackDef = AttackDef { telegraph: 0.5, arc_deg: 200.0, knock: 7.0, shake: 0.35, ..atk("hammer_sweep", "attack2", 18.0, 3.3, 2.0, HitKind::Heavy) };
pub const BOSS_STOMP: AttackDef = AttackDef { telegraph: 0.75, shape: Shape::Around, knock: 9.0, launch: 4.0, shake: 0.8, ..atk("quake", "stomp", 18.0, 0.0, 6.0, HitKind::Unblockable) };
pub const BOSS_CHARGE: AttackDef = AttackDef { telegraph: 0.6, knock: 12.0, launch: 3.0, shake: 0.5, ..atk("charge", "run", 20.0, 1.6, 1.8, HitKind::Knockdown) };

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    Attack(AttackDef),
    Dodge,
    Hurt,
    Knockdown,
    Dead,
    Taunt,
    Interact,
    Land,
    Charge,
}

impl PartialEq for AttackDef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Component, Debug)]
pub struct Fighter {
    pub action: Action,
    pub t: f32,
    pub invuln: f32,
    pub blocking: bool,
    pub block_time: f32,
    pub hit_list: Vec<Entity>,
    pub poise: f32,
    pub poise_max: f32,
    pub armour: bool,
    pub stagger_mult: f32,
    pub combo: usize,
    pub queued: Option<Queued>,
    pub hits_in_swing: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queued {
    Light,
    Heavy,
    Dodge,
}

impl Fighter {
    pub fn new(poise_max: f32) -> Self {
        Self {
            action: Action::None,
            t: 0.0,
            invuln: 0.0,
            blocking: false,
            block_time: -10.0,
            hit_list: vec![],
            poise: poise_max,
            poise_max,
            armour: false,
            stagger_mult: 1.0,
            combo: 0,
            queued: None,
            hits_in_swing: 0,
        }
    }
    pub fn busy(&self) -> bool {
        !matches!(self.action, Action::None)
    }
    pub fn attacking(&self) -> Option<AttackDef> {
        match self.action {
            Action::Attack(a) => Some(a),
            _ => None,
        }
    }
    pub fn set(&mut self, a: Action) {
        self.action = a;
        self.t = 0.0;
        self.hit_list.clear();
        self.hits_in_swing = 0;
    }
}

#[derive(Event, Clone, Debug)]
pub struct HitEvent {
    pub attacker: Entity,
    pub victim: Entity,
    pub attack: AttackDef,
    pub point: Vec3,
    pub dir: Vec3,
}

/// Outcome reported back for HUD/quests/audio.
#[derive(Event, Clone, Debug)]
pub struct HitResult {
    pub attacker: Entity,
    pub victim: Entity,
    pub damage: f32,
    pub blocked: bool,
    pub parried: bool,
    pub killed: bool,
    pub victim_team: Team,
}

#[derive(Resource, Default)]
pub struct TimeFx {
    pub hitstop_until: f64,
    pub slowmo_until: f64,
    pub slowmo_scale: f32,
}

impl TimeFx {
    pub fn hitstop(&mut self, now: f64, dur: f32) {
        self.hitstop_until = self.hitstop_until.max(now + dur as f64);
    }
    pub fn slowmo(&mut self, now: f64, dur: f32, scale: f32) {
        self.slowmo_until = now + dur as f64;
        self.slowmo_scale = scale;
    }
}

pub fn apply_time_fx(real: Res<Time<Real>>, fx: Res<TimeFx>, mut virt: ResMut<Time<Virtual>>) {
    let now = real.elapsed_secs_f64();
    let speed = if now < fx.hitstop_until {
        0.04
    } else if now < fx.slowmo_until {
        fx.slowmo_scale
    } else {
        1.0
    };
    if (virt.relative_speed() - speed).abs() > 1e-3 {
        virt.set_relative_speed(speed);
    }
}

/// Camera shake requests.
#[derive(Event, Clone, Copy)]
pub struct Shake(pub f32);

/// Query hit volumes for an attack at a moment and emit HitEvents against the opposing team.
pub fn sweep_attack(
    attacker: Entity,
    a_pos: Vec3,
    a_fwd: Vec3,
    bone_pos: Option<Vec3>,
    atk: &AttackDef,
    team: Team,
    targets: &[(Entity, Vec3, f32, Team, bool)],
    already: &[Entity],
) -> Vec<HitEvent> {
    let mut out = vec![];
    let fwd = Vec3::new(a_fwd.x, 0.0, a_fwd.z).normalize_or_zero();
    for &(e, p, r, t, dead) in targets {
        if e == attacker || t == team || dead || already.contains(&e) {
            continue;
        }
        let to = p - a_pos;
        let flat = Vec3::new(to.x, 0.0, to.z);
        let dist = flat.length();
        if to.y.abs() > 2.5 {
            continue;
        }
        let dir = flat.normalize_or_zero();
        let ok = match atk.shape {
            Shape::Around => dist <= atk.radius + r,
            Shape::Front => {
                let center = a_pos + fwd * (atk.reach * 0.6);
                let d1 = Vec3::new(p.x - center.x, 0.0, p.z - center.z).length();
                let d2 = bone_pos.map(|b| Vec3::new(p.x - b.x, 0.0, p.z - b.z).length()).unwrap_or(f32::MAX);
                let ang = fwd.dot(dir).clamp(-1.0, 1.0).acos().to_degrees();
                (d1.min(d2) <= atk.radius + r && ang <= atk.arc_deg * 0.5 + 25.0) || (dist <= atk.reach + r && ang <= atk.arc_deg * 0.5)
            }
            Shape::Cone => {
                let ang = fwd.dot(dir).clamp(-1.0, 1.0).acos().to_degrees();
                dist <= atk.reach + r && (ang <= atk.arc_deg * 0.5 || dist < 1.2 + r)
            }
        };
        if ok {
            let point = bone_pos.unwrap_or(a_pos + fwd * atk.reach.min(dist)) * 0.5 + (p + Vec3::Y * 1.0) * 0.5;
            out.push(HitEvent { attacker, victim: e, attack: *atk, point, dir: if dir == Vec3::ZERO { fwd } else { dir } });
        }
    }
    out
}

/// Pure damage rules (unit-tested).
pub fn resolve_damage(atk: &AttackDef, blocking: bool, facing_dot: f32, parry_window: bool, defender_is_player: bool) -> (f32, bool, bool) {
    let can_block = atk.kind != HitKind::Unblockable && facing_dot > 0.1;
    if blocking && can_block {
        if parry_window {
            return (0.0, true, true);
        }
        let chip = if defender_is_player { 0.12 } else { 0.0 };
        let mult = if atk.kind == HitKind::Heavy || atk.kind == HitKind::Knockdown { 2.0 } else { 1.0 };
        return (atk.damage * chip * mult, true, false);
    }
    (atk.damage, false, false)
}

pub const PARRY_WINDOW: f32 = 0.2;

#[allow(clippy::too_many_arguments)]
pub fn process_hits(
    mut events: EventReader<HitEvent>,
    mut results: EventWriter<HitResult>,
    mut q: Query<(&mut Fighter, &mut Health, &mut Body, &Transform, &Team, &mut Animator, Option<&crate::enemy::Enemy>)>,
    mut fx: ResMut<TimeFx>,
    real: Res<Time<Real>>,
    time: Res<Time>,
    mut shake: EventWriter<Shake>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<VfxEvent>,
    mut chi: Option<ResMut<crate::player::PlayerStats>>,
) {
    let now = real.elapsed_secs_f64();
    let gt = time.elapsed_secs();
    for ev in events.read() {
        let attacker_fwd = q.get(ev.attacker).map(|x| x.3.rotation * Vec3::Z).unwrap_or(ev.dir);
        let Ok((mut f, mut h, mut b, tf, team, mut anim, enemy)) = q.get_mut(ev.victim) else { continue };
        if h.dead || f.invuln > 0.0 {
            continue;
        }
        let is_player = *team == Team::Player;
        let my_fwd = tf.rotation * Vec3::Z;
        let facing = my_fwd.dot(-ev.dir);
        let parry_window = gt - f.block_time <= PARRY_WINDOW;
        let (dmg, blocked, parried) = resolve_damage(&ev.attack, f.blocking, facing, parry_window, is_player);
        h.hp -= dmg;
        h.last_hit = gt;
        let killed = h.hp <= 0.0;
        let _ = attacker_fwd;
        if parried {
            sfx.write(SfxEvent::at(Sfx::Parry, ev.point));
            vfx.write(VfxEvent { kind: VfxKind::Parry, pos: ev.point, dir: ev.dir, scale: 1.0 });
            fx.slowmo(now, 0.45, 0.25);
            shake.write(Shake(0.25));
            anim.restart("block_hit", 0.05);
        } else if blocked {
            sfx.write(SfxEvent::at(Sfx::Block, ev.point));
            vfx.write(VfxEvent { kind: VfxKind::BlockSpark, pos: ev.point, dir: ev.dir, scale: 1.0 });
            b.impulse += ev.dir * ev.attack.knock * 0.4;
            anim.restart("block_hit", 0.05);
            fx.hitstop(now, ev.attack.hitstop * 0.6);
        } else {
            let heavy = matches!(ev.attack.kind, HitKind::Heavy | HitKind::Knockdown | HitKind::Unblockable);
            sfx.write(SfxEvent::at(if ev.attack.id == "jab" || ev.attack.id == "cross" || !heavy { Sfx::HitLight } else { Sfx::HitHeavy }, ev.point));
            if is_player {
                sfx.write(SfxEvent::at(Sfx::Hurt, ev.point));
            } else {
                sfx.write(SfxEvent::at(Sfx::EnemyHurt, ev.point));
            }
            vfx.write(VfxEvent { kind: if heavy { VfxKind::HitHeavy } else { VfxKind::HitLight }, pos: ev.point, dir: ev.dir, scale: 1.0 });
            fx.hitstop(now, ev.attack.hitstop);
            shake.write(Shake(ev.attack.shake * if is_player { 1.3 } else { 1.0 }));
            // reaction
            f.poise -= ev.attack.damage * if heavy { 1.6 } else { 1.0 };
            let knock_down = !killed && (ev.attack.kind == HitKind::Knockdown || (ev.attack.kind == HitKind::Unblockable && heavy) || f.poise <= -f.poise_max * 0.5);
            if killed {
                h.hp = 0.0;
                h.dead = true;
                f.set(Action::Dead);
                f.blocking = false;
                anim.restart("death", 0.08);
                b.impulse += ev.dir * (ev.attack.knock + 4.0);
                b.vel.y = ev.attack.launch.max(3.0);
                b.grounded = false;
                sfx.write(SfxEvent::at(Sfx::Ko, ev.point));
                if !is_player {
                    fx.slowmo(now, 0.3, 0.35);
                }
            } else if knock_down && !(f.armour && ev.attack.kind != HitKind::Knockdown) {
                f.set(Action::Knockdown);
                f.blocking = false;
                f.poise = f.poise_max;
                anim.restart("knockdown", 0.06);
                b.impulse += ev.dir * ev.attack.knock;
                if ev.attack.launch > 0.0 {
                    b.vel.y = ev.attack.launch;
                    b.grounded = false;
                }
            } else if !f.armour || f.poise < 0.0 {
                if f.poise < 0.0 {
                    f.poise = f.poise_max;
                }
                f.set(Action::Hurt);
                f.blocking = false;
                let clip = if (h.hp as i32) % 2 == 0 { "hit" } else { "hit2" };
                anim.restart(clip, 0.04);
                b.impulse += ev.dir * ev.attack.knock * if f.armour { 0.3 } else { 1.0 };
            } else {
                // armoured: flinch-less, small push
                b.impulse += ev.dir * ev.attack.knock * 0.2;
            }
            if let Some(stats) = chi.as_deref_mut() {
                if !is_player {
                    stats.chi = (stats.chi + ev.attack.chi_gain).min(stats.chi_max);
                }
            }
        }
        if parried {
            if let Some(stats) = chi.as_deref_mut() {
                if is_player {
                    stats.chi = (stats.chi + 35.0).min(stats.chi_max);
                }
            }
        }
        let _ = enemy;
        results.write(HitResult { attacker: ev.attacker, victim: ev.victim, damage: dmg, blocked, parried, killed, victim_team: *team });
    }
}

/// When a defender parries, the attacker is staggered.
pub fn parry_stagger(mut results: EventReader<HitResult>, mut q: Query<(&mut Fighter, &mut Animator, &mut Body, &Transform)>) {
    for r in results.read() {
        if r.parried {
            if let Ok((mut f, mut an, mut b, tf)) = q.get_mut(r.attacker) {
                f.set(Action::Hurt);
                f.t = -0.6; // longer stagger
                an.restart("hit2", 0.05);
                b.impulse -= tf.rotation * Vec3::Z * 3.0;
            }
        }
    }
}

// ----------------------------------------------------------------------------------------- projectiles
#[derive(Component)]
pub struct Projectile {
    pub owner: Entity,
    pub team: Team,
    pub vel: Vec3,
    pub life: f32,
    pub attack: AttackDef,
    pub radius: f32,
    pub spin: f32,
}

pub fn update_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    terrain: Option<Res<crate::terrain::Terrain>>,
    mut q: Query<(Entity, &mut Transform, &mut Projectile)>,
    targets: Query<(Entity, &Transform, &Body, &Team, &Health), Without<Projectile>>,
    mut hits: EventWriter<HitEvent>,
    mut sfx: EventWriter<SfxEvent>,
) {
    let dt = time.delta_secs();
    let Some(terrain) = terrain else { return };
    for (e, mut tf, mut p) in q.iter_mut() {
        p.life -= dt;
        p.vel.y -= 4.0 * dt;
        tf.translation += p.vel * dt;
        tf.rotate_local_x(p.spin * dt);
        let mut done = p.life <= 0.0;
        if tf.translation.y < terrain.height(tf.translation.x, tf.translation.z) {
            done = true;
            sfx.write(SfxEvent::at(Sfx::KnifeHit, tf.translation));
        }
        for (te, ttf, b, team, h) in targets.iter() {
            if *team == p.team || h.dead || te == p.owner {
                continue;
            }
            let c = ttf.translation + Vec3::Y * b.height * 0.5;
            let d = (tf.translation - c) * Vec3::new(1.0, 0.5, 1.0);
            if d.length() < p.radius + b.radius {
                hits.write(HitEvent { attacker: p.owner, victim: te, attack: p.attack, point: tf.translation, dir: p.vel.normalize_or_zero() });
                done = true;
                break;
            }
        }
        if done {
            commands.entity(e).despawn();
        }
    }
}

/// Bone world position helper for hit volumes.
pub fn bone_world(rig: Option<&Rig>, bone: &Option<String>, globals: &Query<&GlobalTransform>) -> Option<Vec3> {
    let rig = rig?;
    let name = bone.as_ref()?;
    let e = rig.bones.get(name)?;
    globals.get(*e).ok().map(|g| g.translation())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_and_parry_rules() {
        let a = WOLF_SLASH;
        assert_eq!(resolve_damage(&a, false, 1.0, false, true), (9.0, false, false));
        let (d, b, p) = resolve_damage(&a, true, 1.0, false, true);
        assert!(b && !p && d > 0.0 && d < 2.0);
        assert_eq!(resolve_damage(&a, true, 1.0, true, true), (0.0, true, true));
        // blocking from behind does nothing
        assert_eq!(resolve_damage(&a, true, -0.9, true, true).1, false);
        // unblockable
        assert_eq!(resolve_damage(&BOAR_STOMP, true, 1.0, true, true), (BOAR_STOMP.damage, false, false));
    }

    #[test]
    fn sweep_hits_only_enemies_in_front() {
        let me = Entity::from_raw(1);
        let front = Entity::from_raw(2);
        let behind = Entity::from_raw(3);
        let ally = Entity::from_raw(4);
        let targets = vec![
            (front, Vec3::new(0.0, 0.0, 1.4), 0.5, Team::Enemy, false),
            (behind, Vec3::new(0.0, 0.0, -1.4), 0.5, Team::Enemy, false),
            (ally, Vec3::new(0.2, 0.0, 1.2), 0.5, Team::Player, false),
        ];
        let hits = sweep_attack(me, Vec3::ZERO, Vec3::Z, None, &PLAYER_COMBO[0], Team::Player, &targets, &[]);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].victim, front);
        let spin = sweep_attack(me, Vec3::ZERO, Vec3::Z, None, &PLAYER_SPIN, Team::Player, &targets, &[]);
        assert_eq!(spin.len(), 2);
    }
}
