//! Third-person orbit camera with terrain/structure collision, lock-on framing, trauma shake and a
//! cinematic override used by cutscenes and the menu fly-over.

use crate::combat::Shake;
use crate::config::Settings;
use crate::physics::CollisionWorld;
use crate::player::{Player, PlayerCtl, PlayerInput};
use crate::terrain::{fbm, Terrain};
use bevy::prelude::*;

#[derive(Component)]
pub struct MainCamera;

/// Tree canopies / bamboo leaves that hide themselves when they would block the view of the hero.
#[derive(Component)]
pub struct Foliage;

#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub pivot: Vec3,
    pub trauma: f32,
    pub cinematic: Option<(Vec3, Vec3, f32)>, // (eye, look, fov)
    pub smooth_eye: Vec3,
    pub initialized: bool,
    pub focus_dist: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.28,
            dist: 5.8,
            pivot: Vec3::ZERO,
            trauma: 0.0,
            cinematic: None,
            smooth_eye: Vec3::ZERO,
            initialized: false,
            focus_dist: 6.0,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_camera(
    time: Res<Time<Real>>,
    vtime: Res<Time>,
    input: Res<PlayerInput>,
    settings: Res<Settings>,
    terrain: Option<Res<Terrain>>,
    world: Res<CollisionWorld>,
    mut rig: ResMut<CameraRig>,
    mut shakes: EventReader<Shake>,
    players: Query<(&Transform, &PlayerCtl), (With<Player>, Without<MainCamera>)>,
    lock_q: Query<&Transform, (Without<Player>, Without<MainCamera>)>,
    mut cam: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
    state: Option<Res<State<crate::PlayState>>>,
) {
    let dt = time.delta_secs().min(0.1);
    for s in shakes.read() {
        if settings.camera_shake {
            rig.trauma = (rig.trauma + s.0).min(1.0);
        }
    }
    rig.trauma = (rig.trauma - dt * 1.6).max(0.0);
    let Ok((mut ctf, mut proj)) = cam.single_mut() else { return };
    let base_fov = settings.fov.to_radians();

    if let Some((eye, look, fov)) = rig.cinematic {
        ctf.translation = eye;
        ctf.look_at(look, Vec3::Y);
        if let Projection::Perspective(p) = proj.as_mut() {
            p.fov = fov;
        }
        rig.smooth_eye = eye;
        rig.focus_dist = eye.distance(look);
        return;
    }
    let Ok((ptf, ctl)) = players.single() else { return };
    let playing = state.map(|s| *s.get() == crate::PlayState::Playing).unwrap_or(false);

    if playing {
        rig.yaw -= input.look.x;
        rig.pitch = (rig.pitch - input.look.y).clamp(-1.15, 0.55);
        rig.dist = (rig.dist + input.zoom * 0.5).clamp(2.6, 11.0);
    }
    let target_pivot = ptf.translation + Vec3::Y * 1.45;
    if !rig.initialized {
        rig.pivot = target_pivot;
        rig.yaw = ctl.yaw + std::f32::consts::PI;
        rig.initialized = true;
    }
    let k = 1.0 - (-12.0 * dt).exp();
    let ky = 1.0 - (-5.0 * dt).exp();
    rig.pivot.x += (target_pivot.x - rig.pivot.x) * k;
    rig.pivot.z += (target_pivot.z - rig.pivot.z) * k;
    rig.pivot.y += (target_pivot.y - rig.pivot.y) * ky;

    // lock-on: steer yaw so both fighters stay framed
    let mut extra_dist = 0.0;
    if let Some(t) = ctl.lock_target.and_then(|e| lock_q.get(e).ok()) {
        let d = t.translation - ptf.translation;
        let desired = (-d.x).atan2(-d.z);
        let mut diff = desired - rig.yaw;
        while diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        while diff < -std::f32::consts::PI {
            diff += std::f32::consts::TAU;
        }
        rig.yaw += diff * (1.0 - (-4.0 * dt).exp());
        rig.pitch += (-0.3 - rig.pitch) * (1.0 - (-2.0 * dt).exp());
        extra_dist = (d.length() * 0.25).min(3.0);
    }

    let dir = Vec3::new(rig.yaw.sin() * rig.pitch.cos(), -rig.pitch.sin(), rig.yaw.cos() * rig.pitch.cos());
    let want_dist = rig.dist + extra_dist;
    let mut dist = want_dist;
    if let Some(terrain) = terrain.as_ref() {
        // pull in against terrain
        let steps = 16;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let p = rig.pivot + dir * want_dist * t;
            if p.y < terrain.height(p.x, p.z) + 0.35 {
                dist = (want_dist * (i as f32 - 1.0) / steps as f32).max(1.0);
                break;
            }
        }
        if let Some(f) = world.segment_hit(rig.pivot, rig.pivot + dir * dist) {
            dist = (dist * f - 0.3).max(1.0);
        }
    }
    let mut eye = rig.pivot + dir * dist;
    if let Some(terrain) = terrain.as_ref() {
        eye.y = eye.y.max(terrain.height(eye.x, eye.z) + 0.4);
    }
    // smoothing when distance changes abruptly
    if rig.smooth_eye == Vec3::ZERO {
        rig.smooth_eye = eye;
    }
    let ks = 1.0 - (-18.0 * dt).exp();
    rig.smooth_eye = rig.smooth_eye.lerp(eye, ks);
    let mut eye = rig.smooth_eye;

    // trauma shake
    let tr = rig.trauma * rig.trauma;
    let t = vtime.elapsed_secs() * 22.0;
    let shake = Vec3::new(fbm(t, 1.3, 2, 71), fbm(t, 7.7, 2, 72), fbm(t, 4.1, 2, 73)) * tr * 0.45;
    eye += shake;
    let look = rig.pivot + Vec3::Y * 0.1 + shake * 0.5;
    ctf.translation = eye;
    ctf.look_at(look, Vec3::Y);
    ctf.rotate_local_z(fbm(t, 9.9, 2, 74) * tr * 0.05);
    if let Projection::Perspective(p) = proj.as_mut() {
        p.fov += (base_fov - p.fov) * (1.0 - (-6.0 * dt).exp());
    }
    rig.focus_dist = eye.distance(rig.pivot);
}

/// Hide foliage the camera is inside of, or that sits between the camera and the hero, so combat never
/// happens behind a wall of leaves. Pure distance tests over the canopy bounding spheres (cheap: a few
/// thousand sphere checks per frame, only visibility flips are written).
#[allow(clippy::type_complexity)]
pub fn foliage_occlusion(
    cam: Query<&GlobalTransform, With<MainCamera>>,
    player: Query<&Transform, With<Player>>,
    mut leaves: Query<(&GlobalTransform, &bevy::render::primitives::Aabb, &mut Visibility), With<Foliage>>,
) {
    let Ok(c) = cam.single() else { return };
    let c = c.translation();
    let target = player.single().map(|t| t.translation + Vec3::Y * 1.1).ok();
    for (gt, aabb, mut vis) in leaves.iter_mut() {
        let center = gt.transform_point(Vec3::from(aabb.center));
        let scale = gt.compute_transform().scale.max_element();
        let r = Vec3::from(aabb.half_extents).length() * scale * 0.8;
        let d_cam = center.distance(c);
        if d_cam > r + 14.0 {
            if *vis == Visibility::Hidden {
                *vis = Visibility::Inherited;
            }
            continue;
        }
        let mut hide = d_cam < r;
        if let (false, Some(tg)) = (hide, target) {
            let ab = tg - c;
            let t = ((center - c).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
            let closest = c + ab * t;
            hide = t > 0.05 && t < 0.92 && closest.distance(center) < r * 0.75;
        }
        let want = if hide { Visibility::Hidden } else { Visibility::Inherited };
        if *vis != want {
            *vis = want;
        }
    }
}
