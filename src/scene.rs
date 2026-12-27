//! Meadow, sky, light, camera and the living tree entities.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;

use crate::Game;
use crate::tree::{self, MeshData, Quality, Rng, by_stage};

/// On-screen height of the tree per stage. Real scale is faked with camera and scenery.
pub const DISPLAY_HEIGHT: [f32; 7] = [0.55, 2.2, 6.0, 14.0, 20.0, 25.0, 30.0];
const GROW_SECS: f32 = 1.5;

#[derive(Component)]
struct TreeRoot;

#[derive(Component)]
struct Land;

/// Island radius as a share of the meadow.
const ISLAND: f32 = 0.17;

#[derive(Component)]
struct Sway {
    home: Vec3,
    phase: f32,
}

#[derive(Component)]
struct Orb {
    origin: Vec3,
    phase: f32,
}

/// Appears once growth passes `from`.
#[derive(Component)]
struct FromGrowth {
    from: f32,
    height: f32,
}

#[derive(Resource)]
pub struct Look {
    wood: Handle<StandardMaterial>,
    leaves: Handle<StandardMaterial>,
    built: Option<u32>,
    /// Smoothed growth, so scale, sky and camera glide between steps.
    pub shown: f32,
}

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (ease, rebuild_tree, scale_tree, camera, sky, island, glow, reveal, sway, drift).chain(),
        );
    }
}

pub fn to_mesh(d: MeshData) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, d.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, d.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, d.colors)
        .with_inserted_indices(Indices::U32(d.indices))
}

fn linear(c: [u8; 3]) -> [f32; 4] {
    Color::srgb_u8(c[0], c[1], c[2]).to_linear().to_f32_array()
}

/// Thin triangles scattered on a disc: grass blades, or small flower heads.
fn scatter(count: usize, inner: f32, radius: f32, height: f32, width: f32, palette: &[[u8; 3]], head: bool, seed: u64) -> Mesh {
    let mut rng = Rng(seed);
    let mut d = MeshData::default();
    for _ in 0..count {
        let r = inner + radius * rng.next();
        let a = rng.range(0.0, std::f32::consts::TAU);
        let base = Vec3::new(r * a.cos(), ground_height(r), r * a.sin());
        let h = height * rng.range(0.5, 1.4);
        let color = linear(palette[(rng.next() * palette.len() as f32) as usize % palette.len()]);
        let turn = rng.range(0.0, std::f32::consts::TAU);
        let side = Vec3::new(turn.cos(), 0.0, turn.sin()) * width;
        let lean = Vec3::new(rng.range(-0.3, 0.3), 1.0, rng.range(-0.3, 0.3)) * h;
        let n = d.positions.len() as u32;
        let points = if head {
            let c = base + lean;
            vec![c - side, c + side.cross(Vec3::Y), c + side, c - side.cross(Vec3::Y)]
        } else {
            vec![base - side, base + side, base + lean]
        };
        for p in &points {
            d.positions.push(p.to_array());
            d.normals.push([0.0, 1.0, 0.0]);
            d.colors.push(color);
        }
        if head {
            d.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
        } else {
            d.indices.extend([n, n + 1, n + 2]);
        }
    }
    to_mesh(d)
}

/// Flat under the tree, rolling into soft hills far away.
fn ground_height(r: f32) -> f32 {
    let t = ((r - 14.0) / 60.0).clamp(0.0, 1.0);
    t * t * 7.0
}

fn ground() -> Mesh {
    const RINGS: u32 = 40;
    const SIDES: u32 = 72;
    let mut rng = Rng(11);
    let mut d = MeshData::default();
    for ring in 0..=RINGS {
        let r = (ring as f32 / RINGS as f32).powf(1.7) * 120.0;
        for s in 0..SIDES {
            let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            let wobble = if ring > 20 { rng.range(-0.8, 0.8) } else { 0.0 };
            d.positions.push([r * a.cos(), ground_height(r) + wobble, r * a.sin()]);
            d.normals.push([0.0, 1.0, 0.0]);
            // Broad patches by position: per-vertex noise on a polar grid streaks into rays.
            let (x, z) = (r * a.cos(), r * a.sin());
            let patch = (x * 0.31).sin() * (z * 0.27).cos() + (x * 0.09 + z * 0.13).sin();
            let green = [(80.0 + patch * 7.0) as u8, (128.0 + patch * 8.0) as u8, 58];
            d.colors.push(linear(green));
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

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    game: Res<Game>,
) {
    let matte = StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.08, ..default() };
    let soft = materials.add(StandardMaterial { cull_mode: None, ..matte.clone() });
    let wood = materials.add(matte.clone());
    let leaves = materials.add(StandardMaterial {
        cull_mode: None,
        perceptual_roughness: 0.8,
        diffuse_transmission: 0.0,
        ..matte.clone()
    });
    let start = game.economy.growth() as f32;
    commands.insert_resource(Look { wood, leaves, built: None, shown: start });

    commands.spawn((
        Camera3d::default(),
        Tonemapping::TonyMcMapface,
        Bloom { intensity: 0.12, ..Bloom::NATURAL },
        DistanceFog::default(),
        Transform::from_xyz(0.0, 0.8, 2.0),
    ));
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.91, 0.76),
            illuminance: 9_000.0,
            shadow_maps_enabled: !game.mobile,
            ..default()
        },
        CascadeShadowConfigBuilder { num_cascades: 1, maximum_distance: 80.0, first_cascade_far_bound: 80.0, ..default() }.build(),
        Transform::from_xyz(5.0, 7.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((TreeRoot, Transform::default(), Visibility::default()));
    let land = commands.spawn((Land, Transform::default(), Visibility::default())).id();
    commands.spawn((Mesh3d(meshes.add(ground())), MeshMaterial3d(soft.clone()), ChildOf(land)));
    // The rock underneath, revealed as the meadow lifts into the sky.
    let rock = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(140, 112, 94),
        // Lit only from above, the underside would otherwise be a black wedge.
        emissive: LinearRgba::rgb(0.07, 0.05, 0.05),
        ..matte.clone()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cone { radius: 119.0 * ISLAND, height: 11.0 }.mesh().resolution(13))),
        MeshMaterial3d(rock),
        Transform::from_xyz(0.0, -5.6, 0.0).with_rotation(Quat::from_rotation_x(std::f32::consts::PI)),
        FromGrowth { from: 3.3, height: 1.0 },
    ));

    let detail = if game.mobile { 3 } else { 1 };
    let grass = [[96, 150, 58], [132, 172, 66], [74, 128, 62]];
    let mut layer = |mesh: Mesh, from: f32| {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(soft.clone()),
            Transform::default(),
            FromGrowth { from, height: 1.0 },
            NotShadowCaster,
            ChildOf(land),
        ));
    };
    layer(scatter(1_800 / detail, 0.28, 4.0, 0.045, 0.004, &grass, false, 1), 0.0);
    layer(scatter(9_000 / detail, 2.2, 28.0, 0.2, 0.02, &grass, false, 2), 0.0);
    let petals = [[255, 236, 160], [250, 250, 250], [242, 160, 190], [170, 170, 245]];
    layer(scatter(70, 0.3, 4.0, 0.05, 0.012, &petals, true, 3), 0.0);
    layer(scatter(700 / detail, 1.5, 14.0, 0.2, 0.04, &petals, true, 4), 0.9);
    layer(scatter(1_500 / detail, 4.0, 32.0, 0.35, 0.07, &petals, true, 5), 1.8);

    // A mound of fresh soil frames the sprout.
    let soil = materials.add(StandardMaterial { base_color: Color::srgb_u8(112, 82, 58), ..matte.clone() });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap())),
        MeshMaterial3d(soil),
        Transform::from_xyz(0.0, -0.012, 0.0).with_scale(Vec3::new(0.24, 0.035, 0.24)),
    ));

    // Pebbles give the sprout its sense of scale.
    let stone = materials.add(StandardMaterial { base_color: Color::srgb_u8(150, 145, 135), ..matte.clone() });
    let pebble = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let mut rng = Rng(21);
    for i in 0..26 {
        let r = if i < 9 { rng.range(0.22, 0.8) } else { rng.range(2.0, 18.0) };
        let a = rng.range(0.0, std::f32::consts::TAU);
        let s = if i < 9 { rng.range(0.015, 0.05) } else { rng.range(0.1, 0.45) };
        commands.spawn((
            Mesh3d(pebble.clone()),
            MeshMaterial3d(stone.clone()),
            Transform::from_xyz(r * a.cos(), ground_height(r), r * a.sin())
                .with_scale(Vec3::new(s, s * 0.6, s * rng.range(0.7, 1.3)))
                .with_rotation(Quat::from_rotation_y(a)),
            ChildOf(land),
        ));
    }

    // Drifting motes of light.
    let glow = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(5.0, 4.2, 1.8),
        ..default()
    });
    let orb = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    for i in 0..(70 / detail) {
        let origin = Vec3::new(rng.range(-1.0, 1.0), rng.range(0.1, 1.2), rng.range(-1.0, 0.8));
        commands.spawn((
            Mesh3d(orb.clone()),
            MeshMaterial3d(glow.clone()),
            Transform::default(),
            Orb { origin, phase: i as f32 * 1.7 },
            NotShadowCaster,
        ));
    }

    // Clouds gather in stage 4.
    let cloud = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.96, 1.0),
        emissive: LinearRgba::rgb(0.32, 0.33, 0.4),
        ..matte.clone()
    });
    let puff = meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap());
    for i in 0..16 {
        let a = i as f32 * 2.4;
        let centre = Vec3::new(a.cos() * rng.range(18.0, 50.0), if i % 2 == 0 { rng.range(5.0, 17.0) } else { rng.range(-16.0, -6.0) }, a.sin() * 25.0 - 30.0);
        // Overlapping round puffs, biggest in the middle.
        for j in 0..11 {
            let along = j as f32 / 10.0 - 0.5;
            let s = rng.range(0.9, 1.5) * (1.6 - along.abs() * 1.8);
            let offset = Vec3::new(along * 8.0, s * 0.35 + rng.range(-0.2, 0.2), rng.range(-0.8, 0.8));
            commands.spawn((
                Mesh3d(puff.clone()),
                MeshMaterial3d(cloud.clone()),
                Transform::from_translation(centre + offset).with_scale(Vec3::new(s, s * 0.8, s)),
                FromGrowth { from: 2.8, height: s * 0.8 },
                NotShadowCaster,
            ));
        }
    }

    // Stars and planets for the cosmic stages.
    let star = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(12.0, 11.0, 14.0),
        fog_enabled: false,
        ..default()
    });
    for _ in 0..450 / detail {
        let dir = Vec3::new(rng.range(-1.0, 1.0), rng.range(0.02, 1.0), rng.range(-1.0, 0.3)).normalize();
        let s = rng.range(0.08, 0.3);
        commands.spawn((
            Mesh3d(orb.clone()),
            MeshMaterial3d(star.clone()),
            Transform::from_translation(dir * 220.0).with_scale(Vec3::splat(s)),
            FromGrowth { from: 3.6, height: s },
            NotShadowCaster,
        ));
    }
    for (pos, size, color) in [
        (Vec3::new(-70.0, 55.0, -120.0), 13.0, [196, 140, 120]),
        (Vec3::new(85.0, 30.0, -140.0), 8.0, [120, 160, 220]),
        (Vec3::new(45.0, 90.0, -130.0), 4.0, [220, 200, 160]),
    ] {
        let planet = materials.add(StandardMaterial {
            base_color: Color::srgb_u8(color[0], color[1], color[2]),
            fog_enabled: false,
            ..matte.clone()
        });
        commands.spawn((
            Mesh3d(puff.clone()),
            MeshMaterial3d(planet),
            Transform::from_translation(pos).with_scale(Vec3::splat(size)),
            FromGrowth { from: 4.0, height: size },
            NotShadowCaster,
        ));
    }
}

fn ease(mut look: ResMut<Look>, game: Res<Game>, time: Res<Time>) {
    let target = game.economy.growth() as f32;
    let k = 1.0 - (-time.delta_secs() * 3.0 / GROW_SECS).exp();
    look.shown += (target - look.shown) * k;
}

fn rebuild_tree(
    mut commands: Commands,
    mut look: ResMut<Look>,
    mut meshes: ResMut<Assets<Mesh>>,
    game: Res<Game>,
    root: Single<Entity, With<TreeRoot>>,
) {
    // Catch-up and loading jump straight to the latest step.
    let step = tree::step_of(game.economy.growth());
    if look.built == Some(step) {
        return;
    }
    look.built = Some(step);
    let quality = if game.mobile { Quality::MOBILE } else { Quality::DESKTOP };
    let t = tree::generate(game.seed, step as f64 / tree::REBUILD_STEPS_PER_STAGE, quality);
    commands.entity(*root).despawn_children().with_children(|root| {
        root.spawn((Mesh3d(meshes.add(to_mesh(t.wood))), MeshMaterial3d(look.wood.clone())));
        for (i, mut cluster) in t.clusters.into_iter().enumerate() {
            if cluster.mesh.positions.is_empty() {
                continue;
            }
            for p in &mut cluster.mesh.positions {
                *p = (Vec3::from_array(*p) - cluster.pivot).to_array();
            }
            root.spawn((
                Mesh3d(meshes.add(to_mesh(cluster.mesh))),
                MeshMaterial3d(look.leaves.clone()),
                Transform::from_translation(cluster.pivot),
                Sway { home: cluster.pivot, phase: i as f32 * 1.3 },
            ));
        }
    });
}

fn scale_tree(look: Res<Look>, time: Res<Time>, game: Res<Game>, mut root: Single<&mut Transform, With<TreeRoot>>) {
    // A short bounce on each click so the tree answers the player.
    let since = time.elapsed_secs() - game.last_click;
    let bounce = if since < 0.35 { (since / 0.35 * std::f32::consts::PI).sin() * 0.035 } else { 0.0 };
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    root.scale = Vec3::new(h * (1.0 + bounce * 0.5), h * (1.0 + bounce), h * (1.0 + bounce * 0.5));
}

fn camera(
    look: Res<Look>,
    time: Res<Time>,
    window: Single<&Window>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    let aspect = window.width() / window.height().max(1.0);
    // Narrow screens back away so the crown still fits.
    let back = (0.78 / aspect).max(1.0);
    let distance = (h * by_stage([2.1, 2.6, 2.75, 2.75, 2.8, 2.9, 3.0], look.shown) + 0.2) * back;
    let yaw = (time.elapsed_secs() * 0.05).sin() * 0.35;
    let eye_y = h * by_stage([0.95, 0.7, 0.62, 0.55, 0.55, 0.55, 0.55], look.shown) + 0.08;
    camera.translation = Vec3::new(yaw.sin() * distance, eye_y, yaw.cos() * distance);
    camera.look_at(Vec3::Y * h * by_stage([0.52, 0.5, 0.52, 0.53, 0.53, 0.53, 0.53], look.shown), Vec3::Y);
}

fn sky(
    look: Res<Look>,
    time: Res<Time>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut fog: Single<&mut DistanceFog>,
    mut sun: Single<&mut DirectionalLight>,
    camera: Single<&Transform, With<Camera3d>>,
) {
    const SKY: [[f32; 7]; 3] = [
        [0.66, 0.60, 0.52, 0.50, 0.42, 0.10, 0.06],
        [0.80, 0.77, 0.68, 0.66, 0.60, 0.08, 0.05],
        [0.88, 0.88, 0.80, 0.82, 0.90, 0.24, 0.20],
    ];
    let g = look.shown;
    // A slow ten-minute day: warm, clear, rosy, clear.
    let day = (time.elapsed_secs() / 600.0 * std::f32::consts::TAU).sin();
    let warm = day.max(0.0) * 0.09 * (1.0 - g / 6.0);
    let color = Color::srgb(by_stage(SKY[0], g) + warm, by_stage(SKY[1], g), by_stage(SKY[2], g) - warm);
    clear.0 = color;
    let h = by_stage(DISPLAY_HEIGHT, g);
    fog.color = color;
    let away = camera.translation.length();
    fog.falloff = FogFalloff::Linear { start: 6.0 + away, end: 110.0 + away + h * 6.0 };
    sun.color = Color::srgb(1.0, 0.91 - warm, 0.76 - warm * 1.5);
    ambient.color = color;
    ambient.brightness = by_stage([650.0, 600.0, 600.0, 650.0, 700.0, 500.0, 600.0], g);
}

fn island(look: Res<Look>, mut land: Single<&mut Transform, With<Land>>) {
    let k = ((look.shown - 3.0) / 1.0).clamp(0.0, 1.0);
    let s = 1.0 + (ISLAND - 1.0) * k * k * (3.0 - 2.0 * k);
    // Hills flatten with the island, so its rim stays level with the rock.
    land.scale = Vec3::new(s, s * s, s);
}

fn glow(look: Res<Look>, mut materials: ResMut<Assets<StandardMaterial>>, mut last: Local<f32>) {
    let k = by_stage([1.0, 1.0, 1.0, 1.0, 1.0, 1.7, 2.4], look.shown);
    if (k - *last).abs() > 0.02
        && let Some(mut leaves) = materials.get_mut(&look.leaves)
    {
        leaves.base_color = Color::linear_rgb(k, k, k);
        leaves.emissive = LinearRgba::rgb(0.05, 0.03, 0.09) * ((k - 1.0) * 2.0);
        *last = k;
    }
}

fn reveal(look: Res<Look>, mut q: Query<(&FromGrowth, &mut Visibility, &mut Transform)>) {
    for (f, mut visibility, mut t) in &mut q {
        let k = ((look.shown - f.from) / 0.4).clamp(0.0, 1.0);
        visibility.set_if_neq(if k > 0.0 || f.from == 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        if f.from > 0.0 {
            t.scale.y = f.height * k.max(0.001);
        }
    }
}

fn sway(time: Res<Time>, mut q: Query<(&Sway, &mut Transform)>) {
    let s = time.elapsed_secs();
    for (w, mut t) in &mut q {
        let gust = 0.6 + 0.4 * (s * 0.23).sin();
        let a = (s * 1.1 + w.phase).sin() * 0.022 * gust;
        let b = (s * 0.8 + w.phase * 2.0).sin() * 0.018 * gust;
        t.rotation = Quat::from_euler(EulerRot::XYZ, b, 0.0, a);
        t.translation = w.home + Vec3::new(a, 0.0, b) * 0.08;
    }
}

fn drift(look: Res<Look>, time: Res<Time>, mut q: Query<(&Orb, &mut Transform)>) {
    let h = by_stage(DISPLAY_HEIGHT, look.shown).max(0.9);
    let s = time.elapsed_secs() * 0.25;
    for (orb, mut t) in &mut q {
        let wander = Vec3::new((s + orb.phase).sin(), (s * 1.3 + orb.phase).cos() * 0.5, (s * 0.7 + orb.phase).cos());
        t.translation = (orb.origin + wander * 0.15) * h;
        let twinkle = 0.7 + 0.3 * (s * 8.0 + orb.phase).sin();
        t.scale = Vec3::splat(0.0035 * h.sqrt() * twinkle);
    }
}
