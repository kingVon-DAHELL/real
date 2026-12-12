---
name: bamboo-fist-architecture
description: How the Bamboo Fist Bevy 0.16 game is wired - app/play states, system-set order, coordinate conventions, the data-driven mission/dialogue/cutscene tables, enemy groups, combat attack tables and the autotest harness. Use before adding or changing any gameplay system, mission, enemy, dialogue, UI screen or setting in game/src, and when a change "does nothing" because it runs in the wrong state or set.
---

# Bamboo Fist architecture (game/src)

Original IP: hero **Bao** (panda), mentor **Master Lin** (pangolin), villain **Iron Tusk** (boar warlord), Willowbrook village,
Cloudstep monastery. Never add names, designs or music from existing films or games.

## 1. States and lifetimes
- `AppState`: `Loading -> MainMenu <-> InGame` (`#[states(scoped_entities)]`).
- `PlayState` (sub-state of InGame): `Playing | Paused | Dialogue | Cutscene | Map | GameOver`.
- Static world (terrain chunks, buildings, colliders, grass, lantern lights, training posts) is spawned **once**
  in `loading_tick` and is *not* state-scoped, because the main menu flies over it.
- Session entities (player, NPCs, enemies, pickups, story props, HUD, cinema UI) carry `StateScoped(AppState::InGame)`
  and are created in `enter_game` / `OnEnter(InGame)` systems. Anything spawned during a session must be scoped,
  or it leaks into the next "New Game".
- Paused / Map / GameOver pause `Time<Virtual>`; UI code must use `Time<Real>`.

## 2. Frame order (Update)
`GameSet::Control -> Ai -> Combat -> Physics -> Animate -> Camera -> Ui` (chained in `main.rs`).
Quest/story systems run between Combat and Physics. `gather_input` is PreUpdate; `procedural_layer` (look-at, foot IK)
is PostUpdate after `bevy::animation::Animation` and before transform propagation.
Rule: a system that reads `HitEvent` must be in/after `Combat`; one that moves bodies must write `Body.vel`/`impulse`
and let `integrate_bodies` resolve collisions - never write `Transform.translation` of a `Body` directly
except for teleports (then also reset `CameraRig.initialized`).

## 3. Conventions
- Units metres, +Y up. Characters face **+Z**: `forward = rot * Vec3::Z`, `yaw = atan2(dir.x, dir.z)`.
- Blender (x,y,z) -> Bevy (x, z, -y). Collider JSON half extents follow the same swap.
- Terrain: `Terrain::height(x,z)` is triangle-exact with the rendered mesh; use it (or `CollisionWorld::ground`)
  for anything that must sit on the ground.
- World layout constants live in `layout.rs` (sites, river, roads, shrines, lotuses, spawn groups). Keep
  gameplay positions there, not inline.

## 4. Adding content
- **Mission/objective**: edit `story.rs` `MISSIONS` (`Obj` = goal, `Trig` lists for start/finish). Every dialogue
  or cutscene id referenced must exist - the unit test `all_referenced_dialogues_and_cutscenes_exist` enforces it.
- **Dialogue**: add to `DIALOGUES` (speaker names map to voice blips in `dialogue.rs::voice_for`).
- **Enemy type**: add `EnemyKind` + model name in `layout.rs`, a `Profile` in `enemy.rs`, attacks as `AttackDef`
  consts in `combat.rs` (active window frames from the clip's `hit` events), and a spawn group.
- **Attack tuning**: damage/poise/knockback live only in the `AttackDef` tables; `resolve_damage` is pure and
  unit-tested (block, parry window `PARRY_WINDOW`, unblockable, armour).
- **Setting**: field in `config::Settings` (serde default), row in `ui::setting_rows`, handler in
  `ui::change_setting`, effect in `graphics::apply_graphics` (or the consuming system).

## 5. Verification (do this, then report only what ran)
1. `cargo test` (pure rules: physics shapes, damage rules, sweep hit test, story table integrity).
2. `xvfb-run -s "-screen 0 1280x720x24" target/release/bamboo_fist --autotest` - scripted run through menus,
   intro, dialogue, training, combat, specials, ten locations, map and pause; writes
   `logs/autotest/autotest_report.json` (+ screenshots, per-segment frame times).
   A step only counts as passed if it is in `steps_completed`; `failures` must be empty.
3. Look at the screenshots. Software rendering (llvmpipe) FPS is not representative of a GPU - say so.
