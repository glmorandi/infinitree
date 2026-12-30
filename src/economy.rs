//! Essence economy. Numbers: docs/features/essence-economy/design.md.

pub struct Source {
    pub name: &'static str,
    pub stage: usize,
    pub output: f64,
    pub base_cost: f64,
    pub growth: f64,
    pub max: u32,
}

const fn src(name: &'static str, stage: usize, output: f64, base_cost: f64) -> Source {
    Source { name, stage, output, base_cost, growth: 1.16, max: 60 }
}

/// Index 0 raises the click value; the rest add Essence per second.
pub const UPGRADES: [Source; 6] = [
    Source { name: "Watering can", stage: 1, output: 1.0, base_cost: 12.0, growth: 1.3, max: 30 },
    src("Morning dew", 1, 2.0, 300.0),
    src("Mycelium", 3, 12.0, 1_080.0),
    src("Gentle rain", 4, 72.0, 19_440.0),
    src("Starlight", 5, 432.0, 349_920.0),
    src("Echoes of worlds", 6, 2_592.0, 6_298_560.0),
];

/// A one-off purchase that multiplies income and brings something to life in the world.
pub struct Helper {
    pub name: &'static str,
    pub stage: usize,
    pub cost: f64,
    pub passive: f64,
    pub tap: f64,
}

const fn helper(name: &'static str, stage: usize, cost: f64) -> Helper {
    Helper { name, stage, cost, passive: 1.5, tap: 1.0 }
}

/// Offered one at a time, in this order.
pub const HELPERS: [Helper; 10] = [
    Helper { name: "Butterflies", stage: 1, cost: 300.0, passive: 1.0, tap: 2.0 },
    helper("Songbirds", 2, 1_200.0),
    helper("Mushroom ring", 2, 7_200.0),
    helper("Quiet pond", 3, 21_600.0),
    helper("Elder grove", 3, 129_600.0),
    helper("Sky whales", 4, 388_800.0),
    helper("Rainbow", 4, 2_332_800.0),
    helper("Aurora", 5, 6_998_400.0),
    helper("Little moons", 5, 41_990_400.0),
    helper("Galaxies", 6, 125_971_200.0),
];

/// Lifetime Essence that starts stage 2..=6, then the ending.
pub const THRESHOLDS: [f64; 6] = [100e3, 640e3, 10e6, 160e6, 1.9e9, 12e9];
pub const STAGE_NAMES: [&str; 6] = [
    "The Beginning",
    "The Awakening",
    "The Ancient Forest",
    "Beyond the Sky",
    "Cosmic Growth",
    "Infinitree",
];
/// Lifetime Essence where `stage` (1..=6) begins.
pub fn stage_start(stage: usize) -> f64 {
    if stage <= 1 { 0.0 } else { THRESHOLDS[stage - 2] }
}

const PASSIVE_PER_CLICK: f64 = 0.05;
pub const AWAY_CAP_SECS: f64 = 30.0 * 60.0;
pub const CLICKS_PER_SEC_CAP: u32 = 10;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Economy {
    pub essence: f64,
    pub lifetime: f64,
    pub levels: [u32; 6],
    /// How many of `HELPERS` have joined.
    pub helpers: usize,
}

impl Economy {
    pub fn rate(&self) -> f64 {
        let base: f64 = (1..6).map(|i| self.levels[i] as f64 * UPGRADES[i].output).sum();
        base * self.joined().map(|h| h.passive).product::<f64>()
    }

    pub fn click_value(&self) -> f64 {
        let hand = 1.0 + self.levels[0] as f64 * UPGRADES[0].output;
        hand * self.joined().map(|h| h.tap).product::<f64>() + PASSIVE_PER_CLICK * self.rate()
    }

    pub fn joined(&self) -> impl Iterator<Item = &'static Helper> {
        HELPERS.iter().take(self.helpers)
    }

    /// The helper on offer, once its stage is reached.
    pub fn next_helper(&self) -> Option<&'static Helper> {
        HELPERS.get(self.helpers).filter(|h| self.stage() >= h.stage)
    }

    pub fn invite_helper(&mut self) -> bool {
        match self.next_helper() {
            Some(h) if self.essence >= h.cost => {
                self.essence -= h.cost;
                self.helpers += 1;
                true
            }
            _ => false,
        }
    }

    /// 1..=6
    pub fn stage(&self) -> usize {
        1 + THRESHOLDS[..5].iter().filter(|&&t| self.lifetime >= t).count()
    }

    pub fn ended(&self) -> bool {
        self.lifetime >= THRESHOLDS[5]
    }

    /// Seconds to the next stage (the ending, from stage 6) at passive income plus `taps_per_sec` taps. `None` without income.
    pub fn secs_to_next_stage(&self, taps_per_sec: f64) -> Option<f64> {
        let income = self.rate() + taps_per_sec * self.click_value();
        (!self.ended() && income > 0.0).then(|| (THRESHOLDS[self.stage() - 1] - self.lifetime) / income)
    }

    /// Continuous 0..=6, logarithmic between thresholds.
    pub fn growth(&self) -> f64 {
        if self.ended() {
            return 6.0;
        }
        let i = self.stage() - 1;
        let lo = if i == 0 { 1.0 } else { THRESHOLDS[i - 1] };
        let l = if i == 0 { self.lifetime + 1.0 } else { self.lifetime };
        i as f64 + ((l / lo).ln() / (THRESHOLDS[i] / lo).ln()).clamp(0.0, 1.0)
    }

    pub fn earn(&mut self, amount: f64) {
        self.essence += amount;
        self.lifetime += amount;
    }

    pub fn click(&mut self) -> f64 {
        let v = self.click_value();
        self.earn(v);
        v
    }

    /// Negative time (clock moved back) earns nothing.
    pub fn tick(&mut self, secs: f64) {
        self.earn(self.rate() * secs.max(0.0));
    }

    pub fn away(&mut self, secs: f64) -> f64 {
        let before = self.lifetime;
        self.tick(secs.min(AWAY_CAP_SECS));
        self.lifetime - before
    }

    pub fn unlocked(&self, i: usize) -> bool {
        self.stage() >= UPGRADES[i].stage
    }

    pub fn cost(&self, i: usize) -> Option<f64> {
        let u = &UPGRADES[i];
        (self.levels[i] < u.max).then(|| u.base_cost * u.growth.powi(self.levels[i] as i32))
    }

    pub fn can_buy(&self, i: usize) -> bool {
        self.unlocked(i) && self.cost(i).is_some_and(|c| self.essence >= c)
    }

    pub fn buy(&mut self, i: usize) -> bool {
        if !self.can_buy(i) {
            return false;
        }
        self.essence -= self.cost(i).unwrap_or(0.0);
        self.levels[i] += 1;
        true
    }
}

/// 1234 -> "1.23K"
pub fn format(n: f64) -> String {
    const UNITS: [&str; 5] = ["", "K", "M", "B", "T"];
    let mut n = n.max(0.0);
    let mut u = 0;
    while n >= 999.5 && u < UNITS.len() - 1 {
        n /= 1000.0;
        u += 1;
    }
    let decimals = if u == 0 || n >= 99.95 { 0 } else if n >= 9.995 { 1 } else { 2 };
    format!("{n:.decimals$}{}", UNITS[u])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_includes_watering_and_passive_share() {
        let mut e = Economy { levels: [3, 10, 0, 0, 0, 0], ..Default::default() };
        assert_eq!(e.click(), 1.0 + 3.0 + 0.05 * 20.0);
    }

    #[test]
    fn buying_spends_essence_but_not_lifetime() {
        let mut e = Economy::default();
        e.earn(15.0);
        assert!(e.buy(0));
        assert_eq!((e.essence, e.lifetime, e.levels[0]), (3.0, 15.0, 1));
        assert!(!e.buy(0), "cannot afford level 2");
        e.earn(1e6);
        assert!(!e.buy(5), "stage 6 source is still locked");
    }

    #[test]
    fn growth_is_monotonic_and_hits_integers_at_thresholds() {
        let at = |l| Economy { lifetime: l, ..Default::default() }.growth();
        assert_eq!(at(0.0), 0.0);
        for (i, t) in THRESHOLDS.iter().enumerate() {
            assert!((at(*t) - (i + 1) as f64).abs() < 1e-3);
            assert!(at(t * 0.999) <= at(*t));
        }
    }

    #[test]
    fn each_stage_starts_at_its_own_lifetime() {
        for stage in 1..=6 {
            assert_eq!(Economy { lifetime: stage_start(stage), ..Default::default() }.stage(), stage);
        }
        assert_eq!(stage_start(1), 0.0);
    }

    #[test]
    fn away_time_is_capped_and_never_negative() {
        let mut e = Economy { levels: [0, 1, 0, 0, 0, 0], ..Default::default() };
        assert_eq!(e.away(-100.0), 0.0);
        assert_eq!(e.away(1e9), 2.0 * AWAY_CAP_SECS);
    }

    #[test]
    fn helpers_join_in_order_and_multiply_income() {
        let mut e = Economy { levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        e.earn(1_000.0);
        assert!(e.invite_helper());
        assert_eq!((e.rate(), e.click_value()), (20.0, 2.0 + 1.0));
        assert!(e.next_helper().is_none(), "songbirds wait for stage 2");
        e.earn(THRESHOLDS[0]);
        assert!(e.invite_helper());
        assert_eq!(e.rate(), 30.0);
    }

    /// (upgrade or helper, cost, how much a second it adds) for everything on offer.
    fn offers(e: &Economy, cps: f64) -> Vec<(Option<usize>, f64, f64)> {
        let tap = cps.max(0.2);
        let mut o: Vec<_> = (0..6)
            .filter(|&i| e.unlocked(i))
            .filter_map(|i| {
                let mut after = e.clone();
                after.levels[i] += 1;
                let gain = after.rate() - e.rate() + tap * (after.click_value() - e.click_value());
                Some((Some(i), e.cost(i)?, gain))
            })
            .collect();
        if let Some(h) = e.next_helper() {
            let mut after = e.clone();
            after.helpers += 1;
            o.push((None, h.cost, after.rate() - e.rate() + tap * (after.click_value() - e.click_value())));
        }
        o
    }

    fn play(clicks: impl Fn(u32) -> f64) -> (f64, u32) {
        play_watched(clicks, |_, _, _| {})
    }

    /// Plays like a person: the best value, or something affordable if that is over 90 s away.
    /// `watch` sees the economy after each second's purchases, with the taps per second of the last five.
    /// Returns minutes to the ending and the longest wait between purchases, in seconds.
    fn play_watched(clicks: impl Fn(u32) -> f64, mut watch: impl FnMut(u32, &Economy, f64)) -> (f64, u32) {
        let mut e = Economy::default();
        let (mut bought_at, mut longest) = (0, 0);
        let mut last_five = [0.0f64; 5];
        for t in 0..40_000u32 {
            let cps = clicks(t);
            last_five[t as usize % 5] = cps;
            let taps_per_sec = last_five.iter().sum::<f64>() / 5.0;
            let before = e.lifetime;
            e.tick(1.0);
            e.earn(cps * e.click_value());
            let income = (e.lifetime - before).max(1e-9);
            if e.ended() {
                return (t as f64 / 60.0, longest.max(t - bought_at));
            }
            loop {
                let offers = offers(&e, cps);
                let value = |a: &&(Option<usize>, f64, f64), b: &&(Option<usize>, f64, f64)| (a.1 / a.2).total_cmp(&(b.1 / b.2));
                let Some(mut pick) = offers.iter().min_by(value).copied() else { break };
                if e.essence < pick.1 {
                    match offers.iter().filter(|o| o.1 <= e.essence).min_by(value) {
                        Some(&cheap) if (pick.1 - e.essence) / income > 90.0 => pick = cheap,
                        _ => break,
                    }
                }
                let bought = match pick.0 {
                    Some(i) => e.buy(i),
                    None => e.invite_helper(),
                };
                if !bought {
                    break;
                }
                longest = longest.max(t - bought_at);
                bought_at = t;
            }
            watch(t, &e, taps_per_sec);
        }
        (f64::INFINITY, longest)
    }

    /// While the tap rate holds, buying and tapping only shorten the estimate.
    #[test]
    fn estimate_never_rises_while_taps_hold_steady() {
        let curves: [fn(u32) -> f64; 3] = [
            |t| if t < 600 { 3.0 } else if t < 1800 { 1.5 } else { 0.3 },
            |_| 4.0,
            |t| if t < 900 { 3.0 } else { 0.02 },
        ];
        for clicks in curves {
            let mut previous: Option<(usize, f64, f64)> = None;
            play_watched(clicks, |t, e, taps| {
                let (stage, estimate) = (e.stage(), e.secs_to_next_stage(taps));
                if let (Some((s, was_taps, before)), Some(now)) = (previous, estimate)
                    && s == stage
                    && was_taps == taps
                {
                    assert!(now <= before + 1e-9, "estimate rose from {before} to {now} at {t}s in stage {stage}");
                }
                previous = estimate.map(|now| (stage, taps, now));
            });
        }
    }

    #[test]
    fn a_playthrough_takes_three_to_five_hours_without_droughts() {
        let normal = play(|t| if t < 600 { 3.0 } else if t < 1800 { 1.5 } else { 0.3 });
        let keen = play(|_| 4.0);
        let idle = play(|t| if t < 900 { 3.0 } else { 0.02 });
        for (minutes, wait) in [normal, keen, idle] {
            assert!((180.0..=305.0).contains(&minutes), "{normal:?} {keen:?} {idle:?}");
            assert!(wait <= 8 * 60, "{normal:?} {keen:?} {idle:?}");
        }
    }

    #[test]
    fn estimate_is_essence_left_over_income() {
        let e = Economy { lifetime: 40e3, levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        assert_eq!(e.secs_to_next_stage(0.0), Some(3000.0));
    }

    #[test]
    fn estimate_adds_tapped_essence_to_passive_income() {
        let e = Economy { lifetime: 40e3, levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        // 20/s passive, plus 2 taps a second at 2.0 per tap (1.0 hand + 5% of the rate).
        assert_eq!(e.secs_to_next_stage(2.0), Some(2500.0));
    }

    #[test]
    fn estimate_is_unknown_without_income_or_after_the_ending() {
        assert_eq!(Economy::default().secs_to_next_stage(0.0), None);
        let ended = Economy { lifetime: THRESHOLDS[5], levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        assert_eq!(ended.secs_to_next_stage(2.0), None);
    }

    #[test]
    fn estimate_drops_after_buying_income_and_after_a_tap() {
        let mut e = Economy { lifetime: 40e3, essence: 1e6, levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        let before = e.secs_to_next_stage(2.0).unwrap();
        assert!(e.buy(1));
        let after_buy = e.secs_to_next_stage(2.0).unwrap();
        assert!(after_buy < before, "{after_buy} !< {before}");
        e.click();
        assert!(e.secs_to_next_stage(2.0).unwrap() < after_buy);
    }

    #[test]
    fn watering_can_shortens_the_estimate_when_tapping() {
        let mut e = Economy { lifetime: 40e3, essence: 1e6, levels: [0, 10, 0, 0, 0, 0], ..Default::default() };
        let before = e.secs_to_next_stage(2.0).unwrap();
        assert!(e.buy(0));
        assert!(e.secs_to_next_stage(2.0).unwrap() < before);
    }

    #[test]
    fn formats_large_numbers() {
        assert_eq!(format(7.0), "7");
        assert_eq!(format(999.6), "1.00K");
        assert_eq!(format(53_000.0), "53.0K");
        assert_eq!(format(12e9), "12.0B");
    }
}
