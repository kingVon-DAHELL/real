//! Particle VFX: hit sparks, dust, shockwaves, chi bursts, trails, telegraphs, pickups, plus ambient petals,
//! fireflies and campfire embers. Particles share a handful of meshes/materials so they batch well.

use crate::camera::MainCamera;
use crate::layout::*;
use crate::sky::TimeOfDay;
use bevy::math::vec3;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use rand::{rngs::SmallRng, Rng, SeedableRng};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfxKind {
    HitLight,
    HitHeavy,
    BlockSpark,
    Parry,
    Dust,
    Footstep,
    Splash,
    Shockwave,
    Blast,
    ChiBurst,
    ChiCharge,
    Trail,
    Telegraph,
    TelegraphRed,
    Sparkle,
    WoodChips,
}

#[derive(Event, Clone, Copy, Debug)]
pub struct VfxEvent {
    pub kind: VfxKind,
    pub pos: Vec3,
    pub dir: Vec3,
    pub scale: f32,
}

#[derive(Component)]
pub struct Particle {
    pub vel: Vec3,
    pub life: f32,
    pub max_life: f32,
    pub size0: Vec3,
    pub size1: Vec3,
    pub gravity: f32,
    pub drag: f32,
    pub stretch: bool,
    pub spin: f32,
    pub billboard: bool,
}

#[derive(Resource)]
pub struct VfxAssets {
    pub sphere: Handle<Mesh>,
    pub cube: Handle<Mesh>,
    pub ring: Handle<Mesh>,
    pub quad: Handle<Mesh>,
    pub spark: Handle<StandardMaterial>,
    pub chi: Handle<StandardMaterial>,
    pub white: Handle<StandardMaterial>,
    pub dust: Handle<StandardMaterial>,
    pub water: Handle<StandardMaterial>,
    pub wood: Handle<StandardMaterial>,
    pub red: Handle<StandardMaterial>,
    pub petal: Handle<StandardMaterial>,
    pub firefly: Handle<StandardMaterial>,
    pub ember: Handle<StandardMaterial>,
    pub jade: Handle<StandardMaterial>,
    pub gold: Handle<StandardMaterial>,
}

pub fn setup_vfx(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let emissive = |mats: &mut Assets<StandardMaterial>, c: Color, e: LinearRgba| {
        mats.add(StandardMaterial { base_color: c, emissive: e, unlit: true, fog_enabled: false, ..default() })
    };
    let a = VfxAssets {
        sphere: meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap()),
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        ring: meshes.add(Torus::new(0.85, 1.0).mesh().minor_resolution(6).major_resolution(40)),
        quad: meshes.add(Rectangle::new(1.0, 1.0)),
        spark: emissive(&mut mats, Color::srgb(1.0, 0.85, 0.45), LinearRgba::rgb(8.0, 5.0, 1.6)),
        chi: emissive(&mut mats, Color::srgb(0.5, 0.9, 1.0), LinearRgba::rgb(1.5, 5.0, 7.0)),
        white: emissive(&mut mats, Color::WHITE, LinearRgba::rgb(6.0, 6.0, 6.0)),
        dust: mats.add(StandardMaterial { base_color: Color::srgb(0.62, 0.53, 0.4), perceptual_roughness: 1.0, ..default() }),
        water: mats.add(StandardMaterial { base_color: Color::srgb(0.75, 0.9, 0.95), perceptual_roughness: 0.2, emissive: LinearRgba::rgb(0.2, 0.3, 0.35), ..default() }),
        wood: mats.add(StandardMaterial { base_color: Color::srgb(0.55, 0.36, 0.18), perceptual_roughness: 0.9, ..default() }),
        red: emissive(&mut mats, Color::srgb(1.0, 0.2, 0.1), LinearRgba::rgb(9.0, 1.0, 0.4)),
        petal: mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.7, 0.8), double_sided: true, cull_mode: None, emissive: LinearRgba::rgb(0.25, 0.12, 0.15), ..default() }),
        firefly: emissive(&mut mats, Color::srgb(0.9, 1.0, 0.5), LinearRgba::rgb(4.0, 6.0, 1.2)),
        ember: emissive(&mut mats, Color::srgb(1.0, 0.5, 0.15), LinearRgba::rgb(9.0, 3.0, 0.6)),
        jade: emissive(&mut mats, Color::srgb(0.4, 1.0, 0.6), LinearRgba::rgb(1.5, 6.0, 2.5)),
        gold: emissive(&mut mats, Color::srgb(1.0, 0.8, 0.3), LinearRgba::rgb(6.0, 4.0, 1.0)),
    };
    commands.insert_resource(a);
}

#[derive(Resource)]
pub struct VfxRng(pub SmallRng);
impl Default for VfxRng {
    fn default() -> Self {
        Self(SmallRng::seed_from_u64(99))
    }
}

#[allow(clippy::too_many_arguments)]
fn emit(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    mat: &Handle<StandardMaterial>,
    pos: Vec3,
    vel: Vec3,
    life: f32,
    size0: Vec3,
    size1: Vec3,
    gravity: f32,
    drag: f32,
    stretch: bool,
) {
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(pos).with_scale(size0),
        Particle { vel, life, max_life: life, size0, size1, gravity, drag, stretch, spin: 0.0, billboard: false },
        NotShadowCaster,
    ));
}

pub fn spawn_vfx(mut commands: Commands, mut events: EventReader<VfxEvent>, a: Option<Res<VfxAssets>>, mut rng: Local<VfxRng>, count: Query<(), With<Particle>>) {
    let Some(a) = a else { return };
    let mut budget = 700usize.saturating_sub(count.iter().count());
    for ev in events.read() {
        let r = &mut rng.0;
        let mut rv = |s: f32| vec3(r.gen_range(-s..s), r.gen_range(-s..s), r.gen_range(-s..s));
        let s = ev.scale;
        let n_for = |n: usize| n.min(budget);
        match ev.kind {
            VfxKind::HitLight | VfxKind::HitHeavy | VfxKind::BlockSpark => {
                let heavy = ev.kind == VfxKind::HitHeavy;
                let mat = if ev.kind == VfxKind::BlockSpark { &a.white } else { &a.spark };
                let n = n_for(if heavy { 18 } else { 9 });
                for _ in 0..n {
                    let v = (ev.dir * 3.0 + rv(1.0).normalize_or_zero() * if heavy { 9.0 } else { 6.0 }) * s;
                    emit(&mut commands, &a.sphere, mat, ev.pos, v, 0.22, Vec3::splat(0.07), Vec3::splat(0.01), 6.0, 3.0, true);
                }
                emit(&mut commands, &a.sphere, mat, ev.pos, Vec3::ZERO, 0.1, Vec3::splat(if heavy { 0.7 } else { 0.4 }), Vec3::splat(0.05), 0.0, 0.0, false);
                budget = budget.saturating_sub(n + 1);
            }
            VfxKind::Parry => {
                for _ in 0..n_for(24) {
                    let v = rv(1.0).normalize_or_zero() * 10.0;
                    emit(&mut commands, &a.sphere, &a.gold, ev.pos, v, 0.35, Vec3::splat(0.08), Vec3::splat(0.01), 2.0, 2.0, true);
                }
                emit(&mut commands, &a.ring, &a.gold, ev.pos, Vec3::ZERO, 0.3, vec3(0.2, 0.2, 0.2), vec3(2.2, 2.2, 2.2), 0.0, 0.0, false);
                budget = budget.saturating_sub(25);
            }
            VfxKind::Dust | VfxKind::Footstep => {
                let n = n_for(if ev.kind == VfxKind::Dust { 10 } else { 3 });
                for _ in 0..n {
                    let v = vec3(rv(1.0).x, 0.3, rv(1.0).z).normalize_or_zero() * 1.8 * s + Vec3::Y * 0.6;
                    emit(&mut commands, &a.sphere, &a.dust, ev.pos + Vec3::Y * 0.1, v, 0.6, Vec3::splat(0.25 * s), Vec3::splat(0.6 * s), -0.5, 2.5, false);
                }
                budget = budget.saturating_sub(n);
            }
            VfxKind::Splash => {
                for _ in 0..n_for(14) {
                    let v = vec3(rv(1.0).x * 2.0, 4.0 + rv(1.0).y.abs() * 3.0, rv(1.0).z * 2.0);
                    emit(&mut commands, &a.sphere, &a.water, vec3(ev.pos.x, WATER_Y, ev.pos.z), v, 0.6, Vec3::splat(0.12), Vec3::splat(0.04), 14.0, 0.5, true);
                }
                budget = budget.saturating_sub(14);
            }
            VfxKind::Shockwave => {
                let ring_pos = ev.pos + Vec3::Y * 0.15;
                commands.spawn((
                    Mesh3d(a.ring.clone()),
                    MeshMaterial3d(a.chi.clone()),
                    Transform::from_translation(ring_pos).with_scale(vec3(0.3, 0.12, 0.3)),
                    Particle { vel: Vec3::ZERO, life: 0.35, max_life: 0.35, size0: vec3(0.3, 0.15, 0.3), size1: vec3(3.4 * s, 0.05, 3.4 * s), gravity: 0.0, drag: 0.0, stretch: false, spin: 0.0, billboard: false },
                    NotShadowCaster,
                ));
                for _ in 0..n_for(16) {
                    let d = vec3(rv(1.0).x, 0.0, rv(1.0).z).normalize_or_zero();
                    emit(&mut commands, &a.sphere, &a.dust, ev.pos + d * 0.8 + Vec3::Y * 0.1, d * 7.0 * s + Vec3::Y * 1.5, 0.7, Vec3::splat(0.3), Vec3::splat(0.8), 1.0, 3.0, false);
                }
                budget = budget.saturating_sub(17);
            }
            VfxKind::Blast => {
                emit(&mut commands, &a.sphere, &a.chi, ev.pos, ev.dir * 10.0, 0.35, Vec3::splat(0.6), Vec3::splat(3.5), 0.0, 4.0, false);
                emit(&mut commands, &a.sphere, &a.white, ev.pos, ev.dir * 8.0, 0.18, Vec3::splat(1.2), Vec3::splat(2.6), 0.0, 4.0, false);
                for k in 0..3 {
                    commands.spawn((
                        Mesh3d(a.ring.clone()),
                        MeshMaterial3d(a.chi.clone()),
                        Transform::from_translation(ev.pos + ev.dir * (1.5 + k as f32 * 1.6)).looking_to(Vec3::Y, ev.dir).with_scale(Vec3::splat(0.3)),
                        Particle { vel: ev.dir * 9.0, life: 0.45, max_life: 0.45, size0: Vec3::splat(0.4 + k as f32 * 0.3), size1: Vec3::splat(2.5 + k as f32), gravity: 0.0, drag: 1.5, stretch: false, spin: 0.0, billboard: false },
                        NotShadowCaster,
                    ));
                }
                for _ in 0..n_for(40) {
                    let v = (ev.dir * 12.0 + rv(1.0) * 6.0) * s;
                    emit(&mut commands, &a.sphere, &a.chi, ev.pos, v, 0.5, Vec3::splat(0.12), Vec3::splat(0.02), 1.0, 2.0, true);
                }
                budget = budget.saturating_sub(45);
            }
            VfxKind::ChiBurst | VfxKind::ChiCharge => {
                let n = n_for(30);
                for i in 0..n {
                    let ang = i as f32 / n as f32 * std::f32::consts::TAU;
                    let d = vec3(ang.cos(), 0.0, ang.sin());
                    if ev.kind == VfxKind::ChiCharge {
                        emit(&mut commands, &a.sphere, &a.chi, ev.pos + d * 2.2 + Vec3::Y * rv(0.8).y, -d * 4.5, 0.45, Vec3::splat(0.1), Vec3::splat(0.03), 0.0, 0.0, true);
                    } else {
                        emit(&mut commands, &a.sphere, &a.chi, ev.pos, d * 5.0 + Vec3::Y * 2.0, 0.6, Vec3::splat(0.12), Vec3::splat(0.02), -1.0, 2.0, true);
                    }
                }
                budget = budget.saturating_sub(n);
            }
            VfxKind::Trail => {
                for k in 0..n_for(6) {
                    emit(&mut commands, &a.sphere, &a.chi, ev.pos + ev.dir * k as f32 * 0.15, ev.dir * 1.5, 0.25, Vec3::splat(0.12), Vec3::splat(0.02), 0.0, 3.0, false);
                }
                budget = budget.saturating_sub(6);
            }
            VfxKind::Telegraph | VfxKind::TelegraphRed => {
                let mat = if ev.kind == VfxKind::TelegraphRed { &a.red } else { &a.gold };
                emit(&mut commands, &a.sphere, mat, ev.pos, Vec3::Y * 0.5, 0.45, Vec3::splat(0.15), Vec3::splat(0.55 * s), 0.0, 0.0, false);
                if ev.kind == VfxKind::TelegraphRed {
                    let ground = vec3(ev.pos.x, ev.pos.y - 2.4 * s - 0.2, ev.pos.z);
                    commands.spawn((
                        Mesh3d(a.ring.clone()),
                        MeshMaterial3d(a.red.clone()),
                        Transform::from_translation(ground).with_scale(vec3(3.5, 0.05, 3.5)),
                        Particle { vel: Vec3::ZERO, life: 0.8, max_life: 0.8, size0: vec3(4.5, 0.05, 4.5), size1: vec3(0.8, 0.05, 0.8), gravity: 0.0, drag: 0.0, stretch: false, spin: 0.0, billboard: false },
                        NotShadowCaster,
                    ));
                }
                budget = budget.saturating_sub(2);
            }
            VfxKind::Sparkle => {
                for _ in 0..n_for(20) {
                    let v = rv(1.0).normalize_or_zero() * 3.0 + Vec3::Y * 2.0;
                    emit(&mut commands, &a.sphere, &a.jade, ev.pos, v, 0.7, Vec3::splat(0.1), Vec3::splat(0.01), -1.0, 2.0, false);
                }
                budget = budget.saturating_sub(20);
            }
            VfxKind::WoodChips => {
                for _ in 0..n_for((8.0 * s) as usize) {
                    let v = ev.dir * 3.0 + rv(1.0) * 4.0 + Vec3::Y * 3.0;
                    commands.spawn((
                        Mesh3d(a.cube.clone()),
                        MeshMaterial3d(a.wood.clone()),
                        Transform::from_translation(ev.pos).with_scale(vec3(0.08, 0.04, 0.14)),
                        Particle { vel: v, life: 0.8, max_life: 0.8, size0: vec3(0.08, 0.04, 0.14), size1: vec3(0.05, 0.02, 0.08), gravity: 14.0, drag: 0.5, stretch: false, spin: 12.0, billboard: false },
                        NotShadowCaster,
                    ));
                }
                budget = budget.saturating_sub(8);
            }
        }
    }
}

pub fn update_particles(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Transform, &mut Particle)>) {
    let dt = time.delta_secs();
    for (e, mut tf, mut p) in q.iter_mut() {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        p.vel.y -= p.gravity * dt;
        let drag = (-p.drag * dt).exp();
        p.vel *= drag;
        tf.translation += p.vel * dt;
        let u = 1.0 - p.life / p.max_life;
        let mut s = p.size0.lerp(p.size1, u);
        if p.stretch && p.vel.length_squared() > 0.01 {
            let len = (p.vel.length() * 0.035).clamp(1.0, 6.0);
            tf.rotation = Quat::from_rotation_arc(Vec3::Z, p.vel.normalize());
            s.z *= len;
        }
        if p.spin != 0.0 {
            tf.rotate_local_x(p.spin * dt);
            tf.rotate_local_y(p.spin * 0.7 * dt);
        }
        tf.scale = s;
    }
}

/// Ambient particles around the camera: blossom petals by day, fireflies at night, embers at camps.
pub fn ambient_particles(
    mut commands: Commands,
    time: Res<Time>,
    a: Option<Res<VfxAssets>>,
    tod: Res<TimeOfDay>,
    cam: Query<&GlobalTransform, With<MainCamera>>,
    mut rng: Local<VfxRng>,
    mut acc: Local<f32>,
    count: Query<(), With<Particle>>,
    terrain: Option<Res<crate::terrain::Terrain>>,
) {
    let Some(a) = a else { return };
    let Some(terrain) = terrain else { return };
    let Ok(ct) = cam.single() else { return };
    if count.iter().count() > 500 {
        return;
    }
    let dt = time.delta_secs();
    *acc += dt;
    if *acc < 0.08 {
        return;
    }
    *acc = 0.0;
    let c = ct.translation();
    let r = &mut rng.0;
    let night = tod.night_factor();
    let p2 = Vec2::new(c.x, c.z);
    let near_blossom = p2.distance(LAKE.pos) < LAKE.radius * 1.8 || p2.distance(VILLAGE.pos) < 50.0 || p2.distance(MONASTERY.pos) < 70.0;
    if near_blossom && night < 0.6 {
        for _ in 0..2 {
            let off = vec3(r.gen_range(-18.0..18.0), r.gen_range(4.0..10.0), r.gen_range(-18.0..18.0));
            let wind = vec3(1.2, -0.7, 0.5);
            commands.spawn((
                Mesh3d(a.quad.clone()),
                MeshMaterial3d(a.petal.clone()),
                Transform::from_translation(c + off).with_scale(Vec3::splat(0.07)),
                Particle { vel: wind, life: 7.0, max_life: 7.0, size0: Vec3::splat(0.07), size1: Vec3::splat(0.06), gravity: 0.0, drag: 0.0, stretch: false, spin: 2.5, billboard: false },
                NotShadowCaster,
            ));
        }
    }
    if night > 0.5 {
        for _ in 0..2 {
            let off = vec3(r.gen_range(-16.0..16.0), 0.0, r.gen_range(-16.0..16.0));
            let p = c + off;
            let y = terrain.height(p.x, p.z).max(WATER_Y) + r.gen_range(0.4..2.2);
            commands.spawn((
                Mesh3d(a.sphere.clone()),
                MeshMaterial3d(a.firefly.clone()),
                Transform::from_translation(vec3(p.x, y, p.z)).with_scale(Vec3::splat(0.05)),
                Particle {
                    vel: vec3(r.gen_range(-0.4..0.4), r.gen_range(-0.1..0.2), r.gen_range(-0.4..0.4)),
                    life: 4.0,
                    max_life: 4.0,
                    size0: Vec3::splat(0.06),
                    size1: Vec3::splat(0.0),
                    gravity: 0.0,
                    drag: 0.0,
                    stretch: false,
                    spin: 0.0,
                    billboard: false,
                },
                NotShadowCaster,
            ));
        }
    }
    // campfire embers
    for fire in [CAMP.pos, FORTRESS.pos + Vec2::new(-22.0, 20.0), FORTRESS.pos + Vec2::new(20.0, -20.0), Vec2::new(262.0, -300.0)] {
        if fire.distance(p2) > 60.0 {
            continue;
        }
        let y = terrain.height(fire.x, fire.y);
        for _ in 0..3 {
            let v = vec3(r.gen_range(-0.4..0.4), r.gen_range(1.5..3.0), r.gen_range(-0.4..0.4));
            commands.spawn((
                Mesh3d(a.sphere.clone()),
                MeshMaterial3d(a.ember.clone()),
                Transform::from_translation(vec3(fire.x + r.gen_range(-0.3..0.3), y + 0.4, fire.y + r.gen_range(-0.3..0.3))).with_scale(Vec3::splat(0.12)),
                Particle { vel: v, life: 1.1, max_life: 1.1, size0: Vec3::splat(0.22), size1: Vec3::splat(0.02), gravity: -0.5, drag: 0.6, stretch: false, spin: 0.0, billboard: false },
                NotShadowCaster,
            ));
        }
    }
}
