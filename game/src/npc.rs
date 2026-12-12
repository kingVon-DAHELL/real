//! Villagers and named NPCs: idle wandering with collision, looking at Bao, cowering near fights,
//! proximity barks and talk animation during conversations.

use crate::anim::{Animator, LookAt};
use crate::assets::Libraries;
use crate::combat::Health;
use crate::enemy::Enemy;
use crate::layout::*;
use crate::physics::Body;
use crate::player::Player;
use crate::story::{BARKS, NPCS};
use crate::terrain::Terrain;
use crate::world::{InteractKind, Interactable};
use bevy::math::{vec2, vec3};
use bevy::prelude::*;
use rand::{rngs::SmallRng, Rng, SeedableRng};

#[derive(Component)]
pub struct Npc {
    pub id: String,
    pub name: String,
    pub home: Vec3,
    pub wander: f32,
    pub target: Option<Vec3>,
    pub timer: f32,
    pub yaw: f32,
    pub talking: bool,
    pub bark_cd: f32,
    pub seed: u64,
}

#[derive(Component)]
pub struct Bark {
    pub text: String,
    pub ttl: f32,
}

pub fn spawn_npcs(commands: &mut Commands, libs: &Libraries, terrain: &Terrain) {
    for (id, name, model, pos, yaw, idle) in NPCS.iter() {
        let y = terrain.height(pos.x, pos.y);
        let e = commands
            .spawn((
                Name::new(*name),
                Transform::from_translation(vec3(pos.x, y, pos.y)).with_rotation(Quat::from_rotation_y(*yaw)),
                Visibility::default(),
                Body::new(0.4, 1.6, 3.0),
                Animator::new(model),
                LookAt::default(),
                Npc {
                    id: id.to_string(),
                    name: name.to_string(),
                    home: vec3(pos.x, y, pos.y),
                    wander: 0.0,
                    target: None,
                    timer: 2.0,
                    yaw: *yaw,
                    talking: false,
                    bark_cd: 0.0,
                    seed: id.len() as u64 * 31,
                },
                Interactable { kind: InteractKind::Npc(id.to_string(), idle.to_string()), label: format!("Talk to {name}"), radius: 2.8 },
                StateScoped(crate::AppState::InGame),
            ))
            .id();
        crate::anim::spawn_model(commands, libs, e, model, 1.0);
    }
    // generic villagers
    let mut rng = SmallRng::seed_from_u64(4242);
    let models = ["villager_rabbit", "villager_pig", "villager_sheep"];
    let names = ["Villager", "Villager", "Villager"];
    let spots: Vec<(Vec2, f32, usize)> = (0..16)
        .map(|i| {
            let a = rng.gen_range(0.0..std::f32::consts::TAU);
            let r = rng.gen_range(8.0..26.0);
            (VILLAGE.pos + vec2(a.cos(), a.sin()) * r, 10.0, i)
        })
        .chain([(vec2(150.0, 90.0), 20.0, 16), (vec2(140.0, 100.0), 20.0, 17), (vec2(58.0, 250.0), 10.0, 18), (vec2(24.0, -350.0), 14.0, 19), (vec2(40.0, -360.0), 14.0, 20)])
        .collect();
    for (p, wander, i) in spots {
        let model = if i >= 19 { "master_lin" } else { models[i % 3] };
        let model = if model == "master_lin" { models[(i + 1) % 3] } else { model };
        let y = terrain.height(p.x, p.y);
        let e = commands
            .spawn((
                Name::new(format!("{} {i}", names[i % 3])),
                Transform::from_translation(vec3(p.x, y, p.y)).with_rotation(Quat::from_rotation_y(rng.gen_range(0.0..6.28))),
                Visibility::default(),
                Body::new(0.38, 1.5, 1.5),
                Animator::new(model),
                LookAt::default(),
                Npc {
                    id: format!("villager{i}"),
                    name: "Villager".into(),
                    home: vec3(p.x, y, p.y),
                    wander,
                    target: None,
                    timer: rng.gen_range(0.5..4.0),
                    yaw: 0.0,
                    talking: false,
                    bark_cd: rng.gen_range(0.0..5.0),
                    seed: i as u64 * 977 + 3,
                },
                StateScoped(crate::AppState::InGame),
            ))
            .id();
        crate::anim::spawn_model(commands, libs, e, model, 1.0);
    }
}

#[allow(clippy::type_complexity)]
pub fn npc_behavior(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Transform, &mut Body, &mut Animator, &mut Npc, &mut LookAt), Without<Player>>,
    player: Query<&Transform, With<Player>>,
    enemies: Query<(&Transform, &Health), (With<Enemy>, Without<Npc>, Without<Player>)>,
    dialogue: Option<Res<crate::dialogue::DialogueRunner>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let Ok(ptf) = player.single() else { return };
    let pp = ptf.translation;
    let enemy_pos: Vec<Vec3> = enemies.iter().filter(|(_, h)| !h.dead).map(|(t, _)| t.translation).collect();
    for (e, mut tf, mut body, mut an, mut npc, mut look) in q.iter_mut() {
        let pos = tf.translation;
        let dpl = pos.distance(pp);
        npc.timer -= dt;
        npc.bark_cd -= dt;
        let mut rng = SmallRng::seed_from_u64(npc.seed.wrapping_add((time.elapsed_secs() * 3.0) as u64));
        // in conversation?
        let speaking = dialogue.as_ref().and_then(|d| d.speaker_entity).map(|s| s == e).unwrap_or(false);
        let in_convo = dialogue.as_ref().map(|d| d.partner == Some(e)).unwrap_or(false);
        let danger = enemy_pos.iter().any(|ep| ep.distance(pos) < 14.0);
        look.target = if dpl < 6.0 || in_convo { Some(pp + Vec3::Y * 1.4) } else { None };
        let mut desired = Vec3::ZERO;
        if in_convo {
            let d = pp - pos;
            npc.yaw = d.x.atan2(d.z);
            an.play(if speaking { "talk" } else { "idle" }, 0.25);
        } else if danger && npc.wander > 0.0 {
            an.play("cower", 0.2);
        } else if npc.wander > 0.0 {
            if let Some(t) = npc.target {
                let d = Vec3::new(t.x - pos.x, 0.0, t.z - pos.z);
                if d.length() < 0.6 || npc.timer < -8.0 {
                    npc.target = None;
                    npc.timer = rng.gen_range(2.0..7.0);
                } else {
                    desired = d.normalize() * 1.5;
                    npc.yaw = d.x.atan2(d.z);
                    an.play("walk", 0.25);
                    an.speed = 0.85;
                }
            } else {
                an.play("idle", 0.3);
                an.speed = 1.0;
                if npc.timer <= 0.0 {
                    let a = rng.gen_range(0.0..std::f32::consts::TAU);
                    let r = rng.gen_range(1.0..npc.wander);
                    npc.target = Some(npc.home + Vec3::new(a.cos() * r, 0.0, a.sin() * r));
                    npc.timer = 0.0;
                }
                if dpl < 4.0 {
                    let d = pp - pos;
                    npc.yaw = d.x.atan2(d.z);
                }
            }
            // barks
            if dpl < 3.2 && npc.bark_cd <= 0.0 {
                npc.bark_cd = 25.0;
                let text = BARKS[rng.gen_range(0..BARKS.len())].to_string();
                commands.entity(e).insert(Bark { text, ttl: 3.5 });
                an.restart("wave", 0.2);
            }
        } else {
            // named NPC: stand, greet
            an.play("idle", 0.3);
            if dpl < 5.0 {
                let d = pp - pos;
                npc.yaw = d.x.atan2(d.z);
            } else if npc.timer < 0.0 {
                npc.timer = 6.0;
            }
        }
        let k = 1.0 - (-8.0 * dt).exp();
        body.vel.x += (desired.x - body.vel.x) * k;
        body.vel.z += (desired.z - body.vel.z) * k;
        let cur = tf.rotation.to_euler(EulerRot::YXZ).0;
        let mut diff = npc.yaw - cur;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        tf.rotation = Quat::from_rotation_y(cur + diff * (1.0 - (-5.0 * dt).exp()));
    }
}

pub fn tick_barks(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Bark)>) {
    for (e, mut b) in q.iter_mut() {
        b.ttl -= time.delta_secs();
        if b.ttl <= 0.0 {
            commands.entity(e).remove::<Bark>();
        }
    }
}
