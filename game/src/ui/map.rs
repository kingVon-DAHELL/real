//! World map: painted parchment map generated from the terrain, player arrow, objective markers, shrines,
//! discovered locations, and fast travel between visited shrines.

use super::*;
use crate::layout::{SHRINES, SITES};
use crate::player::{Player, PlayerCtl};
use crate::quest::{Notify, NotifyKind, Quest};
use crate::terrain::world_to_map;

#[derive(Resource, Clone)]
pub struct MapImage(pub Handle<Image>);

#[derive(Component)]
pub struct MapShrineRow(pub usize);

#[derive(Resource, Default)]
pub struct MapCursor(pub usize);

pub fn open_map(
    mut commands: Commands,
    assets: Res<GameAssets>,
    img: Res<MapImage>,
    quest: Res<Quest>,
    player: Query<(&Transform, &PlayerCtl), With<Player>>,
    windows: Query<&Window>,
    mut cursor: ResMut<MapCursor>,
) {
    let a = &*assets;
    let (w, h) = windows.single().map(|w| (w.width(), w.height())).unwrap_or((1280.0, 720.0));
    let size = (h * 0.86).min(w * 0.62);
    let ppos = player.single().map(|(t, c)| (Vec2::new(t.translation.x, t.translation.z), c.yaw)).unwrap_or((Vec2::ZERO, 0.0));
    let visited: Vec<usize> = (0..SHRINES.len()).filter(|i| quest.shrines.contains(&(*i as u32))).collect();
    cursor.0 = cursor.0.min(visited.len().saturating_sub(1));
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Row, justify_content: JustifyContent::Center, align_items: AlignItems::Center, column_gap: Val::Px(30.0), ..default() },
            BackgroundColor(Color::srgba(0.03, 0.02, 0.01, 0.88)),
            GlobalZIndex(90),
            StateScoped(PlayState::Map),
        ))
        .with_children(|root| {
            root.spawn((Node { width: Val::Px(size), height: Val::Px(size), border: UiRect::all(Val::Px(4.0)), ..default() }, BorderColor(Color::srgb(0.45, 0.3, 0.15)), ImageNode::new(img.0.clone())))
                .with_children(|m| {
                    let marker = |m: &mut ChildSpawnerCommands, p: Vec2, label: &str, color: Color, size_px: f32| {
                        let uv = world_to_map(p);
                        m.spawn((
                            Node { position_type: PositionType::Absolute, left: Val::Percent(uv.x * 100.0), top: Val::Percent(uv.y * 100.0), margin: UiRect::new(Val::Px(-size_px * 0.3), Val::Px(0.0), Val::Px(-size_px * 0.6), Val::Px(0.0)), ..default() },
                            Text::new(label),
                            TextFont { font: a.font_title.clone(), font_size: size_px, ..default() },
                            TextColor(color),
                        ));
                    };
                    // place site names without overlaps: push a label down until it clears the ones placed so far
                    let mut placed: Vec<(f32, f32, f32)> = Vec::new(); // (centre x, top, half width) in px
                    for s in SITES.iter() {
                        if quest.discovered.contains(s.id) {
                            let uv = world_to_map(s.pos);
                            let (cx, half) = (uv.x * size, s.name.len() as f32 * 3.4 + 4.0);
                            let mut top = uv.y * size + 0.02 * size;
                            while placed.iter().any(|&(x, t, h)| (cx - x).abs() < half + h && (top - t).abs() < 15.0) {
                                top += 15.0;
                            }
                            placed.push((cx, top, half));
                            m.spawn((
                                Node { position_type: PositionType::Absolute, left: Val::Px(cx), top: Val::Px(top), margin: UiRect::left(Val::Px(-60.0)), width: Val::Px(120.0), justify_content: JustifyContent::Center, ..default() },
                                Text::new(s.name),
                                TextFont { font: a.font_body.clone(), font_size: 13.0, ..default() },
                                TextColor(Color::srgb(0.2, 0.1, 0.04)),
                                TextLayout::new_with_justify(JustifyText::Center),
                            ));
                        }
                    }
                    for (i, (p, _)) in SHRINES.iter().enumerate() {
                        let vis = quest.shrines.contains(&(i as u32));
                        marker(m, *p, if vis { "+" } else { "o" }, if vis { Color::srgb(0.1, 0.55, 0.3) } else { Color::srgba(0.25, 0.2, 0.15, 0.6) }, 22.0);
                    }
                    for mk in quest.markers() {
                        marker(m, mk, "X", Color::srgb(0.75, 0.08, 0.05), 26.0);
                    }
                    // player arrow (rotated text is not supported: use a direction letter)
                    let dir = ppos.1;
                    let arrow = {
                        let a8 = ((dir + std::f32::consts::PI) / std::f32::consts::TAU * 8.0).round() as i32 % 8;
                        ["^", "^>", ">", "v>", "v", "<v", "<", "<^"][((8 - a8 + 4) % 8) as usize]
                    };
                    let _ = arrow;
                    marker(m, ppos.0, "@", Color::srgb(0.9, 0.15, 0.1), 26.0);
                });
            root.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), width: Val::Px(320.0), ..default() }).with_children(|c| {
                c.spawn(title_text(a, "THE MISTY VALLEY", 34.0, GOLD));
                c.spawn(body_text(a, &format!("Jade Lotuses: {}/24", quest.lotuses.len()), 17.0, PAPER));
                c.spawn(body_text(a, &format!("Shrines visited: {}/{}", quest.shrines.len(), SHRINES.len()), 17.0, PAPER));
                c.spawn(body_text(a, "@ You     X Objective     + Shrine (visited)     o Shrine", 14.0, Color::srgba(0.96, 0.92, 0.82, 0.7)));
                c.spawn((title_text(a, "Fast travel", 24.0, GOLD), Node { margin: UiRect::top(Val::Px(18.0)), ..default() }));
                if visited.is_empty() {
                    c.spawn(body_text(a, "Meditate at a shrine to unlock fast travel.", 16.0, PAPER));
                }
                for (k, i) in visited.iter().enumerate() {
                    c.spawn((
                        Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)), ..default() },
                        BackgroundColor(Color::NONE),
                        BorderRadius::all(Val::Px(4.0)),
                        MapShrineRow(k),
                    ))
                    .with_children(|r| {
                        r.spawn(body_text(a, SHRINES[*i].1, 17.0, PAPER));
                    });
                }
                c.spawn((body_text(a, "Up/Down choose  -  Enter / (A) travel  -  M / Esc close", 14.0, Color::srgba(0.96, 0.92, 0.82, 0.7)), Node { margin: UiRect::top(Val::Px(18.0)), ..default() }));
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn map_input(
    input: Res<PlayerInput>,
    mut cursor: ResMut<MapCursor>,
    quest: Res<Quest>,
    mut next: ResMut<NextState<PlayState>>,
    mut rows: Query<(&MapShrineRow, &mut BackgroundColor)>,
    mut player: Query<(&mut Transform, &mut crate::physics::Body), With<Player>>,
    terrain: Res<crate::terrain::Terrain>,
    enemies: Query<(&Transform, &crate::enemy::Enemy, &crate::combat::Health), Without<Player>>,
    mut rig: ResMut<crate::camera::CameraRig>,
    mut notify: EventWriter<Notify>,
    mut sfx: EventWriter<SfxEvent>,
) {
    let visited: Vec<usize> = (0..SHRINES.len()).filter(|i| quest.shrines.contains(&(*i as u32))).collect();
    if input.map || input.back || input.pause {
        next.set(PlayState::Playing);
        sfx.write(SfxEvent::ui(Sfx::UiBack));
        return;
    }
    if !visited.is_empty() {
        if input.down {
            cursor.0 = (cursor.0 + 1) % visited.len();
            sfx.write(SfxEvent::ui(Sfx::UiMove));
        }
        if input.up {
            cursor.0 = (cursor.0 + visited.len() - 1) % visited.len();
            sfx.write(SfxEvent::ui(Sfx::UiMove));
        }
        if input.confirm {
            let Ok((mut tf, mut body)) = player.single_mut() else { return };
            let in_combat = enemies.iter().any(|(t, e, h)| !h.dead && e.aggro && t.translation.distance(tf.translation) < 30.0);
            if in_combat {
                notify.write(Notify::new(NotifyKind::Info, "Cannot travel", "Enemies are nearby!"));
                sfx.write(SfxEvent::ui(Sfx::UiBack));
            } else {
                let (p, name) = SHRINES[visited[cursor.0]];
                let dest = p + Vec2::new(0.0, 3.0);
                tf.translation = Vec3::new(dest.x, terrain.height(dest.x, dest.y) + 0.3, dest.y);
                body.vel = Vec3::ZERO;
                rig.initialized = false;
                notify.write(Notify::new(NotifyKind::Info, "Fast travel", name));
                sfx.write(SfxEvent::ui(Sfx::Bell));
                next.set(PlayState::Playing);
            }
        }
    }
    for (r, mut bg) in rows.iter_mut() {
        bg.0 = if r.0 == cursor.0 { Color::srgba(0.55, 0.14, 0.1, 0.85) } else { Color::NONE };
    }
}
