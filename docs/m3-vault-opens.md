# M3 — Vault Opens Summary

## Status: Complete (Verified Blood ↔ V JSON-lines IPC)

- **UI Host:** `build/lilith.exe` (**2.05 MB** Blood Win32 + D3D12 + DirectWrite + DirectComposition)
- **3D Renderer:** `build/lilith_r3d.dll` (**7.01 MB** Rust `wgpu 31.0.1` Vulkan/DX12)
- **Filesystem Engine:** `build/lilith-fs-v.exe` (**389 KB** V `0.5.3`, compiled with `-prod -cc msvc`)
- **IPC Contract:** [shared/protocol/v1.md](../shared/protocol/v1.md) — versioned JSON-lines (`v: 1`), zero shared structs or FFI between Blood and V

## What Was Built

1. **V Filesystem Engine** ([engines/filesystem-v/main.v](../engines/filesystem-v/main.v))
   - Enumerates real local Windows drive roots (`C:\`–`Z:\`), lists real directory contents (folders first, byte sizes, extensions, formatted timestamps, parent path), handles `mkdir`, `delete`, chunked `copy` (64 KiB chunks emitting streaming `OperationEvent` progress lines with real bytes/sec), `move` (with cross-volume fallback), `ping`, and `quit`.
   - Supports both persistent `stdin`/`stdout` JSON-lines IPC mode and one-shot CLI flags (`--ping`, `--drives`, `--list`, `--mkdir`, `--delete`, `--copy`, `--move`).
   - Built with `-cc msvc` because V's default MinGW `gcc` on this host lacks `-municode`.
2. **Blood IPC Client** ([app/shell/fs_ipc.blood](../app/shell/fs_ipc.blood))
   - Uses `std.sys.run_bytes` + `std.json.Cursor` (no custom JSON parser, no C ABI).
   - Auto-detects `lilith-fs-v.exe` (passes `--sample` to force the sample VFS).
   - Uses a clean **pending FS command queue** on `State` (`pending_fs_cmd`/`arg`/`arg2`) so UI event reducer `shell_on` stays pure (zero `std.sys.Process` effect leakage). `main.blood` executes disk ops and applies emitted `OperationEvent`s to the **Animation Director** and **The Rituals** ledger after the one-shot process returns. The V engine writes progress lines while copying, but the M3 Blood client does not display those lines in real time.
   - Ordinary Delete is non-recursive: populated directories fail instead of being removed. Cross-volume directory move still has explicit recursive copy/remove semantics.
   - Safety verification against a populated test directory returned `io_error` and preserved its child file.
3. **Real Navigation & File Actions**
   - Live Windows drive rail (`C:\`, `D:\`, `E:\`), Quick Access (`Lilith`, `%USERPROFILE%\Desktop`, `Downloads`, `Documents`, `Pictures`), clickable real-path breadcrumbs, Back/Forward/Up/Refresh, double-click/Enter folder traversal, `+ New Folder`, `Duplicate`/`Copy`, `Delete`.
   - Real file-type classification (`Blood Source`, `Rust Source`, `V Source`, `C Source`, `docx Doc`, `wgsl 3D Relic`, etc.).

## Verified Views (`1920×1140` @ 1.5× DPI)

- `build/m3-real-grid.png` — Real `D:\Projects\Lilith` in Grid view (11 entries, live breadcrumbs, real drives `C:\`/`D:\`/`E:\`)
- `build/m3-real-details.png` — Real `D:\Projects\Lilith` in Details view with exact byte sizes and timestamps
- `build/m3-real-shader.png` — Real `D:\Projects\Lilith\engines\renderer-wgpu\src` (`lib.rs`, `mesh.rs`, `shader.wgsl` classified as `wgsl 3D Relic`)

## Next: M4 — Hunt Begins

1. Implement the Rust HTTP/HTTPS transfer service (`engines/downloads-rust/`) speaking the same `shared/protocol/v1.md` JSON-lines contract (resumable downloads, real speed/ETA, pause/resume/cancel).
2. Wire **The Hunt** controls to persistent Rust transfers driving **The Relic Chalice** live, with completed files browsable inside **The Vault**.

