# M5 - POC Integration

## Status: Complete

M5 connects the persistent V filesystem service and Rust HTTP downloader to a shared
operation history in The Rituals. It adds asynchronous filesystem progress, rename and
clipboard file actions, package diagnostics, Windows packaging, lifecycle walkthrough
controls, and idle rendering gates.

## Changes

- Blood starts the V filesystem engine as a persistent child and exchanges JSON lines
  through the Windows pipe bridge. Copy and move progress updates without blocking the
  Blood frame loop or the Rust download event polling.
- `mkdir`, `delete`, `copy`, `move`, and `rename` emit normalized operation events.
- The Rituals keeps a bounded history of download and filesystem events. The bottom tray
  reports the active operation count and latest filesystem operation.
- Vault actions use `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, and `F2`; toolbar actions expose Copy,
  Cut, Paste, and Rename.
- Copy EOF on exact multiples of 64 KiB completes successfully. Move destination
  collisions and source-removal errors are reported.
- `lilith.exe --version` and `--diagnostics` report app version and engine presence.
  `packaging/package.ps1` bundles the app, renderer, V engine, Rust download engine, and
  run instructions.
- Decorative crest and progress animation only pulse for real active work. Seeded sample
  operations are queued/paused, so an idle screen does not keep scheduling frames.
- `--animation full|reduced|instant` selects startup motion intensity.
- Animation shims (post-M5): in `Full` mode The Rituals keeps the portrait character live while idle (breathing, blinking, head/posture drift) with ~16 ms busy / 33 ms idle render pacing; Vault/Hunt and `Reduced`/`Instant` modes still drop to a static zero-CPU frame after awakening, velocity, and blink settling.
- `--download-control-after-frame pause|resume|cancel N` schedules a real Rust transfer
  control after frame N for repeatable lifecycle walkthroughs.

## Verification

- Blood `check` and `build` passed. `lint` passed with the same three existing
  `bool_param_flag` advice notes.
- V production build passed.
- Persistent V rename, move, and delete passed.
- App-level async rename passed and captured `build/m5-rename-final.bmp`.
- Concurrency E2E passed: a 32 MiB V copy with exact-multiple chunk length ran alongside
  a 7,000,000-byte Rust HTTP download. Both output hashes matched. Screenshot:
  `build/m5-full-e2e2.bmp` (1920x1140).
- Visible Rituals overlap capture: the 256 MiB copy had written 106,364,928 bytes and the
  concurrent HTTP `.part` file had 1,769,472 bytes when `build/m5-visible/rituals-live.bmp`
  was captured (1920x1140).
- App lifecycle captures used the Rust download service: HTTP 404 failed state at
  `build/m5-states/failed.bmp`; scheduled pause at frame 100 at
  `build/m5-states/pause.bmp`; scheduled cancel at frame 100 at
  `build/m5-states/cancel.bmp`. Completed state is visible in the concurrency E2E. M4
  transfer checks cover resume/retry and integrity recovery.
- Four one-second GPU Engine samples per state reported 0.000% 3D utilization for all
  visible, minimized, and occluded samples. Process CPU time during the roughly three-
  second sample windows was:

  | Motion mode | Visible CPU seconds | Minimized CPU seconds | Occluded CPU seconds |
  |---|---:|---:|---:|
  | Full | 0.078 | 0.000 | 0.000 |
  | Reduced | 0.031 | 0.031 | - |
  | Instant | 0.000 | 0.031 | - |

  The minimized window state was confirmed with `IsIconic`; the occluded sample used a
  maximized Notepad window in front of Lilith. GPU readings were 0.000% in every sample.
- Packaging passed after the final rendering changes; the packaged app reports version
  0.1.0 and all three engines available through `--diagnostics`.

## Exit Condition

The end-to-end Lilith POC passes each checkbox in the POC Acceptance Criteria in
`ROADMAP.md`.
