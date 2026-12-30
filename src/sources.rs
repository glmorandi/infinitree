//! What each Essence source and the watering can leave in the world: a piece per presence level, and sprinkles along the way.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::Game;
use crate::economy::{PRESENCE_LEVELS, SPRINKLES};
use crate::scene::{DISPLAY_HEIGHT, Look};
use crate::tree::{Rng, by_stage};

/// When a piece shows: a source at a presence level, or the watering can with that many sprinkles.
#[derive(Component)]
enum Shows {
    Presence { source: usize, tier: usize },
    Sprinkle(usize),
}

/// Parent of every piece, scaled with the tree. Pieces are placed in tree heights.
#[derive(Component)]
struct Around;

pub struct SourcesPlugin;

impl Plugin for SourcesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(Update, (scale, show));
    }
}

fn glow(colour: Color, strength: f32) -> StandardMaterial {
    StandardMaterial { base_color: colour, emissive: colour.to_linear() * strength, unlit: true, fog_enabled: false, ..default() }
}

fn place(commands: &mut Commands, root: Entity, mesh: &Handle<Mesh>, material: &Handle<StandardMaterial>, at: Transform, shows: Shows) {
    commands.spawn((shows, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), at, Visibility::Hidden, NotShadowCaster, ChildOf(root)));
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let root = commands.spawn((Around, Transform::default(), Visibility::default())).id();
    let mut rng = Rng(53);
    let ball = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let puff = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let thread = meshes.add(Cylinder::new(0.005, 0.3));
    let shaft = meshes.add(Cylinder::new(0.006, 0.9));
    let ring = meshes.add(Annulus::new(0.36, 0.4).mesh().resolution(64));

    let dew = materials.add(glow(Color::srgb(0.7, 0.9, 1.0), 3.0));
    let mycelium = materials.add(glow(Color::srgb(0.8, 0.5, 1.0), 2.0));
    let cloud = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.96, 1.0),
        emissive: LinearRgba::rgb(0.32, 0.33, 0.4),
        perceptual_roughness: 1.0,
        reflectance: 0.08,
        ..default()
    });
    let starlight = materials.add(glow(Color::srgb(1.0, 0.9, 0.6), 4.0));
    let echo = materials.add(glow(Color::srgb(0.9, 0.7, 1.0), 2.5));
    let sprinkle = materials.add(glow(Color::srgb(0.75, 0.95, 1.0), 4.0));

    for tier in 0..PRESENCE_LEVELS.len() {
        for _ in 0..4 {
            let a = rng.range(0.0, TAU);
            let r = rng.range(0.2, 0.45);
            let at = Transform::from_xyz(a.cos() * r, 0.012, a.sin() * r).with_scale(Vec3::splat(0.014));
            place(&mut commands, root, &ball, &dew, at, Shows::Presence { source: 1, tier });
        }
        for _ in 0..2 {
            let a = rng.range(0.0, TAU);
            let r = rng.range(0.15, 0.5);
            let at = Transform::from_xyz(a.cos() * r, 0.004, a.sin() * r).with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(-FRAC_PI_2));
            place(&mut commands, root, &thread, &mycelium, at, Shows::Presence { source: 2, tier });
        }
        for _ in 0..3 {
            let a = rng.range(0.0, TAU);
            let r = rng.range(0.45, 0.6);
            let s = rng.range(0.07, 0.1);
            let at = Transform::from_xyz(a.cos() * r, rng.range(0.95, 1.2), a.sin() * r).with_scale(Vec3::new(s * 1.2, s * 0.6, s));
            place(&mut commands, root, &puff, &cloud, at, Shows::Presence { source: 3, tier });
        }
        for _ in 0..2 {
            let a = rng.range(0.0, TAU);
            let r = rng.range(0.25, 0.5);
            let at = Transform::from_xyz(a.cos() * r, 1.05, a.sin() * r);
            place(&mut commands, root, &shaft, &starlight, at, Shows::Presence { source: 4, tier });
        }
        let at = Transform::from_xyz(0.0, 0.3 + 0.2 * tier as f32, 0.0).with_rotation(Quat::from_rotation_x(-FRAC_PI_2));
        place(&mut commands, root, &ring, &echo, at, Shows::Presence { source: 5, tier });
    }

    for i in 0..SPRINKLES {
        let f = i as f32;
        let a = f * 2.4;
        let r = 0.18 + 0.2 * (f * 0.618).fract();
        let at = Transform::from_xyz(a.cos() * r, 0.03 + 0.08 * (f * 0.37).fract(), a.sin() * r).with_scale(Vec3::splat(0.01));
        place(&mut commands, root, &ball, &sprinkle, at, Shows::Sprinkle(i));
    }
}

fn scale(look: Res<Look>, mut root: Single<&mut Transform, With<Around>>) {
    root.scale = Vec3::splat(by_stage(DISPLAY_HEIGHT, look.shown));
}

fn show(game: Res<Game>, mut q: Query<(&Shows, &mut Visibility)>) {
    let e = &game.economy;
    for (shows, mut visibility) in &mut q {
        let here = match *shows {
            Shows::Presence { source, tier } => e.levels[source] >= PRESENCE_LEVELS[tier],
            Shows::Sprinkle(i) => i < e.sprinkles(),
        };
        visibility.set_if_neq(if here { Visibility::Inherited } else { Visibility::Hidden });
    }
}
