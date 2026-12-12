---
name: bamboo-fist-asset-pipeline
description: Build, modify and validate Bamboo Fist characters and environment props with the headless bpy 5.3 pipeline in blender/ (SDF modelling, auto-rig, skinning, 29-clip animation library with gameplay events, LODs, GLB export, colliders.json). Use when adding a character, editing a body part or animation clip, adding an environment asset, or when an exported GLB looks wrong in the game.
---

# Bamboo Fist asset pipeline (blender/)

Consulted skills it builds on: blender-core (headless bpy), blender-character-rigging (bone naming, <=4 weights),
blender-animation (one action per clip, loop pop checks), blender-game-optimization (decimate + LOD1),
blender-export-pipelines (glTF settings, +Y up), blender-asset-qa (normals, floating parts, scale applied),
blender-stylized-npr (vertex-colour painting, soft film look).

## Run
```bash
PY=/path/to/venv/bin/python   # venv with bpy==5.3.x, numpy, scipy, scikit-image
$PY blender/build_character.py bao --preview /tmp/bao.png   # one character -> GLB + .blend + clips.json
$PY blender/env_kit.py                                     # all environment assets + colliders.json
$PY blender/preview_poses.py bao                           # contact sheet of key poses
```
Outputs: `game/assets/models/characters/<name>.glb` + `<name>.clips.json`, `game/assets/models/env/*.glb`,
`game/assets/models/env/colliders.json`, sources in `blender/sources/*.blend`.

## Character contract (the game relies on it)
- Root node `<Name>_Rig` holds the armature/AnimationPlayer. Meshes `<Name>_Body`, `<Name>_Body_LOD1`, `_Eye`, `_Eyeglow`.
- Faces +Z in Bevy (Blender -Y). Height: Bao ~1.62 m, Iron Tusk ~2.33 m.
- 29 named clips (idle, walk, run, sprint, jump/fall/land, dodge, block, block_hit, parry, light_1..4, heavy, air_slam,
  spin, blast, hit_front/back, knockdown, getup, death, taunt, talk, ...). Locomotion clips must loop with equal end keys
  (the loop check fails otherwise).
- `clips.json`: `{clip: {frames, seconds, loop, events:[{f, type, bone?, t}]}}` - `type` is `hit_start`/`hit_end`
  (attack active window, `bone` = striking limb), `step` (footstep), `vfx`, `cancel` (combo window). Gameplay timing
  is read from these events, so re-timing a clip automatically re-times its hitbox.

## Environment contract
- Node names `<key>_opaque`, `<key>_foliage`, `<key>_glow` (+ `_LOD1`), no node transforms (instancing-friendly).
- Colliders (`colliders.json`): `box {c,h,walkable}`, `cyl {c,r,h}`, `arch {half_len,half_w,height,base}`,
  `deck {half_len,half_w,z}` in Blender axes; the game converts them.

## QA before committing
- Triangle budgets: hero <= 18k LOD0 / 6k LOD1, props <= 2.4k, buildings <= 12k.
- Render the preview and look at it: eyes visible, no hands painted with clothing colours, nothing floating.
- In game, check the asset under `--autotest` screenshots (lighting differs from Blender).
