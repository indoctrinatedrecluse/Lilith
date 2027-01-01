# M2 — Living Relics Summary

## Status: Complete (Verified Dual-Scene `wgpu` → Blood D3D12 Pipeline)

- **UI Host:** `build/lilith.exe` (**1.82 MB** standalone Win32 + D3D12 + DirectWrite + DirectComposition)
- **3D Renderer:** `build/lilith_r3d.dll` (**7.01 MB** Rust `wgpu 31.0.1` + `naga 31.0.1`, running on **`Vulkan (Intel(R) Graphics)`**; DX12 backend also enabled)
- **Bridge:** [bridges/rust/r3d_bridge.c](../bridges/rust/r3d_bridge.c) dynamic `LoadLibraryA` C ABI loader + Blood `extern service R3d` ([app/shell/r3d.blood](../app/shell/r3d.blood)) with automatic fallback to CPU chalice rasterizer if the DLL is absent
- **Checks:** `cargo build --release` (0 warnings, 1.39s incremental), `blood check` (`ok: check`), `blood lint` (0 errors, 0 warnings)

## Architecture

1. **Normalized Operation Event Model & Animation Director** ([app/animation/director.blood](../app/animation/director.blood))
   - Defines `OpKind`, `OpPhase`, and `OperationEvent` (`operation_id`, `kind`, `phase`, `completed_units`, `total_units`, `rate_bps`, `timestamp_ns`, `error_code`).
   - `director_apply_event` converts semantic facts into target artistic parameters; `director_step` advances smooth exponential damping independent of callback frequency or frame rate.
   - Drives **Chalice** (`chalice_fill`, `chalice_agitation`, `chalice_glow`, `chalice_complete_hold`, `chalice_yaw`) and **Awakening Vampire** (`vampire_awaken`, `vampire_breath_phase`, `vampire_eyelid` + natural blink, `vampire_head_pitch`, `vampire_eye_glow`, `vampire_sway`).
2. **Offscreen GPU Renderer** (`engines/renderer-wgpu/`)
   - `src/shader.wgsl` — True linear-RGB lighting rendered into `Bgra8UnormSrgb` (hardware sRGB encoding matching Blood's D3D12 external SRV), with gothic cathedral arch backdrop, flickering candle key + moonlight fill + crimson rim light, Fresnel metallic gold, glossy crimson blood liquid with multi-octave ripple normals, deep ruby cabochons, glowing emissive vampire eyes, and golden ember motes.
   - `src/mesh.rs` — Verified outward-CCW high-tessellation procedural meshes (stepped chalice + knop + filigree + inner bowl + blood surface + droplets + completion ring; hierarchical vampire bust stand-in with cloak, collar wings, tiara, bowed→upright head rig, parting eyelids, and glowing irises). Ready to swap in real Blender `.glb` + skeletal skinning without changing the Blood boundary.

## Measured GPU Performance (`384×384` BGRA8)

| Scene | Render + Staging Readback | Blood D3D12 Upload |
|---|---|---|
| Relic Chalice | `~2.52 ms` (`2518 µs`) | `~0.84 ms` (`842 µs`) |
| Awakening Vampire (Sleep) | `~1.39 ms` (`1394 µs`) | `~0.78 ms` (`777 µs`) |
| Awakening Vampire (Awaken) | `~1.43 ms` (`1429 µs`) | `~1.16 ms` (`1157 µs`) |

## Verified Views (`1920×1140` @ 1.5× DPI)

- `build/m2-hunt-chalice.png` — The Hunt with live `wgpu` chalice (`Fill 72%`, `Agitation 72%`, `Glow 25%`) + interactive `+20%` / `Complete` / `Pause` / `Reset` controls
- `build/m2-rituals-sleep.png` — The Rituals with sleeping vampire (`Awaken 0%`, bowed head, sealed eyelids, cold moonlight backdrop)
- `build/m2-rituals-awake.png` — The Rituals with awakened vampire (`Awaken 100%`, lifted head, parted glowing eyes, crimson aura & embers)
- `build/m2-vault-vamp.png` — Vault Details view with `Vampire_Idle.fbx` selected showing live `wgpu` vampire preview inside Inspector

## Honest Next-Stage Notes

- The M2 vampire bust is a procedural stand-in validating the real-time hierarchical rig, eyelid/eye-glow interpolation, and dual external texture pipeline. Replacing it with a bespoke Blender `.glb` character (or Mixamo test humanoid) in a future asset pass drops straight into `engines/renderer-wgpu`.
- **Next milestone: M3 — Vault Opens** (V-backed local filesystem engine over narrow versioned JSON-lines IPC, enumerating real directories and driving the Awakening vampire from real copy/move operations).

