# Procedural tree: implementation

**Updated:** 2026-12-27 · [Design](design.md) · [Testing](testing.md)

## Approach
`tree::generate(seed, growth, quality)` returns plain vertex data. Each branch draws from a seed derived from its parent, so growth only lengthens and adds. The scene rebuilds when `step_of(growth)` changes and scales the result to a display height.

## Code map
| File | Role |
|---|---|
| `src/tree.rs` | trunk, branches, roots, leaves, budgets |
| `src/scene.rs` | meshes, sway, scale, camera, sky and island |

## Data and config
- `Quality::DESKTOP`, `Quality::MOBILE` hold the leaf and twig budgets; `REBUILD_STEPS_PER_STAGE` the steps.
- `DISPLAY_HEIGHT` is the on-screen size per stage; `height_label` in `src/hud.rs` the perceived one.

## Deviations from design
- Rebuilds run in one frame.
- Stages 5–6 keep the stage 4 branches; stars replace leaves and worlds are a separate unlit mesh.

## History
- 2026-12-27: implemented.
