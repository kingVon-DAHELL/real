//! Persistent settings + save game, stored next to the executable (portable: no registry, no AppData).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Folder containing the executable (or the crate dir when run via cargo).
pub fn base_dir() -> PathBuf {
    if let Ok(p) = std::env::var("BAMBOO_FIST_HOME") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("assets").exists() {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl Quality {
    pub const ALL: [Quality; 4] = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];
    pub fn label(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
            Quality::Ultra => "Ultra",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AntiAlias {
    Off,
    Fxaa,
    Smaa,
    Taa,
}

impl AntiAlias {
    pub fn label(self) -> &'static str {
        match self {
            AntiAlias::Off => "Off",
            AntiAlias::Fxaa => "FXAA",
            AntiAlias::Smaa => "SMAA",
            AntiAlias::Taa => "TAA",
        }
    }
    pub fn next(self) -> Self {
        match self {
            AntiAlias::Off => AntiAlias::Fxaa,
            AntiAlias::Fxaa => AntiAlias::Smaa,
            AntiAlias::Smaa => AntiAlias::Taa,
            AntiAlias::Taa => AntiAlias::Off,
        }
    }
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub preset: Quality,
    pub shadows: u8, // 0 off, 1 low, 2 high, 3 ultra
    pub ssao: bool,
    pub bloom: bool,
    pub aa: AntiAlias,
    pub dof: bool,
    pub motion_blur: bool,
    pub view_distance: u8, // 0 near .. 2 epic
    pub grass: u8,         // 0 off .. 3 dense
    pub fov: f32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub master_volume: f32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub ambience_volume: f32,
    pub voice_volume: f32,
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    pub camera_shake: bool,
    pub subtitles: bool,
    pub day_length_minutes: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let mut s = Self {
            preset: Quality::High,
            shadows: 2,
            ssao: true,
            bloom: true,
            aa: AntiAlias::Smaa,
            dof: true,
            motion_blur: false,
            view_distance: 1,
            grass: 2,
            fov: 60.0,
            fullscreen: false,
            vsync: true,
            master_volume: 0.85,
            music_volume: 0.6,
            sfx_volume: 0.9,
            ambience_volume: 0.7,
            voice_volume: 0.8,
            mouse_sensitivity: 1.0,
            invert_y: false,
            camera_shake: true,
            subtitles: true,
            day_length_minutes: 24.0,
        };
        s.apply_preset(Quality::High);
        s
    }
}

impl Settings {
    pub fn apply_preset(&mut self, q: Quality) {
        self.preset = q;
        match q {
            Quality::Low => {
                self.shadows = 1;
                self.ssao = false;
                self.bloom = false;
                self.aa = AntiAlias::Fxaa;
                self.dof = false;
                self.motion_blur = false;
                self.view_distance = 0;
                self.grass = 0;
            }
            Quality::Medium => {
                self.shadows = 1;
                self.ssao = false;
                self.bloom = true;
                self.aa = AntiAlias::Fxaa;
                self.dof = false;
                self.motion_blur = false;
                self.view_distance = 1;
                self.grass = 1;
            }
            Quality::High => {
                self.shadows = 2;
                self.ssao = true;
                self.bloom = true;
                self.aa = AntiAlias::Smaa;
                self.dof = true;
                self.motion_blur = false;
                self.view_distance = 1;
                self.grass = 2;
            }
            Quality::Ultra => {
                self.shadows = 3;
                self.ssao = true;
                self.bloom = true;
                self.aa = AntiAlias::Taa;
                self.dof = true;
                self.motion_blur = true;
                self.view_distance = 2;
                self.grass = 3;
            }
        }
    }

    pub fn path() -> PathBuf {
        base_dir().join("config").join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            if let Err(e) = std::fs::write(&p, s) {
                warn!("could not save settings to {:?}: {e}", p);
            }
        }
    }

    /// Fog / vegetation distance multiplier.
    pub fn view_mult(&self) -> f32 {
        [0.6, 1.0, 1.6][self.view_distance.min(2) as usize]
    }
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SaveGame {
    pub version: u32,
    pub mission: usize,
    pub objective: usize,
    pub objective_progress: u32,
    pub player_pos: [f32; 3],
    pub player_yaw: f32,
    pub health_max: f32,
    pub collectibles: Vec<u32>,
    pub shrines: Vec<u32>,
    pub discovered: Vec<String>,
    pub unlocked_spin: bool,
    pub unlocked_blast: bool,
    pub time_of_day: f32,
    pub play_seconds: f64,
    pub enemies_defeated: u32,
}

impl SaveGame {
    pub fn path() -> PathBuf {
        base_dir().join("saves").join("slot1.json")
    }
    pub fn exists() -> bool {
        Self::path().exists()
    }
    pub fn load() -> Option<Self> {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok())
    }
    pub fn write(&self) -> bool {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        match serde_json::to_string_pretty(self) {
            Ok(s) => std::fs::write(&p, s).is_ok(),
            Err(_) => false,
        }
    }
}
