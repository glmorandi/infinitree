# Infinitree — Architecture

[GDD](GDD.md)

Bevy 0.20 compiled to WebAssembly (WebGL 2). No asset files: meshes, textures and sounds are generated at start-up.

| Module | Role |
|---|---|
| `src/economy.rs`, `src/tree.rs` | pure rules and geometry, unit tested |
| `src/main.rs` | `Game` resource, income, app setup |
| `src/scene.rs`, `src/world.rs`, `src/hud.rs`, `src/audio.rs`, `src/menu.rs` | one plugin each |
| `src/settings.rs` | player preferences and their stored form, unit tested |
| `src/quality.rs` | automatic preset from the measured frame rate, unit tested |
| `src/wind.rs`, `src/wind.wesl` | meadow wind in the vertex shader |
| `src/finale.rs` | ending sequence and growth replay, timing unit tested |
| `src/moments.rs` | rare ambient sights, schedule unit tested |
| `src/feel.rs` | button and pop motion |
| `src/textures.rs` | tileable textures and normal maps built at start-up |
| `src/save.rs` | versioned text save; settings under their own key |

- Build: `./build-web.sh` writes `dist/`; `./build-web.sh dev` keeps the `?grow=` preview, which never saves.
- Deploy: `.github/workflows/deploy.yml` tests and builds pull requests, and publishes `main` to GitHub Pages.

## Performance

Fill rate is the limit: 4x multisampling on a dense screen was the largest single cost, so it is off from 1.5 drawn pixels per CSS pixel, and High draws at most 1.6 on desktop. The automatic preset steps down when frames average over 25 ms.
