# M4 — Hunt Begins

## Status: Complete

The Rust transfer service and Blood integration compile and start together. Local HTTP
transfers, pause/resume, cancel, resumable integrity, one-shot mode, and the complete
Hunt-to-Vault path were verified against a local test server.

## Components

- `engines/downloads-rust/`: persistent Rust JSON-lines service using `reqwest` with
  Rustls. Transfers stream into `<destination>.part`, send `Range` when resuming, and
  rename the partial file only after a successful response and flush. The one-shot
  `--download <URL> <DEST>` mode emits the same event format.
- `shared/protocol/v1.md`: M4 start/pause/resume/cancel/status commands and lifecycle
  event fields.
- `bridges/rust/dl_bridge.c`: Windows child-process stdin/stdout pipes. The bridge reads
  complete JSON lines without blocking the Blood frame loop.
- `app/shell/dl_ipc.blood`: JSON request construction and the narrow C service binding.
- `app/main.blood`: owns pending download commands and polls engine events, forwarding
  normalized progress to `director_apply_event`.
- `The Hunt`: uses the existing navigation text field for a URL and an editable folder
  field for the destination. It derives a filename from the URL, supports start,
  pause/resume, cancel, retry, and Open in Vault.

## Verification

- `cargo build --release --offline`: passed.
- Local HTTP E2E: **1,550,000 bytes**, exact SHA-256
  `17c35524b6d670e32db29a866a40e7241ddabfb664ada1bf8ff20f9485c29970`.
- Slow local HTTP E2E: resumed from an existing `.part`, paused, resumed, and completed
  **4,518,000 bytes** with exact SHA-256
  `681ace2d9f728b33c28fb80e26290af6575c4a1ac44479fee486dc5273397fbe`.
- Slow local HTTP cancel E2E: emitted `cancelled` and retained its `.part` file.
- One-shot local HTTP E2E: **26,000 bytes**, exact file comparison.
- Full app E2E: Hunt transfer wrote **720,000 bytes** with exact SHA-256
  `332acf97e8d234ec138bd08774bf0d3179534b511abb549aa1239b56c94d1378`, opened the
  destination folder in Vault, exited cleanly, and captured `build/m4-ui-final.bmp`
  (**1920×1140**).
- `blood check`: passed.
- `blood lint`: passed with the same three pre-existing `bool_param_flag` advice notes.
- `blood build -o build/lilith.exe`: passed.
- Short Hunt workspace launch: Rust engine connected, frame saved at 1920×1140, clean
  exit.

The M3 V copy path still batches its event output in the Blood one-shot client; M4's
persistent event pipe is live.
