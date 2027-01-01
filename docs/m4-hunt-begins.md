# M4 — Hunt Begins

## Current status: Core implementation complete; final interaction verification remains

The Rust transfer service and Blood integration compile and start together. Local HTTP
transfers, pause/resume, cancel, resumable integrity, and one-shot mode were verified
against a test server. The remaining gap is a complete transfer started from the Hunt UI
and visibly confirmed in Vault, plus destination selection.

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
- `The Hunt`: uses the existing navigation text field for a URL, saves under the user's
  Downloads directory with a generated `.download` name, and exposes start,
  pause/resume, and cancel controls.

## Verification

- `cargo build --release --offline`: passed.
- Local HTTP E2E: **1,550,000 bytes**, exact SHA-256
  `17c35524b6d670e32db29a866a40e7241ddabfb664ada1bf8ff20f9485c29970`.
- Slow local HTTP E2E: resumed from an existing `.part`, paused, resumed, and completed
  **4,518,000 bytes** with exact SHA-256
  `681ace2d9f728b33c28fb80e26290af6575c4a1ac44479fee486dc5273397fbe`.
- Slow local HTTP cancel E2E: emitted `cancelled` and retained its `.part` file.
- One-shot local HTTP E2E: **26,000 bytes**, exact file comparison.
- `blood check`: passed.
- `blood lint`: passed with the same three pre-existing `bool_param_flag` advice notes.
- `blood build -o build/lilith.exe`: passed.
- Short Hunt workspace launch: Rust engine connected, frame saved at 1920×1140, clean
  exit.

## Known gaps before closing M4

- Add a destination picker and a useful output filename derived from the URL or response.
- Verify the completed file appears in Vault and capture a final M4 screenshot.
- The M3 V copy path still batches its event output in the Blood one-shot client; M4's
  persistent event pipe is live.
