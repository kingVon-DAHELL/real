//! Menus and screens: loading, main menu, settings (graphics/audio/controls), controls reference, credits,
//! pause, game over. Mouse, keyboard and gamepad navigation share one cursor model.

pub mod hud;
pub mod map;

use crate::assets::GameAssets;
use crate::audio::{Sfx, SfxEvent};
use crate::config::{AntiAlias, Quality, SaveGame, Settings};
use crate::player::PlayerInput;
use crate::{AppState, PlayState};
use bevy::prelude::*;

pub const GOLD: Color = Color::srgb(0.98, 0.8, 0.4);
pub const INK: Color = Color::srgb(0.06, 0.04, 0.03);
pub const PAPER: Color = Color::srgb(0.96, 0.92, 0.82);
pub const JADE: Color = Color::srgb(0.35, 0.85, 0.6);
pub const CRIMSON: Color = Color::srgb(0.78, 0.16, 0.14);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Screen {
    None,
    Main,
    Settings,
    Controls,
    Credits,
    Pause,
    GameOver,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingKey {
    Preset,
    Shadows,
    Ssao,
    Bloom,
    Aa,
    Dof,
    MotionBlur,
    ViewDistance,
    Grass,
    Fov,
    Fullscreen,
    Vsync,
    Master,
    Music,
    Sfx,
    Ambience,
    Voice,
    Sensitivity,
    InvertY,
    Shake,
    Subtitles,
    DayLength,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    Continue,
    NewGame,
    Settings,
    Controls,
    Credits,
    Quit,
    Resume,
    SaveGame,
    OpenMap,
    QuitToMenu,
    Retry,
    Back,
    Setting(SettingKey),
}

#[derive(Component)]
pub struct MenuItem {
    pub idx: usize,
    pub action: MenuAction,
    pub enabled: bool,
}

#[derive(Component)]
pub struct MenuItemLabel(pub usize);

#[derive(Component)]
pub struct ScreenRoot;

#[derive(Resource)]
pub struct MenuNav {
    pub screen: Screen,
    pub stack: Vec<Screen>,
    pub selected: usize,
    pub count: usize,
    pub dirty: bool,
}

impl Default for MenuNav {
    fn default() -> Self {
        Self { screen: Screen::None, stack: vec![], selected: 0, count: 0, dirty: false }
    }
}

impl MenuNav {
    pub fn open(&mut self, s: Screen) {
        if self.screen != Screen::None && self.screen != s {
            self.stack.push(self.screen);
        }
        self.screen = s;
        self.selected = 0;
        self.dirty = true;
    }
    pub fn replace(&mut self, s: Screen) {
        self.stack.clear();
        self.screen = s;
        self.selected = 0;
        self.dirty = true;
    }
    pub fn back(&mut self) -> bool {
        if let Some(s) = self.stack.pop() {
            self.screen = s;
            self.selected = 0;
            self.dirty = true;
            true
        } else {
            false
        }
    }
    pub fn close(&mut self) {
        self.screen = Screen::None;
        self.stack.clear();
        self.dirty = true;
    }
}

#[derive(Event, Clone, Copy, Debug)]
pub struct MenuEvent(pub MenuAction, pub i32);

/// Request to start the game (new or from save).
#[derive(Resource, Clone)]
pub struct StartRequest {
    pub save: Option<SaveGame>,
}

#[derive(Resource, Default)]
pub struct ShowCredits(pub bool);

// ----------------------------------------------------------------------------------------- widgets
pub fn title_text(assets: &GameAssets, s: &str, size: f32, color: Color) -> impl Bundle {
    (Text::new(s), TextFont { font: assets.font_title.clone(), font_size: size, ..default() }, TextColor(color), TextLayout::new_with_justify(JustifyText::Center))
}

pub fn body_text(assets: &GameAssets, s: &str, size: f32, color: Color) -> impl Bundle {
    (Text::new(s), TextFont { font: assets.font_body.clone(), font_size: size, ..default() }, TextColor(color))
}

fn button(parent: &mut ChildSpawnerCommands, assets: &GameAssets, idx: usize, label: &str, action: MenuAction, enabled: bool, width: f32) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(width),
                height: Val::Px(46.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor(Color::srgba(0.98, 0.8, 0.4, 0.0)),
            BorderRadius::all(Val::Px(6.0)),
            BackgroundColor(Color::srgba(0.08, 0.05, 0.03, 0.55)),
            MenuItem { idx, action, enabled },
        ))
        .with_children(|b| {
            b.spawn((body_text(assets, label, 22.0, if enabled { PAPER } else { Color::srgba(0.8, 0.75, 0.7, 0.4) }), MenuItemLabel(idx)));
        });
}

fn panel(commands: &mut Commands, dim: f32) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.01, 0.01, dim)),
            GlobalZIndex(100),
            ScreenRoot,
        ))
        .id()
}

// ----------------------------------------------------------------------------------------- loading
#[derive(Component)]
pub struct LoadingUi;
#[derive(Component)]
pub struct LoadingBar;
#[derive(Component)]
pub struct LoadingText;
#[derive(Component)]
pub struct LoadingTip;

pub const TIPS: &[&str] = &[
    "Tap Block just before a blow lands to PARRY and stagger your foe.",
    "Attacks that flash red cannot be blocked: roll out of the way!",
    "Meditate at shrines to heal, grow stronger and unlock fast travel.",
    "Jade Lotuses strengthen Bao. Can you find all twenty-four?",
    "Light, light, light... HEAVY! Finish combos with the Mountain Palm.",
    "In the air, press Light Attack for a crushing Belly Slam.",
    "Belly Drum (T) slowly restores chi, if nobody interrupts you.",
    "Lock on (Tab / LB) to keep the camera on your opponent.",
    "Boar brutes shrug off light blows. Break their guard with heavies and specials.",
];

pub fn spawn_loading_ui(mut commands: Commands, server: Res<AssetServer>) {
    // fonts may not be loaded yet: use the default font
    let _ = server;
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(18.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.07, 0.05, 0.04)),
            LoadingUi,
            StateScoped(AppState::Loading),
        ))
        .with_children(|p| {
            p.spawn((Text::new("BAMBOO FIST"), TextFont { font_size: 64.0, ..default() }, TextColor(GOLD)));
            p.spawn((Text::new("Legend of the Misty Valley"), TextFont { font_size: 24.0, ..default() }, TextColor(PAPER)));
            p.spawn((
                Node { width: Val::Px(520.0), height: Val::Px(14.0), border: UiRect::all(Val::Px(2.0)), ..default() },
                BorderColor(GOLD),
                BorderRadius::all(Val::Px(7.0)),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)),
            ))
            .with_children(|b| {
                b.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(JADE), BorderRadius::all(Val::Px(5.0)), LoadingBar));
            });
            p.spawn((Text::new("Loading..."), TextFont { font_size: 18.0, ..default() }, TextColor(PAPER), LoadingText));
            p.spawn((
                Text::new(TIPS[0]),
                TextFont { font_size: 18.0, ..default() },
                TextColor(Color::srgba(0.96, 0.92, 0.82, 0.75)),
                TextLayout::new_with_justify(JustifyText::Center),
                Node { max_width: Val::Px(700.0), margin: UiRect::top(Val::Px(30.0)), ..default() },
                LoadingTip,
            ));
        });
}

// ----------------------------------------------------------------------------------------- screens
pub fn rebuild_screen(mut commands: Commands, mut nav: ResMut<MenuNav>, assets: Option<Res<GameAssets>>, roots: Query<Entity, With<ScreenRoot>>, settings: Res<Settings>, input: Res<PlayerInput>) {
    if !nav.dirty {
        return;
    }
    let Some(assets) = assets else { return };
    nav.dirty = false;
    for e in roots.iter() {
        commands.entity(e).despawn();
    }
    let a = &*assets;
    let mut count = 0;
    match nav.screen {
        Screen::None => {}
        Screen::Main => {
            let root = panel(&mut commands, 0.0);
            commands.entity(root).insert(Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::left(Val::Percent(7.0)),
                row_gap: Val::Px(10.0),
                ..default()
            });
            let has_save = SaveGame::exists();
            commands.entity(root).with_children(|p| {
                p.spawn(title_text(a, "BAMBOO FIST", 96.0, GOLD));
                p.spawn((body_text(a, "Legend of the Misty Valley", 28.0, PAPER), Node { margin: UiRect::bottom(Val::Px(36.0)), ..default() }));
                let items = [
                    ("Continue", MenuAction::Continue, has_save),
                    ("New Game", MenuAction::NewGame, true),
                    ("Settings", MenuAction::Settings, true),
                    ("Controls", MenuAction::Controls, true),
                    ("Credits", MenuAction::Credits, true),
                    ("Quit", MenuAction::Quit, true),
                ];
                for (i, (l, act, en)) in items.iter().enumerate() {
                    button(p, a, i, l, *act, *en, 300.0);
                }
                count = items.len();
                p.spawn((
                    body_text(a, "An original fan-made kung-fu adventure. Built with Bevy + Blender.  v1.0", 14.0, Color::srgba(0.96, 0.92, 0.82, 0.55)),
                    Node { position_type: PositionType::Absolute, bottom: Val::Px(16.0), left: Val::Px(20.0), ..default() },
                ));
            });
            if has_save {
                nav.selected = 0;
            } else {
                nav.selected = 1;
            }
        }
        Screen::Pause => {
            let root = panel(&mut commands, 0.6);
            commands.entity(root).with_children(|p| {
                p.spawn((title_text(a, "PAUSED", 64.0, GOLD), Node { margin: UiRect::bottom(Val::Px(20.0)), ..default() }));
                let items = [
                    ("Resume", MenuAction::Resume),
                    ("World Map", MenuAction::OpenMap),
                    ("Save Game", MenuAction::SaveGame),
                    ("Settings", MenuAction::Settings),
                    ("Controls", MenuAction::Controls),
                    ("Quit to Main Menu", MenuAction::QuitToMenu),
                ];
                for (i, (l, act)) in items.iter().enumerate() {
                    button(p, a, i, l, *act, true, 320.0);
                }
                count = items.len();
            });
        }
        Screen::GameOver => {
            let root = panel(&mut commands, 0.7);
            commands.entity(root).with_children(|p| {
                p.spawn(title_text(a, "DEFEATED", 80.0, CRIMSON));
                p.spawn((body_text(a, "\"Fall seven times, stand up eight.\"", 22.0, PAPER), Node { margin: UiRect::bottom(Val::Px(26.0)), ..default() }));
                button(p, a, 0, "Retry from checkpoint", MenuAction::Retry, true, 340.0);
                button(p, a, 1, "Quit to Main Menu", MenuAction::QuitToMenu, true, 340.0);
                count = 2;
            });
        }
        Screen::Settings => {
            let root = panel(&mut commands, 0.78);
            let rows: Vec<(&str, SettingKey, String)> = setting_rows(&settings);
            commands.entity(root).with_children(|p| {
                p.spawn((title_text(a, "SETTINGS", 54.0, GOLD), Node { margin: UiRect::bottom(Val::Px(6.0)), ..default() }));
                p.spawn(body_text(a, "Up/Down select  -  Left/Right change  -  Esc / (B) back. Saved to config/settings.json", 15.0, Color::srgba(0.96, 0.92, 0.82, 0.7)));
                p.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(30.0), ..default() }).with_children(|cols| {
                    let half = rows.len().div_ceil(2);
                    for (c, chunk) in rows.chunks(half).enumerate() {
                        cols.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(5.0), ..default() }).with_children(|col| {
                            for (k, (label, key, value)) in chunk.iter().enumerate() {
                                let idx = c * half + k;
                                col.spawn((
                                    Button,
                                    Node {
                                        width: Val::Px(430.0),
                                        height: Val::Px(36.0),
                                        justify_content: JustifyContent::SpaceBetween,
                                        align_items: AlignItems::Center,
                                        padding: UiRect::horizontal(Val::Px(14.0)),
                                        border: UiRect::all(Val::Px(2.0)),
                                        ..default()
                                    },
                                    BorderColor(Color::NONE),
                                    BorderRadius::all(Val::Px(5.0)),
                                    BackgroundColor(Color::srgba(0.08, 0.05, 0.03, 0.6)),
                                    MenuItem { idx, action: MenuAction::Setting(*key), enabled: true },
                                ))
                                .with_children(|r| {
                                    r.spawn(body_text(a, label, 18.0, PAPER));
                                    r.spawn((body_text(a, &format!("<  {value}  >"), 18.0, GOLD), MenuItemLabel(idx)));
                                });
                            }
                        });
                    }
                });
                button(p, a, rows.len(), "Back", MenuAction::Back, true, 260.0);
                count = rows.len() + 1;
            });
        }
        Screen::Controls => {
            let root = panel(&mut commands, 0.85);
            commands.entity(root).with_children(|p| {
                p.spawn((title_text(a, "CONTROLS", 54.0, GOLD), Node { margin: UiRect::bottom(Val::Px(10.0)), ..default() }));
                let rows = [
                    ("Move", "W A S D", "Left Stick"),
                    ("Camera / Zoom", "Mouse / Wheel", "Right Stick"),
                    ("Sprint / Walk", "Shift / X", "L3"),
                    ("Jump", "Space", "A"),
                    ("Light attack (combo)", "Left Mouse / J", "X"),
                    ("Heavy attack", "Right Mouse / K", "Y"),
                    ("Belly Slam (in air)", "Light attack while airborne", "X in air"),
                    ("Block / Parry (tap on impact)", "F / Middle Mouse", "RB"),
                    ("Dodge roll", "Left Ctrl / C", "B"),
                    ("Whirlwind Kick (1 chi)", "Q", "RT"),
                    ("Thunder Palm (2 chi)", "R", "LT"),
                    ("Lock on", "Tab", "LB / R3"),
                    ("Interact / Talk", "E", "D-Pad Up"),
                    ("Belly Drum (chi)", "T", "D-Pad Down"),
                    ("World map / Pause", "M / Esc", "Select / Start"),
                    ("Toggle FPS display", "F3", "-"),
                ];
                p.spawn(Node { display: Display::Grid, grid_template_columns: vec![GridTrack::px(320.0), GridTrack::px(300.0), GridTrack::px(200.0)], row_gap: Val::Px(6.0), column_gap: Val::Px(16.0), ..default() })
                    .with_children(|g| {
                        for h in ["Action", "Keyboard & Mouse", "Gamepad"] {
                            g.spawn(body_text(a, h, 18.0, GOLD));
                        }
                        for (act, kb, pad) in rows {
                            g.spawn(body_text(a, act, 17.0, PAPER));
                            g.spawn(body_text(a, kb, 17.0, PAPER));
                            g.spawn(body_text(a, pad, 17.0, PAPER));
                        }
                    });
                button(p, a, 0, "Back", MenuAction::Back, true, 260.0);
                count = 1;
            });
        }
        Screen::Credits => {
            let root = panel(&mut commands, 0.88);
            commands.entity(root).with_children(|p| {
                p.spawn((title_text(a, "CREDITS", 54.0, GOLD), Node { margin: UiRect::bottom(Val::Px(10.0)), ..default() }));
                for line in CREDITS {
                    let (size, col) = if line.starts_with('#') { (22.0, GOLD) } else { (17.0, PAPER) };
                    p.spawn(body_text(a, line.trim_start_matches('#'), size, col));
                }
                button(p, a, 0, "Back", MenuAction::Back, true, 260.0);
                count = 1;
            });
        }
    }
    nav.count = count;
    nav.selected = nav.selected.min(count.saturating_sub(1));
    let _ = input;
}

pub const CREDITS: &[&str] = &[
    "#Bamboo Fist: Legend of the Misty Valley",
    "An original kung-fu adventure. Characters, story, world, music and sound are original works made for this project.",
    "#Engine & tools",
    "Bevy 0.16 game engine (MIT/Apache-2.0)  -  Rust",
    "Blender 5.3 Python module (bpy, GPL) for modelling, rigging, animation and export",
    "NumPy, SciPy, scikit-image, SoundFile for procedural geometry and audio synthesis",
    "#Fonts (SIL Open Font License 1.1)",
    "See assets/fonts/LICENSES.txt",
    "#Skills consulted",
    "game-dev skills by Thiago Lopes (MIT), blender skills by EL4CTEO (MIT), mromidev Blender skills (MIT)",
    "#Thanks",
    "To classic kung-fu cinema and every player who finds all 24 lotuses.",
];

fn onoff(b: bool) -> String {
    if b { "On".into() } else { "Off".into() }
}

pub fn setting_rows(s: &Settings) -> Vec<(&'static str, SettingKey, String)> {
    vec![
        ("Quality preset", SettingKey::Preset, s.preset.label().into()),
        ("Shadows", SettingKey::Shadows, ["Off", "Low", "High", "Ultra (soft)"][s.shadows.min(3) as usize].into()),
        ("Ambient occlusion (SSAO)", SettingKey::Ssao, onoff(s.ssao)),
        ("Bloom", SettingKey::Bloom, onoff(s.bloom)),
        ("Anti-aliasing", SettingKey::Aa, s.aa.label().into()),
        ("Depth of field", SettingKey::Dof, onoff(s.dof)),
        ("Motion blur", SettingKey::MotionBlur, onoff(s.motion_blur)),
        ("View distance", SettingKey::ViewDistance, ["Near", "Far", "Epic"][s.view_distance.min(2) as usize].into()),
        ("Grass density", SettingKey::Grass, ["Off", "Low", "Medium", "Dense"][s.grass.min(3) as usize].into()),
        ("Field of view", SettingKey::Fov, format!("{:.0}", s.fov)),
        ("Fullscreen", SettingKey::Fullscreen, onoff(s.fullscreen)),
        ("V-Sync", SettingKey::Vsync, onoff(s.vsync)),
        ("Master volume", SettingKey::Master, format!("{:.0}%", s.master_volume * 100.0)),
        ("Music volume", SettingKey::Music, format!("{:.0}%", s.music_volume * 100.0)),
        ("Effects volume", SettingKey::Sfx, format!("{:.0}%", s.sfx_volume * 100.0)),
        ("Ambience volume", SettingKey::Ambience, format!("{:.0}%", s.ambience_volume * 100.0)),
        ("Voice volume", SettingKey::Voice, format!("{:.0}%", s.voice_volume * 100.0)),
        ("Mouse / stick sensitivity", SettingKey::Sensitivity, format!("{:.1}", s.mouse_sensitivity)),
        ("Invert camera Y", SettingKey::InvertY, onoff(s.invert_y)),
        ("Camera shake", SettingKey::Shake, onoff(s.camera_shake)),
        ("Subtitles", SettingKey::Subtitles, onoff(s.subtitles)),
        ("Day length (minutes)", SettingKey::DayLength, format!("{:.0}", s.day_length_minutes)),
    ]
}

pub fn change_setting(s: &mut Settings, key: SettingKey, dir: i32) {
    let step = |v: f32, d: f32, lo: f32, hi: f32| (v + d * dir as f32).clamp(lo, hi);
    let cyc = |v: u8, n: u8| ((v as i32 + dir).rem_euclid(n as i32)) as u8;
    match key {
        SettingKey::Preset => {
            let i = Quality::ALL.iter().position(|q| *q == s.preset).unwrap_or(2) as i32;
            let n = Quality::ALL[(i + dir).rem_euclid(4) as usize];
            s.apply_preset(n);
        }
        SettingKey::Shadows => s.shadows = cyc(s.shadows, 4),
        SettingKey::Ssao => s.ssao = !s.ssao,
        SettingKey::Bloom => s.bloom = !s.bloom,
        SettingKey::Aa => {
            s.aa = if dir > 0 {
                s.aa.next()
            } else {
                match s.aa {
                    AntiAlias::Off => AntiAlias::Taa,
                    AntiAlias::Fxaa => AntiAlias::Off,
                    AntiAlias::Smaa => AntiAlias::Fxaa,
                    AntiAlias::Taa => AntiAlias::Smaa,
                }
            }
        }
        SettingKey::Dof => s.dof = !s.dof,
        SettingKey::MotionBlur => s.motion_blur = !s.motion_blur,
        SettingKey::ViewDistance => s.view_distance = cyc(s.view_distance, 3),
        SettingKey::Grass => s.grass = cyc(s.grass, 4),
        SettingKey::Fov => s.fov = step(s.fov, 5.0, 45.0, 100.0),
        SettingKey::Fullscreen => s.fullscreen = !s.fullscreen,
        SettingKey::Vsync => s.vsync = !s.vsync,
        SettingKey::Master => s.master_volume = step(s.master_volume, 0.05, 0.0, 1.0),
        SettingKey::Music => s.music_volume = step(s.music_volume, 0.05, 0.0, 1.0),
        SettingKey::Sfx => s.sfx_volume = step(s.sfx_volume, 0.05, 0.0, 1.0),
        SettingKey::Ambience => s.ambience_volume = step(s.ambience_volume, 0.05, 0.0, 1.0),
        SettingKey::Voice => s.voice_volume = step(s.voice_volume, 0.05, 0.0, 1.0),
        SettingKey::Sensitivity => s.mouse_sensitivity = step(s.mouse_sensitivity, 0.1, 0.2, 3.0),
        SettingKey::InvertY => s.invert_y = !s.invert_y,
        SettingKey::Shake => s.camera_shake = !s.camera_shake,
        SettingKey::Subtitles => s.subtitles = !s.subtitles,
        SettingKey::DayLength => s.day_length_minutes = step(s.day_length_minutes, 4.0, 4.0, 120.0),
    }
}

/// Keyboard/gamepad/mouse navigation for whichever screen is open.
pub fn menu_navigation(
    input: Res<PlayerInput>,
    mut nav: ResMut<MenuNav>,
    mut items: Query<(&Interaction, &MenuItem, &mut BackgroundColor, &mut BorderColor)>,
    mut events: EventWriter<MenuEvent>,
    mut sfx: EventWriter<SfxEvent>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if nav.screen == Screen::None || nav.count == 0 {
        return;
    }
    let before = nav.selected;
    if input.down {
        nav.selected = (nav.selected + 1) % nav.count;
    }
    if input.up {
        nav.selected = (nav.selected + nav.count - 1) % nav.count;
    }
    let mut clicked: Option<(MenuAction, bool)> = None;
    for (inter, item, _, _) in items.iter() {
        match inter {
            Interaction::Hovered => {
                if nav.selected != item.idx {
                    nav.selected = item.idx;
                }
            }
            Interaction::Pressed => {
                if mouse.just_pressed(MouseButton::Left) {
                    clicked = Some((item.action, item.enabled));
                    nav.selected = item.idx;
                }
            }
            _ => {}
        }
    }
    if nav.selected != before {
        sfx.write(SfxEvent::ui(Sfx::UiMove).vol(0.5));
    }
    let selected_item = items.iter().find(|(_, it, _, _)| it.idx == nav.selected).map(|(_, it, _, _)| (it.action, it.enabled));
    if let Some((act, en)) = clicked {
        if en {
            events.write(MenuEvent(act, 1));
        }
    } else if let Some((act, en)) = selected_item {
        let is_setting = matches!(act, MenuAction::Setting(_));
        if is_setting && (input.left || input.right) {
            events.write(MenuEvent(act, if input.right { 1 } else { -1 }));
        } else if input.confirm && en {
            events.write(MenuEvent(act, 1));
        }
    }
    if input.back && nav.screen != Screen::Main && nav.screen != Screen::GameOver {
        events.write(MenuEvent(MenuAction::Back, 0));
    }
    for (_, item, mut bg, mut border) in items.iter_mut() {
        let sel = item.idx == nav.selected;
        bg.0 = if sel { Color::srgba(0.55, 0.14, 0.1, 0.85) } else { Color::srgba(0.08, 0.05, 0.03, 0.55) };
        border.0 = if sel { GOLD } else { Color::NONE };
    }
}

#[allow(clippy::too_many_arguments)]
pub fn menu_actions(
    mut commands: Commands,
    mut events: EventReader<MenuEvent>,
    mut nav: ResMut<MenuNav>,
    mut settings: ResMut<Settings>,
    app_state: Res<State<AppState>>,
    mut next_app: ResMut<NextState<AppState>>,
    play_state: Option<Res<State<PlayState>>>,
    mut next_play: ResMut<NextState<PlayState>>,
    mut sfx: EventWriter<SfxEvent>,
    mut exit: EventWriter<AppExit>,
    mut save: EventWriter<crate::quest::RequestSave>,
    mut notify: EventWriter<crate::quest::Notify>,
    mut labels: Query<(&mut Text, &MenuItemLabel)>,
    mut retry: EventWriter<RetryEvent>,
) {
    for MenuEvent(act, dir) in events.read().copied() {
        match act {
            MenuAction::Setting(key) => {
                change_setting(&mut settings, key, if dir == 0 { 1 } else { dir });
                settings.save();
                sfx.write(SfxEvent::ui(Sfx::UiMove));
                // refresh labels in place
                let rows = setting_rows(&settings);
                for (mut t, l) in labels.iter_mut() {
                    if let Some((_, _, v)) = rows.get(l.0) {
                        **t = format!("<  {v}  >");
                    }
                }
                continue;
            }
            MenuAction::Back => {
                sfx.write(SfxEvent::ui(Sfx::UiBack));
                if !nav.back() {
                    if *app_state.get() == AppState::InGame {
                        nav.close();
                        next_play.set(PlayState::Playing);
                    }
                }
                continue;
            }
            _ => {}
        }
        sfx.write(SfxEvent::ui(Sfx::UiSelect));
        match act {
            MenuAction::Continue => {
                if let Some(s) = SaveGame::load() {
                    commands.insert_resource(StartRequest { save: Some(s) });
                    nav.close();
                    next_app.set(AppState::InGame);
                }
            }
            MenuAction::NewGame => {
                commands.insert_resource(StartRequest { save: None });
                nav.close();
                next_app.set(AppState::InGame);
            }
            MenuAction::Settings => nav.open(Screen::Settings),
            MenuAction::Controls => nav.open(Screen::Controls),
            MenuAction::Credits => nav.open(Screen::Credits),
            MenuAction::Quit => {
                settings.save();
                exit.write(AppExit::Success);
            }
            MenuAction::Resume => {
                nav.close();
                next_play.set(PlayState::Playing);
            }
            MenuAction::SaveGame => {
                save.write(crate::quest::RequestSave);
                notify.write(crate::quest::Notify::new(crate::quest::NotifyKind::Info, "Game saved", "saves/slot1.json"));
            }
            MenuAction::OpenMap => {
                nav.close();
                next_play.set(PlayState::Map);
            }
            MenuAction::QuitToMenu => {
                save.write(crate::quest::RequestSave);
                nav.close();
                next_app.set(AppState::MainMenu);
            }
            MenuAction::Retry => {
                nav.close();
                retry.write(RetryEvent);
                next_play.set(PlayState::Playing);
            }
            _ => {}
        }
        let _ = &play_state;
    }
}

#[derive(Event, Clone, Copy)]
pub struct RetryEvent;

/// Esc / Start opens the pause menu; M opens the map.
pub fn pause_toggle(
    input: Res<PlayerInput>,
    state: Res<State<PlayState>>,
    mut next: ResMut<NextState<PlayState>>,
    mut nav: ResMut<MenuNav>,
    mut sfx: EventWriter<SfxEvent>,
) {
    match state.get() {
        PlayState::Playing => {
            if input.pause {
                next.set(PlayState::Paused);
                nav.replace(Screen::Pause);
                sfx.write(SfxEvent::ui(Sfx::UiSelect));
            } else if input.map {
                next.set(PlayState::Map);
                sfx.write(SfxEvent::ui(Sfx::UiSelect));
            }
        }
        PlayState::Paused => {
            if input.pause && nav.screen == Screen::Pause && nav.stack.is_empty() {
                // Esc closes the pause menu (Back is handled by menu_navigation for sub-screens)
            }
        }
        _ => {}
    }
}

pub fn update_loading_ui(
    mut bar: Query<&mut Node, With<LoadingBar>>,
    mut text: Query<&mut Text, (With<LoadingText>, Without<LoadingTip>)>,
    mut tip: Query<&mut Text, (With<LoadingTip>, Without<LoadingText>)>,
    progress: Res<crate::LoadProgress>,
    real: Res<Time<Real>>,
) {
    if let Ok(mut n) = bar.single_mut() {
        n.width = Val::Percent(progress.frac * 100.0);
    }
    if let Ok(mut t) = text.single_mut() {
        **t = progress.message.clone();
    }
    if let Ok(mut t) = tip.single_mut() {
        let i = (real.elapsed_secs() / 5.0) as usize % TIPS.len();
        **t = format!("Tip: {}", TIPS[i]);
    }
}
