//! Camera creation and live application of graphics settings (AA, SSAO, bloom, DoF, motion blur, shadows,
//! fog distance, window mode, vsync) plus an animated-film colour grade.

use crate::audio::Listener;
use crate::camera::{CameraRig, MainCamera};
use crate::config::{AntiAlias, Settings};
use bevy::core_pipeline::bloom::Bloom;
use bevy::core_pipeline::dof::{DepthOfField, DepthOfFieldMode};
use bevy::core_pipeline::experimental::taa::TemporalAntiAliasing;
use bevy::core_pipeline::fxaa::Fxaa;
use bevy::core_pipeline::motion_blur::MotionBlur;
use bevy::core_pipeline::smaa::{Smaa, SmaaPreset};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DirectionalLightShadowMap, DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::prelude::*;
use bevy::render::view::ColorGrading;
use bevy::window::{PresentMode, PrimaryWindow, WindowMode};

pub fn spawn_camera(mut commands: Commands, settings: Res<Settings>) {
    let mut grading = ColorGrading::default();
    grading.global.post_saturation = 1.12;
    grading.global.exposure = 0.15;
    grading.shadows.lift = 0.012;
    grading.shadows.saturation = 1.05;
    grading.highlights.gain = 1.02;
    let e = commands
        .spawn((
            Name::new("MainCamera"),
            Camera3d::default(),
            Camera { hdr: true, ..default() },
            Projection::Perspective(PerspectiveProjection { fov: settings.fov.to_radians(), near: 0.1, far: 4000.0, ..default() }),
            Tonemapping::TonyMcMapface,
            grading,
            Msaa::Off,
            Transform::from_xyz(0.0, 20.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y),
            DistanceFog { color: Color::srgb(0.7, 0.78, 0.86), falloff: FogFalloff::from_visibility(800.0), ..default() },
            MainCamera,
            Listener,
        ))
        .id();
    commands.entity(e).insert(SpatialListener::new(0.3));
    commands.insert_resource(CameraRig::default());
}

#[allow(clippy::too_many_arguments)]
pub fn apply_graphics(
    mut commands: Commands,
    settings: Res<Settings>,
    cam: Query<Entity, With<MainCamera>>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut suns: Query<&mut DirectionalLight>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut last: Local<Option<Settings>>,
) {
    let Ok(cam) = cam.single() else { return };
    let changed = last.as_ref().map(|l| serde_json::to_string(l).ok() != serde_json::to_string(&*settings).ok()).unwrap_or(true);
    if !changed {
        return;
    }
    *last = Some(settings.clone());
    let mut ec = commands.entity(cam);
    // anti-aliasing
    ec.remove::<(Fxaa, Smaa, TemporalAntiAliasing)>();
    match settings.aa {
        AntiAlias::Off => {}
        AntiAlias::Fxaa => {
            ec.insert(Fxaa::default());
        }
        AntiAlias::Smaa => {
            ec.insert(Smaa { preset: SmaaPreset::High });
        }
        AntiAlias::Taa => {
            ec.insert(TemporalAntiAliasing::default());
        }
    }
    if settings.ssao {
        ec.insert(ScreenSpaceAmbientOcclusion { quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium, constant_object_thickness: 0.4 });
    } else {
        ec.remove::<ScreenSpaceAmbientOcclusion>();
    }
    if settings.bloom {
        ec.insert(Bloom { intensity: 0.12, ..Bloom::NATURAL });
    } else {
        ec.remove::<Bloom>();
    }
    if settings.dof {
        ec.insert(DepthOfField { mode: DepthOfFieldMode::Gaussian, focal_distance: 8.0, aperture_f_stops: 2.8, max_depth: 400.0, ..default() });
    } else {
        ec.remove::<DepthOfField>();
    }
    if settings.motion_blur {
        ec.insert(MotionBlur { shutter_angle: 0.35, samples: 2 });
    } else {
        ec.remove::<MotionBlur>();
    }
    shadow_map.size = match settings.shadows {
        0 | 1 => 1024,
        2 => 2048,
        _ => 4096,
    };
    for mut s in suns.iter_mut() {
        s.shadows_enabled = settings.shadows > 0;
        s.soft_shadow_size = if settings.shadows >= 3 { Some(1.5) } else { None };
    }
    if let Ok(mut w) = windows.single_mut() {
        let mode = if settings.fullscreen { WindowMode::BorderlessFullscreen(MonitorSelection::Current) } else { WindowMode::Windowed };
        if w.mode != mode {
            w.mode = mode;
        }
        let pm = if settings.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
        if w.present_mode != pm {
            w.present_mode = pm;
        }
    }
}

/// Keep depth-of-field focused on whatever the camera frames (player, speaker).
pub fn dof_focus(rig: Res<CameraRig>, mut q: Query<&mut DepthOfField, With<MainCamera>>, settings: Res<Settings>) {
    if !settings.dof {
        return;
    }
    if let Ok(mut d) = q.single_mut() {
        let target = rig.focus_dist.clamp(1.5, 60.0);
        d.focal_distance += (target - d.focal_distance) * 0.2;
        d.aperture_f_stops = if rig.cinematic.is_some() { 1.4 } else { 4.0 };
    }
}
