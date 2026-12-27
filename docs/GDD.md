# Infinitree — Game Design Document

**Version:** 0.8 · **Updated:** 2026-12-27 · [Features](#feature-index) · [Decisions](#decisions) · [Change log](#change-log) · [Architecture](ARCHITECTURE.md)

## Summary
A relaxing 3D incremental game in which you nurture a sprout into a tree that reaches beyond the universe. You click, buy upgrades and let the tree grow on its own while the world changes around it. It has a definitive ending after 3–5 hours: no prestige, no reset, no endless grind.

| | |
|---|---|
| Genre and camera | 3D incremental / idle; cinematic, gently moving camera |
| Audience | Casual players looking for something calm [ASSUMPTION] |
| Platforms and input | Desktop and mobile browsers; mouse or touch |
| Session | 3–5 hours to the ending, over one or more visits |
| Engine | Bevy (Rust) compiled to WebAssembly, hosted on GitHub Pages |
| Scope | Small release; first milestone is one beautiful meadow with a sprout |

## Pillars
1. **The tree is the game.** Progress is seen first in the tree's shape, size and light; numbers only support that.
2. **Digital sanctuary.** No timers, punishment or flashing effects; it is pleasant to leave running and watch.
3. **A journey with an end.** Every upgrade moves toward the finale; nothing resets and nothing loops.
4. **Grown, not swapped.** The tree and surroundings are generated procedurally, never a handful of static models.

## Core loop
```
click → Essence → buy an upgrade or invite a helper → the tree grows on its own → the world changes → new upgrades
```
- **Seconds:** click the tree for [Essence](features/essence-economy/design.md), watch it [grow](features/procedural-tree/design.md).
- **Minutes:** buy upgrades; the tree gains branches, leaves and roots.
- **Session and between sessions:** reach new stages; a short, capped catch-up greets a returning player.

## Feature index
| Feature | Status | Scope | Summary | Docs |
|---|---|---|---|---|
| Essence economy | implemented | MVP | One resource; clicks and sources earn it, helpers multiply it, lifetime total drives growth and stages | [design](features/essence-economy/design.md) |
| Procedural tree | implemented | MVP | Seeded trunk, branches, roots and leaves that grow with progress | [design](features/procedural-tree/design.md) |
| Atmosphere and audio | implemented | MVP | Procedural textures, contact shade, particles, fog, day/night light; synthesised music, nature sounds and effects | — |
| Camera | in progress | MVP | Starts close on the sprout, pulls back and tilts up as the tree grows | — |
| HUD and upgrade menu | in progress | MVP | Essence, rate, upgrade list, progress to the next stage; touch friendly | — |
| Web build and deploy | in progress | MVP | WASM build published to GitHub Pages | — |
| Save and catch-up | in progress | later | Browser save of seed and progress | — |
| Environment stages | in progress | later | Meadow → awakening → ancient forest → sky → cosmos → Infinitree | — |
| Ending | implemented | later | Blossoms, the camera draws back among other universes, then credits; the growth can be replayed in 30 s | — |
| Rare moments | implemented | later | Shooting star, fireflies at night, a fox asleep by the trunk; nothing to collect | — |
| Menus and settings | implemented | MVP | Title and pause menus, restart; graphics presets, four volumes, camera, key remapping, accessibility; all saved | — |

## Stages
Stages are reached by growth, not by timers. Times are targets; thresholds are in the [economy note](features/essence-economy/design.md#numbers).

| Stage | Target minutes | Sight | New |
|---|---|---|---|
| 1 The Beginning | 0–10 | Sprout in a meadow, first leaves and roots | Clicking, watering, automatic growth, butterflies |
| 2 The Awakening | 10–60 | A recognisable tree; grass and flowers spread | Songbirds, mushroom ring |
| 3 The Ancient Forest | 60–120 | Colossal trunk, sprawling roots, a living ecosystem | Stronger automation |
| 4 Beyond the Sky | 120–180 | Above the clouds, wind | New source |
| 5 Cosmic Growth | 180–240 | Space, planets, stars as leaves | New source |
| 6 Infinitree | 240–300 | Universes as branches, peaceful ending | Final source and finale |

## Milestones
1. **M1, sprout in a meadow:** economy (stages 1–2), procedural tree, camera, HUD, ambient audio, web deploy · done when: the GitHub Pages build runs on a desktop and a phone, clicking and one automatic upgrade visibly grow the sprout, and the first 5 minutes look good enough to keep watching.
2. **M2, the journey:** stages 3–6, environments, save, ending · done when: a full playthrough from a fresh save reaches the completion screen in 3–5 hours.
3. **M3, polish:** quality settings, audio, final transformation · done when: the performance budgets in the [tree note](features/procedural-tree/design.md#numbers) hold on the target devices.

## Game-level acceptance
- A playthrough with no prior knowledge ends in 3–5 hours.
- Each of the six stages is recognisable from a screenshot without the HUD.
- After the ending nothing asks the player to keep going.

## Decisions
| ID | Date | Decision | Alternatives considered | Why | Affects |
|---|---|---|---|---|---|
| D-001 | 2026-12-27 | Desktop and mobile browsers | desktop first; desktop only | owner's choice; sets touch UI and phone GPU budget from day one | all |
| D-002 | 2026-12-27 | Capped catch-up for away time | only while open; full offline | rewards returning without skipping the journey | [economy](features/essence-economy/design.md) |
| D-003 | 2026-12-27 | Painterly stylized art | low-poly; near-realistic | achievable with procedural meshes in a browser | [tree](features/procedural-tree/design.md) |
| D-004 | 2026-12-27 | One resource, Essence; spending never shrinks the tree | several resources; growth as currency | simple to read and to balance; the tree only moves forward | [economy](features/essence-economy/design.md) |
| D-005 | 2026-12-27 | Stage 1 lasts about 10 minutes, with automatic growth inside it | 20 minutes of clicking only | clicking alone drags | [economy](features/essence-economy/design.md) |
| D-006 | 2026-12-27 | Ten one-off helpers, each visible in the world | only levelled sources | rewards the player with sight, and removes long waits | [economy](features/essence-economy/design.md) |

## Open questions
- **Assumptions to confirm:** casual audience; every number marked [ASSUMPTION] in the feature notes.
- **Risk, graphics on the web:** which fog, shadow and wind effects work at the target frame rate, especially on phones. Find out with an M1 spike before building environments.
- **Risk, download size:** measure the WASM and asset size of the first deploy.
- **Risk, beauty:** procedural trees can look mechanical. Judge the M1 sprout and a stage 3 test tree by eye early.

## Change log
**0.8 (2026-12-27):** stars for leaves in stage 5 and worlds on the branches in stage 6; finale with blossoms, other universes, credits and a growth replay; shooting star, fireflies and a sleeping fox.
**0.7 (2026-12-27):** automatic graphics preset per device that steps down when frames are slow; resolution setting on the web; wind in grass and flowers; bluer, brighter daytime sky.
**0.6 (2026-12-27):** polish: buttons answer hover and press, shop shows the wait for a price, title and pause stand beside the tree, pausing saves, sound fades in and softens while paused.
**0.5 (2026-12-27):** title, pause and settings menus; restart with confirmation; separate music, nature and effect volumes; painterly ground, bark, rock and grass; nothing grows while a menu is open.
**0.4 (2026-12-27):** minimal interface (six-part journey line, shop column or rows, fading messages), ten-minute day cycle before space, stage celebration, admire mode (button or H), calmer opening, rock keel and ringed planet.
**0.3 (2026-12-27):** helpers, retuned pacing, sky, mountains, forest and completion card.
**0.2 (2026-12-27):** first playable web build: economy, tree, sky stages, save, audio.
**0.1 (2026-12-27):** first draft; economy and procedural tree designed.
