# Procedural tree

**Status:** implemented · **Updated:** 2026-12-27 · [GDD](../../GDD.md) · [Implementation](implementation.md) · [Testing](testing.md)

The centrepiece: one tree, generated from a seed, that keeps growing without ever turning into a different tree (pillars: the tree is the game; grown, not swapped).

## Rules
1. The same seed and growth value always give the same tree.
2. Growth value runs from 0 to 6, one unit per stage, advancing logarithmically with [lifetime Essence](../essence-economy/design.md) between two thresholds.
3. Structure: curved trunk → primary, secondary, then tertiary branches; roots from the base; leaves along branches.
4. Growth never removes or moves an existing branch; it lengthens, thickens and adds.
5. Meshes are rebuilt only when growth crosses a rebuild step. Between steps the whole tree's size eases; new branches appear with their step.
6. Leaves are merged into one mesh per primary branch, plus one for the crown, and each mesh sways in the wind. Finer branches have fewer sides.
7. Stylized painterly look: soft colours, simple shapes, glow and fog; foliage goes from natural green to cosmic colours.

## Numbers
All [ASSUMPTION].

| At end of stage | Height (m) | Trunk width (m) | Branch levels | Look |
|---|---|---|---|---|
| Start | 0.1 | 0.01 | 0 | Sprout, two leaves |
| 1 | 1 | 0.1 | 1 | Sapling |
| 2 | 8 | 0.8 | 2 | Young tree |
| 3 | 80 | 12 | 3 | Ancient giant |
| 4 | 2,000 | 250 | 3 | Above the clouds |
| 5 | planetary | — | 3 | Puff leaves in the crown |
| 6 | beyond the universe | — | 3 | Worlds on the branches |

Heights beyond stage 3 are what the player should perceive; scale is faked with camera and scenery, not huge coordinates.

| Name | Desktop | Mobile |
|---|---|---|
| Frame rate | 60 fps | 30 fps |
| Maximum leaves | 30,000 | 8,000 |
| Twigs per secondary branch | 4 | 2 |

| Name | Value | Unit |
|---|---|---|
| Rebuild steps per stage | 20 | — |
| Growth animation | 1.5 | s |
| Longest frame during a rebuild | 50 | ms |

Target devices: a mid-range laptop with integrated graphics and a mid-range phone [ASSUMPTION].

## Edge cases
- Several steps crossed at once (catch-up, loading): build only the latest, then animate.
- Phone: fewer but larger leaves and fewer twigs, no shadows.

## Open questions
- [ASSUMPTION] No player control over the tree's shape or colour.

## History
- 2026-12-27: stages 5–6 got their own geometry: leaves turn into stars, worlds hang from the branches.
- 2026-12-27: designed; implemented with merged leaf meshes instead of instancing.
