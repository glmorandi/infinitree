# Essence economy: implementation

**Updated:** 2026-12-27 · [Design](design.md) · [Testing](testing.md)

## Approach
`Economy` is plain Rust with no engine types, so rules and pacing are unit tested. Income uses wall-clock gaps: a gap over 5 s counts as away time and is capped.

## Code map
| File | Role |
|---|---|
| `src/economy.rs` | upgrades, helpers, costs, thresholds, growth, number format |
| `src/world.rs` | what each helper brings to the world |
| `src/main.rs` | income tick, tap rate cap, load and catch-up |
| `src/save.rs` | localStorage save (a file under `target/` when native) |
| `src/hud.rs` | tap surface, upgrade buttons, messages |

## Data and config
- `UPGRADES`, `HELPERS`, `THRESHOLDS`, `AWAY_CAP_SECS`, `CLICKS_PER_SEC_CAP`, `PASSIVE_PER_CLICK` hold the [design numbers](design.md#numbers).
- Saved: version `2`, seed, essence, lifetime, levels, time, muted, helpers, time played (version `1` still loads); written every 5 s and on purchase or mute.

## History
- 2026-12-27: implemented.
