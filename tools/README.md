# Local build runner

Use PowerShell from the repository root:

```powershell
.\tools\build.ps1
```

The default run typechecks and lints Blood, builds the V filesystem service, builds the
Rust renderer and download service, builds the desktop app, then runs the available Blood,
V, and Rust tests plus app CLI/window smoke checks.

```powershell
.\tools\build.ps1 --skip-tests
.\tools\build.ps1 -run
```

`--skip-tests` skips test suites and smoke checks while still building every engine and
the app. `-run` launches `build/lilith.exe` after the normal build and test stages.
Both switches can be combined.
