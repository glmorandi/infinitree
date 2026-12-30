//! Rare sights with nothing to collect: a shooting star, fireflies, a fox asleep by the trunk, and visitors to the crown.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::Game;
use crate::scene::{DISPLAY_HEIGHT, Look, daylight};
use crate::settings::Settings;
use crate::touch::{Kind, Touchable};
use crate::tree::{Rng, by_stage};

/// Seconds between windows, and how long each sight lasts.
const STAR: (f32, f32) = (110.0, 1.6);
const FOX: (f32, f32) = (420.0, 100.0);

/// The window `secs` falls in and how far through the sight it is, if it is showing.
/// Each window places it differently, so it never feels scheduled.
fn visit(secs: f32, (every, lasts): (f32, f32)) -> Option<(u64, f32)> {
    let window = (secs / every) as u64;
    let starts = Rng(window.wrapping_add(every as u64)).next() * (every - lasts);
    let k = (secs - window as f32 * every - starts) / lasts;
    (0.0..1.0).contains(&k).then_some((window, k))
}

/// Visitors come every 10 to 15 minutes of played time, each for 40 seconds.
const VISITOR_WINDOW: f64 = 750.0;
const VISITOR_JITTER: f64 = 150.0;
const VISITOR_LASTS: f64 = 40.0;

/// Progress through a visit that began at `start`, if it is showing at `secs`.
fn progress(start: f64, secs: f64) -> Option<f32> {
    let k = (secs - start) / VISITOR_LASTS;
    (0.0..1.0).contains(&k).then_some(k as f32)
}

/// Progress through the periodic visit that is showing at `secs`, if any.
/// Each window's visit starts within its first 150 s, so gaps stay between 600 and 900 s.
fn visitor_at(secs: f64) -> Option<f32> {
    let window = (secs / VISITOR_WINDOW) as u64;
    let start = window as f64 * VISITOR_WINDOW + Rng(window ^ 0x7131).next() as f64 * VISITOR_JITTER;
    progress(start, secs)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Visitor {
    /// Winged seeds that land in the crown of a stage 4 tree.
    Seeds,
    /// A being of light that circles and lands on the crown in stages 5 and 6.
    Light,
}

fn visitor_for_stage(stage: usize) -> Option<Visitor> {
    match stage {
        4 => Some(Visitor::Seeds),
        5 | 6 => Some(Visitor::Light),
        _ => None,
    }
}

#[derive(Component)]
struct ShootingStar;

#[derive(Component)]
struct Firefly(f32);

#[derive(Component)]
struct Fox;

#[derive(Component)]
struct Guest {
    visitor: Visitor,
    phase: f32,
}

pub struct MomentsPlugin;

impl Plugin for MomentsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (shoot, flicker, rest, visitors));
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let ball = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let light = |r, g, b| StandardMaterial { base_color: Color::linear_rgb(r, g, b), unlit: true, fog_enabled: false, ..default() };

    let streak = materials.add(light(10.0, 10.0, 12.0));
    commands.spawn((ShootingStar, Mesh3d(ball.clone()), MeshMaterial3d(streak), Transform::default(), Visibility::Hidden, NotShadowCaster));

    let glow = materials.add(light(3.0, 5.0, 0.8));
    for i in 0..24 {
        commands.spawn((Firefly(i as f32), Mesh3d(ball.clone()), MeshMaterial3d(glow.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster));
    }

    let coat = |c| StandardMaterial { base_color: c, perceptual_roughness: 1.0, reflectance: 0.08, ..default() };
    let red = materials.add(coat(Color::srgb_u8(214, 112, 48)));
    let cream = materials.add(coat(Color::srgb_u8(244, 232, 210)));
    let dark = materials.add(coat(Color::srgb_u8(52, 34, 28)));
    let cone = meshes.add(Cone::new(1.0, 1.0));
    // Curled up, about one unit across.
    let parts = [
        (&ball, &red, Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.44, 0.22, 0.32)),
        (&ball, &red, Vec3::new(0.36, 0.2, 0.18), Vec3::new(0.19, 0.15, 0.17)),
        (&ball, &cream, Vec3::new(0.5, 0.13, 0.25), Vec3::new(0.11, 0.07, 0.08)),
        (&ball, &dark, Vec3::new(0.6, 0.14, 0.29), Vec3::splat(0.028)),
        (&cone, &red, Vec3::new(0.29, 0.38, 0.14), Vec3::new(0.07, 0.15, 0.07)),
        (&cone, &red, Vec3::new(0.42, 0.37, 0.1), Vec3::new(0.07, 0.15, 0.07)),
        (&ball, &red, Vec3::new(-0.22, 0.12, 0.27), Vec3::new(0.3, 0.11, 0.12)),
        (&ball, &cream, Vec3::new(0.08, 0.1, 0.34), Vec3::new(0.14, 0.09, 0.09)),
    ];
    let fox = commands.spawn((Fox, Touchable::on(Kind::Fox, 0.8), Transform::default(), Visibility::Hidden)).id();
    for (mesh, material, at, scale) in parts {
        commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), Transform::from_translation(at).with_scale(scale), ChildOf(fox)));
    }

    let seed = materials.add(coat(Color::srgb_u8(236, 214, 150)));
    let wing = materials.add(light(1.2, 1.2, 1.0));
    for i in 0..5 {
        let phase = i as f32 / 5.0 * std::f32::consts::TAU;
        commands
            .spawn((Guest { visitor: Visitor::Seeds, phase }, Mesh3d(ball.clone()), MeshMaterial3d(seed.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster))
            .with_children(|c| {
                for side in [-1.0, 1.0] {
                    c.spawn((Mesh3d(ball.clone()), MeshMaterial3d(wing.clone()), Transform::from_translation(Vec3::new(0.0, 0.3, side * 0.6)).with_scale(Vec3::new(0.7, 0.08, 0.35)), NotShadowCaster));
                }
            });
    }
    let being = materials.add(light(2.5, 3.5, 6.0));
    commands.spawn((Guest { visitor: Visitor::Light, phase: 0.0 }, Mesh3d(ball), MeshMaterial3d(being), Transform::default(), Visibility::Hidden, NotShadowCaster));
}

/// Where a visitor is at progress `k`: it circles in from afar, then settles on the crown.
fn pose(k: f32, h: f32, phase: f32) -> Vec3 {
    let settle = (k * 2.0).min(1.0);
    let a = phase + std::f32::consts::TAU * 0.6 * k;
    let orbit = Vec3::new(a.cos() * 1.6, 1.4, a.sin() * 1.6);
    let crown = Vec3::new(phase.cos() * 0.3, 0.84, phase.sin() * 0.3);
    orbit.lerp(crown, settle) * h
}

/// Seeds and the being of light come, settle on the crown and leave. Touching them does nothing extra.
fn visitors(
    look: Res<Look>,
    game: Res<Game>,
    settings: Res<Settings>,
    mut stage_seen: Local<usize>,
    mut arrived: Local<Option<f64>>,
    mut q: Query<(&Guest, &mut Transform, &mut Visibility)>,
) {
    let stage = game.economy.stage();
    // The first frame only remembers where a loaded game already is.
    if *stage_seen != 0 && stage > *stage_seen && visitor_for_stage(stage).is_some() {
        *arrived = Some(game.played);
    }
    *stage_seen = stage;
    // A restart sets played back to zero, which ends any visit still pending.
    if arrived.is_some_and(|start| game.played < start) {
        *arrived = None;
    }
    let k = arrived.and_then(|start| progress(start, game.played)).or_else(|| visitor_at(game.played));
    let h = by_stage(DISPLAY_HEIGHT, look.shown).max(1.0);
    for (guest, mut t, mut visibility) in &mut q {
        let Some(k) = k.filter(|_| visitor_for_stage(stage) == Some(guest.visitor) && !settings.reduce_motion) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let size = h * if guest.visitor == Visitor::Seeds { 0.02 } else { 0.05 };
        let fade = (k * 10.0).min(1.0) * ((1.0 - k) * 10.0).min(1.0);
        t.translation = pose(k, h, guest.phase);
        t.scale = Vec3::splat(size * fade);
    }
}

/// Crosses the sky when it is dark enough to see: at night, or above the clouds.
fn shoot(look: Res<Look>, game: Res<Game>, settings: Res<Settings>, mut q: Single<(&mut Transform, &mut Visibility), With<ShootingStar>>) {
    let secs = game.played as f32;
    let (_, night) = daylight(if settings.day_cycle { secs } else { 0.0 }, look.shown);
    let seen = visit(secs, STAR).filter(|_| !settings.reduce_motion && (night > 0.3 || look.shown > 3.8));
    let (t, visibility) = &mut *q;
    visibility.set_if_neq(if seen.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((window, k)) = seen else { return };
    let mut rng = Rng(window ^ 0x57A2);
    let from = Vec3::new(rng.range(-80.0, 80.0), rng.range(70.0, 110.0), -170.0);
    let way = Vec3::new(if from.x > 0.0 { -90.0 } else { 90.0 }, rng.range(-45.0, -20.0), 0.0);
    let fade = (k * std::f32::consts::PI).sin();
    t.translation = from + way * k;
    t.rotation = Quat::from_rotation_arc(Vec3::X, way.normalize());
    t.scale = Vec3::new(9.0, 0.22, 0.22) * fade.max(0.001);
}

/// Low over the grass on earthly nights.
fn flicker(look: Res<Look>, game: Res<Game>, time: Res<Time>, settings: Res<Settings>, mut q: Query<(&Firefly, &mut Transform, &mut Visibility)>) {
    let secs = time.elapsed_secs();
    let (_, night) = daylight(if settings.day_cycle { game.played as f32 } else { 0.0 }, look.shown);
    let h = by_stage(DISPLAY_HEIGHT, look.shown).max(1.0);
    let s = if settings.reduce_motion { 0.0 } else { secs * 0.3 };
    for (fly, mut t, mut visibility) in &mut q {
        visibility.set_if_neq(if night > 0.2 { Visibility::Inherited } else { Visibility::Hidden });
        let a = fly.0 * 2.4;
        let r = h * (0.18 + (fly.0 * 0.618).fract() * 0.4);
        let wander = Vec3::new((s + a).sin(), (s * 1.7 + a).sin() * 0.5, (s * 0.8 + a).cos()) * h * 0.04;
        t.translation = Vec3::new(a.cos() * r, h * (0.03 + (fly.0 * 0.37).fract() * 0.14), a.sin() * r) + wander;
        let pulse = (secs * 1.4 + a).sin().max(0.0);
        t.scale = Vec3::splat(0.026 * h.sqrt() * pulse * (night * 2.0).min(1.0));
    }
}

/// Now and then, while the tree stands in a meadow.
fn rest(look: Res<Look>, game: Res<Game>, time: Res<Time>, mut q: Single<(&mut Transform, &mut Visibility), With<Fox>>) {
    let secs = time.elapsed_secs();
    let g = look.shown;
    let here = visit(game.played as f32, FOX).filter(|_| (0.8..3.0).contains(&g));
    let (t, visibility) = &mut *q;
    visibility.set_if_neq(if here.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((_, k)) = here else { return };
    let h = by_stage(DISPLAY_HEIGHT, g);
    // Settles in and slips away without popping.
    let size = h * 0.11 * (k * 25.0).min(1.0) * ((1.0 - k) * 25.0).min(1.0);
    let breath = 1.0 + (secs * 1.6).sin() * 0.025;
    t.translation = Vec3::new(-h * 0.3, 0.0, h * 0.27);
    t.scale = Vec3::new(size, size * breath, size);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_firefly_night_comes_near_five_and_three_quarter_minutes_played() {
        let first = (0..7000).map(|i| i as f32 * 0.1).find(|&s| daylight(s, 0.0).1 > 0.2).unwrap();
        assert!((first / 60.0 - 5.7).abs() < 0.1, "{first}");
    }

    #[test]
    fn each_window_holds_one_visit_of_the_stated_length() {
        for window in 0..50 {
            let seen: Vec<f32> = (0..4200)
                .map(|i| window as f32 * FOX.0 + i as f32 * 0.1)
                .filter(|&s| visit(s, FOX).is_some())
                .collect();
            let lasted = seen.len() as f32 * 0.1;
            assert!((lasted - FOX.1).abs() < 0.5, "window {window}: {lasted}");
        }
    }

    #[test]
    fn visitors_come_every_ten_to_fifteen_minutes_and_stay_forty_seconds() {
        let seen: Vec<bool> = (0..120_000).map(|i| visitor_at(i as f64 * 0.1).is_some()).collect();
        let starts: Vec<usize> = (0..seen.len()).filter(|&i| seen[i] && (i == 0 || !seen[i - 1])).collect();
        assert!(starts.len() >= 15, "{}", starts.len());
        for pair in starts.windows(2) {
            let gap = (pair[1] - pair[0]) as f64 * 0.1;
            assert!((600.0..=900.0).contains(&gap), "gap {gap}");
        }
        for &start in &starts {
            let lasted = seen[start..].iter().take_while(|&&s| s).count() as f64 * 0.1;
            assert!((lasted - 40.0).abs() < 0.2, "lasted {lasted}");
        }
    }

    #[test]
    fn seeds_visit_stage_four_and_the_light_visits_five_and_six() {
        assert_eq!(visitor_for_stage(3), None);
        assert_eq!(visitor_for_stage(4), Some(Visitor::Seeds));
        assert_eq!(visitor_for_stage(5), Some(Visitor::Light));
        assert_eq!(visitor_for_stage(6), Some(Visitor::Light));
    }

    #[test]
    fn a_stage_opens_with_one_visit_lasting_forty_seconds() {
        assert!(progress(100.0, 99.9).is_none());
        assert_eq!(progress(100.0, 100.0), Some(0.0));
        assert!(progress(100.0, 139.9).is_some());
        assert!(progress(100.0, 140.0).is_none());
    }
}
