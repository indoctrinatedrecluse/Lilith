# Lilith Windows package

Run `lilith.exe` from this folder. The V filesystem and Rust download services
are launched automatically. Keep all four executable/library files together.

`lilith.exe --version` prints the app version.
`lilith.exe --diagnostics` reports whether the 3D renderer, V filesystem, and
Rust download service are present beside the app.

To rebuild from source, install Blood, V with MSVC build tools, Rust/Cargo, and
the Windows SDK. Build the renderer from `engines/renderer-wgpu`, the V service
from `engines/filesystem-v`, the Rust download service from
`engines/downloads-rust`, and the Blood app from the repository root. Copy the
resulting `lilith_r3d.dll`, `lilith-fs-v.exe`, `lilith-dl-rs.exe`, and
`lilith.exe` into the repository `build` folder, then run
`packaging/package.ps1`.
