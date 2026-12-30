//! Things in the world that answer a touch. Every touch earns the same Essence and sound;
//! a target only adds a short reaction on top.

use bevy::prelude::*;

/// Targets in the order a touch prefers them. The crown comes last: it covers what sits behind it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Butterflies,
    Birds,
    Mushrooms,
    Pond,
    Fox,
    Whales,
    Moons,
    Canopy,
    Sky,
}

const KINDS: usize = 9;

/// Smallest touch radius in logical pixels: a 44 px target.
const MIN_RADIUS: f32 = 22.0;
/// A target answers again only after this many seconds.
const GAP: f32 = 0.3;
/// The big reaction happens at most this often (trigger: the first target touched after the last big one, once a minute).
const BIG_GAP: f32 = 60.0;
const VARIATIONS: u32 = 3;
/// Shortcut: a guess until measured on a phone; the sparks of one touch must stay under it.
pub const MAX_SPARKS: usize = 160;

/// A place in the world that answers a touch. `at` and `reach` are in the entity's own units.
#[derive(Component, Clone, Copy)]
pub struct Touchable {
    pub kind: Kind,
    pub at: Vec3,
    pub reach: f32,
}

impl Touchable {
    pub fn on(kind: Kind, reach: f32) -> Self {
        Self { kind, at: Vec3::ZERO, reach }
    }
}

/// How hard a reaction is and which of its variations it plays.
#[derive(Debug, PartialEq, Eq)]
pub struct Reaction {
    pub big: bool,
    pub variant: u32,
}

#[derive(Resource)]
pub struct Reactions {
    last: [f32; KINDS],
    turns: [u32; KINDS],
    big: f32,
}

impl Default for Reactions {
    fn default() -> Self {
        Self { last: [f32::NEG_INFINITY; KINDS], turns: [0; KINDS], big: f32::NEG_INFINITY }
    }
}

/// Index of the target a touch lands on. Targets the crown covers win; among equals, the nearest.
/// Each entry is the kind and how far the touch is from its centre, as a share of its radius.
pub fn pick(shares: &[(Kind, f32)]) -> Option<usize> {
    shares
        .iter()
        .enumerate()
        .filter(|(_, (_, share))| *share <= 1.0)
        .min_by(|(_, (a, sa)), (_, (b, sb))| (*a == Kind::Canopy).cmp(&(*b == Kind::Canopy)).then(sa.total_cmp(sb)))
        .map(|(i, _)| i)
}

/// How far a touch is from a target's centre, as a share of its radius. At most 1 is a hit.
pub fn share(touch_distance: f32, radius: f32) -> f32 {
    touch_distance / radius.max(MIN_RADIUS)
}

impl Reactions {
    /// Returns the reaction if `kind` may react at `now` (seconds), and records it.
    pub fn admit(&mut self, kind: Kind, now: f32) -> Option<Reaction> {
        let slot = kind as usize;
        if now - self.last[slot] < GAP {
            return None;
        }
        self.last[slot] = now;
        self.turns[slot] += 1;
        let big = kind != Kind::Sky && now - self.big >= BIG_GAP;
        if big {
            self.big = now;
        }
        Some(Reaction { big, variant: self.turns[slot] % VARIATIONS })
    }
}

/// Whether `extra` more sparks fit under the cap alongside `existing`.
pub fn room(existing: usize, extra: usize) -> bool {
    existing + extra <= MAX_SPARKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_covered_by_the_crown_wins_even_when_the_crown_is_nearer() {
        assert_eq!(pick(&[(Kind::Canopy, 0.1), (Kind::Moons, 0.9)]), Some(1));
    }

    #[test]
    fn the_nearest_of_several_uncovered_targets_wins() {
        assert_eq!(pick(&[(Kind::Butterflies, 0.6), (Kind::Birds, 0.3)]), Some(1));
    }

    #[test]
    fn the_crown_is_picked_when_nothing_else_is_in_reach() {
        assert_eq!(pick(&[(Kind::Canopy, 0.5)]), Some(0));
    }

    #[test]
    fn a_touch_outside_every_reach_falls_through_to_the_sky() {
        assert_eq!(pick(&[(Kind::Moons, 1.5), (Kind::Canopy, 2.0)]), None);
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn a_small_target_still_answers_within_22_px() {
        assert!(share(20.0, 4.0) <= 1.0);
        assert!(share(23.0, 4.0) > 1.0);
    }

    #[test]
    fn a_target_answers_again_only_after_0_3_seconds() {
        let mut reactions = Reactions::default();
        assert!(reactions.admit(Kind::Butterflies, 10.0).is_some());
        assert!(reactions.admit(Kind::Butterflies, 10.2).is_none());
        assert!(reactions.admit(Kind::Butterflies, 10.35).is_some());
    }

    #[test]
    fn the_gap_belongs_to_each_target_separately() {
        let mut reactions = Reactions::default();
        assert!(reactions.admit(Kind::Butterflies, 10.0).is_some());
        assert!(reactions.admit(Kind::Birds, 10.1).is_some());
    }

    #[test]
    fn three_reactions_in_a_row_use_three_different_variations() {
        let mut reactions = Reactions::default();
        let variants: Vec<u32> = (0..3).map(|i| reactions.admit(Kind::Moons, i as f32).unwrap().variant).collect();
        let mut sorted = variants.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "{variants:?}");
    }

    #[test]
    fn the_big_reaction_happens_at_most_once_a_minute() {
        let mut reactions = Reactions::default();
        assert_eq!(reactions.admit(Kind::Butterflies, 0.0).map(|r| r.big), Some(true));
        assert_eq!(reactions.admit(Kind::Birds, 30.0).map(|r| r.big), Some(false));
        assert_eq!(reactions.admit(Kind::Birds, 60.5).map(|r| r.big), Some(true));
    }

    #[test]
    fn the_sky_never_takes_the_big_reaction() {
        let mut reactions = Reactions::default();
        assert_eq!(reactions.admit(Kind::Sky, 0.0).map(|r| r.big), Some(false));
        assert_eq!(reactions.admit(Kind::Moons, 1.0).map(|r| r.big), Some(true));
    }

    #[test]
    fn sparks_stop_at_the_global_cap() {
        assert!(room(MAX_SPARKS - 10, 10));
        assert!(!room(MAX_SPARKS - 9, 10));
    }
}
