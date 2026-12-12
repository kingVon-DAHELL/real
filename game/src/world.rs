//! World construction: settlements, monastery, bridges, stairs, vegetation scatter with LOD ranges, props,
//! shrines, collectibles, training posts, the streaming grass ring and night lantern lights.

use crate::assets::{GameAssets, Libraries, PartKind};
use crate::audio::{Sfx, SfxEvent};
use crate::combat::{HitEvent, Team};
use crate::config::Settings;
use crate::layout::*;
use crate::physics::{Body, CollisionWorld};
use crate::quest::{DummyStruck, Quest};
use crate::story::*;
use crate::terrain::{fbm, polyline_dist_any_road, smoothstep, stair_param, Terrain};
use bevy::asset::RenderAssetUsages;
use bevy::math::{vec2, vec3};
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::view::VisibilityRange;
use rand::{rngs::SmallRng, Rng, SeedableRng};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cat {
    Building,
    Tree,
    Bamboo,
    Rock,
    Karst,
    Prop,
    Grass,
}

impl Cat {
    /// (lod0 end, lod1 end) in metres before the view-distance multiplier.
    fn ranges(self) -> (f32, f32) {
        match self {
            Cat::Building => (110.0, 700.0),
            Cat::Tree => (70.0, 420.0),
            Cat::Bamboo => (55.0, 260.0),
            Cat::Rock => (45.0, 220.0),
            Cat::Karst => (260.0, 2000.0),
            Cat::Prop => (75.0, 75.0),
            Cat::Grass => (36.0, 36.0),
        }
    }
}

#[derive(Component)]
pub struct WorldProp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickupKind {
    Lotus,
    Scroll,
    Dumpling,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Pickup {
    pub kind: PickupKind,
    pub id: u32,
}

#[derive(Clone, Debug)]
pub enum InteractKind {
    Npc(String, String),
    Shrine(u32),
    Story(String),
}

#[derive(Component, Clone, Debug)]
pub struct Interactable {
    pub kind: InteractKind,
    pub label: String,
    pub radius: f32,
}

#[derive(Component)]
pub struct Dummy {
    pub heavy: bool,
    pub wobble: f32,
    pub wobble_dir: Vec3,
    pub base_rot: Quat,
}

#[derive(Component)]
pub struct StoryProp(pub &'static str);

/// Inserted once the static world exists (gates world-dependent systems).
#[derive(Resource)]
pub struct WorldReady;

#[derive(Resource, Default)]
pub struct LightSpots(pub Vec<Vec3>);

#[derive(Resource)]
pub struct WorldCtx {
    pub view_mult: f32,
}

/// Place an env asset: spawns one entity per mesh part (no hierarchy => cheap transforms + auto-instancing).
#[allow(clippy::too_many_arguments)]
pub fn place(
    commands: &mut Commands,
    libs: &Libraries,
    assets: &GameAssets,
    coll: &mut CollisionWorld,
    key: &str,
    pos: Vec3,
    yaw: f32,
    scale: f32,
    cat: Cat,
    view_mult: f32,
    collide: bool,
) -> Vec<Entity> {
    let Some(parts) = libs.env.get(key) else {
        warn!("missing env asset {key}");
        return vec![];
    };
    let (r0, r1) = cat.ranges();
    let (r0, r1) = (r0 * view_mult, r1 * view_mult);
    let has_lod = parts.iter().any(|p| p.lod1);
    let tf = Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(scale));
    let mut out = vec![];
    for p in parts {
        let range = if p.lod1 {
            VisibilityRange { start_margin: r0..r0, end_margin: r1..r1, use_aabb: false }
        } else if has_lod {
            VisibilityRange { start_margin: 0.0..0.0, end_margin: r0..r0, use_aabb: false }
        } else {
            let end = if cat == Cat::Prop || cat == Cat::Grass { r0 } else { r1 };
            VisibilityRange { start_margin: 0.0..0.0, end_margin: end..end, use_aabb: false }
        };
        let mut ec = commands.spawn((Mesh3d(p.mesh.clone()), MeshMaterial3d(p.material.clone()), tf, range, WorldProp));
        if p.lod1 || cat == Cat::Grass || p.kind == PartKind::Glow {
            ec.insert(NotShadowCaster);
        }
        if p.kind == PartKind::Foliage && cat != Cat::Grass && !p.lod1 {
            ec.insert(crate::camera::Foliage);
        }
        out.push(ec.id());
    }
    if collide {
        if let Some(defs) = assets.colliders.get(key) {
            coll.add_instance(defs, pos, yaw, scale);
        }
    }
    out
}

/// Lowest terrain height over a footprint (so buildings never float).
fn base_y(t: &Terrain, p: Vec2, r: f32) -> f32 {
    let mut m = t.height(p.x, p.y);
    for (dx, dz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r), (r * 0.7, r * 0.7), (-r * 0.7, r * 0.7), (r * 0.7, -r * 0.7), (-r * 0.7, -r * 0.7)] {
        m = m.min(t.height(p.x + dx, p.y + dz));
    }
    m
}

fn face(from: Vec2, to: Vec2) -> f32 {
    let d = to - from;
    d.x.atan2(d.y)
}

#[allow(clippy::too_many_arguments)]
pub fn build_world(
    commands: &mut Commands,
    libs: &Libraries,
    assets: &GameAssets,
    terrain: &Terrain,
    coll: &mut CollisionWorld,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    settings: &Settings,
    quest: &Quest,
) -> LightSpots {
    let vm = settings.view_mult();
    let mut lights = LightSpots::default();
    let mut rng = SmallRng::seed_from_u64(20240611);
    let mut occupied: Vec<(Vec2, f32)> = vec![];
    macro_rules! put {
        ($key:expr, $p:expr, $yaw:expr, $scale:expr, $cat:expr) => {{
            let p2: Vec2 = $p;
            let y = base_y(terrain, p2, 2.0 * $scale);
            place(commands, libs, assets, coll, $key, vec3(p2.x, y, p2.y), $yaw, $scale, $cat, vm, true);
            occupied.push((p2, 4.0 * $scale));
        }};
        ($key:expr, $p:expr, $yaw:expr, $scale:expr, $cat:expr, $y:expr) => {{
            let p2: Vec2 = $p;
            place(commands, libs, assets, coll, $key, vec3(p2.x, $y, p2.y), $yaw, $scale, $cat, vm, true);
            occupied.push((p2, 4.0 * $scale));
        }};
    }

    // ------------------------------------------------------------------ Willowbrook village
    let vc = VILLAGE.pos;
    let road_angles = [0.0f32, 90.0, 180.0, 270.0];
    let house_keys = ["house_0", "house_1", "house_2"];
    let mut hi = 0;
    for (r, angles) in [(34.0f32, [38.0f32, 62.0, 118.0, 142.0, 218.0, 242.0, 298.0, 322.0]), (52.0, [28.0, 56.0, 124.0, 152.0, 208.0, 236.0, 304.0, 332.0])] {
        for a in angles {
            let ar = a.to_radians();
            let p = vc + vec2(ar.cos(), ar.sin()) * r;
            let key = house_keys[hi % 3];
            hi += 1;
            let yaw = face(p, vc);
            put!(key, p, yaw, 1.0, Cat::Building, VILLAGE.flat.unwrap());
            // lanterns on the porch light the night
            let porch = p + (vc - p).normalize() * 5.6;
            lights.0.push(vec3(porch.x, VILLAGE.flat.unwrap() + 3.6, porch.y));
            // clutter
            let side = vec2((ar + 1.57).cos(), (ar + 1.57).sin());
            let c1 = p + (vc - p).normalize() * 6.5 + side * 4.0;
            let clutter = ["barrel", "crate", "pots"][rng.gen_range(0..3)];
            put!(clutter, c1, rng.gen_range(0.0..6.28), 1.0, Cat::Prop);
        }
    }
    let _ = road_angles;
    put!("well", vc, 0.0, 1.0, Cat::Prop);
    for (i, a) in [20.0f32, 70.0, 160.0, 205.0, 335.0].iter().enumerate() {
        let ar = a.to_radians();
        let p = vc + vec2(ar.cos(), ar.sin()) * 12.5;
        put!("stall", p, face(p, vc), 1.0, Cat::Prop);
        if i % 2 == 0 {
            put!("crate", p + vec2(ar.cos(), ar.sin()) * 2.2 + vec2(-ar.sin(), ar.cos()) * 1.6, 0.3 * i as f32, 1.0, Cat::Prop);
        }
    }
    put!("pavilion", vc + vec2(-14.0, 26.0), 0.5, 1.0, Cat::Building);
    put!("cart", vc + vec2(8.0, -16.0), 1.1, 1.0, Cat::Prop);
    put!("cart", vc + vec2(40.0, 6.0), -0.3, 1.0, Cat::Prop);
    put!("gate", vec2(-46.0, 60.0), std::f32::consts::FRAC_PI_2, 1.0, Cat::Building);
    put!("gate", vec2(88.0, 62.0), std::f32::consts::FRAC_PI_2, 1.0, Cat::Building);
    put!("gate", vec2(21.0, 128.0), 0.0, 1.0, Cat::Building);
    for (i, a) in [10.0f32, 100.0, 190.0, 280.0, 55.0, 235.0].iter().enumerate() {
        let ar = a.to_radians();
        let p = vc + vec2(ar.cos(), ar.sin()) * 22.0;
        let key = if i % 2 == 0 { "tree_blossom0" } else { "tree_blossom1" };
        put!(key, p, rng.gen_range(0.0..6.28), 0.9, Cat::Tree);
    }
    // stone lanterns along the main streets
    for k in 0..6 {
        for (dir, off) in [(vec2(1.0, 0.0), vec2(0.0, 4.5)), (vec2(-1.0, 0.0), vec2(0.0, -4.5)), (vec2(0.0, 1.0), vec2(4.5, 0.0)), (vec2(0.0, -1.0), vec2(-4.5, 0.0))] {
            let p = vc + dir * (18.0 + k as f32 * 9.0) + off;
            put!("stone_lantern", p, 0.0, 1.0, Cat::Prop);
            if k % 2 == 0 {
                lights.0.push(vec3(p.x, VILLAGE.flat.unwrap() + 1.4, p.y));
            }
        }
    }
    // farms fences
    let fc = FARMS.pos;
    for i in 0..18 {
        let a = i as f32 / 18.0 * std::f32::consts::TAU;
        if (a - 3.3).abs() < 0.3 {
            continue;
        }
        let p = fc + vec2(a.cos(), a.sin()) * 42.0;
        let yaw = (-(a.cos())).atan2(-(a.sin())) + std::f32::consts::FRAC_PI_2;
        put!("fence", p, yaw, 1.0, Cat::Prop);
    }
    put!("house_2", fc + vec2(-6.0, -30.0), 0.2, 1.0, Cat::Building);
    put!("cart", fc + vec2(4.0, -24.0), 2.2, 1.0, Cat::Prop);

    // ------------------------------------------------------------------ Cloudstep Monastery
    let mc = MONASTERY.pos;
    let my = MONASTERY.flat.unwrap();
    put!("gate", vec2(30.0, -306.0), 0.0, 1.15, Cat::Building, my);
    put!("temple_hall", vec2(30.0, -394.0), 0.0, 1.0, Cat::Building, my);
    put!("pagoda", vec2(-6.0, -374.0), 0.3, 1.0, Cat::Building, my);
    put!("bell_tower", BELL_TOWER_POS, -0.6, 1.0, Cat::Building, my);
    put!("pavilion", vec2(0.0, -328.0), 0.4, 1.0, Cat::Building, my);
    put!("pavilion", vec2(70.0, -390.0), -0.8, 0.9, Cat::Building, my);
    for k in 0..6 {
        for x in [24.0f32, 36.0] {
            let p = vec2(x, -314.0 - k as f32 * 11.0);
            if k == 2 || k == 3 {
                continue; // training yard
            }
            put!("stone_lantern", p, 0.0, 1.0, Cat::Prop, my);
            lights.0.push(vec3(p.x, my + 1.4, p.y));
        }
    }
    put!("rack", vec2(14.0, -344.0), 1.57, 1.0, Cat::Prop, my);
    put!("rack", vec2(50.0, -344.0), -1.57, 1.0, Cat::Prop, my);
    put!("tree_blossom0", vec2(62.0, -318.0), 0.7, 1.35, Cat::Tree, my);
    put!("tree_pine0", vec2(-14.0, -400.0), 0.0, 1.2, Cat::Tree, my);
    put!("tree_pine1", vec2(78.0, -372.0), 1.0, 1.1, Cat::Tree, my);
    put!("tree_pine0", vec2(-20.0, -340.0), 2.0, 1.0, Cat::Tree, my);
    put!("tree_blossom1", vec2(6.0, -404.0), 0.4, 1.1, Cat::Tree, my);
    for i in 0..4 {
        let p = vec2(-30.0 + i as f32 * 6.0, -356.0 + (i % 2) as f32 * 3.0);
        put!(["pots", "barrel", "crate", "pots"][i], p, i as f32, 1.0, Cat::Prop, my);
    }

    // ------------------------------------------------------------------ stairs (visual steps + balustrades)
    commands.spawn((
        Name::new("Cloudstep Stairs"),
        Mesh3d(meshes.add(stair_mesh(terrain))),
        MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.85, ..default() })),
        Transform::default(),
        WorldProp,
    ));
    let sdir = (STAIR_TOP - STAIR_BOTTOM).normalize();
    let sperp = vec2(-sdir.y, sdir.x);
    for k in 1..14 {
        let t = k as f32 / 14.0;
        let c = STAIR_BOTTOM.lerp(STAIR_TOP, t);
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let p = c + sperp * side * (STAIR_HALF_WIDTH + 0.9);
        let (h, _, _) = stair_param(c);
        put!("stone_lantern", p, 0.0, 1.0, Cat::Prop, h);
        lights.0.push(vec3(p.x, h + 1.4, p.y));
    }
    let rest = STAIR_BOTTOM.lerp(STAIR_TOP, 0.52) + sperp * 9.5;
    let (rh, _, _) = stair_param(STAIR_BOTTOM.lerp(STAIR_TOP, 0.52));
    put!("pavilion", rest, face(rest, rest - sperp), 0.85, Cat::Building, rh.min(terrain.height(rest.x, rest.y)));

    // ------------------------------------------------------------------ bridges & pier
    let by = (terrain.height(-94.0, 60.0).min(terrain.height(-64.0, 60.0)) - 0.35).max(WATER_Y + 0.3);
    place(commands, libs, assets, coll, "bridge_stone", vec3(BRIDGE_W.pos.x, by, BRIDGE_W.pos.y), 0.0, 1.0, Cat::Building, vm, true);
    let wy = {
        let a = BRIDGE_WOOD_POS + vec2(0.914, -0.406) * 10.0;
        let b = BRIDGE_WOOD_POS - vec2(0.914, -0.406) * 10.0;
        ((terrain.height(a.x, a.y) + terrain.height(b.x, b.y)) * 0.5).max(WATER_Y + 0.6)
    };
    place(commands, libs, assets, coll, "bridge_wood", vec3(BRIDGE_WOOD_POS.x, wy, BRIDGE_WOOD_POS.y), 0.418, 1.0, Cat::Building, vm, true);
    // lake pier
    place(commands, libs, assets, coll, "bridge_wood", vec3(62.0, WATER_Y + 0.55, 258.0), -std::f32::consts::FRAC_PI_2, 1.0, Cat::Building, vm, true);

    // ------------------------------------------------------------------ Howling Ridge camp
    let cc = CAMP.pos;
    let cy = CAMP.flat.unwrap();
    for i in 0..6 {
        let a = i as f32 / 6.0 * std::f32::consts::TAU + 0.3;
        let p = cc + vec2(a.cos(), a.sin()) * 16.0;
        put!("tent", p, face(p, cc), 1.0, Cat::Building, cy);
    }
    put!("campfire", cc, 0.0, 1.0, Cat::Prop, cy);
    lights.0.push(vec3(cc.x, cy + 1.0, cc.y));
    for a in [0.8f32, 3.9] {
        let p = cc + vec2(a.cos(), a.sin()) * 27.0;
        put!("watchtower", p, a, 1.0, Cat::Building, cy);
    }
    palisade_ring(commands, libs, assets, coll, terrain, cc, 31.0, &[std::f32::consts::PI], 0.42, vm);
    put!("crate", CAMP_CHEST_POS, 0.4, 1.35, Cat::Prop, cy);
    commands.spawn((
        Transform::from_translation(vec3(CAMP_CHEST_POS.x, cy + 0.8, CAMP_CHEST_POS.y)),
        Interactable { kind: InteractKind::Story("camp_chest".into()), label: "Search the loot chest".into(), radius: 2.8 },
    ));
    for i in 0..8 {
        let a = i as f32 * 0.8 + 0.2;
        let p = cc + vec2(a.cos(), a.sin()) * rng.gen_range(6.0..11.0);
        put!(["barrel", "crate", "rack", "pots"][i % 4], p, a, 1.0, Cat::Prop, cy);
    }
    put!("cart", cc + vec2(-20.0, 8.0), 0.4, 1.0, Cat::Prop, cy);

    // ------------------------------------------------------------------ Tuskgate Fortress
    let fc = FORTRESS.pos;
    let fy = FORTRESS.flat.unwrap();
    palisade_ring(commands, libs, assets, coll, terrain, fc, 44.0, &[std::f32::consts::PI, -std::f32::consts::FRAC_PI_2], 0.3, vm);
    put!("gate", fc + vec2(-44.0, 0.0), std::f32::consts::FRAC_PI_2, 1.2, Cat::Building, fy);
    put!("gate", fc + vec2(0.0, -44.0), 0.0, 1.2, Cat::Building, fy);
    for k in 0..4 {
        let a = std::f32::consts::FRAC_PI_4 + k as f32 * std::f32::consts::FRAC_PI_2;
        put!("watchtower", fc + vec2(a.cos(), a.sin()) * 39.0, a, 1.1, Cat::Building, fy);
    }
    for k in 0..5 {
        let a = 0.5 + k as f32 * 1.15;
        let p = fc + vec2(a.cos(), a.sin()) * 30.0;
        put!("tent", p, face(p, fc), 1.0, Cat::Building, fy);
    }
    for p in [fc + vec2(-22.0, 20.0), fc + vec2(20.0, -20.0)] {
        put!("campfire", p, 0.0, 1.2, Cat::Prop, fy);
        lights.0.push(vec3(p.x, fy + 1.0, p.y));
    }
    for i in 0..6 {
        let p = fc + vec2(-8.0 + i as f32 * 3.2, 24.0 + (i % 2) as f32 * 1.5);
        put!(["rack", "crate", "barrel"][i % 3], p, 0.0, 1.0, Cat::Prop, fy);
    }

    // ------------------------------------------------------------------ Old Watchtower ruins
    put!("watchtower", vec2(272.0, -288.0), 0.3, 1.2, Cat::Building);
    put!("palisade", vec2(256.0, -310.0), 0.9, 1.0, Cat::Prop);
    put!("palisade", vec2(280.0, -312.0), -0.6, 1.0, Cat::Prop);
    put!("campfire", vec2(262.0, -300.0), 0.0, 1.0, Cat::Prop);

    // ------------------------------------------------------------------ shrines
    for (i, (p, name)) in SHRINES.iter().enumerate() {
        let y = base_y(terrain, *p, 1.2);
        place(commands, libs, assets, coll, "shrine", vec3(p.x, y, p.y), face(*p, VILLAGE.pos), 1.0, Cat::Building, vm, true);
        commands.spawn((
            Name::new(*name),
            Transform::from_translation(vec3(p.x, y + 1.0, p.y)),
            Interactable { kind: InteractKind::Shrine(i as u32), label: format!("Meditate at {name}"), radius: 3.2 },
        ));
        lights.0.push(vec3(p.x, y + 1.6, p.y));
        occupied.push((*p, 4.0));
    }

    // ------------------------------------------------------------------ karst towers
    for (i, (p, s)) in KARST.iter().enumerate() {
        let key = ["karst0", "karst1", "karst2"][i % 3];
        let y = base_y(terrain, *p, 6.0 * s) - 2.0;
        place(commands, libs, assets, coll, key, vec3(p.x, y, p.y), i as f32 * 1.7, *s, Cat::Karst, vm, false);
        coll.add(crate::physics::Shape::Cyl { c: vec3(p.x, y + 30.0 * s, p.y), r: 9.0 * s, h: 30.0 * s });
        occupied.push((*p, 12.0 * s));
    }
    // small pillars in the stone forest
    let mut placed = 0;
    while placed < 26 {
        let a = rng.gen_range(0.0..std::f32::consts::TAU);
        let r = rng.gen_range(18.0..105.0f32);
        let p = STONE_FOREST.pos + vec2(a.cos(), a.sin()) * r;
        if p.distance(vec2(-343.0, 335.0)) < 22.0 || polyline_dist_any_road(p) < 8.0 {
            continue;
        }
        let s = rng.gen_range(0.12..0.3);
        let y = base_y(terrain, p, 5.0 * s) - 0.5;
        let key = ["karst0", "karst1", "karst2"][placed % 3];
        place(commands, libs, assets, coll, key, vec3(p.x, y, p.y), a * 3.0, s, Cat::Karst, vm, false);
        coll.add(crate::physics::Shape::Cyl { c: vec3(p.x, y + 30.0 * s, p.y), r: 8.0 * s, h: 30.0 * s });
        occupied.push((p, 9.0 * s));
        placed += 1;
    }

    let _ = quest;
    // ------------------------------------------------------------------ training posts
    let dummy_mat = materials.add(StandardMaterial { base_color: Color::srgb(0.55, 0.38, 0.2), perceptual_roughness: 0.8, ..default() });
    let _ = dummy_mat;
    for p in DUMMY_POS.iter() {
        spawn_dummy(commands, libs, vec3(p.x, my, p.y), false);
    }
    spawn_dummy(commands, libs, vec3(HEAVY_DUMMY_POS.x, my, HEAVY_DUMMY_POS.y), true);

    // ------------------------------------------------------------------ vegetation scatter
    scatter_vegetation(commands, libs, assets, terrain, coll, vm, &occupied);
    lights
}

fn palisade_ring(
    commands: &mut Commands,
    libs: &Libraries,
    assets: &GameAssets,
    coll: &mut CollisionWorld,
    terrain: &Terrain,
    c: Vec2,
    r: f32,
    gaps: &[f32],
    gap_half: f32,
    vm: f32,
) {
    let n = ((std::f32::consts::TAU * r) / 5.8).ceil() as usize;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::PI;
        if gaps.iter().any(|g| {
            let mut d = a - g;
            while d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            }
            while d < -std::f32::consts::PI {
                d += std::f32::consts::TAU;
            }
            d.abs() < gap_half
        }) {
            continue;
        }
        let p = c + vec2(a.cos(), a.sin()) * r;
        let yaw = (-a.cos()).atan2(-a.sin());
        let y = base_y(terrain, p, 3.0) - 0.2;
        place(commands, libs, assets, coll, "palisade", vec3(p.x, y, p.y), yaw, 1.0, Cat::Building, vm, true);
    }
}

/// Collectibles are per play session (scoped to InGame): spawned on entering the game, minus those already taken.
pub fn spawn_collectibles(commands: &mut Commands, libs: &Libraries, terrain: &Terrain, quest: &Quest) {
    for (i, p) in LOTUSES.iter().enumerate() {
        if quest.lotuses.contains(&(i as u32)) {
            continue;
        }
        let y = terrain.height(p.x, p.y).max(WATER_Y) + 0.9;
        spawn_pickup(commands, libs, "collectible", vec3(p.x, y, p.y), PickupKind::Lotus, i as u32);
    }
}

pub fn spawn_pickup(commands: &mut Commands, libs: &Libraries, key: &str, pos: Vec3, kind: PickupKind, id: u32) -> Entity {
    let root = commands
        .spawn((Name::new(format!("{kind:?} {id}")), Transform::from_translation(pos), Visibility::default(), Pickup { kind, id }, StateScoped(crate::AppState::InGame)))
        .id();
    if let Some(parts) = libs.env.get(key) {
        for p in parts.iter().filter(|p| !p.lod1) {
            commands.spawn((
                Mesh3d(p.mesh.clone()),
                MeshMaterial3d(p.material.clone()),
                Transform::default(),
                VisibilityRange { start_margin: 0.0..0.0, end_margin: 125.0..125.0, use_aabb: false },
                NotShadowCaster,
                ChildOf(root),
            ));
        }
    }
    root
}

pub fn spawn_dummy(commands: &mut Commands, libs: &Libraries, pos: Vec3, heavy: bool) -> Entity {
    let scale = if heavy { 1.35 } else { 1.0 };
    let root = commands
        .spawn((
            Name::new(if heavy { "Iron-wood post" } else { "Training post" }),
            Transform::from_translation(pos),
            Visibility::default(),
            Dummy { heavy, wobble: 0.0, wobble_dir: Vec3::X, base_rot: Quat::IDENTITY },
            Body { mass: 1000.0, gravity: 0.0, ..Body::new(0.35 * scale, 2.0, 1000.0) },
            Team::Enemy,
            crate::combat::Health::new(1.0e6),
        ))
        .id();
    if let Some(parts) = libs.env.get("dummy") {
        for p in parts.iter().filter(|p| !p.lod1) {
            commands.spawn((Mesh3d(p.mesh.clone()), MeshMaterial3d(p.material.clone()), Transform::from_scale(Vec3::splat(scale)), ChildOf(root)));
        }
    }
    root
}

/// Training posts react to hits (wobble) and report to the quest.
pub fn dummy_hits(
    time: Res<Time>,
    mut hits: EventReader<HitEvent>,
    mut q: Query<(Entity, &mut Dummy, &mut Transform, &mut Body)>,
    mut struck: EventWriter<DummyStruck>,
    mut sfx: EventWriter<SfxEvent>,
    mut vfx: EventWriter<crate::vfx::VfxEvent>,
    mut shake: EventWriter<crate::combat::Shake>,
) {
    for h in hits.read() {
        if let Ok((e, mut d, _, _)) = q.get_mut(h.victim) {
            let heavy = matches!(h.attack.kind, crate::combat::HitKind::Heavy | crate::combat::HitKind::Knockdown);
            d.wobble = if heavy { 1.0 } else { 0.55 };
            d.wobble_dir = h.dir;
            sfx.write(SfxEvent::at(Sfx::HitWood, h.point));
            vfx.write(crate::vfx::VfxEvent { kind: crate::vfx::VfxKind::WoodChips, pos: h.point, dir: h.dir, scale: if heavy { 1.5 } else { 0.8 } });
            if heavy {
                shake.write(crate::combat::Shake(0.3));
            }
            if !d.heavy || heavy {
                struck.write(DummyStruck { dummy: e, heavy: heavy && d.heavy });
            }
        }
    }
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (_, mut d, mut tf, mut b) in q.iter_mut() {
        b.vel = Vec3::ZERO;
        b.impulse = Vec3::ZERO;
        d.wobble = (d.wobble - dt * 0.9).max(0.0);
        let axis = Vec3::new(d.wobble_dir.z, 0.0, -d.wobble_dir.x).normalize_or_zero();
        let ang = d.wobble * 0.35 * (t * 14.0).sin();
        tf.rotation = if axis != Vec3::ZERO { Quat::from_axis_angle(axis, ang) } else { Quat::IDENTITY };
    }
}

/// Scroll pickups, chest and bell props appear/disappear with story progress.
pub fn story_props(
    mut commands: Commands,
    libs: Res<Libraries>,
    terrain: Option<Res<Terrain>>,
    quest: Res<Quest>,
    props: Query<(Entity, &StoryProp)>,
    scrolls: Query<&Pickup>,
) {
    let Some(terrain) = terrain else { return };
    if !quest.is_changed() {
        return;
    }
    let have: HashSet<&str> = props.iter().map(|(_, s)| s.0).collect();
    // scrolls during mission 3
    if quest.mission == 2 {
        for (i, (p, _)) in SCROLLS.iter().enumerate() {
            let exists = scrolls.iter().any(|s| s.kind == PickupKind::Scroll && s.id == i as u32);
            if !quest.scrolls[i] && !exists {
                let y = terrain.height(p.x, p.y) + 1.0;
                spawn_pickup(&mut commands, &libs, "scroll", vec3(p.x, y, p.y), PickupKind::Scroll, i as u32);
            }
        }
    }
    let want_boss_bell = quest.mission == 5 && !quest.has_bell;
    let want_tower_bell = quest.has_bell || quest.mission >= 6;
    let mut ensure = |id: &'static str, want: bool, pos: Vec3, interact: Option<(&str, &str)>| {
        if want && !have.contains(id) {
            let root = commands
                .spawn((Name::new(id), Transform::from_translation(pos), Visibility::default(), StoryProp(id), StateScoped(crate::AppState::InGame)))
                .id();
            if let Some(parts) = libs.env.get("relic_bell") {
                for p in parts.iter().filter(|p| !p.lod1) {
                    commands.spawn((Mesh3d(p.mesh.clone()), MeshMaterial3d(p.material.clone()), Transform::default(), ChildOf(root)));
                }
            }
            if let Some((sid, label)) = interact {
                commands.entity(root).insert(Interactable { kind: InteractKind::Story(sid.into()), label: label.into(), radius: 3.5 });
            }
        } else if !want && have.contains(id) {
            for (e, s) in props.iter() {
                if s.0 == id {
                    commands.entity(e).despawn();
                }
            }
        }
    };
    let fy = FORTRESS.flat.unwrap();
    ensure("boss_bell_prop", want_boss_bell, vec3(BOSS_BELL_POS.x, fy + 0.6, BOSS_BELL_POS.y), Some(("boss_bell", "Take the Lotus Bell")));
    let my = MONASTERY.flat.unwrap();
    ensure("tower_bell_prop", want_tower_bell, vec3(BELL_TOWER_POS.x, my + 3.3, BELL_TOWER_POS.y), Some(("ring_bell", "Ring the Lotus Bell")));
}

fn scatter_vegetation(
    commands: &mut Commands,
    libs: &Libraries,
    assets: &GameAssets,
    terrain: &Terrain,
    coll: &mut CollisionWorld,
    vm: f32,
    occupied: &[(Vec2, f32)],
) {
    let mut rng = SmallRng::seed_from_u64(77);
    let step = 8.5f32;
    let n = (WORLD_HALF * 2.0 / step) as i32;
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for gz in 0..n {
        for gx in 0..n {
            let x = -WORLD_HALF + (gx as f32 + rng.gen_range(0.1..0.9)) * step;
            let z = -WORLD_HALF + (gz as f32 + rng.gen_range(0.1..0.9)) * step;
            let p = vec2(x, z);
            let r = p.length();
            if r > 500.0 {
                continue;
            }
            let h = terrain.height(x, z);
            if h < WATER_Y + 0.5 {
                continue;
            }
            let slope = terrain.slope(x, z);
            if slope > 0.95 {
                continue;
            }
            // exclusions
            if SITES.iter().any(|s| s.flat.is_some() && p.distance(s.pos) < s.radius * 0.98) {
                continue;
            }
            if polyline_dist_any_road(p) < 5.5 {
                continue;
            }
            let (_, st, sd) = stair_param(p);
            if st > 0.0 && st < 1.0 && sd < 9.0 {
                continue;
            }
            if occupied.iter().any(|(c, rr)| p.distance(*c) < *rr + 2.0) {
                continue;
            }
            if p.distance(vec2(-312.0, 20.0)) < 18.0 || p.distance(vec2(-343.0, 335.0)) < 20.0 || p.distance(vec2(-79.0, 60.0)) < 18.0 {
                continue; // story clearings / bridge
            }
            let (rd, _, _) = polyline_dist(p, &RIVER);
            let dl = p.distance(LAKE.pos);
            let db = p.distance(BAMBOO.pos);
            let forest = fbm(x * 0.012, z * 0.012, 3, 91);
            let rim = smoothstep(330.0, 460.0, r);
            let roll: f32 = rng.gen();
            let pick: Option<(&str, f32, Cat)> = if db < BAMBOO.radius && roll < 0.85 * (1.0 - smoothstep(BAMBOO.radius * 0.7, BAMBOO.radius, db)) + 0.1 {
                Some((if rng.gen_bool(0.5) { "bamboo0" } else { "bamboo1" }, rng.gen_range(0.85..1.3), Cat::Bamboo))
            } else if rd > 9.0 && rd < 22.0 && roll < 0.35 {
                Some(("tree_willow0", rng.gen_range(0.85..1.2), Cat::Tree))
            } else if dl > LAKE.radius * 0.95 && dl < LAKE.radius * 1.7 && roll < 0.3 {
                Some((if rng.gen_bool(0.5) { "tree_blossom0" } else { "tree_blossom1" }, rng.gen_range(0.8..1.15), Cat::Tree))
            } else if (h > 45.0 || rim > 0.2) && roll < 0.45 * (1.0 - smoothstep(150.0, 200.0, h)) {
                Some((if rng.gen_bool(0.5) { "tree_pine0" } else { "tree_pine1" }, rng.gen_range(0.9..1.5), Cat::Tree))
            } else if forest > 0.12 && roll < 0.55 {
                Some((if rng.gen_bool(0.5) { "tree_round0" } else { "tree_round1" }, rng.gen_range(0.85..1.35), Cat::Tree))
            } else if roll < 0.035 {
                Some((if rng.gen_bool(0.6) { "tree_round0" } else { "tree_blossom1" }, rng.gen_range(0.8..1.2), Cat::Tree))
            } else if roll < 0.075 + slope * 0.06 {
                Some((["rock0", "rock1", "rock2"][rng.gen_range(0..3)], rng.gen_range(0.6..1.8), Cat::Rock))
            } else {
                None
            };
            if let Some((key, s, cat)) = pick {
                let y = terrain.height(x, z) - 0.15 * s;
                place(commands, libs, assets, coll, key, vec3(x, y, z), rng.gen_range(0.0..std::f32::consts::TAU), s, cat, vm, cat != Cat::Bamboo || rng.gen_bool(0.5));
                *counts.entry(key).or_default() += 1;
            }
        }
    }
    let total: u32 = counts.values().sum();
    info!("vegetation scatter: {total} instances {counts:?}");
}

/// Visual stone steps along the Cloudstep stair.
fn stair_mesh(terrain: &Terrain) -> Mesh {
    let _ = terrain;
    let mut pos: Vec<[f32; 3]> = vec![];
    let mut nor: Vec<[f32; 3]> = vec![];
    let mut col: Vec<[f32; 4]> = vec![];
    let mut idx: Vec<u32> = vec![];
    let len = STAIR_BOTTOM.distance(STAIR_TOP);
    let dir = (STAIR_TOP - STAIR_BOTTOM).normalize();
    let perp = vec2(-dir.y, dir.x);
    let rise_total = MONASTERY.flat.unwrap() - (VILLAGE.flat.unwrap() + 0.3);
    let step_h = 0.24;
    let steps = (rise_total / step_h).round() as usize;
    let depth = len / steps as f32;
    let mut add_box = |c: Vec3, hx: Vec2, hz: Vec2, hy: f32, color: [f32; 3]| {
        // oriented box with axes hx (width), hz (depth) in XZ
        let corners = |sx: f32, sy: f32, sz: f32| -> Vec3 { c + vec3(hx.x * sx + hz.x * sz, hy * sy, hx.y * sx + hz.y * sz) };
        let faces: [([f32; 3], [(f32, f32, f32); 4]); 5] = [
            ([0.0, 1.0, 0.0], [(-1.0, 1.0, -1.0), (1.0, 1.0, -1.0), (1.0, 1.0, 1.0), (-1.0, 1.0, 1.0)]),
            ([0.0, 0.0, 0.0], [(-1.0, -1.0, -1.0), (1.0, -1.0, -1.0), (1.0, 1.0, -1.0), (-1.0, 1.0, -1.0)]),
            ([0.0, 0.0, 0.0], [(1.0, -1.0, 1.0), (-1.0, -1.0, 1.0), (-1.0, 1.0, 1.0), (1.0, 1.0, 1.0)]),
            ([0.0, 0.0, 0.0], [(-1.0, -1.0, 1.0), (-1.0, -1.0, -1.0), (-1.0, 1.0, -1.0), (-1.0, 1.0, 1.0)]),
            ([0.0, 0.0, 0.0], [(1.0, -1.0, -1.0), (1.0, -1.0, 1.0), (1.0, 1.0, 1.0), (1.0, 1.0, -1.0)]),
        ];
        for (_n, quad) in faces.iter() {
            let base = pos.len() as u32;
            let vs: Vec<Vec3> = quad.iter().map(|(a, b, cc)| corners(*a, *b, *cc)).collect();
            let mut n = (vs[1] - vs[0]).cross(vs[2] - vs[0]).normalize_or_zero();
            let center = vs.iter().copied().sum::<Vec3>() / 4.0;
            if n.dot(center - c) < 0.0 {
                n = -n;
            }
            for v in &vs {
                pos.push(v.to_array());
                nor.push(n.to_array());
                col.push([color[0], color[1], color[2], 1.0]);
            }
            // winding so that the normal points outward (CCW seen from outside)
            let cross = (vs[1] - vs[0]).cross(vs[2] - vs[0]);
            if cross.dot(n) > 0.0 {
                idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            } else {
                idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            }
        }
    };
    let base_h = VILLAGE.flat.unwrap() + 0.3;
    for s in 0..steps {
        let t0 = s as f32 / steps as f32;
        let c2 = STAIR_BOTTOM + dir * (len * t0 + depth * 0.5);
        let top = base_h + (s as f32 + 1.0) * step_h - step_h * 0.5;
        let shade = 0.9 + 0.1 * ((s * 7919) % 13) as f32 / 13.0;
        let col = [0.5 * shade, 0.47 * shade, 0.42 * shade];
        add_box(vec3(c2.x, top - 0.6, c2.y), perp * STAIR_HALF_WIDTH, dir * (depth * 0.5 + 0.02), 0.6, col);
        // balustrade blocks every 4 steps
        if s % 4 == 0 {
            for side in [-1.0f32, 1.0] {
                let b = c2 + perp * side * (STAIR_HALF_WIDTH + 0.25);
                add_box(vec3(b.x, top + 0.2, b.y), perp * 0.22, dir * (depth * 2.0 + 0.05), 0.75, [0.42, 0.4, 0.37]);
            }
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
    mesh
}

// ----------------------------------------------------------------------------------------- grass ring
#[derive(Component)]
pub struct GrassCell(pub (i32, i32));

#[derive(Resource, Default)]
pub struct GrassState {
    pub cells: HashMap<(i32, i32), Vec<Entity>>,
}

const GRASS_CELL: f32 = 8.0;

pub fn stream_grass(
    mut commands: Commands,
    libs: Res<Libraries>,
    terrain: Option<Res<Terrain>>,
    settings: Res<Settings>,
    mut state: ResMut<GrassState>,
    cam: Query<&GlobalTransform, With<crate::camera::MainCamera>>,
) {
    let Some(terrain) = terrain else { return };
    let Ok(ct) = cam.single() else { return };
    let per_cell = [0usize, 3, 6, 10][settings.grass.min(3) as usize];
    let radius = 34.0 * settings.view_mult().min(1.2);
    let c = ct.translation();
    let (cx, cz) = ((c.x / GRASS_CELL).floor() as i32, (c.z / GRASS_CELL).floor() as i32);
    let rc = (radius / GRASS_CELL).ceil() as i32;
    let mut want = HashSet::new();
    if per_cell > 0 {
        for dz in -rc..=rc {
            for dx in -rc..=rc {
                let k = (cx + dx, cz + dz);
                let center = vec2((k.0 as f32 + 0.5) * GRASS_CELL, (k.1 as f32 + 0.5) * GRASS_CELL);
                if center.distance(vec2(c.x, c.z)) <= radius {
                    want.insert(k);
                }
            }
        }
    }
    // despawn cells out of range
    let old: Vec<(i32, i32)> = state.cells.keys().copied().filter(|k| !want.contains(k)).collect();
    for k in old {
        if let Some(es) = state.cells.remove(&k) {
            for e in es {
                commands.entity(e).despawn();
            }
        }
    }
    let mut budget = 6; // cells spawned per frame
    for k in want {
        if state.cells.contains_key(&k) || budget == 0 {
            continue;
        }
        budget -= 1;
        let mut ents = vec![];
        let mut rng = SmallRng::seed_from_u64(((k.0 as i64 * 73856093) ^ (k.1 as i64 * 19349663)) as u64);
        for _ in 0..per_cell {
            let x = (k.0 as f32 + rng.gen::<f32>()) * GRASS_CELL;
            let z = (k.1 as f32 + rng.gen::<f32>()) * GRASS_CELL;
            let p = vec2(x, z);
            let h = terrain.height(x, z);
            if h < WATER_Y + 0.4 || terrain.slope(x, z) > 0.7 || polyline_dist_any_road(p) < 3.5 {
                continue;
            }
            if p.distance(VILLAGE.pos) < VILLAGE.radius * 0.55 || p.distance(MONASTERY.pos) < MONASTERY.radius * 0.8 || p.distance(CAMP.pos) < CAMP.radius * 0.8 {
                continue;
            }
            let (_, st, sd) = stair_param(p);
            if st > 0.0 && st < 1.0 && sd < 5.0 {
                continue;
            }
            let key = ["grass0", "grass1", "grass2"][rng.gen_range(0..3)];
            if let Some(parts) = libs.env.get(key) {
                let s = rng.gen_range(0.7..1.3);
                let tf = Transform::from_translation(vec3(x, h - 0.05, z)).with_rotation(Quat::from_rotation_y(rng.gen_range(0.0..6.28))).with_scale(Vec3::splat(s));
                for part in parts.iter().filter(|p| !p.lod1) {
                    ents.push(
                        commands
                            .spawn((
                                Mesh3d(part.mesh.clone()),
                                MeshMaterial3d(part.material.clone()),
                                tf,
                                NotShadowCaster,
                                VisibilityRange { start_margin: 0.0..0.0, end_margin: radius..radius, use_aabb: false },
                                GrassCell(k),
                            ))
                            .id(),
                    );
                }
            }
        }
        state.cells.insert(k, ents);
    }
}

// ----------------------------------------------------------------------------------------- lantern lights
#[derive(Component)]
pub struct LanternLight;

pub fn lantern_lights(
    mut commands: Commands,
    spots: Option<Res<LightSpots>>,
    tod: Res<crate::sky::TimeOfDay>,
    cam: Query<&GlobalTransform, With<crate::camera::MainCamera>>,
    mut lights: Query<(Entity, &mut Transform, &mut PointLight), With<LanternLight>>,
    mut timer: Local<f32>,
    time: Res<Time<Real>>,
) {
    let Some(spots) = spots else { return };
    let Ok(ct) = cam.single() else { return };
    *timer -= time.delta_secs();
    let night = tod.night_factor();
    let count = lights.iter().count();
    if count == 0 {
        for _ in 0..8 {
            commands.spawn((
                PointLight { color: Color::srgb(1.0, 0.62, 0.3), intensity: 0.0, range: 14.0, radius: 0.2, shadows_enabled: false, ..default() },
                Transform::default(),
                LanternLight,
            ));
        }
        return;
    }
    if *timer > 0.0 {
        // just fade intensity
        for (_, _, mut l) in lights.iter_mut() {
            l.intensity = 90_000.0 * night;
        }
        return;
    }
    *timer = 0.5;
    let c = ct.translation();
    let mut near: Vec<&Vec3> = spots.0.iter().filter(|p| p.distance(c) < 70.0).collect();
    near.sort_by(|a, b| a.distance(c).partial_cmp(&b.distance(c)).unwrap());
    for (i, (_, mut tf, mut l)) in lights.iter_mut().enumerate() {
        if let Some(p) = near.get(i) {
            tf.translation = **p;
            l.intensity = 90_000.0 * night;
        } else {
            l.intensity = 0.0;
        }
    }
}
