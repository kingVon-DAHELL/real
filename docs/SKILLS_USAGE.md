# Skills used for this project

The skills are installed **project-locally** in `.claude/skills/` (nothing global). The table below records which
skills were consulted and where they were applied in the code and assets.

## Third-party skill repositories

| Repository | Licence | Installed locally | Consulted for |
|---|---|---|---|
| anthropics/skills | Apache-2.0 (per skill) | not copied, read only | `skill-creator`: structure, frontmatter and trigger-description rules used to write the 4 custom skills below |
| ThiagoFdaSLopes/game-dev-skills | MIT | `game-plan`, `game-implement`, `game-debug`, `game-test`, `game-review`, `game-optimize`, `game-dev-questline` | planning, implementation, debugging, testing and optimisation workflow (details below) |
| EL4CTEO/blender-skills | MIT | `blender-core`, `-character-rigging`, `-animation`, `-asset-qa`, `-export-pipelines`, `-game-optimization`, `-environment-kits`, `-stylized-npr`, `-pbr-materials`, `-lighting-lookdev`, `-facial-shapekeys` | the whole Blender asset pipeline (details below) |
| mromidev/claude-blender-skills | MIT | `mromi-blender-film`, `mromi-blender-forest` | cutscene staging and environment scatter ideas |
| Sophriel/Claude-Code-Skill-for-Unreal-Engine | no open-source licence ("provided as-is") | **not copied**, read only | the UE5 feasibility decision only. UE5 was not used, see README |

### Where each skill was applied

| Skill | Applied in | How |
|---|---|---|
| game-plan | `game/src/story.rs`, `layout.rs` | player promise → core loop (explore, fight, grow) → 7-mission structure with dependency-ordered systems; open-world site layout and spawn groups planned as data |
| game-implement | `game/src/*` | vertical slices with test seams: pure functions for damage rules (`combat::resolve_damage`), collision shapes (`physics`) and story-table integrity (`story::tests`) |
| game-debug | terrain "pale ground" bug | reproduced with the `--shots` tool, bisected with `BF_DEBUG` toggles (shadows → SSAO → unlit → LOD0-only) to the root cause: dithered LOD cross-fade on 64 m chunks. Smallest fix: abrupt per-chunk LOD. Also the autotest timing bug, a Vorbis-encoder segfault, and two Windows-only failures found under Wine: a winit startup assertion on incomplete display modes, and a process left hanging after a panic |
| game-test | `game/src/autotest.rs`, `cargo test`, Wine run of the exe | observed vs unverified results kept separate in `docs/TEST_REPORT.md`; frame-count-based scripted inputs so the test is valid at 2 FPS |
| game-review | before each commit | ordering of system sets, state-scoped entity lifetimes (session vs static world) |
| game-optimize | terrain/props/grass | measure first (per-segment frame times in the autotest report). LOD + culling per category, grass streaming, NotShadowCaster on LOD1/small parts, collision proxies |
| blender-core | `blender/*.py` | headless `bpy` 5.3 as a Python module, context-free data API, version checks |
| blender-character-rigging | `blender/rig.py`, `build_character.py` | bone naming, ≤4 normalised weights, membership skinning with smooth falloff, rig validation |
| blender-animation | `blender/anim.py` | one action per clip, equal end keys for loops (loop pop check), follow-through/overlap curves, gameplay events exported to `*.clips.json` |
| blender-asset-qa | `build_character.py`, `env_kit.py` | normals/scale checks, floating-part checks, preview contact sheets reviewed before export |
| blender-export-pipelines | export functions | glTF/GLB with +Y up, applied transforms, named nodes for LOD detection, per-clip animation export |
| blender-game-optimization | decimation + `_LOD1` meshes | triangle budgets per asset class; LOD1 for every character and prop |
| blender-environment-kits | `blender/env_kit.py`, `game/src/world.rs` | modular buildings on a metric grid with pivots at the base, colliders authored alongside meshes, biome scatter by slope/height with spacing |
| blender-stylized-npr | vertex-colour painting | soft, saturated, film-like palette rather than photoreal textures |
| blender-pbr-materials | material setup | roughness/metalness ranges, sRGB vs linear (the procedural normal maps are linear) |
| blender-lighting-lookdev | `game/src/sky.rs`, `graphics.rs` | warm key / cool fill, time-of-day palettes, exposure and colour grading |
| blender-facial-shapekeys | character eyes/brows | expression read through eye/brow geometry and head look-at (no shape keys, see TEST_REPORT limits) |
| mromi-blender-film | `game/src/story.rs` cutscenes | shot planning: establishing → medium → close shots, eased camera paths, title cards |
| mromi-blender-forest | `world.rs::scatter_vegetation` | scatter rules: clearances around roads and buildings, clustered species, density by biome |

## Custom skills written for this project (`.claude/skills/`)

| Skill | Purpose |
|---|---|
| `bamboo-fist-architecture` | How the Bevy game is wired: states, system-set order, conventions, how to add missions, enemies and settings, and how to verify |
| `bamboo-fist-asset-pipeline` | The bpy character/environment pipeline: the contract between the GLB files and the game (node names, clips, events, colliders) and QA budgets |
| `bamboo-fist-release` | Windows cross-compile, DLL dependency check, portable package layout, Play.bat rules, honest smoke tests. Updated with what running the exe under Wine taught: clean-env Wine start, Vulkan instead of DX12 under Wine, the vendored winit fix, `tools/package_release.py` |
| `procedural-game-audio` | The numpy/scipy synthesis toolkit: instruments, seamless loops, levels, and how to add a sound end to end |
