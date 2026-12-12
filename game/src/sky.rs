//! Day/night cycle: sun & moon light, painted gradient sky dome, drifting clouds, layered far-mountain
//! silhouettes, stars, ambient light and atmospheric distance fog (with morning mist).

use crate::camera::MainCamera;
use crate::config::Settings;
use crate::terrain::{fbm, smoothstep};
use bevy::asset::RenderAssetUsages;
use bevy::math::vec3;
use bevy::pbr::{CascadeShadowConfigBuilder, DistanceFog, FogFalloff, NotShadowCaster};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::Face;

#[derive(Resource)]
pub struct TimeOfDay {
    /// 0 = midnight, 0.25 = sunrise, 0.5 = noon, 0.75 = sunset.
    pub t: f32,
    pub paused: bool,
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self { t: 0.3, paused: false }
    }
}

impl TimeOfDay {
    pub fn sun_dir(&self) -> Vec3 {
        let a = (self.t - 0.25) * std::f32::consts::TAU;
        vec3(a.cos(), a.sin(), 0.38).normalize()
    }
    pub fn night_factor(&self) -> f32 {
        let e = self.sun_dir().y;
        1.0 - smoothstep(-0.12, 0.08, e)
    }
    pub fn clock(&self) -> String {
        let mins = (self.t * 24.0 * 60.0) as u32;
        format!("{:02}:{:02}", mins / 60 % 24, mins % 60)
    }
}

#[derive(Component)]
pub struct Sun;
#[derive(Component)]
pub struct SkyDome;
#[derive(Component)]
pub struct Cloud {
    pub speed: f32,
}
#[derive(Component)]
pub struct Stars;
#[derive(Component)]
pub struct SunDisc;

#[derive(Resource)]
pub struct SkyAssets {
    pub dome: Handle<Mesh>,
    pub cloud_mat: Handle<StandardMaterial>,
    pub far_mats: Vec<Handle<StandardMaterial>>,
    pub disc_mat: Handle<StandardMaterial>,
}

fn sky_colors(t: &TimeOfDay) -> (Vec3, Vec3, Vec3) {
    // (zenith, horizon, sun glow) in linear RGB
    let e = t.sun_dir().y;
    let day_z = vec3(0.18, 0.38, 0.78);
    let day_h = vec3(0.62, 0.78, 0.92);
    let dusk_z = vec3(0.22, 0.24, 0.48);
    let dusk_h = vec3(0.95, 0.64, 0.46);
    let night_z = vec3(0.01, 0.015, 0.05);
    let night_h = vec3(0.04, 0.06, 0.12);
    let day = smoothstep(0.0, 0.35, e);
    let dusk = smoothstep(-0.15, 0.05, e) * (1.0 - smoothstep(0.05, 0.3, e));
    let mut z = night_z.lerp(day_z, smoothstep(-0.1, 0.25, e));
    let mut h = night_h.lerp(day_h, smoothstep(-0.1, 0.25, e));
    z = z.lerp(dusk_z, dusk * 0.6);
    h = h.lerp(dusk_h, dusk);
    let glow = vec3(1.0, 0.8, 0.5).lerp(vec3(1.0, 0.45, 0.2), 1.0 - day);
    (z, h, glow)
}

fn dome_mesh() -> Mesh {
    let (nu, nv) = (48, 24);
    let mut pos = vec![];
    let mut nor = vec![];
    let mut col = vec![];
    let mut idx: Vec<u32> = vec![];
    for j in 0..=nv {
        let v = j as f32 / nv as f32;
        let phi = (v - 0.5) * std::f32::consts::PI; // -pi/2..pi/2
        for i in 0..=nu {
            let u = i as f32 / nu as f32;
            let th = u * std::f32::consts::TAU;
            let d = vec3(phi.cos() * th.cos(), phi.sin(), phi.cos() * th.sin());
            pos.push((d * 1800.0).to_array());
            nor.push((-d).to_array());
            col.push([1.0, 1.0, 1.0, 1.0]);
        }
    }
    let w = nu + 1;
    for j in 0..nv {
        for i in 0..nu {
            let a = (j * w + i) as u32;
            let b = a + 1;
            let c = a + w as u32;
            let d = c + 1;
            idx.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m
}

fn far_mountains(radius: f32, base: f32, amp: f32, seed: u32, color: Vec3) -> Mesh {
    let n = 256;
    let mut pos = vec![];
    let mut nor = vec![];
    let mut col = vec![];
    let mut idx: Vec<u32> = vec![];
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let ridge = 1.0 - (fbm(a.cos() * 3.0 + 10.0, a.sin() * 3.0, 5, seed)).abs() * 1.6;
        let h = base + amp * ridge.max(0.05) * (0.6 + 0.4 * fbm(a.cos() * 1.3, a.sin() * 1.3, 2, seed + 9));
        let d = vec3(a.cos(), 0.0, a.sin());
        pos.push((d * radius + Vec3::Y * -60.0).to_array());
        pos.push((d * radius + Vec3::Y * h).to_array());
        nor.push((-d).to_array());
        nor.push(((-d) + Vec3::Y * 0.6).normalize().to_array());
        let c0 = color * 0.8;
        col.push([c0.x, c0.y, c0.z, 1.0]);
        col.push([color.x, color.y, color.z, 1.0]);
    }
    for i in 0..n as u32 {
        let a = i * 2;
        idx.extend_from_slice(&[a, a + 2, a + 1, a + 1, a + 2, a + 3]);
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    m
}

pub fn setup_sky(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, settings: Res<Settings>) {
    let dome = meshes.add(dome_mesh());
    commands.spawn((
        Name::new("Sky"),
        Mesh3d(dome.clone()),
        MeshMaterial3d(mats.add(StandardMaterial { base_color: Color::WHITE, unlit: true, fog_enabled: false, cull_mode: Some(Face::Front), ..default() })),
        Transform::default(),
        SkyDome,
        NotShadowCaster,
    ));
    // sun/moon disc
    let disc_mat = mats.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(30.0, 26.0, 18.0), unlit: true, fog_enabled: false, ..default() });
    commands.spawn((Name::new("SunDisc"), Mesh3d(meshes.add(Sphere::new(38.0).mesh().ico(2).unwrap())), MeshMaterial3d(disc_mat.clone()), Transform::default(), SunDisc, NotShadowCaster));
    // stars
    let mut star_mesh = Mesh::from(Sphere::new(1.0).mesh().ico(0).unwrap());
    let _ = &mut star_mesh;
    let star = meshes.add(Sphere::new(2.2).mesh().ico(0).unwrap());
    let star_mat = mats.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(6.0, 6.0, 7.0), unlit: true, fog_enabled: false, ..default() });
    let stars = commands.spawn((Name::new("Stars"), Transform::default(), Visibility::Hidden, Stars)).id();
    for i in 0..260 {
        let a = fbm(i as f32 * 0.37, 1.1, 1, 300) * 10.0 + i as f32 * 2.399;
        let y = 0.15 + 0.85 * ((i * 7919 % 1000) as f32 / 1000.0);
        let r = (1.0 - y * y).sqrt();
        let d = vec3(r * a.cos(), y, r * a.sin());
        commands.spawn((Mesh3d(star.clone()), MeshMaterial3d(star_mat.clone()), Transform::from_translation(d * 1700.0).with_scale(Vec3::splat(0.6 + (i % 5) as f32 * 0.25)), NotShadowCaster, ChildOf(stars)));
    }
    // clouds
    let cloud_mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, fog_enabled: false, emissive: LinearRgba::rgb(0.6, 0.6, 0.65), ..default() });
    let puff = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    for i in 0..26 {
        let a = i as f32 * 2.1 + 0.4;
        let r = 300.0 + (i * 37 % 700) as f32;
        let center = vec3(a.cos() * r, 230.0 + (i * 13 % 90) as f32, a.sin() * r);
        let cloud = commands.spawn((Name::new("Cloud"), Transform::from_translation(center), Visibility::default(), Cloud { speed: 2.0 + (i % 4) as f32 })).id();
        for k in 0..6 {
            let o = vec3((k as f32 * 1.7).sin() * 38.0, ((k * 3) % 4) as f32 * 6.0, (k as f32 * 2.3).cos() * 18.0);
            let s = vec3(40.0 + (k * 11 % 25) as f32, 14.0 + (k * 7 % 10) as f32, 26.0 + (k * 5 % 12) as f32);
            commands.spawn((Mesh3d(puff.clone()), MeshMaterial3d(cloud_mat.clone()), Transform::from_translation(o).with_scale(s), NotShadowCaster, ChildOf(cloud)));
        }
    }
    // far mountain silhouettes
    let mut far_mats = vec![];
    for (k, (radius, base, amp, color)) in [(980.0, 120.0, 320.0, vec3(0.32, 0.38, 0.46)), (1350.0, 200.0, 460.0, vec3(0.42, 0.5, 0.62))].iter().enumerate() {
        let m = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 1.0, unlit: true, fog_enabled: true, ..default() });
        far_mats.push(m.clone());
        commands.spawn((Name::new("FarMountains"), Mesh3d(meshes.add(far_mountains(*radius, *base, *amp, 500 + k as u32, *color))), MeshMaterial3d(m), Transform::default(), NotShadowCaster));
    }
    // sun light
    let cascades = match settings.shadows {
        0 | 1 => CascadeShadowConfigBuilder { num_cascades: 2, maximum_distance: 70.0, first_cascade_far_bound: 18.0, ..default() },
        2 => CascadeShadowConfigBuilder { num_cascades: 3, maximum_distance: 120.0, first_cascade_far_bound: 16.0, ..default() },
        _ => CascadeShadowConfigBuilder { num_cascades: 4, maximum_distance: 200.0, first_cascade_far_bound: 14.0, ..default() },
    };
    commands.spawn((
        Name::new("Sun"),
        DirectionalLight { illuminance: 10_000.0, shadows_enabled: settings.shadows > 0, color: Color::srgb(1.0, 0.95, 0.85), ..default() },
        cascades.build(),
        Transform::default(),
        Sun,
    ));
    commands.insert_resource(SkyAssets { dome, cloud_mat, far_mats, disc_mat });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_sky(
    (time, real, settings): (Res<Time>, Res<Time<Real>>, Res<Settings>),
    mut tod: ResMut<TimeOfDay>,
    app_state: Res<State<crate::AppState>>,
    play_state: Option<Res<State<crate::PlayState>>>,
    sky: Option<Res<SkyAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut sun: Query<(&mut Transform, &mut DirectionalLight), (With<Sun>, Without<MainCamera>, Without<SkyDome>)>,
    mut dome: Query<&mut Transform, (With<SkyDome>, Without<Sun>, Without<MainCamera>, Without<Cloud>)>,
    mut disc: Query<&mut Transform, (With<SunDisc>, Without<SkyDome>, Without<Sun>, Without<MainCamera>, Without<Cloud>)>,
    mut stars: Query<(&mut Transform, &mut Visibility), (With<Stars>, Without<SkyDome>, Without<Sun>, Without<MainCamera>, Without<Cloud>, Without<SunDisc>)>,
    mut clouds: Query<(&mut Transform, &Cloud), (Without<SkyDome>, Without<Sun>, Without<MainCamera>)>,
    mut cam: Query<(&GlobalTransform, Option<&mut DistanceFog>), With<MainCamera>>,
    mut ambient: ResMut<AmbientLight>,
    mut acc: Local<f32>,
) {
    let Some(sky) = sky else { return };
    let advancing = *app_state.get() == crate::AppState::InGame && play_state.map(|s| *s.get() == crate::PlayState::Playing).unwrap_or(false);
    if advancing && !tod.paused {
        let day_secs = settings.day_length_minutes.max(1.0) * 60.0;
        tod.t = (tod.t + time.delta_secs() / day_secs).fract();
    } else if *app_state.get() == crate::AppState::MainMenu {
        tod.t = 0.37;
    }
    let sd = tod.sun_dir();
    let night = tod.night_factor();
    let moon = night > 0.5;
    let light_dir = if moon { vec3(-sd.x, (-sd.y).max(0.25), -sd.z).normalize() } else { vec3(sd.x, sd.y.max(0.04), sd.z).normalize() };
    let (zen, hor, glow) = sky_colors(&tod);
    let Ok((ct, fog)) = cam.single_mut() else { return };
    let cpos = ct.translation();
    if let Ok((mut tf, mut l)) = sun.single_mut() {
        *tf = Transform::from_translation(cpos + light_dir * 100.0).looking_at(cpos, Vec3::Y);
        let e = sd.y;
        if moon {
            l.illuminance = 1_400.0 * smoothstep(0.5, 0.8, night);
            l.color = Color::srgb(0.6, 0.7, 1.0);
        } else {
            l.illuminance = 11_000.0 * smoothstep(-0.05, 0.25, e).max(0.05);
            let warm = 1.0 - smoothstep(0.05, 0.35, e);
            l.color = Color::srgb(1.0, 0.95 - warm * 0.35, 0.85 - warm * 0.55);
        }
    }
    // cool sky-fill in the shadows against the warm sun: the classic animated-film key/fill contrast
    let fill = zen.lerp(hor, 0.35).lerp(vec3(0.55, 0.65, 0.85), 0.3);
    ambient.color = Color::srgb(fill.x, fill.y, fill.z);
    ambient.brightness = 850.0 * (1.0 - night) + 300.0 * night;
    if let Ok(mut t) = dome.single_mut() {
        t.translation = cpos;
    }
    if let Ok(mut t) = disc.single_mut() {
        let d = if moon { -sd } else { sd };
        t.translation = cpos + d * 1650.0;
        t.scale = Vec3::splat(if moon { 0.7 } else { 1.0 });
    }
    if let Ok((mut t, mut v)) = stars.single_mut() {
        t.translation = cpos;
        t.rotation = Quat::from_rotation_z(tod.t * std::f32::consts::TAU * 0.3);
        *v = if night > 0.35 { Visibility::Inherited } else { Visibility::Hidden };
    }
    let dt = time.delta_secs();
    for (mut t, c) in clouds.iter_mut() {
        t.translation.x += c.speed * dt;
        if t.translation.x > 1100.0 {
            t.translation.x = -1100.0;
        }
    }
    // update gradient colours ~4x per second (real time)
    *acc -= real.delta_secs();
    if *acc <= 0.0 {
        *acc = 0.25;
        if let Some(m) = meshes.get_mut(&sky.dome) {
            if let Some(bevy::render::mesh::VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) {
                let cols: Vec<[f32; 4]> = p
                    .iter()
                    .map(|v| {
                        let d = Vec3::from_array(*v).normalize();
                        let up = d.y.max(0.0);
                        let mut c = hor.lerp(zen, up.powf(0.55));
                        if d.y < 0.0 {
                            c = hor * (1.0 + d.y * 0.5);
                        }
                        let sun_amt = d.dot(if moon { -sd } else { sd }).max(0.0).powf(12.0) * if moon { 0.15 } else { 0.9 };
                        c += glow * sun_amt;
                        [c.x, c.y, c.z, 1.0]
                    })
                    .collect();
                m.insert_attribute(Mesh::ATTRIBUTE_COLOR, cols);
            }
        }
        if let Some(m) = mats.get_mut(&sky.cloud_mat) {
            let c = hor.lerp(Vec3::ONE, 0.6 * (1.0 - night)) * (1.0 - night * 0.75);
            m.base_color = Color::linear_rgb(c.x, c.y, c.z);
            let e = glow * (1.0 - night) * 0.25 + hor * 0.3;
            m.emissive = LinearRgba::rgb(e.x, e.y, e.z);
        }
        for (k, fm) in sky.far_mats.iter().enumerate() {
            if let Some(m) = mats.get_mut(fm) {
                let base = if k == 0 { vec3(0.30, 0.37, 0.45) } else { vec3(0.46, 0.55, 0.68) };
                let c = base.lerp(hor, 0.35 + 0.15 * k as f32) * (1.0 - night * 0.85);
                m.base_color = Color::linear_rgb(c.x, c.y, c.z);
            }
        }
        if let Some(m) = mats.get_mut(&sky.disc_mat) {
            m.emissive = if moon { LinearRgba::rgb(3.0, 3.2, 4.0) } else { LinearRgba::rgb(30.0, 24.0 + glow.y * 4.0, 14.0) };
        }
    }
    if let Some(mut fog) = fog {
        // light valley mist just after sunrise, otherwise long sight lines
        let morning_mist = 1.0 - smoothstep(0.0, 0.04, (tod.t - 0.27).abs());
        let vis = (1300.0 * settings.view_mult()) * (1.0 - 0.35 * morning_mist) * (1.0 - 0.3 * night);
        let low_sun = (1.0 - smoothstep(0.05, 0.3, sd.y)) * (1.0 - night);
        let fogc = hor.lerp(zen, 0.15 + 0.4 * low_sun);
        fog.color = Color::linear_rgba(fogc.x, fogc.y, fogc.z, 1.0);
        fog.directional_light_color = Color::linear_rgba(glow.x, glow.y * 0.9, glow.z * 0.75, if moon { 0.05 } else { 0.22 });
        fog.directional_light_exponent = 32.0;
        fog.falloff = FogFalloff::from_visibility_colors(vis, Color::linear_rgb(fogc.x * 0.9, fogc.y * 0.95, fogc.z), Color::linear_rgb(fogc.x, fogc.y, fogc.z));
    }
}
