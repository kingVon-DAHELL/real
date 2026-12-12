# Local patch to winit 0.30.13

Upstream: https://github.com/rust-windowing/winit (Apache-2.0, see LICENSE in this folder).

Bamboo Fist ships this crate with **one** change, in
`src/platform_impl/windows/monitor.rs` (`MonitorHandle::video_modes`):

```diff
-            assert!(has_flag(mode.dmFields, REQUIRED_FIELDS));
+            if !has_flag(mode.dmFields, REQUIRED_FIELDS) {
+                i += 1;
+                continue;
+            }
```

Why: bevy_winit enumerates every monitor's video modes at startup. Under Wine
(tested: Wine 9.0 + Xvfb) `EnumDisplaySettingsExW` returns modes without
`DM_DISPLAYFREQUENCY`, and the upstream assertion aborted the game before the
first frame. Skipping such modes is harmless; the game only uses borderless
fullscreen or a window.
