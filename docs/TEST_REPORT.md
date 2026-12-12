# Test report

This report lists only checks that were actually executed, with their real output. Anything not executed is
listed under "Not verified". All runs took place in the build container: Linux, 4 CPU cores, **no GPU**.
Rendering ran on **llvmpipe**, Mesa's CPU software rasterizer, through Vulkan. Frame rates measured there show
that the game runs and where it is heavy. They are **not** representative of a real graphics card.

## 1. Unit tests (`cargo test --release`)

__UNIT__

## 2. Scripted play-through (`bamboo_fist --autotest`, Linux release build)

The autotest drives the real game through scripted input, frame by frame. It goes through the main menu,
settings, New Game, the intro cutscene, dialogue with Master Lin, the training posts, two combat encounters
with special moves, ten locations across the open world, the world map and the pause menu. It saves screenshots
and per-segment frame times, and writes `logs/autotest/autotest_report.json`. Every number below is copied
from that file.

**Result: PASS**. 23 steps completed, 0 failures, 287 s wall time, window 1280x720, adapter `llvmpipe (LLVM 20.1.2, 256 bits) (Cpu, Vulkan)`.

Steps completed, in order:

- loading finished -> main menu
- intro cutscene started
- intro skipped / finished
- talked to Master Lin (dialogue opened)
- dialogue completed
- training posts struck (combo hits registered on dummies)
- heavy attack registered on iron-wood post
- defeated a wolf patrol in combat
- whirlwind kick triggered
- thunder palm triggered
- specials + combat cleared a mixed patrol
- visited village_day
- visited village_square
- visited cloudstep_stairs
- visited monastery_yard
- visited bamboo_forest
- visited stone_bridge
- visited mirror_lake_sunset
- visited stone_forest
- visited ridge_camp_night
- visited tuskgate_fortress
- world map opens
- pause menu opens

| Counter | Value |
|---|---:|
| hits_dealt | 20 |
| hits_taken | 2 |
| enemies_killed | 5 |
| dummies_struck | 21 |
| quest_mission | 0 |
| quest_objective | 3 |
| entity_count | 14178 |

Frame times per segment (High preset, 1280x720, llvmpipe CPU rendering):

| Segment | Frames | Avg FPS | Min FPS | Avg ms | p95 ms |
|---|---:|---:|---:|---:|---:|
| main_menu | 17 | 2.38 | 2.26 | 421 | 442 |
| intro_cutscene | 25 | 1.91 | 1.37 | 522 | 697 |
| monastery_gameplay | 106 | 2.08 | 1.73 | 482 | 534 |
| combat_2_wolves | 91 | 1.84 | 1.53 | 545 | 621 |
| specials | 139 | 2.02 | 1.67 | 494 | 557 |
| village_day | 9 | 1.52 | 1.43 | 658 | 701 |
| village_square | 9 | 1.54 | 1.45 | 650 | 691 |
| cloudstep_stairs | 9 | 2.12 | 2.07 | 473 | 483 |
| monastery_yard | 9 | 2.14 | 1.97 | 468 | 508 |
| bamboo_forest | 9 | 1.97 | 1.90 | 507 | 526 |
| stone_bridge | 9 | 1.86 | 1.74 | 537 | 575 |
| mirror_lake_sunset | 9 | 1.73 | 1.66 | 579 | 603 |
| stone_forest | 9 | 1.84 | 1.77 | 542 | 564 |
| ridge_camp_night | 9 | 2.51 | 2.40 | 399 | 416 |
| tuskgate_fortress | 9 | 2.34 | 2.26 | 428 | 443 |

23 screenshots were saved (`logs/autotest/*.png`).

What the numbers mean: each frame takes 0.4 to 0.7 s because llvmpipe rasterises every pixel on the 4 CPU cores
(High preset: cascaded shadows, SSAO, bloom, SMAA and depth of field, at 1280x720 with 14,000 entities). The relative costs still say something:
the village views (many houses, stalls, NPCs and blossom trees) are the heaviest at about 650 ms, and the night
camp is the lightest at about 400 ms. **No GPU frame rates are claimed.** The game shows its own FPS counter
(F3) on real hardware. The graphics presets run from Low (lowest shadow setting, no SSAO, bloom, DoF or motion
blur, FXAA, shortest view distance, no grass) to Ultra (TAA, motion blur, longest view distance).

Earlier runs of the same autotest during development: a debug build failed 6 steps. Those were timing bugs in
the test script itself, which assumed time-based pulses that a 2 FPS renderer skips. The steps were rewritten
to count frames. The run above is the final, unmodified release build.

## 3. Windows executable

| Check | Result |
|---|---|
| Cross-compile `cargo build --profile dist --target x86_64-pc-windows-gnu` | __WINBUILD__ |
| DLL imports (`x86_64-w64-mingw32-objdump -p`) | only Windows system DLLs: __DLLS__. No MinGW runtime DLLs (`libgcc_s`, `libstdc++`, `libwinpthread`) |
| Run under **Wine 9.0** (64-bit prefix, Xvfb, Vulkan through winevulkan to llvmpipe), `BambooFist.exe --shots` | __WINE__ |

Problems that running under Wine found and that are now fixed:

1. **winit startup assertion.** bevy_winit lists each monitor's video modes at startup. Wine reports modes
   without the refresh-rate field, and winit 0.30.13 aborted on an `assert!`. Any Windows display driver
   that does the same would crash the game before its first frame. Fix: `game/vendor/winit`, a vendored copy
   that skips such modes (documented in `BAMBOO_FIST_PATCH.md`).
2. **Hung process after a crash.** The panic hook wrote `logs/crash.log`, but the process never exited
   because threads stayed blocked. Play.bat would then wait forever instead of showing the error. Fix: the
   panic hook now ends the process with exit code 101 once the log is written.
3. **DX12 under Wine.** wgpu picks DX12 by default. Wine's `d3dcompiler_47` does not implement FXC shader
   compilation, so the device was lost. Real Windows ships FXC. Play.bat detects GPU-device errors in
   crash.log and retries once with `WGPU_BACKEND=vulkan`. The Wine runs used Vulkan.

## 4. Package checks (`tools/package_release.py`)

__PACKAGE__

## 5. Assets, audio and licences

| Check | Result |
|---|---|
| `tools/make_manifest.py game/assets LICENSES` | 129 files, 33.5 MB. Every file has a known origin and licence; 0 unknown. Written to `LICENSES/ASSET_MANIFEST.md` and `asset_manifest.json` with SHA-256 hashes |
| Audio files (58 OGG Vorbis files, 10.1 MB: 8 music tracks, 44 SFX, 6 ambience loops) | decoded and checked offline: every peak below 1.0, no NaN samples, loop seam jumps at most 0.095 |
| Characters (9 GLB files with LOD1 meshes, clip and event JSON) | loaded by the game in every run ("libraries: 9 characters, 47 environment assets"); the colliders JSON parses (unit test) |
| Rust crate licences | 323 crates statically linked, all permissive (MIT / Apache-2.0 / Zlib / BSD / ISC / Unicode / CC0 variants); see `LICENSES/RUST_CRATES.md` |
| Third-party media | only two SIL OFL 1.1 fonts (Kaushan Script, Alegreya Sans). No film, game or stock assets |

## Not verified

- **Not run on real Windows or a real GPU.** The exe was built, its imports checked, and it was run under Wine
  on a software rasterizer. Wine is a strong smoke test of the Windows code paths: window creation, file paths,
  logging, asset loading, rendering, input polling and exit. It is still not Windows. GPU performance is unknown.
- **No audio device** in the container. The audio files were checked offline (peaks, NaNs, loop seams), and the
  game logged "No audio device found" and kept running. Mixing and music cross-fades were never heard.
- **Gamepad input** is wired through gilrs but no controller was connected.
- **Long play sessions** (a whole story run, save/continue over many sessions) were not played by a person. The
  autotest covers the first missions and teleports between locations.

## Known limitations (honest scope)

- **The game is original IP.** The brief named Kung Fu Panda characters and places. Those are DreamWorks
  copyrights, so the game uses its own cast, world and story in a similar spirit (see README).
- **Animation** is keyframed in code through the bpy pipeline: 29 clips for Bao and 20–23 for every other
  character, with follow-through and overlap via spring-driven secondary motion. In-engine layers add cross-fade blending, two-bone foot IK with
  pelvis drop, and head look-at. There is no motion capture. **Root motion** is not extracted from clips:
  movement is driven by the character controller, and each attack has a timed forward-lunge window
  (start, end, speed) in its attack table. **Facial expression** is bone-based (jaw, brows, eye/lid scale, per clip). There are no blend
  shapes and no lip-sync.
- **Graphics:** distance fog, cascaded shadows, SSAO, bloom, DoF, motion blur, AA and tonemapping are all
  real and adjustable in Settings. There is no ray-traced or baked **global illumination**. Bounce light is
  approximated by a time-of-day sky ambient plus SSAO. SSAO output looked noisy on llvmpipe and was not judged
  on a GPU.
- **Asset budget:** the brief allowed up to 10 GB of licensed downloads. The container's network allowlist
  blocks the usual asset hosts (Poly Haven, ambientCG, Kenney, Sketchfab, Freesound). All models, animation,
  music and sounds were therefore generated by scripts in this repository. The only downloads are two OFL
  fonts. Total shipped assets: 33.5 MB.
- **Unreal Engine 5** was not used: no GPU, no Epic account or Windows host in the container. See README.
