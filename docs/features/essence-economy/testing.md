# Essence economy: testing

**Updated:** 2026-12-27 · [Design](design.md) · [Implementation](implementation.md)

## Acceptance criteria
- [x] A tap yields base, watering and 5% of the rate. *(`src/economy.rs` › click_includes_watering_and_passive_share)*
- [x] Buying spends Essence, not lifetime Essence; locked sources cannot be bought. *(`src/economy.rs` › buying_spends_essence_but_not_lifetime)*
- [x] Away time is capped and never negative. *(`src/economy.rs` › away_time_is_capped_and_never_negative)*
- [x] A simulated buyer finishes in 3–5 hours at three click rates and never waits over 8 minutes. *(`src/economy.rs` › a_playthrough_takes_three_to_five_hours_without_droughts)*
- [x] Helpers join in order, wait for their stage and multiply income. *(`src/economy.rs` › helpers_join_in_order_and_multiply_income)*
- [x] At most 10 taps count per second. *(`src/main.rs` › taps_are_capped_per_second)*
- [x] A save round-trips; malformed saves are rejected or clamped. *(`src/save.rs` tests)*
- [x] In the browser a tap earns, a purchase applies and a returning player is credited. *(manual check 2026-12-27: desktop Chromium pane, dev build, away time faked by editing the save)*
- [ ] A person finishes in 3–5 hours. *(not proven: no full playthrough)*
