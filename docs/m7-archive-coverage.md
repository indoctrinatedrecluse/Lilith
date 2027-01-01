# M7 Archive Coverage

The filesystem engine can list and extract archives through the Windows `tar.exe`
provided by libarchive. Process calls use literal argument arrays rather than a shell.

Supported and integration-tested formats are ZIP, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, and
TAR.ZST. Extraction requires a destination that does not already exist. Before
writing, the engine rejects absolute paths, `..` path segments, links, and special
file entries. A failed extraction removes its newly created destination.

Commands are available over filesystem IPC as `archive_list` and `archive_extract`,
and through the one-shot CLI as `--archive-list` and `--archive-extract`. The unified
smoke test creates all six formats, lists each, extracts each, and checks an extracted
file. The Vault inspector exposes **Inspect**, an editable extraction destination, and
**Extract Safely**. Extraction lifecycle events enter the shared operation ledger and
Animation Director, so the existing 3D awakening scene responds to the archive action.

Hostile archive fixtures and extraction interruption cases remain part of the M10
hardening work. The app continues to use its Blood composition and the existing
Rust/`wgpu` scene renderer; this phase adds no alternate UI or rendering stack.
