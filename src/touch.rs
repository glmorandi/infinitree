//! Things in the world that answer a touch. Every touch earns the same Essence and sound;
//! a target only adds a short reaction on top.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;

use crate::settings::Settings;
use crate::world::{Spark, SparkLook};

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
const MAX_SPARKS: usize = 160;
/// A touch that strays farther than this from where it began is a drag, not a tap.
const DRAG_LIMIT: f32 = 10.0;
/// How far a drag can turn the camera, each way; it adds to the camera's own sway.
const SWING_LIMIT: f32 = 35.0 * PI / 180.0;
/// Shortcut: a guess until measured on a phone; radians of turn per pixel dragged.
const SWING_PER_PX: f32 = 0.005;
/// Time for half of a drag's turn to fade after release.
const SWING_HALF_LIFE: f32 = 0.5;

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

/// How many of `wanted` new sparks fit under the cap alongside `existing`.
pub fn fit(existing: usize, wanted: usize) -> usize {
    wanted.min(MAX_SPARKS.saturating_sub(existing))
}

/// Whether a touch that strayed `travel` px from where it began still counts as a tap.
pub fn is_tap(travel: f32) -> bool {
    travel <= DRAG_LIMIT
}

/// The camera's drag turn after a horizontal drag of `dx` px, kept within the limit.
pub fn swing_after(yaw: f32, dx: f32) -> f32 {
    (yaw - dx * SWING_PER_PX).clamp(-SWING_LIMIT, SWING_LIMIT)
}

/// The drag turn left after `dt` seconds with the finger up.
pub fn settle(yaw: f32, dt: f32) -> f32 {
    yaw * 0.5f32.powf(dt / SWING_HALF_LIFE)
}

/// One touch in progress on the tree: where it began and how far it has strayed.
struct Gesture {
    origin: Vec2,
    travel: f32,
}

/// The touches in progress on the tree, one per pointer, so that each finger or mouse counts on its own.
#[derive(Resource, Default)]
pub struct Gestures {
    active: HashMap<PointerId, Gesture>,
}

impl Gestures {
    pub fn press(&mut self, pointer: PointerId, origin: Vec2) {
        self.active.insert(pointer, Gesture { origin, travel: 0.0 });
    }

    pub fn drag(&mut self, pointer: PointerId, travel: f32) {
        if let Some(gesture) = self.active.get_mut(&pointer) {
            gesture.travel = gesture.travel.max(travel);
        }
    }

    /// Ends the touch of `pointer`; returns where it began if it was a tap.
    pub fn release(&mut self, pointer: PointerId) -> Option<Vec2> {
        self.active.remove(&pointer).filter(|gesture| is_tap(gesture.travel)).map(|gesture| gesture.origin)
    }

    /// Drops the touch of `pointer` without counting it as a tap.
    pub fn cancel(&mut self, pointer: PointerId) {
        self.active.remove(&pointer);
    }

    pub fn any_down(&self) -> bool {
        !self.active.is_empty()
    }
}

/// The camera's turn from dragging in admire mode, in radians; zero when at rest.
#[derive(Resource, Default)]
pub struct Swing {
    pub yaw: f32,
}

/// Everything a touch needs to find what it landed on and answer it.
#[derive(SystemParam)]
pub struct Touches<'w, 's> {
    commands: Commands<'w, 's>,
    reactions: ResMut<'w, Reactions>,
    settings: Res<'w, Settings>,
    look: Res<'w, SparkLook>,
    sparks: Query<'w, 's, (), With<Spark>>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    targets: Query<'w, 's, (&'static Touchable, &'static GlobalTransform, &'static InheritedVisibility)>,
}

/// Sky sparks fly from this far in front of the camera; the sky has no size of its own.
const SKY_DISTANCE: f32 = 20.0;
const SKY_REACH: f32 = 4.0;

impl Touches<'_, '_> {
    /// Answers a touch at `at` (logical pixels) and returns what it landed on.
    pub fn answer(&mut self, at: Vec2, now: f32) -> Kind {
        let (camera, camera_at) = *self.camera;
        let mut hits = Vec::new();
        for (target, gt, visible) in &self.targets {
            if !visible.get() {
                continue;
            }
            let centre = gt.transform_point(target.at);
            let reach = target.reach * gt.scale().max_element();
            let Ok(screen) = camera.world_to_viewport(camera_at, centre) else { continue };
            let edge = camera.world_to_viewport(camera_at, centre + camera_at.right().as_vec3() * reach).unwrap_or(screen);
            hits.push((target.kind, centre, reach, share(at.distance(screen), screen.distance(edge))));
        }
        let shares: Vec<(Kind, f32)> = hits.iter().map(|&(kind, _, _, s)| (kind, s)).collect();
        let (kind, centre, reach) = match pick(&shares) {
            Some(i) => (hits[i].0, hits[i].1, hits[i].2),
            None => {
                let point = camera.viewport_to_world(camera_at, at).map_or(camera_at.translation(), |ray| ray.get_point(SKY_DISTANCE));
                (Kind::Sky, point, SKY_REACH)
            }
        };
        let Some(reaction) = self.reactions.admit(kind, now) else { return kind };
        if !self.settings.reduce_motion {
            self.burst(kind, centre, reach, &reaction);
        }
        kind
    }

    fn burst(&mut self, kind: Kind, at: Vec3, reach: f32, reaction: &Reaction) {
        let count = 6 + 4 * reaction.variant as usize + if reaction.big { 24 } else { 0 };
        if !room(self.sparks.iter().count(), count) {
            return;
        }
        let life = 0.5 + 0.2 * reaction.variant as f32;
        let speed = reach * if reaction.big { 1.6 } else { 0.8 };
        for i in 0..count {
            let a = i as f32 / count as f32 * TAU;
            let dir = match kind {
                // Ripples spread flat over the water.
                Kind::Pond => Vec3::new(a.cos(), 0.0, a.sin()),
                // Spores rise from the caps.
                Kind::Mushrooms => Vec3::new(a.cos() * 0.3, 1.0, a.sin() * 0.3),
                _ => Vec3::new(a.cos(), 0.5, a.sin()),
            };
            self.commands.spawn((
                Spark { velocity: dir.normalize() * speed / life.sqrt(), life },
                Mesh3d(self.look.mesh.clone()),
                MeshMaterial3d(self.look.material.clone()),
                Transform::from_translation(at).with_scale(Vec3::splat((reach * 0.05).max(0.01))),
                NotShadowCaster,
            ));
        }
    }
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

    #[test]
    fn a_burst_is_cut_to_the_free_room_under_the_global_cap() {
        assert_eq!(fit(MAX_SPARKS - 10, 26), 10);
        assert_eq!(fit(MAX_SPARKS - 100, 144), 100);
        assert_eq!(fit(MAX_SPARKS, 26), 0);
        assert_eq!(fit(0, 26), 26);
    }

    #[test]
    fn a_touch_that_strays_more_than_10_px_is_a_drag_not_a_tap() {
        assert!(is_tap(10.0));
        assert!(!is_tap(10.5));
    }

    #[test]
    fn a_drag_turns_the_camera_35_degrees_each_way_at_most() {
        let limit = 35f32.to_radians();
        assert!((swing_after(0.0, 10_000.0) + limit).abs() < 1e-6);
        assert!((swing_after(0.0, -10_000.0) - limit).abs() < 1e-6);
        assert!((swing_after(limit, -50.0) - limit).abs() < 1e-6);
    }

    #[test]
    fn each_pointer_counts_as_its_own_tap_when_releases_interleave() {
        let (first, second) = (PointerId::Touch(1), PointerId::Touch(2));
        let mut gestures = Gestures::default();
        gestures.press(first, Vec2::new(10.0, 10.0));
        gestures.press(second, Vec2::new(200.0, 40.0));
        assert_eq!(gestures.release(first), Some(Vec2::new(10.0, 10.0)));
        assert_eq!(gestures.release(second), Some(Vec2::new(200.0, 40.0)));
    }

    #[test]
    fn a_drag_of_one_pointer_does_not_spoil_the_tap_of_another() {
        let (first, second) = (PointerId::Touch(1), PointerId::Touch(2));
        let mut gestures = Gestures::default();
        gestures.press(first, Vec2::new(10.0, 10.0));
        gestures.press(second, Vec2::new(200.0, 40.0));
        gestures.drag(first, 25.0);
        assert_eq!(gestures.release(first), None);
        assert_eq!(gestures.release(second), Some(Vec2::new(200.0, 40.0)));
    }

    #[test]
    fn a_cancelled_pointer_leaves_the_others_touch_alone() {
        let (first, second) = (PointerId::Touch(1), PointerId::Touch(2));
        let mut gestures = Gestures::default();
        gestures.press(first, Vec2::new(10.0, 10.0));
        gestures.press(second, Vec2::new(200.0, 40.0));
        gestures.cancel(first);
        assert!(gestures.any_down());
        assert_eq!(gestures.release(second), Some(Vec2::new(200.0, 40.0)));
        assert!(!gestures.any_down());
    }

    #[test]
    fn the_camera_turns_back_to_rest_within_3_seconds_of_release() {
        let mut yaw = 35f32.to_radians();
        for _ in 0..180 {
            yaw = settle(yaw, 1.0 / 60.0);
        }
        assert!(yaw.abs() < 1f32.to_radians(), "{yaw}");
    }
}
