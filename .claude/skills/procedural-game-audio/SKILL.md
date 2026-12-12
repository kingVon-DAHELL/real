---
name: procedural-game-audio
description: Generate original, licence-free game music, SFX and ambience with numpy/scipy synthesis (Karplus-Strong plucks, additive flute and bowed fiddle, taiko, gongs, bells, formant voices, convolution reverb) and write seamless OGG loops. Use when a game needs new sounds or music and no licensed library is available, when adding an SFX name to Bamboo Fist, or when a loop clicks at its seam.
---

# Procedural game audio (tools/audio/gen_audio.py)

```bash
python tools/audio/gen_audio.py game/assets/audio                 # everything (deterministic, seeded)
python tools/audio/gen_audio.py game/assets/audio --only sfx      # just SFX; or --only boss,ambient
```

## Rules
- Everything is synthesised; no samples, so the licence is the project's own. Melodies are generated from seeded
  pentatonic phrase grammars (motif A, variation, motif B, variation) - never transcribe an existing tune.
- **Seamless music loops**: render bars + 7 s tail, then `loopify` wraps the tail (reverb, ringing notes) onto the
  start. Do not fade loop ends. Ambience uses a 1.5 s crossfade (`loop_crossfade`).
- **Levels**: music peak ~0.88 after `soft_limit`; SFX normalised to 0.9 then mixed in-game by `play_sfx`
  (distance attenuation, per-category volume settings). Keep transient SFX < 0.6 s so they don't smear in combat.
- **Names**: the game loads exactly the names in `game/src/assets.rs` (`MUSIC`, `SFX`, `AMBIENT`). Adding a sound =
  add to the bank in `sfx_bank()` *and* the list in assets.rs *and* a variant in `audio.rs::Sfx`.
- Mono for positional SFX (spatial audio), stereo for music/ambience.

## Recipes
- Impact = pitch-dropping sine `thump` + band-passed noise crack (short tau) + low noise body.
- Whoosh = noise through a moving band-pass (`sweep_noise`) under a sin^1.6 envelope.
- Creature voice = saw pulse train with an f0 contour through 2-3 formant band-passes (`formant_voice`), add
  `rough` for growl.
- Metal ring = a few inharmonic sines with different decays + a short descending noise "shing".

## Check
Listen-free checks you can run: file count/names match assets.rs, durations, peak < 1.0, no NaN, loop seam
continuity (compare RMS of last/first 50 ms), total size. Say that the sound design was not listened to by a human
if that is the case.
