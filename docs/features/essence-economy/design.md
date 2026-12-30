# Essence economy

**Status:** implemented · **Updated:** 2026-12-27 · [GDD](../../GDD.md) · [Implementation](implementation.md) · [Testing](testing.md)

The player clicks to nurture the tree and buys upgrades until it mostly grows by itself. One resource, Essence, keeps it calm and readable (pillar: a journey with an end).

## Rules
1. A click or tap on the scene gives `(1 + watering level) × helper tap bonus + 5% of the passive rate` Essence.
2. Each source adds `level × output` Essence per second, multiplied by every helper's growth bonus. Until the first source is bought, a base trickle of 0.5 Essence per second applies. A source can be bought once its stage is reached.
3. Level n+1 costs `base cost × growth^n`. Every upgrade has a maximum level.
4. **Essence** is spent on upgrades. **Lifetime Essence** only increases; it sets tree size and stage.
5. A stage starts when lifetime Essence reaches its threshold. Reaching the last threshold starts the ending, once.
6. Helpers are one-off purchases, offered one at a time in a fixed order once their stage is reached. Each multiplies income and appears in the world.
7. An upgrade or helper appears in the shop once lifetime Essence nears its price (80% for the watering can, 30% for the rest).
8. Away time (page closed or tab hidden) is credited at the passive rate, up to the cap. Clicks are never simulated.
9. Each source shows a piece in the world at levels 1, 10, 25 and 60. The watering can drops a sprinkle at each lifetime mark: 640K Essence, then 1.25 times more each time, up to 46 sprinkles. In the three simulated playthroughs no stretch from stage 3 to the ending goes more than 12 minutes without a visible milestone (unit tested).

## Numbers
All [ASSUMPTION], fitted with a simulation of a player buying the best value, not yet playtested.

| Upgrade | Unlocks in stage | Output per level | Base cost | Cost growth | Max level |
|---|---|---|---|---|---|
| Watering can | 1 | +1 per click | 12 | 1.3 | 30 |
| Morning dew | 1 | 2 /s | 300 | 1.16 | 60 |
| Mycelium | 3 | 12 /s | 2,160 | 1.16 | 60 |
| Gentle rain | 4 | 72 /s | 38,880 | 1.16 | 60 |
| Starlight | 5 | 432 /s | 699,840 | 1.16 | 60 |
| Echoes of worlds | 6 | 2,592 /s | 6,298,560 | 1.16 | 60 |

| Helper | Offered in stage | Cost | Bonus |
|---|---|---|---|
| Butterflies | 1 | 300 | taps ×2 |
| Songbirds | 2 | 1,200 | growth ×1.5 |
| Mushroom ring | 2 | 7,200 | growth ×1.5 |
| Quiet pond | 3 | 21,600 | growth ×1.5 |
| Elder grove | 3 | 129,600 | growth ×1.5 |
| Sky whales | 4 | 388,800 | growth ×1.5 |
| Rainbow | 4 | 2,332,800 | growth ×1.5 |
| Aurora | 5 | 6,998,400 | growth ×1.5 |
| Little moons | 5 | 41,990,400 | growth ×1.5 |
| Galaxies | 6 | 125,971,200 | growth ×1.5 |

| Reaching | Lifetime Essence | Simulated minute |
|---|---|---|
| Stage 2 | 100,000 | 10 |
| Stage 3 | 640,000 | 55 |
| Stage 4 | 10,000,000 | 120 |
| Stage 5 | 160,000,000 | 197 |
| Stage 6 | 1,900,000,000 | 273 |
| Ending | 12,000,000,000 | 321 |

| Name | Value | Unit |
|---|---|---|
| Passive share per click | 5 | % of rate |
| Away-time cap | 30 | minutes per absence |

The minutes assume 3 clicks/s for 10 minutes, 1.5 until minute 30, then 0.3. A constant 4 clicks/s ends near minute 245; almost no clicks after minute 15 ends near 335. The three simulated runs end at 321, 245 and 335 minutes. No simulated wait between purchases exceeds 8 minutes. Away time and decision delays are not modelled.

## Edge cases
- Fast or multi-finger input: count at most 10 clicks per second [ASSUMPTION].
- Device clock moved back: away time is zero, never negative.
- After the ending: the shop disappears and a completion card shows the time played; closing it leaves the tree to admire.
- A finished upgrade leaves the shop.
- Keyboard: Space or Enter taps the tree.
- Tapping the HUD never counts as a tap on the tree.

## Open questions
- [ASSUMPTION] Sources need no active abilities or choices between branches of upgrades.
- Do waits of up to 8 minutes late in the game feel calm or dull? Playtest.

## History
- 2026-12-30: added a base trickle of 0.5 Essence/s until the first source is bought (the first source still costs 300), so a run does not start at zero.
- 2026-12-30: doubled the base cost of Mycelium, Gentle rain and Starlight, so their levels 1, 10 and 25 spread out after unlock (in the normal run: 2.7 to 4.5 minutes from level 1 to 10, and 8.3 to 22.2 from 10 to 25). The target playthrough widened to 3–6 hours.
- 2026-12-27: added helpers, earlier Morning dew, new costs and thresholds, to remove waits of up to 42 minutes.
- 2026-12-27: designed and implemented.
