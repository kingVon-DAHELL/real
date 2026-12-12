//! Asset manifest, loading-state tracking and per-model libraries (animation graphs, env mesh parts).

use crate::config::base_dir;
use crate::physics::ColliderDef;
use bevy::asset::LoadState;
use bevy::gltf::{Gltf, GltfMesh, GltfNode};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

pub const CHARACTERS: [&str; 9] = ["bao", "master_lin", "wolf", "wolf_scout", "boar", "iron_tusk", "villager_rabbit", "villager_pig", "villager_sheep"];

pub const ENV: [&str; 47] = [
    "house_0", "house_1", "house_2", "temple_hall", "pagoda", "gate", "pavilion", "bell_tower", "bridge_stone", "bridge_wood", "crate", "barrel",
    "stall", "dummy", "rack", "stone_lantern", "fence", "cart", "well", "pots", "tent", "palisade", "watchtower", "campfire", "shrine", "relic_bell",
    "collectible", "dumpling", "scroll", "tree_round0", "tree_round1", "tree_pine0", "tree_pine1", "tree_blossom0", "tree_blossom1", "tree_willow0",
    "bamboo0", "bamboo1", "rock0", "rock1", "rock2", "karst0", "karst1", "karst2", "grass0", "grass1", "grass2",
];

pub const MUSIC: [&str; 8] = ["menu", "explore", "village", "monastery", "combat", "boss", "night", "victory"];
pub const SFX: [&str; 44] = [
    "whoosh_light", "whoosh_heavy", "hit_light", "hit_heavy", "hit_wood", "block", "parry", "step_dirt", "step_stone", "land", "jump", "dodge",
    "chi_charge", "spin", "blast", "stomp", "slam", "drum", "howl", "roar", "throw", "knife_hit", "ui_move", "ui_select", "ui_back", "pickup", "lotus",
    "scroll", "quest_start", "quest_complete", "discover", "levelup", "bell", "gong", "hurt", "enemy_hurt", "ko", "splash", "telegraph", "voice_0",
    "voice_1", "voice_2", "voice_3", "voice_4",
];
pub const AMBIENT: [&str; 6] = ["wind", "birds", "crickets", "river", "village", "fire"];

#[derive(Deserialize, Clone, Debug)]
pub struct ClipEvent {
    #[allow(dead_code)]
    pub f: u32,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub bone: Option<String>,
    pub t: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ClipMeta {
    #[allow(dead_code)]
    pub frames: u32,
    pub seconds: f32,
    #[serde(rename = "loop")]
    pub looping: bool,
    #[serde(default)]
    pub events: Vec<ClipEvent>,
}

#[derive(Resource, Default)]
pub struct GameAssets {
    pub chars: HashMap<&'static str, Handle<Gltf>>,
    pub env: HashMap<&'static str, Handle<Gltf>>,
    pub audio: HashMap<String, Handle<AudioSource>>,
    pub font_title: Handle<Font>,
    pub font_body: Handle<Font>,
    pub clip_meta: HashMap<String, HashMap<String, ClipMeta>>,
    pub colliders: HashMap<String, Vec<ColliderDef>>,
    pub errors: Vec<String>,
}

impl GameAssets {
    pub fn untyped(&self) -> Vec<UntypedHandle> {
        let mut v: Vec<UntypedHandle> = vec![];
        v.extend(self.chars.values().map(|h| h.clone().untyped()));
        v.extend(self.env.values().map(|h| h.clone().untyped()));
        v.extend(self.audio.values().map(|h| h.clone().untyped()));
        v.push(self.font_title.clone().untyped());
        v.push(self.font_body.clone().untyped());
        v
    }
    pub fn sfx(&self, name: &str) -> Option<Handle<AudioSource>> {
        self.audio.get(name).cloned()
    }
}

pub fn start_loading(server: &AssetServer) -> GameAssets {
    let mut a = GameAssets::default();
    let root = base_dir().join("assets");
    for c in CHARACTERS {
        a.chars.insert(c, server.load(format!("models/characters/{c}.glb")));
        let p = root.join(format!("models/characters/{c}.clips.json"));
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
            Ok(m) => {
                a.clip_meta.insert(c.to_string(), m);
            }
            Err(e) => a.errors.push(format!("{}: {e}", p.display())),
        }
    }
    for e in ENV {
        a.env.insert(e, server.load(format!("models/env/{e}.glb")));
    }
    let cp = root.join("models/env/colliders.json");
    match std::fs::read_to_string(&cp).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
        Ok(m) => a.colliders = m,
        Err(e) => a.errors.push(format!("{}: {e}", cp.display())),
    }
    for m in MUSIC {
        a.audio.insert(format!("music_{m}"), server.load(format!("audio/music/{m}.ogg")));
    }
    for s in SFX {
        a.audio.insert(s.to_string(), server.load(format!("audio/sfx/{s}.ogg")));
    }
    for s in AMBIENT {
        a.audio.insert(format!("amb_{s}"), server.load(format!("audio/ambient/{s}.ogg")));
    }
    a.font_title = server.load("fonts/title.ttf");
    a.font_body = server.load("fonts/body.ttf");
    a
}

/// Returns (loaded, total, failures).
pub fn progress(server: &AssetServer, a: &GameAssets) -> (usize, usize, Vec<String>) {
    let handles = a.untyped();
    let mut done = 0;
    let mut failed = vec![];
    for h in &handles {
        match server.get_load_state(h.id()) {
            Some(LoadState::Loaded) => {
                if server.is_loaded_with_dependencies(h.id()) {
                    done += 1;
                }
            }
            Some(LoadState::Failed(err)) => {
                failed.push(format!("{}", err));
                done += 1;
            }
            _ => {}
        }
    }
    (done, handles.len(), failed)
}

// ----------------------------------------------------------------------------------------- libraries
pub struct CharLib {
    pub scene: Handle<Scene>,
    pub graph: Handle<AnimationGraph>,
    pub nodes: HashMap<String, AnimationNodeIndex>,
    pub meta: HashMap<String, ClipMeta>,
}

pub struct EnvPart {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub lod1: bool,
    pub kind: PartKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PartKind {
    Opaque,
    Foliage,
    Glow,
}

#[derive(Resource, Default)]
pub struct Libraries {
    pub chars: HashMap<String, CharLib>,
    pub env: HashMap<String, Vec<EnvPart>>,
}

impl Libraries {
    pub fn char(&self, key: &str) -> &CharLib {
        self.chars.get(key).unwrap_or_else(|| panic!("character library missing: {key}"))
    }
}

pub fn build_libraries(
    a: &GameAssets,
    gltfs: &Assets<Gltf>,
    gltf_meshes: &Assets<GltfMesh>,
    gltf_nodes: &Assets<GltfNode>,
    graphs: &mut Assets<AnimationGraph>,
    materials: &mut Assets<StandardMaterial>,
) -> Libraries {
    let mut lib = Libraries::default();
    for (key, h) in &a.chars {
        let Some(g) = gltfs.get(h) else {
            error!("character {key} failed to load");
            continue;
        };
        let mut graph = AnimationGraph::new();
        let mut nodes = HashMap::new();
        let mut names: Vec<_> = g.named_animations.keys().cloned().collect();
        names.sort();
        for name in names {
            let clip = g.named_animations[&name].clone();
            let idx = graph.add_clip(clip, 1.0, graph.root);
            nodes.insert(name.to_string(), idx);
        }
        // Tweak glTF materials for a soft, film-like read.
        for mh in g.named_materials.values() {
            if let Some(m) = materials.get_mut(mh) {
                m.perceptual_roughness = m.perceptual_roughness.max(0.55);
                m.reflectance = 0.35;
            }
        }
        let scene = g.default_scene.clone().unwrap_or_else(|| g.scenes[0].clone());
        lib.chars.insert(
            key.to_string(),
            CharLib { scene, graph: graphs.add(graph), nodes, meta: a.clip_meta.get(*key).cloned().unwrap_or_default() },
        );
    }
    for (key, h) in &a.env {
        let Some(g) = gltfs.get(h) else {
            error!("env asset {key} failed to load");
            continue;
        };
        let mut parts = vec![];
        // which meshes are instanced by *_LOD1 nodes
        let mut lod1_meshes = std::collections::HashSet::new();
        for (nname, nh) in &g.named_nodes {
            if let Some(node) = gltf_nodes.get(nh) {
                if let Some(mh) = &node.mesh {
                    if nname.ends_with("_LOD1") {
                        lod1_meshes.insert(mh.id());
                    }
                }
            }
        }
        let mut names: Vec<_> = g.named_meshes.keys().cloned().collect();
        names.sort();
        for name in names {
            let Some(gm) = gltf_meshes.get(&g.named_meshes[&name]) else { continue };
            // mesh names look like "house_0_opaque.002" (LOD1 meshes come from *_LOD1 nodes; Blender suffixes .002/.003)
            let lod1 = lod1_meshes.contains(&g.named_meshes[&name].id());
            let lname = name.to_lowercase();
            let kind = if lname.contains("foliage") {
                PartKind::Foliage
            } else if lname.contains("glow") {
                PartKind::Glow
            } else {
                PartKind::Opaque
            };
            for prim in &gm.primitives {
                let material = prim.material.clone().unwrap_or_default();
                if let Some(m) = materials.get_mut(&material) {
                    match kind {
                        PartKind::Foliage => {
                            m.double_sided = true;
                            m.cull_mode = None;
                            m.perceptual_roughness = 0.8;
                            m.diffuse_transmission = 0.35;
                        }
                        PartKind::Glow => {}
                        PartKind::Opaque => {
                            m.perceptual_roughness = m.perceptual_roughness.max(0.6);
                        }
                    }
                }
                parts.push(EnvPart { mesh: prim.mesh.clone(), material, lod1, kind });
            }
        }
        lib.env.insert(key.to_string(), parts);
    }
    lib
}
