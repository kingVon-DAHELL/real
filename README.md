# Bamboo Fist: Legend of the Misty Valley

An **original** open-world 3D kung-fu action-adventure, built with the **Bevy 0.16** engine (Rust), with every
model, animation, sound and piece of music generated from scripts in this repository.

> **About the brief.** The request asked for a *Kung Fu Panda* game with Po, Shifu and the Furious Five. Those
> characters, names, designs and locations are DreamWorks' copyrighted IP, so they are **not** in this game. Instead
> it tells an original story in the same spirit:
>
> | Original cast / place | Role |
> |---|---|
> | **Bao** | the playable hero, a young panda in a crimson vest and indigo trousers |
> | **Master Lin** | an elderly pangolin kung-fu master |
> | **Iron Tusk** | a boar warlord, the final boss |
> | Wolf bandits, wolf scouts, boar brutes | the enemy types |
> | Elder Wen, Auntie Hu, Pip, Ferryman Tao, Farmer Mei | villagers |
> | Willowbrook Village, Cloudstep Monastery, the Misty Valley | the main locations |
>
> No film assets, names, music or likenesses are used.

![screenshots](docs/screenshots/overview.jpg)

## Play it (Windows)

1. Extract the whole ZIP somewhere you own (for example Desktop or Documents, **not** `C:\Program Files`).
2. Double-click **`Play.bat`**. It checks the files and starts `BambooFist.exe`. You can also run the exe directly.
3. No installer, no admin rights, no registry. Settings, saves and logs are written next to the exe in `config\`,
   `saves\` and `logs\`.

You need a GPU and driver with DirectX 12 or Vulkan support (most GPUs from 2016 onwards).

**Launcher options:**

| Option | Effect |
|---|---|
| `Play.bat --windowed` | Run in a window |
| `Play.bat --res 1920x1080` | Set the window size |
| `Play.bat --preset low\|medium\|high\|ultra` | Choose a graphics preset |
| `Play.bat --new-game --skip-intro` | Start a new game straight away, without the intro |

If the game fails, Play.bat prints the cause from `logs\crash.log` / `logs\startup_error.txt`. On a GPU start-up
error it also retries once with the Vulkan backend.

### Controls

| Action | Keyboard / mouse | Gamepad |
|---|---|---|
| Move / sprint / walk | WASD / Shift / X | Left stick / L3 |
| Camera / zoom | Mouse / wheel | Right stick |
| Light attack (4-hit combo) | Left mouse / J | X / Square |
| Heavy attack (combo finisher) | Right mouse / K | Y / Triangle |
| Block (tap just before a hit to **parry**) | F / middle mouse / L | RB |
| Dodge roll (i-frames) | Ctrl / C / Alt | B / Circle |
| Jump (Light in mid-air = Belly Slam) | Space | A / Cross |
| Whirlwind Kick / Thunder Palm (chi specials) | Q / R | RT / LT |
| Lock on | Tab | LB / R3 |
| Talk / interact / meditate | E | D-pad up |
| Belly Drum (taunt, restores chi) | T | D-pad down |
| World map (fast travel at visited shrines) | M | Select |
| Pause | Esc / P | Start |

## What is in the game

**Open world.** A 1.2 x 1.2 km valley with:
- Willowbrook Village, with market stalls, a well and blossom trees
- terraced farms and a river with a stone bridge and a wooden bridge
- the Cloudstep stairs climbing to the monastery peak
- the Whispering Bamboo forest, Mirror Lake with Lotus Isle, and the Stone Forest karst pillars
- an old watchtower, a wolf camp on Howling Ridge, and the boss fortress, Tuskgate

All of it is reachable on foot with no loading screens. There are also 7 meditation shrines (heal, +max HP,
fast-travel points), 24 Jade Lotus collectibles, 3 technique scrolls and named locations to discover.

**Story.** Seven missions:
1. Morning Lessons
2. Smoke over Willowbrook
3. Scrolls of the Bamboo Fist
4. Ambush at the Stone Bridge
5. Howling Ridge
6. Tuskgate
7. The Bell of Dawn

They are told through scripted cutscenes (letterbox, eased camera shots, title cards, hold-to-skip), NPC
dialogue with typewriter text and voice blips, objectives with compass and map markers, checkpoints and a
save/continue slot. Free roam continues after the ending.

**Combat:**
- light/heavy attacks with combo chaining on cancel windows and an input buffer
- blocking with a 0.2 s parry window that staggers the attacker, and dodge rolls with invulnerability frames
- an air slam, two chi-powered specials unlocked by scrolls, and lock-on with soft targeting
- hit-stop, slow-motion on finishers, camera shake, hit sparks, shockwaves and damage-flash feedback
- per-attack data tables: damage, poise, knockback, active frames taken from animation events, unblockable attacks

**Enemy AI:**
- perception and alert howls, plus attack tokens so that at most 2 enemies attack at once
- circling, flanking and telegraphed attacks
- wolf scouts that keep their distance and throw knives
- armoured boar brutes
- the multi-phase Iron Tusk boss: summons reinforcements at 60% HP, enrages at 28%, and has charge, sweep and stomp attacks

**Animation:**
- 9 rigged characters (29 clips for Bao, 20–23 for the others): locomotion, attacks, blocks, dodges, hit reactions, knockdowns, get-ups, deaths, talk and taunt
- cross-fade blending, with locomotion playback speed matched to movement speed
- procedural two-bone foot IK with pelvis adjustment on slopes and steps, and head/neck look-at toward targets and speakers
- follow-through and overlap keyed into the clips, and gameplay events (hit windows, footsteps, VFX) authored in the clips

**Presentation:**
- a dynamic day/night cycle with sun and moon, sky gradient, stars, drifting clouds, morning mist and lanterns lit at night
- distance fog, cascaded soft shadows, SSAO, bloom, depth of field, motion blur, SMAA/TAA/FXAA and filmic tonemapping with colour grading
- ambient particles: petals, fireflies and embers
- original adaptive music that switches between exploration, village, monastery, night, combat and boss tracks with cross-fades, plus positional SFX and ambience loops

**UI:**
- a main menu with New Game, Continue, Settings, Controls, Credits and Quit
- settings in two columns: graphics preset and every effect individually, view distance, grass density, FOV, window mode, vsync, five volume sliders, sensitivity, invert-Y, camera shake, subtitles and day length
- pause and game-over screens
- a HUD with health, chi segments, ability cooldowns, objective, compass, combo counter, boss bar, enemy health bars, NPC barks, interaction prompts, hints, clock and optional FPS (F3)
- a world map with fast travel, notifications, and a loading screen with progress and tips
- mouse, keyboard and gamepad navigation everywhere

**Optimisation:**
- terrain in 64 m chunks with two LODs and skirts
- LOD1 meshes for every character and prop, and distance culling per object category scaled by the view-distance setting
- grass streamed in 8 m cells around the camera
- one entity per mesh part for automatic GPU instancing
- simplified collision proxies on a spatial hash rather than render meshes
- shadow-caster culling on small or distant parts, foliage hidden when it blocks the camera
- Vorbis-compressed audio, and a parallel heightfield generated while the GPU assets stream in

## Engine and toolchain choice (and why not Unreal Engine 5)

The brief preferred UE5 "if the hardware allows". It did not, in the environment this was built in:
- a Linux container with **4 CPU cores and no GPU**
- no access to an Epic Games account, which UE5 downloads require
- no way to build or cook a Windows UE5 package from Linux without the Windows toolchain

Godot, JavaScript/TypeScript, Node.js and browser engines were excluded by the brief. **Bevy (Rust)** was chosen
because it:
- is fully open-source (MIT/Apache-2.0)
- has a modern PBR renderer: clustered forward rendering, cascaded shadows, SSAO, TAA/SMAA, bloom, DoF and motion blur
- has skeletal animation with blending
- cross-compiles to a **single self-contained Windows .exe** from Linux with MinGW, with no runtime DLLs to install

Blender is used in its **portable Python-module form** (`bpy` 5.3 in a virtual environment) for all modelling,
rigging, skinning, animation and glTF export.

## Repository layout

```
game/                    Bevy game (Rust)
  src/                   ~11k lines: states, terrain, physics, combat, AI, animation, quests, UI, audio...
  assets/                models (GLB), audio (OGG), fonts (OFL)
  dist_files/Play.bat    portable launcher
  tools/*.json           camera shot lists for the --shots review mode
  vendor/winit/          winit 0.30.13 with one Windows fix (see its BAMBOO_FIST_PATCH.md)
blender/                 bpy pipeline: SDF modelling, rigging, animation, environment kit, previews
  sources/               .blend source files for every character and prop
tools/audio/gen_audio.py procedural music / SFX / ambience generator
tools/make_manifest.py   licence manifest generator
tools/package_release.py builds and verifies the portable Windows ZIP and the project ZIP
release/                 the finished ZIPs (game for Windows, whole project)
LICENSES/                asset manifest (every file, size, hash, origin, licence) + font licences
docs/                    skills usage log, test report, screenshots
.claude/skills/          project-local skills (third-party ones consulted + custom ones written for this project)
```

## Building from source

| Task | Command |
|---|---|
| Run on Linux (needs a Vulkan driver) | `cd game && cargo run --release` |
| Unit tests | `cd game && cargo test` |
| Scripted play-through with screenshots and frame timing | `game/target/release/bamboo_fist --autotest` |
| Camera shots for visual review | `game/target/release/bamboo_fist --shots game/tools/shots_tod.json` |
| Windows exe from Linux | `cd game && cargo build --profile dist --target x86_64-pc-windows-gnu` |
| Package + verify the release ZIPs | `python3 tools/make_manifest.py game/assets LICENSES && python3 tools/package_release.py` |
| Regenerate a character | `python blender/build_character.py bao` (venv with `bpy==5.3.*`) |
| Regenerate the environment kit | `python blender/env_kit.py` |
| Regenerate audio | `python tools/audio/gen_audio.py game/assets/audio` |

## Testing and measured results

See [docs/TEST_REPORT.md](docs/TEST_REPORT.md). It covers what was executed, the results, measured frame times,
and what could **not** be verified in this environment.

## Licences

- **Code, models, animations, music and sound:** created for this project and generated by the scripts in this
  repository. See `LICENSES/ASSET_MANIFEST.md` for every file with its origin.
- **Fonts:**
  - Kaushan Script (titles) and Alegreya Sans (UI), under the SIL Open Font License 1.1.
- **Engine and libraries:**
  - Bevy and its dependencies are MIT/Apache-2.0.
- **Not affiliated with DreamWorks Animation.** "Kung Fu Panda" is a trademark of DreamWorks Animation; this game
  does not use any of its characters or assets.
