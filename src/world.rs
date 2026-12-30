//! Sky, horizon and everything the helpers bring to life.

use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::Game;
use crate::economy::HELPERS;
use crate::settings::{self, Settings};
use crate::scene::{DISPLAY_HEIGHT, Look, daylight, stage_seen, to_mesh};
use crate::touch::{Kind, Touchable, fit};
use crate::tree::{self, MeshData, Quality, Rng, by_stage};

/// Sent after every purchase, to celebrate it around the tree.
#[derive(Message)]
pub struct Bought;

/// Lives in the world once that many helpers have joined.
#[derive(Component)]
struct Joins {
    helper: usize,
    age: f32,
}

#[derive(Component)]
enum Motion {
    /// Circles the tree; lengths are shares of its height.
    Orbit { radius: f32, height: f32, speed: f32, phase: f32, size: f32 },
    /// Sized with the tree and otherwise still.
    Rooted,
    /// Crosses the far sky and comes round again.
    Glide { z: f32, height: f32, speed: f32, phase: f32 },
    Spin(f32),
    Wave { home: Vec3, phase: f32 },
    Still,
}

#[derive(Component)]
struct Wing(f32);

#[derive(Component)]
pub(crate) struct Spark {
    pub(crate) velocity: Vec3,
    pub(crate) life: f32,
}

/// A leaf on its way down; the number sets where and when.
#[derive(Component)]
struct Falling(f32);

#[derive(Component)]
struct Zenith;

#[derive(Component)]
struct Sun;

const SUN_DISTANCE: f32 = 190.0;
const SUN_RADIUS: f32 = 6.0;
/// Camera space, on the lit side and in the open band between the top buttons and the upgrade panels.
const SUN_IN_VIEW: Vec3 = Vec3::new(0.0, 35.0, -SUN_DISTANCE);
/// Horizontal share of the half-width where the sun sits, which is 75 units at aspect 1.6.
const SUN_NDC_X: f32 = 0.595;

fn sun_in_view(golden: f32, aspect: f32) -> Vec3 {
    let half_width = SUN_NDC_X * SUN_DISTANCE * (PI / 8.0).tan() * aspect;
    SUN_IN_VIEW + Vec3::X * half_width - Vec3::Y * 12.0 * golden
}

/// Normalised device coordinates of a world point, for Bevy's default 45 degree vertical field of view.
#[cfg(test)]
fn sun_ndc(camera: &Transform, aspect: f32, point: Vec3) -> Vec2 {
    let p = camera.to_matrix().inverse().transform_point3(point);
    let tan = (PI / 8.0).tan();
    Vec2::new(p.x / (-p.z * tan * aspect), p.y / (-p.z * tan))
}

#[derive(Component)]
struct Mountain(f32);

/// Distant trees that stay behind on the ground when the meadow lifts off.
#[derive(Component)]
struct FarTree;

#[derive(Resource)]
pub(crate) struct SparkLook {
    pub(crate) mesh: Handle<Mesh>,
    pub(crate) material: Handle<StandardMaterial>,
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Bought>()
            .add_systems(Startup, (sky, helpers, leaves))
            .add_systems(Update, (tint, join, animate, flap, burst, sparks, fall));
    }
}

fn unlit(color: Color) -> StandardMaterial {
    StandardMaterial { base_color: color, unlit: true, fog_enabled: false, cull_mode: None, ..default() }
}

fn quad(d: &mut MeshData, corners: [Vec3; 4], colors: [[f32; 4]; 4]) {
    let n = d.positions.len() as u32;
    for (p, c) in corners.into_iter().zip(colors) {
        d.positions.push(p.to_array());
        d.normals.push([0.0, 1.0, 0.0]);
        d.colors.push(c);
    }
    d.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
}

/// A strip between two edges, `edge(i)` giving (low, high, low colour, high colour).
fn ribbon(segments: u32, edge: impl Fn(f32) -> (Vec3, Vec3, [f32; 4], [f32; 4])) -> MeshData {
    let mut d = MeshData::default();
    for i in 0..segments {
        let a = edge(i as f32 / segments as f32);
        let b = edge((i + 1) as f32 / segments as f32);
        quad(&mut d, [a.0, b.0, b.1, a.1], [a.2, b.2, b.3, a.3]);
    }
    d
}

/// A dome whose opacity rises toward the top, over a clear colour that is the horizon.
fn dome() -> Mesh {
    const RINGS: u32 = 12;
    const SIDES: u32 = 32;
    let mut d = MeshData::default();
    for ring in 0..=RINGS {
        let up = ring as f32 / RINGS as f32;
        let elevation = up * PI / 2.0;
        for s in 0..SIDES {
            let a = s as f32 / SIDES as f32 * TAU;
            d.positions.push([a.cos() * elevation.cos() * 400.0, elevation.sin() * 400.0 - 12.0, a.sin() * elevation.cos() * 400.0]);
            d.normals.push([0.0, -1.0, 0.0]);
            d.colors.push([1.0, 1.0, 1.0, (up * 4.5).min(1.0).powf(1.2)]);
        }
    }
    for ring in 0..RINGS {
        for s in 0..SIDES {
            let a = ring * SIDES + s;
            let b = ring * SIDES + (s + 1) % SIDES;
            d.indices.extend([a, b, a + SIDES, b, b + SIDES, a + SIDES]);
        }
    }
    to_mesh(d)
}

/// Heights of the ridge's peaks (even) and valleys (odd), as shares of its height.
/// Valleys sit above 0.5, so the crest stays continuous instead of dropping to the ground.
fn ridge_peaks(seed: u64) -> Vec<f32> {
    let mut rng = Rng(seed);
    (0..40).map(|i| if i % 2 == 0 { rng.range(0.5, 1.0) } else { rng.range(0.5, 0.65) }).collect()
}

fn range_of_mountains(radius: f32, height: f32, seed: u64) -> Mesh {
    let peaks = ridge_peaks(seed);
    to_mesh(ribbon(384, |t| {
        let x = t * peaks.len() as f32;
        let i = x as usize % peaks.len();
        let h = peaks[i] + (peaks[(i + 1) % peaks.len()] - peaks[i]) * x.fract();
        // Small crags keep the long slopes from looking like cones.
        let h = h + (t * 310.0).sin() * 0.025 + (t * 887.0).sin() * 0.012;
        let a = t * TAU;
        let at = Vec3::new(a.cos() * radius, 0.0, a.sin() * radius);
        let top = 0.75 + h * 0.25;
        (at, at + Vec3::Y * h * height, [1.0, 1.0, 1.0, 1.0], [top, top, top, 1.0])
    }))
}

fn sky(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let zenith = materials.add(StandardMaterial { alpha_mode: AlphaMode::Blend, depth_bias: -10_000.0, ..unlit(Color::WHITE) });
    commands.spawn((Zenith, Mesh3d(meshes.add(dome())), MeshMaterial3d(zenith), Transform::default(), NotShadowCaster));

    let sun = materials.add(unlit(Color::linear_rgb(9.0, 6.5, 3.5)));
    // Behind the disc and scaled with it, so the halo fades out with the sun.
    let halo = materials.add(StandardMaterial { alpha_mode: AlphaMode::Blend, ..unlit(Color::linear_rgba(1.0, 0.8, 0.5, 0.07)) });
    commands
        .spawn((
            Sun,
            Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap())),
            MeshMaterial3d(sun),
            Transform::from_xyz(48.0, 58.0, -190.0).with_scale(Vec3::splat(6.0)),
            NotShadowCaster,
        ))
        .with_child((
            Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap())),
            MeshMaterial3d(halo),
            Transform::from_xyz(0.0, 0.0, -3.0).with_scale(Vec3::splat(1.7)),
            NotShadowCaster,
        ));

    // Two ridges; the farther one fades more into the sky.
    for (radius, height, haze, seed) in [(96.0, 15.0, 0.45, 31), (125.0, 28.0, 0.72, 32)] {
        commands.spawn((
            Mountain(haze),
            Mesh3d(meshes.add(range_of_mountains(radius, height, seed))),
            MeshMaterial3d(materials.add(unlit(Color::WHITE))),
            Transform::default(),
            NotShadowCaster,
        ));
    }

    commands.insert_resource(SparkLook {
        mesh: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        material: materials.add(unlit(Color::linear_rgb(6.0, 5.0, 1.6))),
    });
}

/// Zenith, sun and mountains follow the stage.
#[allow(clippy::too_many_arguments)]
fn tint(
    look: Res<Look>,
    clear: Res<ClearColor>,
    game: Res<Game>,
    settings: Res<Settings>,
    window: Single<&Window>,
    sun_material: Single<&MeshMaterial3d<StandardMaterial>, With<Sun>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    zenith: Single<&MeshMaterial3d<StandardMaterial>, With<Zenith>>,
    camera: Single<&Transform, (With<Camera3d>, Without<Sun>)>,
    mut sun: Single<&mut Transform, (With<Sun>, Without<Mountain>, Without<Camera3d>)>,
    mut mountains: Query<(&Mountain, &MeshMaterial3d<StandardMaterial>, &mut Transform, &mut Visibility), (Without<Sun>, Without<Camera3d>)>,
    mut last: Local<Option<(Color, f32)>>,
) {
    let g = look.shown;
    // Changing a material re-uploads it, so only do so when the sky visibly moved.
    let horizon = clear.0.to_srgba();
    if let Some((c, at)) = *last
        && (c.to_srgba().red - horizon.red).abs() < 0.004
        && (at - g).abs() < 0.02
    {
        return;
    }
    *last = Some((clear.0, g));
    let top = Color::srgb(
        by_stage([0.30, 0.25, 0.22, 0.18, 0.13, 0.02, 0.01], g),
        by_stage([0.52, 0.47, 0.42, 0.36, 0.28, 0.02, 0.01], g),
        by_stage([0.82, 0.82, 0.76, 0.70, 0.66, 0.10, 0.08], g),
    );
    let (golden, night) = daylight(if settings.day_cycle { game.played as f32 } else { 0.0 }, g);
    let top = top.mix(&Color::srgb(0.38, 0.36, 0.66), golden * 0.7).mix(&Color::srgb(0.03, 0.05, 0.16), night);
    // By night the sun gives way to a pale moon.
    if let Some(mut m) = materials.get_mut(&sun_material.0) {
        m.base_color = Color::linear_rgb(9.0, 6.5, 3.5)
            .mix(&Color::linear_rgb(12.0, 5.0, 1.8), golden)
            .mix(&Color::linear_rgb(2.4, 2.7, 3.4), night);
    }
    let aspect = window.width() / window.height().max(1.0);
    sun.translation = camera.transform_point(sun_in_view(golden, aspect));
    if let Some(mut m) = materials.get_mut(&zenith.0) {
        m.base_color = Color::LinearRgba((top.to_linear() * (1.3 - 0.3 * night)).with_alpha(1.0));
    }
    sun.scale = Vec3::splat(SUN_RADIUS * (1.0 - ((g - 3.8) / 0.8).clamp(0.0, 1.0)).max(0.001));
    let gone = ((g - 3.0) / 0.5).clamp(0.0, 1.0);
    for (mountain, material, mut t, mut visibility) in &mut mountains {
        if let Some(mut m) = materials.get_mut(&material.0) {
            m.base_color = Color::srgb(0.20, 0.36, 0.36).mix(&clear.0, mountain.0);
        }
        t.translation.y = -40.0 * gone;
        *visibility = if gone < 1.0 { Visibility::Inherited } else { Visibility::Hidden };
    }
}

/// Two triangles that flap about the body.
fn winged(
    commands: &mut Commands,
    parent: Entity,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    speed: f32,
) {
    for side in [1.0, -1.0] {
        commands.spawn((
            Wing(side * speed),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_scale(Vec3::new(side, 1.0, 1.0)),
            NotShadowCaster,
            ChildOf(parent),
        ));
    }
}

fn wing_mesh(tip: f32, front: f32, back: f32) -> Mesh {
    let mut d = MeshData::default();
    quad(
        &mut d,
        [Vec3::ZERO, Vec3::new(tip, 0.0, front), Vec3::new(tip * 0.8, 0.0, -back * 0.3), Vec3::new(0.0, 0.0, -back)],
        [[1.0; 4]; 4],
    );
    to_mesh(d)
}

fn helpers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    game: Res<Game>,
) {
    let mut rng = Rng(77);
    let detail = if game.mobile { 2 } else { 1 };
    let ball = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let joins = |commands: &mut Commands, helper: usize, motion: Motion| {
        commands
            .spawn((Joins { helper, age: 0.0 }, motion, Transform::default(), Visibility::Hidden))
            .id()
    };

    // 0: butterflies
    let wing = meshes.add(wing_mesh(1.0, 0.7, 0.6));
    let colours = [[255, 176, 70], [120, 190, 255], [255, 130, 170]]
        .map(|[r, g, b]| materials.add(StandardMaterial { emissive: Color::srgb_u8(r, g, b).to_linear() * 1.5, ..unlit(Color::srgb_u8(r, g, b)) }));
    for i in 0..18 / detail {
        let motion = Motion::Orbit {
            radius: rng.range(0.25, 0.65),
            height: rng.range(0.2, 0.95),
            speed: rng.range(0.25, 0.6) * if i % 3 == 0 { -1.0 } else { 1.0 },
            phase: rng.range(0.0, TAU),
            size: 0.055,
        };
        let body = joins(&mut commands, 0, motion);
        commands.entity(body).insert(Touchable::on(Kind::Butterflies, 1.0));
        winged(&mut commands, body, &wing, &colours[i % 3], 14.0);
    }

    // 1: songbirds
    let wing = meshes.add(wing_mesh(1.4, 0.1, 0.45));
    let feathers = materials.add(unlit(Color::srgb_u8(44, 52, 74)));
    for i in 0..11 {
        let motion = Motion::Orbit {
            radius: rng.range(0.7, 1.15),
            height: rng.range(0.85, 1.2),
            speed: rng.range(0.16, 0.24),
            phase: i as f32 * 0.21,
            size: 0.032,
        };
        let body = joins(&mut commands, 1, motion);
        commands.entity(body).insert(Touchable::on(Kind::Birds, 1.0));
        winged(&mut commands, body, &wing, &feathers, 6.0);
    }

    // 2: mushroom ring
    let cap = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(214, 86, 70),
        emissive: LinearRgba::rgb(0.5, 0.12, 0.08),
        perceptual_roughness: 0.6,
        ..default()
    });
    let stem = materials.add(StandardMaterial { base_color: Color::srgb_u8(238, 228, 205), ..default() });
    let ring = joins(&mut commands, 2, Motion::Rooted);
    commands.entity(ring).insert(Touchable::on(Kind::Mushrooms, 0.35));
    let stalk = meshes.add(Cylinder::new(0.3, 1.0));
    for i in 0..22 {
        let a = i as f32 / 22.0 * TAU + rng.range(-0.08, 0.08);
        let r = 0.27 + rng.range(-0.02, 0.02);
        let s = rng.range(0.008, 0.018);
        let at = Vec3::new(a.cos() * r, 0.0, a.sin() * r);
        commands.spawn((Mesh3d(stalk.clone()), MeshMaterial3d(stem.clone()), Transform::from_translation(at + Vec3::Y * s * 0.7).with_scale(Vec3::new(s, s * 1.4, s)), ChildOf(ring)));
        commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(cap.clone()), Transform::from_translation(at + Vec3::Y * s * 1.45).with_scale(Vec3::new(s, s * 0.6, s)), ChildOf(ring)));
    }

    // 3: quiet pond
    let water = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(86, 160, 190),
        emissive: LinearRgba::rgb(0.02, 0.07, 0.1),
        perceptual_roughness: 0.08,
        metallic: 0.4,
        ..default()
    });
    let pad = materials.add(StandardMaterial { base_color: Color::srgb_u8(70, 140, 70), ..default() });
    let pond = joins(&mut commands, 3, Motion::Rooted);
    let disc = meshes.add(Cylinder::new(1.0, 1.0).mesh().resolution(40));
    let centre = Vec3::new(0.3, 0.0, 0.24);
    commands.entity(pond).insert(Touchable { kind: Kind::Pond, at: centre, reach: 0.25 });
    commands.spawn((Mesh3d(disc.clone()), MeshMaterial3d(water), Transform::from_translation(centre + Vec3::Y * 0.002).with_scale(Vec3::new(0.2, 0.004, 0.16)), ChildOf(pond)));
    for _ in 0..9 {
        let off = Vec3::new(rng.range(-0.13, 0.13), 0.007, rng.range(-0.1, 0.1));
        commands.spawn((Mesh3d(disc.clone()), MeshMaterial3d(pad.clone()), Transform::from_translation(centre + off).with_scale(Vec3::new(0.014, 0.002, 0.014)), ChildOf(pond)));
    }

    // 4: elder grove, three seeded shapes repeated around the back of the meadow
    let young = Quality { max_leaves: 1_800 / detail, tertiary: 1, sides: 4, density: 0.45 };
    let matte = StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.08, cull_mode: None, ..default() };
    let bark = materials.add(matte.clone());
    let shapes: Vec<(Handle<Mesh>, Vec<Handle<Mesh>>)> = (0..3)
        .map(|i| {
            let t = tree::generate(game.seed ^ (i + 9), 2.6, young);
            let leaves = t.clusters.into_iter().filter(|c| !c.mesh.positions.is_empty()).map(|c| meshes.add(to_mesh(c.mesh))).collect();
            (meshes.add(to_mesh(t.wood)), leaves)
        })
        .collect();
    let plant = |commands: &mut Commands, rng: &mut Rng, at: Vec3, size: f32, i: usize, parent: Entity| {
        let (wood, leaves) = &shapes[i % shapes.len()];
        let root = commands
            .spawn((Transform::from_translation(at).with_scale(Vec3::splat(size)).with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU))), Visibility::default(), ChildOf(parent)))
            .id();
        for mesh in std::iter::once(wood).chain(leaves) {
            commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(bark.clone()), NotShadowCaster, ChildOf(root)));
        }
    };
    let grove = joins(&mut commands, 4, Motion::Still);
    for i in 0..14 {
        // Behind the great tree only, so none ever stands in front of the camera.
        let a = PI * 1.08 + i as f32 / 13.0 * PI * 0.84;
        let r = rng.range(14.0, 18.5);
        let size = rng.range(1.8, 3.4);
        plant(&mut commands, &mut rng, Vec3::new(a.cos() * r, 0.0, a.sin() * r), size, i, grove);
    }
    let far = commands.spawn((FarTree, Joins { helper: 4, age: 0.0 }, Motion::Still, Transform::default(), Visibility::Hidden)).id();
    for i in 0..40 / detail {
        let a = PI * 0.8 + rng.next() * PI * 1.4;
        let r = rng.range(26.0, 65.0);
        let size = rng.range(2.5, 6.0);
        plant(&mut commands, &mut rng, Vec3::new(a.cos() * r, (r - 14.0).max(0.0).powi(2) / 520.0, a.sin() * r), size, i, far);
    }

    // 5: sky whales
    let skin = materials.add(StandardMaterial { base_color: Color::srgb_u8(110, 150, 200), emissive: LinearRgba::rgb(0.06, 0.1, 0.2), ..default() });
    let fin = meshes.add(wing_mesh(1.0, 0.25, 0.7));
    let belly = materials.add(StandardMaterial { base_color: Color::srgb_u8(215, 230, 245), emissive: LinearRgba::rgb(0.1, 0.13, 0.2), ..default() });
    let eye = materials.add(unlit(Color::srgb_u8(14, 18, 34)));
    for i in 0..3 {
        let motion = Motion::Glide { z: -40.0 - i as f32 * 14.0, height: 0.55 + i as f32 * 0.28, speed: 0.011 + i as f32 * 0.003, phase: i as f32 * 0.31 };
        let whale = joins(&mut commands, 5, motion);
        commands.entity(whale).insert(Touchable::on(Kind::Whales, 4.0));
        commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(belly.clone()), Transform::from_xyz(0.6, -0.55, 0.0).with_scale(Vec3::new(4.0, 1.25, 1.65)), NotShadowCaster, ChildOf(whale)));
        for z in [1.55, -1.55] {
            commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(eye.clone()), Transform::from_xyz(3.1, 0.15, z).with_scale(Vec3::splat(0.24)), NotShadowCaster, ChildOf(whale)));
        }
        for (at, scale) in [(Vec3::ZERO, Vec3::new(5.0, 1.7, 1.8)), (Vec3::new(-4.6, 0.3, 0.0), Vec3::new(2.4, 0.6, 0.7))] {
            commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(skin.clone()), Transform::from_translation(at).with_scale(scale), NotShadowCaster, ChildOf(whale)));
        }
        for side in [1.0, -1.0] {
            commands.spawn((Mesh3d(fin.clone()), MeshMaterial3d(skin.clone()), Transform::from_xyz(-6.4, 0.5, 0.0).with_scale(Vec3::new(2.6, 1.0, side * 3.4)).with_rotation(Quat::from_rotation_x(side * 0.75) * Quat::from_rotation_y(PI / 2.0 * side)), NotShadowCaster, ChildOf(whale)));
            commands.spawn((Wing(side * 1.2), Mesh3d(fin.clone()), MeshMaterial3d(skin.clone()), Transform::from_xyz(0.5, -0.6, side * 1.4).with_scale(Vec3::new(1.0, 1.0, 3.2)).with_rotation(Quat::from_rotation_y(-PI / 2.0 * side)), NotShadowCaster, ChildOf(whale)));
        }
    }

    // 6: rainbow
    let glow = materials.add(StandardMaterial { alpha_mode: AlphaMode::Add, ..unlit(Color::WHITE) });
    let rainbow = joins(&mut commands, 6, Motion::Still);
    commands.spawn((Mesh3d(meshes.add(to_mesh(rainbow_bands()))), MeshMaterial3d(glow.clone()), Transform::from_xyz(6.0, -8.0, -85.0), NotShadowCaster, ChildOf(rainbow)));

    // 7: aurora curtains
    for (i, [r, g, b]) in [[60, 255, 170], [90, 170, 255], [200, 110, 255]].into_iter().enumerate() {
        let c = Color::srgb_u8(r, g, b).to_linear() * 0.55;
        let curtain = ribbon(90, |t| {
            let x = (t - 0.5) * 230.0;
            let ripple = (t * 23.0 + i as f32 * 2.0).sin();
            let low = Vec3::new(x, ripple * 4.0 + (t * 7.0).sin() * 6.0, ripple * 6.0);
            let edge = (t * PI).sin();
            let shimmer = edge * (0.6 + 0.4 * (t * 61.0).sin().abs());
            let lit = [c.red * shimmer, c.green * shimmer, c.blue * shimmer, 1.0];
            (low, low + Vec3::Y * (22.0 + ripple * 7.0), lit, [0.0, 0.0, 0.0, 1.0])
        });
        let home = Vec3::new((i as f32 - 1.0) * 40.0, 52.0 + i as f32 * 14.0, -170.0 - i as f32 * 15.0);
        let body = joins(&mut commands, 7, Motion::Wave { home, phase: i as f32 * 2.1 });
        commands.spawn((Mesh3d(meshes.add(to_mesh(curtain))), MeshMaterial3d(glow.clone()), NotShadowCaster, ChildOf(body)));
    }

    // 8: little moons
    let moon_colours = [[232, 224, 200], [200, 150, 230], [150, 220, 220]]
        .map(|[r, g, b]| materials.add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), emissive: Color::srgb_u8(r, g, b).to_linear() * 0.25, fog_enabled: false, ..default() }));
    for i in 0..7 {
        let motion = Motion::Orbit { radius: 0.62 + i as f32 * 0.07, height: 0.55 + rng.range(0.0, 0.55), speed: 0.09 + rng.range(0.0, 0.08), phase: i as f32 * 0.9, size: rng.range(0.018, 0.04) };
        let moon = joins(&mut commands, 8, motion);
        commands.entity(moon).insert(Touchable::on(Kind::Moons, 1.0));
        commands.spawn((Mesh3d(ball.clone()), MeshMaterial3d(moon_colours[i % 3].clone()), NotShadowCaster, ChildOf(moon)));
    }

    // 9: spiral galaxies
    let dust = materials.add(unlit(Color::linear_rgb(1.2, 1.2, 1.2)));
    for (i, (at, radius)) in [(Vec3::new(-105.0, 75.0, -180.0), 42.0), (Vec3::new(120.0, 100.0, -200.0), 34.0), (Vec3::new(95.0, -5.0, -170.0), 24.0)].into_iter().enumerate() {
        let rim = [Vec3::new(0.15, 0.3, 1.0), Vec3::new(0.6, 0.15, 1.0), Vec3::new(0.1, 0.8, 0.7)][i];
        let mesh = spiral(&mut rng, 2400 / detail, radius, rim);
        let galaxy = joins(&mut commands, 9, Motion::Spin(0.02 + i as f32 * 0.008));
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(dust.clone()), Transform::from_rotation(Quat::from_rotation_x(0.5 - i as f32 * 0.4)), NotShadowCaster, ChildOf(galaxy)));
        // The spin turns the parent; its place lives on the child chain.
        commands.entity(galaxy).insert(Transform::from_translation(at));
    }
}

/// Six concentric arcs that fade out toward both feet.
fn rainbow_bands() -> MeshData {
    let mut bands = MeshData::default();
    let hues = [[255, 70, 70], [255, 160, 60], [255, 230, 80], [90, 220, 110], [80, 160, 255], [160, 110, 240]];
    for (i, [r, g, b]) in hues.into_iter().enumerate() {
        let outer = 62.0 - i as f32 * 1.3;
        let c = Color::srgb_u8(r, g, b).to_linear() * 0.16;
        let band = ribbon(64, |t| {
            let a = t * PI;
            let dir = Vec3::new(-a.cos(), a.sin(), 0.0);
            // sin(PI) is slightly negative in f32, and its power would be NaN: a black square.
            let fade = a.sin().max(0.0).powf(0.6);
            let colour = [c.red * fade, c.green * fade, c.blue * fade, 1.0];
            (dir * (outer - 1.3), dir * outer, colour, colour)
        });
        let base = bands.positions.len() as u32;
        bands.positions.extend(band.positions);
        bands.normals.extend(band.normals);
        bands.colors.extend(band.colors);
        bands.indices.extend(band.indices.iter().map(|i| i + base));
    }
    bands
}

/// A flat spiral of dust, warm at the core and `rim`-coloured at its edge.
pub fn spiral(rng: &mut Rng, dots: usize, radius: f32, rim: Vec3) -> Mesh {
    let mut d = MeshData::default();
    for n in 0..dots {
        let t = rng.next();
        let arm = (n % 3) as f32 * TAU / 3.0 + t * 5.5 + rng.range(-0.4, 0.4);
        let p = Vec3::new(arm.cos(), arm.sin(), 0.0) * (t * radius + rng.range(0.0, radius * 0.05));
        let s = rng.range(0.3, 1.1) * (1.25 - t) * (radius / 34.0).max(0.4);
        let c = Vec3::new(1.0, 0.85, 0.6).lerp(rim, t);
        let c = [c.x, c.y, c.z, 1.0];
        quad(&mut d, [p - Vec3::X * s, p - Vec3::Y * s, p + Vec3::X * s, p + Vec3::Y * s], [c; 4]);
    }
    to_mesh(d)
}

fn leaves(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, game: Res<Game>) {
    let mesh = meshes.add(wing_mesh(1.0, 0.45, 0.45));
    let colours = [[214, 164, 62], [186, 190, 74], [212, 122, 54]]
        .map(|[r, g, b]| materials.add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), cull_mode: None, perceptual_roughness: 0.9, ..default() }));
    let count = if game.mobile { 10 } else { 24 };
    for i in 0..count {
        commands.spawn((
            Falling(i as f32 / count as f32),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(colours[i % 3].clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
}

/// Leaves let go of the crown once there is one, until the tree leaves the earth.
fn fall(look: Res<Look>, time: Res<Time>, settings: Res<Settings>, mut q: Query<(&Falling, &mut Transform, &mut Visibility)>) {
    let g = look.shown;
    let calm = settings.reduce_motion || settings.level == settings::Quality::Low;
    let shown = if !calm && g > 0.7 && g < 3.8 { Visibility::Inherited } else { Visibility::Hidden };
    let h = by_stage(DISPLAY_HEIGHT, g);
    let s = time.elapsed_secs();
    for (leaf, mut t, mut visibility) in &mut q {
        visibility.set_if_neq(shown);
        let k = (s / 11.0 + leaf.0 * 7.31).fract();
        let a = leaf.0 * TAU * 5.0 + (s / 11.0 + leaf.0 * 7.31).floor() * 2.4;
        let r = h * (0.12 + (leaf.0 * 13.7).fract() * 0.3) + (s * 0.9 + a).sin() * h * 0.05;
        t.translation = Vec3::new(a.cos() * r + k * h * 0.15, h * 0.8 * (1.0 - k), a.sin() * r);
        t.rotation = Quat::from_euler(EulerRot::YXZ, s * 0.7 + a, (s * 1.9 + a).sin() * 0.9, (s * 1.3 + a).cos() * 0.9);
        // Grows in as it lets go and melts into the grass.
        t.scale = Vec3::splat(0.016 * h.sqrt().max(0.7) * (k * 8.0).min(1.0) * ((1.0 - k) * 8.0).min(1.0));
    }
}

/// Shows each helper once it has joined.
fn join(game: Res<Game>, look: Res<Look>, time: Res<Time>, mut q: Query<(&mut Joins, &mut Visibility, Has<FarTree>)>) {
    for (mut joins, mut visibility, far) in &mut q {
        if game.economy.helpers <= joins.helper {
            joins.age = 0.0;
        }
        // A replay shows each helper only from its own stage on.
        let early = look.shown < (HELPERS[joins.helper].stage - 1) as f32;
        let here = game.economy.helpers > joins.helper && !early && !(far && look.shown > 3.1);
        visibility.set_if_neq(if here { Visibility::Inherited } else { Visibility::Hidden });
        if here {
            joins.age += time.delta_secs();
        }
    }
}

fn animate(look: Res<Look>, time: Res<Time>, mut q: Query<(&Joins, &Motion, &mut Transform)>) {
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    let s = time.elapsed_secs();
    for (joins, motion, mut t) in &mut q {
        // Newcomers swell into place.
        let arrive = (joins.age / 2.0).clamp(0.001, 1.0);
        match *motion {
            Motion::Orbit { radius, height, speed, phase, size } => {
                let a = s * speed + phase;
                let reach = radius * h.max(0.8);
                let bob = (s * 1.7 + phase * 3.0).sin() * 0.04;
                t.translation = Vec3::new(a.cos() * reach, (height + bob) * h.max(0.6), a.sin() * reach);
                t.rotation = Quat::from_rotation_y(-a + if speed < 0.0 { PI } else { 0.0 });
                t.scale = Vec3::splat(size * h.max(1.0).powf(0.8) * arrive);
            }
            Motion::Rooted => t.scale = Vec3::splat(h.max(1.0) * arrive),
            Motion::Glide { z, height, speed, phase } => {
                let k = (s * speed + phase).fract();
                t.translation = Vec3::new(-75.0 + 150.0 * k, height * h + (s * 0.4 + phase * 9.0).sin() * 1.5, z);
                t.rotation = Quat::from_rotation_z((s * 0.4 + phase * 9.0).cos() * 0.06);
                t.scale = Vec3::splat(arrive);
            }
            Motion::Spin(rate) => {
                t.rotation = Quat::from_rotation_z(s * rate);
                t.scale = Vec3::splat(arrive);
            }
            Motion::Wave { home, phase } => {
                t.translation = home + Vec3::new((s * 0.11 + phase).sin() * 9.0, (s * 0.17 + phase).sin() * 2.5, 0.0);
                t.scale = Vec3::new(1.0, (0.85 + 0.2 * (s * 0.3 + phase).sin()) * arrive, 1.0);
            }
            Motion::Still => t.scale = Vec3::splat(1.0),
        }
    }
}

fn flap(time: Res<Time>, mut q: Query<(&Wing, &ChildOf, &mut Transform)>) {
    let s = time.elapsed_secs();
    for (wing, parent, mut t) in &mut q {
        // Neighbours beat out of step.
        let beat = (s * wing.0.abs() + parent.parent().to_bits() as f32 % 7.0).sin() * 0.7;
        let (yaw, _, _) = t.rotation.to_euler(EulerRot::YXZ);
        t.rotation = Quat::from_euler(EulerRot::YXZ, yaw, 0.0, beat * wing.0.signum());
    }
}

/// A ring of light for every purchase, and a fountain of them for a new stage.
#[allow(clippy::too_many_arguments)]
fn burst(
    mut commands: Commands,
    mut bought: MessageReader<Bought>,
    mut look: ResMut<Look>,
    game: Res<Game>,
    spark: Res<SparkLook>,
    settings: Res<Settings>,
    sparks: Query<(), With<Spark>>,
    mut rng: Local<u64>,
    mut seen: Local<usize>,
) {
    let stage = stage_seen(look.back, &game.economy);
    // The first frame only remembers where a loaded game already is.
    let advanced = *seen != 0 && stage > *seen;
    *seen = stage;
    let mut rings: Vec<(f32, u32, f32)> = Vec::new();
    if bought.read().count() > 0 {
        rings.push((0.65, 26, 1.2));
    }
    if advanced {
        look.cheer = 1.0;
        rings.extend([(0.1, 48, 3.0), (0.5, 48, 3.6), (0.95, 48, 4.2)]);
    }
    if settings.reduce_motion {
        return;
    }
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    let mut alive = sparks.iter().count();
    for (height, wanted, life) in rings {
        let count = fit(alive, wanted as usize);
        alive += count;
        *rng += 1;
        let mut r = Rng(*rng);
        for i in 0..count {
            let a = i as f32 / count as f32 * TAU;
            let out = Vec3::new(a.cos(), r.range(-0.2, 0.9), a.sin());
            commands.spawn((
                Spark { velocity: out * h * r.range(0.3, 0.55) / life.sqrt(), life },
                Mesh3d(spark.mesh.clone()),
                MeshMaterial3d(spark.material.clone()),
                Transform::from_translation(Vec3::Y * h * height).with_scale(Vec3::splat(0.012 * h.max(0.8))),
                NotShadowCaster,
            ));
        }
    }
}

fn sparks(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Spark, &mut Transform)>) {
    let dt = time.delta_secs();
    for (entity, mut spark, mut t) in &mut q {
        spark.life -= dt;
        t.translation += spark.velocity * dt;
        t.scale *= 1.0 - (dt * 1.4 / spark.life.max(1.0)).min(0.5);
        if spark.life <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rainbow_colour_is_a_number() {
        assert!(rainbow_bands().colors.iter().flatten().all(|v| v.is_finite()));
    }

    #[test]
    fn sun_disc_stays_whole_on_any_screen_and_clear_of_the_hud_in_landscape() {
        let radius = SUN_RADIUS / (SUN_DISTANCE * (PI / 8.0).tan());
        let cameras = [
            (Vec3::new(0.0, 0.6, 1.36), Vec3::new(0.0, 0.29, 0.0)),
            (Vec3::new(0.0, 3.8, 16.7), Vec3::new(0.0, 3.1, 0.0)),
            (Vec3::new(0.0, 16.6, 99.0), Vec3::new(0.0, 13.8, 0.0)),
        ];
        for aspect in [0.46, 1.6] {
            for golden in [0.0, 1.0] {
                for (eye, target) in cameras {
                    let camera = Transform::from_translation(eye).looking_at(target, Vec3::Y);
                    let centre = sun_ndc(&camera, aspect, camera.transform_point(sun_in_view(golden, aspect)));
                    assert!(inside_frame(centre, radius, aspect), "aspect {aspect}, golden {golden}, eye {eye:?}: disc at {centre:?}");
                    if aspect > 1.0 {
                        assert!(clear_of_hud(centre, radius), "golden {golden}, eye {eye:?}: disc at {centre:?}");
                    }
                }
            }
        }
    }

    fn inside_frame(c: Vec2, r: f32, aspect: f32) -> bool {
        c.x.abs() + r / aspect < 1.0 && c.y.abs() + r < 1.0
    }

    fn clear_of_hud(c: Vec2, r: f32) -> bool {
        let inside = c.x.abs() + r < 1.0 && c.y.abs() + r < 1.0;
        let above_or_left_of_buttons = c.y + r < 0.78 || c.x + r < 0.29;
        let above_or_left_of_panels = c.y - r > 0.05 || c.x + r < 0.47;
        inside && c.x > 0.0 && above_or_left_of_buttons && above_or_left_of_panels
    }

    #[test]
    fn ridge_valleys_stay_above_the_floor() {
        for seed in [31, 32, 1, 999] {
            let peaks = ridge_peaks(seed);
            assert!(peaks.iter().skip(1).step_by(2).all(|&v| (0.5..=0.65).contains(&v)), "seed {seed}");
        }
    }

    #[test]
    fn ridge_peaks_keep_their_range() {
        for seed in [31, 32, 1, 999] {
            let peaks = ridge_peaks(seed);
            assert!(peaks.iter().step_by(2).all(|&v| (0.5..=1.0).contains(&v)), "seed {seed}");
        }
    }
}
