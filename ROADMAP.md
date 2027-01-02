# Lilith — POC Roadmap & Milestone Log

Detailed checklist and milestone tracker for all M-phases (`M0`–`M5`) leading up to the initial **The Cathedral** POC.

---

## Overview

| Milestone | Status | Work | Exit Condition |
|---|---|---|---|
| **M0 — Technical Validation** | `[x]` Complete | Minimal Blood Windows app; verify windowing, input, fonts, canvas, GPU/shaders, texture composition, and frame scheduling. Spike a 3D scene-to-texture path. | Known-good Windows build and documented rendering decision. |
| **M1 — Cathedral Shell** | `[x]` Complete | Single-pane spatial shell: navigation rail, breadcrumbs, toolbar, content surface, preview/inspector, operation tray, theme tokens, and components. | Visually coherent explorer shell using sample data. |
| **M2 — Living Relics** | `[x]` Complete | Animation Director; real 3D chalice & vampire scenes; simulated events drive fill, turbulence, glow, and character animation. | Two convincing real-time 3D scenes respond smoothly to simulated progress. |
| **M3 — Vault Opens** | `[x]` Complete | Minimal V filesystem domain/bridge; enumerate directories, navigate, select entries, and basic copy/move/mkdir/delete with events. | Real filesystem browsing and operations drive vampire animation. |
| **M4 — Hunt Begins** | `[x]` Complete | Rust HTTP/HTTPS service and live Blood-facing controls/events. | Real download progress drives chalice; completed file visible in explorer. |
| **M5 - POC Integration** | `[x]` Complete | Shared live operation ledger, async filesystem IPC, rename/cut/paste, diagnostics, packaging, lifecycle walkthrough, and idle rendering measurements. | End-to-end Lilith demonstration meeting all POC acceptance criteria. |

---

## POC Acceptance Criteria (§7 — The Cathedral)

- [x] Windows desktop build launches into a recognizably Lilith-branded gothic interface.
- [x] Explorer has one main location view, breadcrumb path, left navigation, and a conventional toolbar.
- [x] Users can navigate folders, select/open items, and switch between grid and details/list views.
- [x] Chalice is a real 3D object; liquid visibly responds to simulated and real download progress.
- [x] Vampire is a real 3D animated character; awakening is driven by simulated and real file-operation progress *(procedural stand-in ready for Blender `.glb` swap)*.
- [x] A real local directory can be browsed through V (`lilith-fs-v.exe`).
- [x] A real HTTP/HTTPS download can be started and its progress displayed (`M4`).
- [x] One unified operation center displays concurrent real download and filesystem operations (`M5`).

---

## [x] M0 — Technical Validation (Complete, 2027-01-01)

Detailed log: [docs/m0-validation.md](docs/m0-validation.md)

### Checklist
- [x] Record exact Blood compiler/runtime/package versions (`Blood 0.0.30`, `Rust 1.101.0`, `V 0.5.3`, `LLVM/Clang 23.1.7`, `MSVC 14.52.37025`, `Windows SDK 10.0.26100.0`).
- [x] Update toolchains cleanly (`Blood 0.0.25 → 0.0.30` SHA-256 verified, `Rust 1.100.1 → 1.101.0`).
- [x] Build and run a minimal Windows x64 native window (`build/lilith-m0.exe`, **1.74 MB**, zero external DLLs, ~11s build, `ExitCode: 0`).
- [x] Verify resizing, DPI scaling (`960×600` pt → `1440×900` px @ 1.5×), input, focus, and window lifecycle.
- [x] Render custom fonts (`Palatino Linotype` via `ui.FACE_USER`, measured `83.765625` pt), vector ornaments (`v.canvas`), images, and alpha-composited panels.
- [x] Audit Blood Windows D3D12 shader/GPU source (`pkg/ui/win/d3d12_win.c`, `shaders.hlsl`, `ui_win.h`).
- [x] Spike a genuine 3D mesh with camera, depth buffer, material, lighting, and `UI_CAP_EXTERNAL_TEX` render-to-texture composition (`~297–308 µs` raster, `~450–730 µs` upload, `5,184,000 / 5,184,000` bytes exact readback).
- [x] Document limitations and lock rendering decision (**Blood `pkg/ui`** for shell + **Rust/`wgpu`** offscreen 3D renderer).

### Key Findings
- Blood's D3D12 backend compiles 7 fixed 2D instanced PSOs (`DepthEnable = FALSE`, `CullMode = NONE`, no user HLSL/DXIL emitter).
- Supported caps: `CAP_EXTERNAL_TEX` (CPU BGRA8/RGBA8 upload), `CAP_GLASS`, `CAP_SHADER_RELOAD`, `CAP_UI_SCALE`, `CAP_HOTKEYS`. Unset: `CAP_QUAD_FROST`, `CAP_HAPTICS`.
- Environment note: `BloodPATH=C:\blood\bin` is set instead of adding `C:\blood\bin` and `C:\Program Files\LLVM\bin` to `PATH`.

---

## [x] M1 — Cathedral Shell (Complete, 2027-01-01)

Detailed log: [docs/m1-cathedral-shell.md](docs/m1-cathedral-shell.md)

### Checklist
- [x] Create gothic design tokens (`app/theme/tokens.blood`: obsidian, stone, oxblood velvet, antique gold, silver, parchment ink).
- [x] Build GPU-drawn vector ornaments and icons (`app/components/ornaments.blood`: winged crest, filigree rules, folder/image/3D-relic/SVG/archive/doc icons, animated progress pulse bar).
- [x] Build reusable controls (`app/components/controls.blood`: bevelled gothic button, nav glyph button, workspace tab, quick-access link, drive row with capacity bar, badge pill).
- [x] Build single-pane spatial shell (`app/shell/shell.blood`): top chrome, nav row (Back/Forward/Up/Refresh + clickable breadcrumbs + live search), context-sensitive toolbar, left rail (`Vault`, `Hunt`, `Rituals`, `Sanctum`), and persistent bottom download tray.
- [x] Implement sample hierarchical explorer (`app/shell/model.blood`), **Grid** and **Details/List** views, empty/no-match state, and collapsible **Preview/Inspector** panel (`app/workspaces/vault.blood`).
- [x] Implement cohesive secondary workspaces (`app/workspaces/secondary.blood`): **The Hunt**, **The Rituals**, and **The Sanctum** (`Full` / `Reduced` / `Instant` animation intensity + diagnostics).
- [x] Wire keyboard navigation (`Arrows`, `Enter`, `Backspace`, `Delete`, `Ctrl+A`, `Ctrl+1`/`2`, `Ctrl+P`, `Escape`) and idle 3D update gating.
- [x] Upgrade text layout from `OutlineText` (`step_with`) to native **DirectWrite measurement (`step_host_with`)**.
- [x] Verify `blood check`, `blood lint` (0 errors, 0 warnings), build (`build/lilith.exe`, **1.88 MB**), and visually inspect all 5 `1920×1140` D3D12 views.

---

## [x] M2 — Living Relics (Complete, 2027-01-01)

Detailed log: [docs/m2-living-relics.md](docs/m2-living-relics.md)

### Checklist
- [x] Define normalized semantic operation event model (`app/animation/director.blood`: `OpKind`, `OpPhase`, `OperationEvent`).
- [x] Implement Blood-side **Animation Director** with frame-rate-independent exponential damping (`director_apply_event`, `director_step`).
- [x] Scaffold Rust `wgpu 31.0.1` offscreen 3D renderer crate (`engines/renderer-wgpu/` → `build/lilith_r3d.dll`, **7.01 MB**, running live on **`Vulkan (Intel(R) Graphics)`** with DX12 enabled).
- [x] Author linear-RGB WGSL shader (`src/shader.wgsl`) rendering into `Bgra8UnormSrgb` (gothic arch backdrop, flickering candle key + moonlight fill + crimson rim, Fresnel gold, rippling blood liquid, ruby cabochons, emissive vampire eyes, golden embers).
- [x] Build verified outward-CCW high-tessellation procedural 3D scenes (`src/mesh.rs`):
  - [x] **The Relic Chalice** (`~2.52 ms` render + `0.84 ms` upload @ `384×384`): stepped lathe goblet, knop, collar, filigree, rising crimson blood liquid, droplets, embers, completion halo ring.
  - [x] **The Awakening Vampire** (`~1.39–1.43 ms` render + `0.78–1.16 ms` upload @ `384×384`): procedural rig stand-in driven by breath, head pitch/lift, eyelid parting + natural blink, hair sway, and crimson/gold eye emissive glow.
- [x] Build dynamic C ABI bridge (`bridges/rust/r3d_bridge.c` + `app/shell/r3d.blood`) with graceful CPU chalice fallback if `lilith_r3d.dll` is absent.
- [x] Wire dual `UI_CAP_EXTERNAL_TEX` slots (`slot 1` = Chalice, `slot 2` = Vampire) into **The Hunt**, **The Rituals**, and **The Vault Inspector** with interactive simulation controls (`Pause`, `+20%`, `Complete`, `Reset`, `Sleep`, `Stir`, `Awaken`).
- [x] Visually verify all 4 end-to-end `1920×1140` views (`m2-hunt-chalice.png`, `m2-rituals-sleep.png`, `m2-rituals-awake.png`, `m2-vault-vamp.png`).
- [x] Add a GPU-skinned glTF/GLB avatar loader with embedded and external 4K base-color maps, mipmapped alpha-tested hair, waist-up portrait framing, and the procedural scene as fallback.
- [x] Load the DaemonGirl facial-expression GLB (53 ARKit-style morph targets matched vertex-for-vertex) and drive an awakening expression from the Animation Director.
- [x] Add hierarchical procedural rig animation driven by Animation Director signals: breathing spine, neck/head, eyelids, gaze saccades, hair/ponytail chains, ears, earrings, and tail.
- [x] Add continuous Sleep → Stir → Awaken behaviour (critically damped spring, staged eyelids, nonlinear crimson eye glow plus crimson backdrop aura/rim), sleeping chest/shoulder breathing, and live idle variation (drowsy/awake blinks, head glances, posture drift) at ~30 fps idle pacing in The Rituals.
- [ ] Load authored animation clips once the supplied GLB includes exported glTF animation tracks (the current file reports zero clips).

---

## [x] M3 — Vault Opens (Complete, 2027-01-01)

Detailed log: [docs/m3-vault-opens.md](docs/m3-vault-opens.md)

### Checklist
- [x] Define narrow, versioned JSON-lines IPC protocol (`shared/protocol/v1.md`, `v: 1`) with zero shared structs or FFI between Blood and V.
- [x] Implement V filesystem engine (`engines/filesystem-v/main.v` → `build/lilith-fs-v.exe`, **389 KB**, compiled with `v -prod -cc msvc`):
  - [x] `ping`, `drives`, `list` (folders first, sizes, extensions, timestamps, parent path), `mkdir`, `delete`, `move`, `quit`.
  - [x] Chunked `copy` (64 KiB chunks) emitting streaming `OperationEvent` progress lines with real bytes/sec.
  - [x] Support both persistent `stdin`/`stdout` JSON-lines IPC and one-shot CLI flags.
- [x] Implement Blood IPC client (`app/shell/fs_ipc.blood`) using `std.sys.run_bytes` + `std.json.Cursor` with auto-detection (`--sample` fallback) and file-type classification.
- [x] Keep `shell_on` pure via pending FS command queue (`pending_fs_cmd`/`arg`/`arg2`); execute real disk ops in `main.blood`. **Correction:** the V engine emits progress lines during copy, but the current Blood M3 client uses one-shot `run_bytes`, so the UI consumes those events after the operation returns rather than live.
- [x] Wire live Windows drive rail, real Quick Access links (`Lilith`, `%USERPROFILE%\Desktop`, `Downloads`, `Documents`, `Pictures`), real-path breadcrumbs, Back/Forward/Up/Refresh, `+ New Folder`, `Duplicate`/`Copy`, and `Delete`.
- [x] Verify V-engine E2E `--mkdir` → `--copy` (**34 live `OperationEvent`s**, exact **2,048,512 bytes**) → `--delete`.
- [x] Make ordinary `delete` non-recursive; populated folders return an I/O error instead of being recursively erased.
- [x] Visually verify real-directory `1920×1140` views (`m3-real-grid.png`, `m3-real-details.png`, `m3-real-shader.png`).

---

## [x] M4 — Hunt Begins (Complete)

Detailed log: [docs/m4-hunt-begins.md](docs/m4-hunt-begins.md)

### Work Completed
- [x] Extend [shared/protocol/v1.md](shared/protocol/v1.md) with `download_start`, `download_pause`, `download_resume`, `download_cancel`, and `download_status`.
- [x] Add Rust HTTP/HTTPS service (`engines/downloads-rust/` → `build/lilith-dl-rs.exe`) with streaming bodies, `Range` resume, `.part` files, throughput/progress fields, and structured network/HTTP/I/O errors.
- [x] Emit normalized JSON-lines lifecycle events and support persistent stdio IPC plus `--download <URL> <DEST>` one-shot mode.
- [x] Add Blood client and Windows pipe bridge (`app/shell/dl_ipc.blood`, `bridges/rust/dl_bridge.c`); keep reducer actions queued and perform IPC in the main loop.
- [x] Add URL start, default `%USERPROFILE%\Downloads` destination, pause/resume/cancel, and live operation tray/chalice progress.
- [x] Verify a local HTTP transfer of **1,550,000 bytes** with exact SHA-256: `17c35524b6d670e32db29a866a40e7241ddabfb664ada1bf8ff20f9485c29970`.
- [x] Verify slow-server resume/pause/resume (**4,518,000 bytes**, exact SHA-256) and cancel with `.part` retention.
- [x] Verify one-shot CLI transfer and app startup with persistent service connected.
- [x] Add editable destination folder, URL-derived filenames, Retry, and Open in Vault actions.
- [x] Run the complete app transfer path against a local HTTP server: **720,000 bytes**, exact SHA-256 `332acf97e8d234ec138bd08774bf0d3179534b511abb549aa1239b56c94d1378`; automatically opened the download folder in Vault.
- [x] Capture a final **1920×1140** frame (`build/m4-ui-final.bmp`).
- [x] Run `cargo build --release --offline`, `blood check`, `blood lint`, build `build/lilith.exe`, and launch the Hunt workspace with the Rust service connected.

### Exit Condition
- Real HTTP/HTTPS download progress drives **The Relic Chalice** live; completed file is visible and selectable inside **The Vault**.

---

## [x] M5 - POC Integration (Complete, 2027-01-01)

Detailed log: [docs/m5-poc-integration.md](docs/m5-poc-integration.md)

### Work Completed
- [x] Run V filesystem actions over persistent nonblocking JSON-lines IPC; progress no longer blocks Blood’s frame loop.
- [x] Feed download and filesystem events into the shared **The Rituals** operation history and show active operation count/details in the bottom tray.
- [x] Implement `F2` Rename and `Ctrl+C`/`Ctrl+X`/`Ctrl+V` copy/cut/paste against the V engine.
- [x] Fix exact 64 KiB multiple file copies being marked failed at EOF; ordinary Delete remains non-recursive and move cleanup reports failures.
- [x] Add `--version`, `--diagnostics`, and `packaging/package.ps1` with a bundled Windows README.
- [x] Verify app-level async rename; persistent V rename/move/delete; concurrent V copy + Rust download; package creation and packaged diagnostics.
- [x] Confirm the idle hidden Vault app used **0.000 s CPU over 4 s** (sampled process CPU time).
- [x] Capture a concurrent-operation showcase frame (`build/m5-full-e2e2.bmp`, **1920×1140**).
- [x] Gate idle UI animation on real active work; seeded sample transfers and operations no longer pulse while idle.
- [x] Add `--animation` selection and deterministic download pause/resume/cancel walkthrough controls.
- [x] Measure visible, minimized, and occluded idle rendering for all animation modes; record CPU/GPU samples in the M5 log.
- [x] Capture overlapping, failed, paused, cancelled, and completed operation states; verify package diagnostics after the final rendering changes.

### Final M5 Walkthrough
- [x] Capture a visible **The Rituals** operation-center frame while a 256 MiB filesystem copy and HTTP download are both progressing.
- [x] Verify running, paused, cancelled, failed, and completed operation states in the app. Resume/retry behavior is covered by M4 Rust transfer lifecycle checks.
- [x] Measure visible, minimized, and occluded idle rendering for Full/Reduced/Instant modes and record per-process CPU/GPU samples.
- [x] Run the final POC acceptance walkthrough; the unified operation-center criterion is checked above.

### Exit Condition
- End-to-end Lilith demonstration passing every checkbox in **POC Acceptance Criteria** above.

---

## Post-POC Product Phases
### M6 - Indexed Search

Detailed log: [docs/m6-indexed-search.md](docs/m6-indexed-search.md)

- [x] Recursively index filesystem metadata into a replace-on-success JSONL snapshot, skipping inaccessible paths and guarding against directory cycles.
- [x] Add compound `name:`, `path:`, `ext:`, `type:`, and size filters with streamed search results.
- [x] Find exact duplicates by size prefilter plus streaming SHA-256 verification.
- [x] Connect The Vault Find All and Duplicates actions to persistent V IPC and the operation ledger.
- [x] Add V, Blood, and Rust tests plus app-level search integration to `tools/build.ps1`.
- [ ] Add incremental index refresh after filesystem changes and background watcher-based updates.
- [ ] Complete root selection, cancellation, and partial-index recovery cases.

## [x] M7 - Archive Coverage (Complete)

Detailed log: [docs/m7-archive-coverage.md](docs/m7-archive-coverage.md)

- [x] Add archive listing and extraction commands to the filesystem engine using Windows libarchive `tar.exe` with literal process arguments.
- [x] Support ZIP and common tar/compressed-tar formats exposed by libarchive.
- [x] Reject absolute and parent-traversal entry paths before extraction.
- [x] Reject links and special file entries; require a new destination and remove partial output when extraction fails.
- [x] Add archive list/extract integration coverage to the unified smoke workflow.
- [x] Add a user-facing archive inspector and editable extraction destination flow to the Vault inspector.
- [x] Route extraction lifecycle events through the operation ledger and Animation Director.
- [x] Verify the ZIP/TAR/TAR.GZ/TAR.BZ2/TAR.XZ/TAR.ZST format matrix and app-to-engine extraction flow.
- [ ] Add hostile archive fixtures and interruption/fault recovery checks in M10 hardening.


| Milestone | Status | Scope | Exit condition |
|---|---|---|---|
| **M6 - Indexed Search** | `[~]` In progress | Persistent full-tree index, rich query filters, incremental refresh, exact duplicate detection. | Index/search/duplicates work against a real tree and are exposed through the app workflow. |
| **M7 - Archive Coverage** | `[x]` Complete | Inspect/extract ZIP and common tar/compressed-tar formats through the filesystem engine and Vault inspector. | Common-format matrix passes; traversal/link/special-file protections are active and extraction drives the operation/animation model. |
| **M8 - Plugin Platform** | `[ ]` Planned | Versioned local plugin manifests, capabilities, discovery, and a constrained scripting host. | Plugins can be installed, enabled, permissioned, updated, and removed without compromising the host. |
| **M9 - Scale and Performance** | `[ ]` Planned | 10k+ item virtualization, indexed incremental updates, profiling, native OLE drag/drop and zero-copy feasibility. | Large trees stay responsive and measured bottlenecks have an implementation plan. |
| **M10 - Resilience Hardening** | `[ ]` Planned | Durable operation journal, crash-safe downloads/filesystem actions, recovery and repair flows. | Fault injection and restart recovery preserve user data and report operation outcomes. |
| **M11 - UI Focus** | `[ ]` Planned | Visual system, workspace layout, interaction polish, and accessibility after behavior is hardened. | UI review is based on stable flows and completed capability work. |

`tools/build.ps1` is the local build/test entry point. Run `tools\build.ps1` to build and test,
`tools\build.ps1 --skip-tests` to build only, or `tools\build.ps1 -run` to build, test, and
launch the app.

---

## Deferred Beyond POC

- Torrent / magnet download workflows
- Browser extensions and media extraction
- Hostile archive fixtures and extraction interruption/fault recovery (M10)
- Plugin marketplace / scripting ecosystem
- Full indexing, duplicate detection, and advanced search
- Enterprise-grade crash/recovery guarantees
- Deep performance tuning, virtualized 10k+ row scrolling, native OLE drag-and-drop, and shared DXGI/D3D12 zero-copy texture handles
