# M1 — Cathedral Shell Summary

## Status: Complete (Verified on Windows D3D12)

- **Executable:** `build/lilith.exe` (**1.88 MB** standalone Win32 + D3D12 + DirectWrite + DirectComposition binary, zero external DLLs)
- **Checks:** `blood check` (`ok: check`), `blood lint` (0 warnings, 0 errors; 2 minor `bool_param_flag` advice notes)
- **Text layout upgrade:** Switched `Scene.step_with` (`OutlineText`) to **`Scene.step_host_with` (native DirectWrite measurement)** — eliminated every uppercase/serif truncation and made button pills, breadcrumbs, badges, and wrapped copy pixel-accurate.

## Module Layout

| File | Responsibility |
|---|---|
| `app/theme/tokens.blood` | Obsidian, stone, oxblood velvet, antique gold, silver, parchment ink tokens & layout constants |
| `app/components/ornaments.blood` | GPU-drawn `v.canvas` vector assets: Lilith winged crest, filigree rule, gothic folder/image/3D-relic/SVG/archive/doc icons, animated download pulse bar |
| `app/components/controls.blood` | Reusable bevelled gothic button, nav glyph button, workspace rail tab, quick-access link, drive row with capacity bar, badge pill |
| `app/shell/model.blood` | Sample hierarchical filesystem (`This PC`, `C:\`–`F:\`, `D:\Artworks\Gothic`), navigation history, live case-insensitive search, folder-first sorting, downloads/rituals state, and 3D chalice software rasterizer |
| `app/workspaces/vault.blood` | Single-pane spatial explorer (Grid + Details views), empty/no-match state, and collapsible Inspector panel with live 3D chalice preview for `.blend`/`.glb`/`.fbx`/relic entries |
| `app/workspaces/secondary.blood` | Cohesive **The Hunt** (downloads queue + large live 3D chalice), **The Rituals** (file operations ledger), and **The Sanctum** (animation intensity Full/Reduced/Instant + diagnostics) |
| `app/shell/shell.blood` | Top chrome, nav row (Back/Forward/Up/Refresh + clickable breadcrumbs + live search), context-sensitive toolbar, left rail, workspace router, persistent bottom download tray, keyboard shortcuts, and reducer |
| `app/main.blood` | Thin entrypoint with `ui.WindowHost` setup, Palatino Linotype custom font, idle-aware 3D update gating, and CLI flags (`--frames`, `--bmp`, `--workspace`, `--view`, `--select`) |

## Verified Views (`1920×1140` @ 1.5× DPI)

- `build/m1-vault-grid.png` — Vault Grid view (`Lilith_001.png` selected, inspector metadata)
- `build/m1-vault-3d.png` — Vault Grid view (`Chalice_Model.blend` selected, live 3D chalice preview in inspector)
- `build/m1-vault-details.png` — Vault Details/List view (`Cathedral.glb` selected, high-contrast columns + 3D preview)
- `build/m1-hunt.png` — The Hunt downloads queue + live 3D chalice card
- `build/m1-sanctum.png` — The Sanctum animation intensity controls + runtime diagnostics

## Next: M2 — Living Relics

1. Introduce a dedicated Rust + `wgpu` offscreen 3D renderer crate (`engines/renderer-wgpu/` or `bridges/rust/`) streaming BGRA8 frames into Blood's `UI_CAP_EXTERNAL_TEX` slots.
2. Build the **Animation Director** mapping normalized semantic operation events to smooth visual parameters (fill level, liquid agitation, bubble rate, vampire awakening blend, eye emissive ramp).
3. Integrate real `.glb` assets: gold chalice with shader-driven crimson liquid + rigged humanoid vampire test scene.

