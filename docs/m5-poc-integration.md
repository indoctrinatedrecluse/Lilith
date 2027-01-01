# M5 — POC Integration

## Status: In progress

M5 adds persistent asynchronous V filesystem IPC so file operations can run while Rust
downloads continue. The app has a shared event history, file rename/cut/paste, version
and diagnostics commands, and a Windows packaging script. The final visible walkthrough
and minimized/occluded measurements remain.

## Changes

- Blood starts the V filesystem engine as a persistent child and exchanges JSON lines
  through the Windows pipe bridge. A copy or move streams progress while the Blood frame
  loop continues to poll downloads and redraw.
- `mkdir`, `delete`, `copy`, `move`, and `rename` emit normalized operation events.
- The Rituals view keeps a bounded operation history for download and filesystem events.
  The bottom tray reports active operation count and the latest filesystem operation.
- Vault actions use `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, and `F2`; toolbar actions expose Copy,
  Cut, Paste, and Rename. Rename accepts a new name through the toolbar field.
- Copy EOF on exact multiples of the 64 KiB chunk now completes successfully. Move
  destination collisions and source-removal errors are reported.
- `lilith.exe --version` and `--diagnostics` report app version and engine presence.
- `packaging/package.ps1` bundles the app, renderer, V engine, Rust download engine, and
  run instructions.
- Chalice and vampire scenes stop redrawing when their state has settled and there is no
  active operation or explicit simulation. `Reduced` and `Instant` do not render the
  live 3D scenes.

## Verification

- Blood check and build passed. Lint passed with the three existing boolean-parameter
  advice notes.
- V production build passed.
- Persistent V rename, move, and delete passed.
- Blood app async rename passed and captured `build/m5-rename-final.bmp`.
- App concurrency E2E passed: a **32 MiB** V copy with exact-multiple chunk length ran
  concurrently with a **7,000,000-byte** Rust HTTP download. Both output hashes matched
  their sources. Screenshot: `build/m5-full-e2e2.bmp` (**1920×1140**).
- Package creation passed. Running the packaged app’s `--version` and `--diagnostics`
  reported all three engines available.
- Idle hidden Vault app CPU sample: **0.000 s over 4 s**.

## Remaining before closing M5

- Visually inspect a live The Rituals operation-center frame with concurrent progress.
- Measure minimized and occluded behavior and record CPU/GPU samples for reduced motion.
- Walk through and visually verify all POC acceptance criteria, including error and
  recovery states.
