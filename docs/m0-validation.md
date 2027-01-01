# M0 — Windows Validation Report & Rendering Decision

## Toolchain Snapshot

| Component | Version / Path | Status |
|---|---|---|
| Blood | `0.0.30 (#29ac5249, store vintage #0a10e4f8)` (`C:\blood\bin\blood.exe`) | Updated from `0.0.25` (SHA-256 verified) |
| Rust / Cargo | `rustc 1.101.0 (4fe83d837 2026-12-22)` / `cargo 1.101.0` | Updated from `1.100.1` |
| V | `V 0.5.3 (888d04db, 2026-12-29)` (`C:\v\v.exe`) | Ready |
| LLVM / Clang / LLD | `23.1.7` (`C:\Program Files\LLVM\bin`) | Ready |
| MSVC Build Tools | `14.52.37025` (Visual Studio Enterprise 2026 `18.12.12412.261`) | Ready |
| Windows SDK | `10.0.26100.0` | Ready |

> **Environment note:** The user environment currently defines `BloodPATH=C:\blood\bin` rather than adding `C:\blood\bin` and `C:\Program Files\LLVM\bin` to `PATH`. Add both to `PATH` for interactive shell use.

## What Was Built and Verified

- Manifest: [package.blood](../package.blood) (depends on `ui` `source: .Blood`, `allow_ffi: true`, `allow_callbacks: ["blood_ui_live_relayout_cb"]`; 10 verified dependencies locked in `package.lock`).
- Probe: [app/main.blood](../app/main.blood) — native Win32 + Direct3D 12 + DirectWrite + DirectComposition executable (`build/lilith-m0.exe`, **1.74 MB**, zero external DLLs, ~11s full build).

### Measured Results (`--frames 20`, 960×600 logical pt)

| Check | Result |
|---|---|
| Window lifecycle | Opened and closed cleanly (`ExitCode: 0`) |
| DPI scaling | `960×600` logical pt → `1440×900` physical px (1.5× scale) |
| Custom font (`ui.FACE_USER`) | `Palatino Linotype` loaded (`ok=true`, `"LILITH"` measured `83.765625` pt) |
| Vector ornament canvas (`v.canvas`) | Animated Bezier (`Drift.Slide`), ring (`Drift.Fill`), arc (`Drift.Spin`); `1143` lit px verified |
| Offscreen D3D12 readback | `5184000 / 5184000` bytes exact (`1440×900×4` BGRA8) |
| External texture 3D spike (`UI_CAP_EXTERNAL_TEX`) | Pure-Blood z-buffered Blinn-Phong + Fresnel chalice (`256×256` BGRA8) composited live: **`~297–308 µs`** raster, **`~450–730 µs`** D3D12 upload (`7858` lit px verified) |
| Pixel checks | `title=true (4310 px)`, `ornament=true (1143 px)`, `chalice3d=true (7858 px)` |

### Windows D3D12 Capability Matrix

| Capability | Supported |
|---|---|
| `CAP_EXTERNAL_TEX` | Yes (`ui_gpu_upload_external_pixels`, CPU BGRA8/RGBA8 upload) |
| `CAP_GLASS` | Yes |
| `CAP_SHADER_RELOAD` | Yes |
| `CAP_UI_SCALE` | Yes |
| `CAP_HOTKEYS` | Yes |
| `CAP_QUAD_FROST` | No (explicitly unset on D3D12 backend) |
| `CAP_HAPTICS` | No |

### UI Gotchas Observed

- `v.text` applies `color` and `font` from `Style`, not `bg`/`border`/`pad` — wrap badges/pills in a `v.row`/`v.col` container with `style`.
- Default `v.button` sizing fits tight on labels — style custom gothic buttons explicitly in M1.
- `ui.Border` does not exist; borders use `Style { border_w: f32, border: Option<ui.Color> }`.
- `std.sys.Stdio.eprintln` does not fail (do not wrap in `?`).
- `ui.tokens.Theme` requires `Dep { name: "ui.tokens", source: .Blood }`; bare enum shorthand `.Dark` works without the extra dep.
- Program `main()` must `provide { ui.WindowHost } { ... }` instead of listing it in `needs`.

## Source-Level Rendering Findings & Decision

Inspecting Blood `v0.0.30`'s Windows backend (`pkg/ui/win/d3d12_win.c`, `shaders.hlsl`, `ui_win.h`):

- Blood's D3D12 backend compiles **7 fixed 2D instanced PSOs** (`quad`, `vibrancy`, `tri`, `glyph`, `glyph_ct`, `stroke`, `image`) from precompiled `shaders_dxil.inc`.
- `DepthEnable = FALSE`, `DepthClipEnable = FALSE`, `CullMode = NONE`.
- `pkg/shader` targets WGSL (CPU reference interpreter) and MSL 3.x (Apple Metal) — there is no HLSL/DXIL custom shader path on Windows.
- `UI_CAP_EXTERNAL_TEX` exposes CPU pixel upload (`RGBA8_UNORM_SRGB` / `BGRA8_UNORM_SRGB`), not yet shared `ID3D12Resource*` / DXGI handles.

### Rendering Decision

1. **Keep Blood (`pkg/ui`) for the entire desktop shell, navigation, layout, typography, ornaments (`v.canvas`), motion tokens, and input handling.** It works cleanly on Windows D3D12, compiles fast, and produces tiny standalone binaries with zero external DLLs.
2. **Use a dedicated offscreen 3D renderer (Rust + `wgpu`) for M2's hero relics (chalice/liquid shader + rigged/skinned vampire character)**, streaming rendered RGBA8/BGRA8 frames into Blood's `UI_CAP_EXTERNAL_TEX` slots via `upload_external`.
   - Rust `1.101.0` is already installed and planned for the download engine (`engines/downloads-rust/`).
   - `wgpu` supports full PBR shaders, depth buffering, glTF skeletal skinning, animation clip blending, and custom liquid/Fresnel/refraction shaders on D3D12/Vulkan.
   - Start with CPU readback → `upload_external` (already proven sub-millisecond at `256×256` and ~2–4 ms budgetable at `512×512` with staging buffers). Upgrade to shared DXGI/D3D12 texture handles only if profiling shows CPU readback is a bottleneck at target resolution.
   - Keep the renderer throttled/paused when minimized, occluded, or when animations are reduced in The Sanctum.
