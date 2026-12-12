//! Hand-authored world layout for the Misty Valley: landmark positions, roads, river, spawn groups,
//! collectibles. Shared by terrain generation, prop placement, quests and the world map.
//!
//! Coordinates: Bevy world space, metres. +X = east, -Z = north, +Y = up.

use bevy::math::{vec2, Vec2};

pub const WORLD_HALF: f32 = 600.0;
pub const WATER_Y: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub id: &'static str,
    pub name: &'static str,
    pub pos: Vec2,
    pub radius: f32,
    /// Flattened plateau height (None = natural terrain).
    pub flat: Option<f32>,
}

pub const VILLAGE: Site = Site { id: "village", name: "Willowbrook Village", pos: vec2(20.0, 60.0), radius: 72.0, flat: Some(9.0) };
pub const MONASTERY: Site = Site { id: "monastery", name: "Cloudstep Monastery", pos: vec2(30.0, -362.0), radius: 64.0, flat: Some(78.0) };
pub const BAMBOO: Site = Site { id: "bamboo", name: "Whispering Bamboo", pos: vec2(-300.0, 20.0), radius: 140.0, flat: None };
pub const CAMP: Site = Site { id: "camp", name: "Howling Ridge Camp", pos: vec2(330.0, -40.0), radius: 42.0, flat: Some(27.0) };
pub const FORTRESS: Site = Site { id: "fortress", name: "Tuskgate Fortress", pos: vec2(320.0, 330.0), radius: 58.0, flat: Some(14.0) };
pub const LAKE: Site = Site { id: "lake", name: "Mirror Lake", pos: vec2(70.0, 320.0), radius: 74.0, flat: None };
pub const ISLAND: Site = Site { id: "island", name: "Lotus Isle", pos: vec2(88.0, 332.0), radius: 15.0, flat: Some(3.4) };
pub const STONE_FOREST: Site = Site { id: "stone_forest", name: "Stone Forest", pos: vec2(-330.0, 335.0), radius: 110.0, flat: None };
pub const WATCHTOWER: Site = Site { id: "watchtower", name: "Old Watchtower", pos: vec2(262.0, -300.0), radius: 30.0, flat: Some(34.0) };
pub const FARMS: Site = Site { id: "farms", name: "Terrace Farms", pos: vec2(160.0, 90.0), radius: 55.0, flat: None };
pub const WATERFALL: Site = Site { id: "waterfall", name: "Silver Thread Falls", pos: vec2(-128.0, -330.0), radius: 30.0, flat: None };
pub const BRIDGE_W: Site = Site { id: "stone_bridge", name: "Stone Bridge", pos: vec2(-79.0, 60.0), radius: 22.0, flat: None };

pub const SITES: [Site; 12] = [VILLAGE, MONASTERY, BAMBOO, CAMP, FORTRESS, LAKE, ISLAND, STONE_FOREST, WATCHTOWER, FARMS, WATERFALL, BRIDGE_W];

/// River centre line, from the falls down to Mirror Lake.
pub const RIVER: [Vec2; 10] = [
    vec2(-150.0, -440.0),
    vec2(-128.0, -330.0),
    vec2(-110.0, -240.0),
    vec2(-92.0, -150.0),
    vec2(-82.0, -60.0),
    vec2(-79.0, 20.0),
    vec2(-70.0, 100.0),
    vec2(-38.0, 172.0),
    vec2(10.0, 232.0),
    vec2(48.0, 270.0),
];
pub const RIVER_HALF_WIDTH: f32 = 8.5;

/// Monastery stair: bottom (village side) -> top (monastery gate).
pub const STAIR_BOTTOM: Vec2 = vec2(24.0, -14.0);
pub const STAIR_TOP: Vec2 = vec2(30.0, -298.0);
pub const STAIR_HALF_WIDTH: f32 = 3.2;

/// Dirt roads (polylines). Purely cosmetic + slight flattening.
pub const ROADS: &[&[Vec2]] = &[
    // village west gate -> stone bridge -> bamboo forest
    &[vec2(-44.0, 60.0), vec2(-79.0, 60.0), vec2(-130.0, 52.0), vec2(-200.0, 40.0), vec2(-260.0, 25.0), vec2(-300.0, 15.0)],
    // village east -> farms -> ridge camp
    &[vec2(84.0, 62.0), vec2(150.0, 78.0), vec2(220.0, 40.0), vec2(270.0, -10.0), vec2(305.0, -38.0)],
    // village south -> lake north shore -> fortress
    &[vec2(22.0, 128.0), vec2(36.0, 190.0), vec2(120.0, 230.0), vec2(170.0, 260.0), vec2(220.0, 300.0), vec2(266.0, 326.0)],
    // village south-west -> wooden bridge -> stone forest
    &[vec2(4.0, 126.0), vec2(-38.0, 172.0), vec2(-100.0, 215.0), vec2(-180.0, 262.0), vec2(-270.0, 320.0)],
    // camp -> old watchtower
    &[vec2(330.0, -78.0), vec2(318.0, -160.0), vec2(292.0, -240.0), vec2(266.0, -282.0)],
    // camp -> fortress north gate
    &[vec2(342.0, 0.0), vec2(360.0, 100.0), vec2(350.0, 200.0), vec2(326.0, 270.0)],
    // stair bottom -> village
    &[vec2(24.0, -14.0), vec2(22.0, 0.0)],
    // waterfall trail
    &[vec2(-79.0, 20.0), vec2(-100.0, -100.0), vec2(-118.0, -230.0), vec2(-122.0, -300.0)],
];
pub const ROAD_HALF_WIDTH: f32 = 2.6;

/// Wooden bridge over the river on the stone-forest road.
pub const BRIDGE_WOOD_POS: Vec2 = vec2(-38.0, 172.0);

/// Karst limestone towers (position, scale).
pub const KARST: &[(Vec2, f32)] = &[
    (vec2(-340.0, 300.0), 1.0),
    (vec2(-300.0, 380.0), 0.8),
    (vec2(-390.0, 360.0), 1.2),
    (vec2(-260.0, 350.0), 0.7),
    (vec2(-360.0, 240.0), 0.9),
    (vec2(-420.0, 300.0), 1.1),
    (vec2(-230.0, 410.0), 1.0),
    (vec2(-450.0, 180.0), 1.3),
    (vec2(-150.0, 420.0), 1.0),
    (vec2(150.0, 450.0), 1.2),
    (vec2(450.0, 150.0), 1.25),
    (vec2(470.0, -150.0), 1.3),
    (vec2(-470.0, -120.0), 1.2),
    (vec2(-200.0, -420.0), 1.1),
    (vec2(200.0, -440.0), 1.2),
    (vec2(-60.0, 300.0), 0.6),
    (vec2(220.0, 200.0), 0.55),
    (vec2(-180.0, -200.0), 0.6),
    (vec2(400.0, 420.0), 1.1),
    (vec2(-430.0, 450.0), 1.2),
];

/// Meditation shrines (+health / +chi, fast-travel points).
pub const SHRINES: [(Vec2, &str); 7] = [
    (vec2(20.0, 40.0), "Willowbrook Shrine"),
    (vec2(42.0, -346.0), "Monastery Shrine"),
    (vec2(-306.0, 2.0), "Bamboo Shrine"),
    (vec2(-336.0, 352.0), "Stone Forest Shrine"),
    (vec2(90.0, 334.0), "Lotus Isle Shrine"),
    (vec2(250.0, -292.0), "Watchtower Shrine"),
    (vec2(-118.0, -300.0), "Falls Shrine"),
];

/// 24 Jade Lotus collectibles.
pub const LOTUSES: [Vec2; 24] = [
    vec2(-8.0, 92.0),
    vec2(58.0, 30.0),
    vec2(26.0, -150.0),
    vec2(6.0, -392.0),
    vec2(70.0, -380.0),
    vec2(-124.0, -322.0),
    vec2(-96.0, -150.0),
    vec2(-240.0, -30.0),
    vec2(-350.0, 60.0),
    vec2(-280.0, 110.0),
    vec2(-180.0, 262.0),
    vec2(-372.0, 330.0),
    vec2(-300.0, 290.0),
    vec2(30.0, 280.0),
    vec2(94.0, 326.0),
    vec2(140.0, 360.0),
    vec2(200.0, 160.0),
    vec2(170.0, 60.0),
    vec2(250.0, 10.0),
    vec2(356.0, -50.0),
    vec2(300.0, -200.0),
    vec2(276.0, -310.0),
    vec2(360.0, 120.0),
    vec2(280.0, 360.0),
];

/// Bamboo Fist scrolls: (pos, name, technique).
pub const SCROLLS: [(Vec2, &str); 3] = [
    (vec2(-318.0, 30.0), "Scroll of Wind"),
    (vec2(-350.0, 318.0), "Scroll of Thunder"),
    (vec2(268.0, -306.0), "Scroll of the Mountain"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    Wolf,
    Scout,
    Boar,
    IronTusk,
}

impl EnemyKind {
    pub fn model(self) -> &'static str {
        match self {
            EnemyKind::Wolf => "wolf",
            EnemyKind::Scout => "wolf_scout",
            EnemyKind::Boar => "boar",
            EnemyKind::IronTusk => "iron_tusk",
        }
    }
    pub fn display(self) -> &'static str {
        match self {
            EnemyKind::Wolf => "Wolf Bandit",
            EnemyKind::Scout => "Wolf Scout",
            EnemyKind::Boar => "Boar Brute",
            EnemyKind::IronTusk => "Iron Tusk",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpawnGroup {
    pub id: &'static str,
    pub center: Vec2,
    pub spread: f32,
    pub members: &'static [EnemyKind],
    /// Spawned only when a mission asks for it.
    pub scripted: bool,
    /// Roaming groups respawn after they were cleared and the player left.
    pub respawn: bool,
}

use EnemyKind::*;
pub const GROUPS: &[SpawnGroup] = &[
    SpawnGroup { id: "village_raid", center: vec2(22.0, 62.0), spread: 9.0, members: &[Wolf, Wolf, Wolf, Scout], scripted: true, respawn: false },
    SpawnGroup { id: "bamboo_guard", center: vec2(-312.0, 26.0), spread: 10.0, members: &[Wolf, Wolf, Scout, Wolf], scripted: true, respawn: false },
    SpawnGroup { id: "stone_guard", center: vec2(-344.0, 318.0), spread: 10.0, members: &[Boar, Wolf, Wolf, Scout], scripted: true, respawn: false },
    SpawnGroup { id: "tower_guard", center: vec2(264.0, -298.0), spread: 9.0, members: &[Scout, Scout, Wolf, Wolf], scripted: true, respawn: false },
    SpawnGroup { id: "ambush_1", center: vec2(-96.0, 58.0), spread: 8.0, members: &[Wolf, Wolf, Wolf], scripted: true, respawn: false },
    SpawnGroup { id: "ambush_2", center: vec2(-60.0, 66.0), spread: 8.0, members: &[Scout, Scout, Wolf, Wolf], scripted: true, respawn: false },
    SpawnGroup { id: "ambush_3", center: vec2(-80.0, 48.0), spread: 6.0, members: &[Boar, Wolf, Wolf], scripted: true, respawn: false },
    SpawnGroup { id: "camp", center: vec2(330.0, -40.0), spread: 16.0, members: &[Wolf, Wolf, Wolf, Scout, Scout, Boar, Wolf, Boar], scripted: true, respawn: false },
    SpawnGroup { id: "fort_gate", center: vec2(280.0, 328.0), spread: 10.0, members: &[Wolf, Wolf, Scout, Boar], scripted: true, respawn: false },
    SpawnGroup { id: "boss", center: vec2(322.0, 336.0), spread: 1.0, members: &[IronTusk], scripted: true, respawn: false },
    SpawnGroup { id: "boss_adds", center: vec2(322.0, 316.0), spread: 14.0, members: &[Wolf, Wolf, Scout], scripted: true, respawn: false },
    // roaming patrols for the open world
    SpawnGroup { id: "roam_farms", center: vec2(190.0, 130.0), spread: 8.0, members: &[Wolf, Wolf], scripted: false, respawn: true },
    SpawnGroup { id: "roam_lake", center: vec2(170.0, 270.0), spread: 8.0, members: &[Wolf, Scout], scripted: false, respawn: true },
    SpawnGroup { id: "roam_road", center: vec2(-190.0, 250.0), spread: 8.0, members: &[Wolf, Wolf, Scout], scripted: false, respawn: true },
    SpawnGroup { id: "roam_ridge", center: vec2(300.0, -170.0), spread: 8.0, members: &[Boar, Wolf], scripted: false, respawn: true },
    SpawnGroup { id: "roam_falls", center: vec2(-100.0, -190.0), spread: 8.0, members: &[Wolf, Scout], scripted: false, respawn: true },
    SpawnGroup { id: "roam_east", center: vec2(360.0, 140.0), spread: 8.0, members: &[Wolf, Wolf, Boar], scripted: false, respawn: true },
];

pub fn group(id: &str) -> Option<&'static SpawnGroup> {
    GROUPS.iter().find(|g| g.id == id)
}

/// Distance from p to segment ab, and the parameter t along it.
pub fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    ((a + ab * t - p).length(), t)
}

/// Distance to a polyline plus the (segment index, t) of the nearest point.
pub fn polyline_dist(p: Vec2, pts: &[Vec2]) -> (f32, usize, f32) {
    let mut best = (f32::MAX, 0, 0.0);
    for i in 0..pts.len().saturating_sub(1) {
        let (d, t) = seg_dist(p, pts[i], pts[i + 1]);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    best
}

pub fn site_at(p: Vec2) -> Option<&'static Site> {
    // smallest containing site wins
    SITES.iter().filter(|s| s.pos.distance(p) < s.radius).min_by(|a, b| a.radius.partial_cmp(&b.radius).unwrap())
}
