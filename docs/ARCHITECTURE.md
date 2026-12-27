# Infinitree — Architecture

[GDD](GDD.md)

Bevy 0.20 compiled to WebAssembly (WebGL 2). No asset files: meshes and sounds are generated at start-up.

| Module | Role |
|---|---|
| `src/economy.rs`, `src/tree.rs` | pure rules and geometry, unit tested |
| `src/main.rs` | `Game` resource, income, app setup |
| `src/scene.rs`, `src/world.rs`, `src/hud.rs`, `src/audio.rs` | one plugin each |
| `src/save.rs` | versioned text save |

- Build: `./build-web.sh` writes `dist/`; `./build-web.sh dev` keeps the `?grow=` preview, which never saves.
- Deploy: `.github/workflows/deploy.yml` tests and builds pull requests, and publishes `main` to GitHub Pages.
