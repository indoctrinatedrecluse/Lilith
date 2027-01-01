# M6 - Indexed Search

## Status: In progress

M6 introduces a recursive filesystem metadata index, compound search filters, streamed
results, and exact duplicate detection. The Vault exposes Find All and Duplicates actions;
F3 starts the current-directory tree search and F4 finds exact duplicate files.

## Index format and refresh

The V filesystem engine writes a JSONL metadata snapshot under
`%USERPROFILE%\AppData\Local\Lilith\index-v1.jsonl`. It walks directories iteratively,
tracks canonical directory paths to avoid cycles, and writes a temporary file before replacing
the active index. Inaccessible entries are counted and skipped. Search and duplicate output
is streamed over the persistent JSON-lines channel.

Each search currently rebuilds the selected directory tree index. Incremental updates,
background watching, user-selected search roots, cancellation, and recovery from an interrupted
index replacement remain open M6 work.

## Query syntax

Tokens are ANDed. Plain tokens match the name or full path. Supported filters include:

- `name:manual`
- `path:documents`
- `ext:pdf`
- `type:folder`, `type:archive`, `type:image`, `type:document`, `type:3d`
- `size>10mb`, `size>=2kb`, `size<1gb`, `size<=500kb`, and `size=0`

`duplicates` groups files by size first, then computes streaming SHA-256 hashes for candidates.
Only groups with at least two matching hashes are returned.

## Verification

- V filesystem production build passed.
- V tests cover compound query filtering and streamed hashing for identical files.
- Local service smoke fixture indexed four entries, matched both duplicate documents with
  `name:duplicate type:document ext:txt size>=2kb`, and found one exact two-file duplicate group.
- The built Lilith app consumed streamed search results through persistent V IPC and exited
  cleanly in the app integration smoke check.
- `tools/build.ps1 --skip-tests` built all engines and the app.
- `tools/build.ps1` passed Blood typecheck/lint/tests, V tests, Rust download tests, and the
  app CLI/window smoke checks. The dedicated indexed-search integration check is now part of
  this script.

## Next M6 work

- Reuse the existing index when unchanged and update affected entries after file operations.
- Add a cancellable background index job with resumable progress and stale-index recovery.
- Let the user select the search root and expose more date/size sort and filter controls.
