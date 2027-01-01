# Lilith

A gothic Windows desktop vault explorer built with the Blood UI stack, a V filesystem engine, a Rust download service, and a real-time Rust/wgpu 3D renderer.

## WIP Demo

The rigged 3D avatar rendering inside **The Rituals** workspace while the Animation Director runs a Sleep → Awaken → Sleep progression:

![Lilith WIP demo — avatar awakening inside The Rituals](docs/rituals-avatar-progression.gif)

Captured with [`tools/capture-rituals-gif.ps1`](tools/capture-rituals-gif.ps1).

## Build & Run

From PowerShell at the repository root:

```powershell
.\tools\build.ps1
.\tools\build.ps1 --skip-tests
.\tools\build.ps1 -run
```

See [`tools/README.md`](tools/README.md) for details and [`ROADMAP.md`](ROADMAP.md) for the milestone log.
