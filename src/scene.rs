//! Meadow, sky, light, camera and the living tree entities.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfig, CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, Msaa};

use crate::Game;
use crate::economy::Economy;
use crate::finale::{Blossom, Finale, blossom_mesh};
use crate::menu::Menu;
use crate::settings::{self, Settings};
use crate::textures::{Surface, Textures};
use crate::touch::{Gestures, Kind, Swing, Touchable, settle};
use crate::tree::{self, MeshData, Quality, Rng, by_stage};
use crate::wind::{Meadow, Wind};

/// On-screen height of the tree per stage. Real scale is faked with camera and scenery.
pub const DISPLAY_HEIGHT: [f32; 7] = [0.55, 2.2, 6.0, 14.0, 20.0, 25.0, 30.0];
const GROW_SECS: f32 = 1.5;

/// How golden and how night-like it is, each 0..=1. A day lasts ten minutes and fades out in space.
pub fn daylight(secs: f32, g: f32) -> (f32, f32) {
    let day = (secs / 600.0 * std::f32::consts::TAU).sin();
    let earthly = 1.0 - (g - 3.0).clamp(0.0, 1.0);
    (day.max(0.0).powi(2) * earthly, day.min(0.0).powi(2) * earthly)
}

/// Depth behind the trunk, as a share of the tree's height, that the sun shadow must still cover.
const SHADOW_DEPTH: f32 = 0.5;

/// Far bound of the single sun cascade: the trunk at the camera's distance, plus the crown behind it.
pub fn shadow_reach(away: f32, h: f32) -> f32 {
    away + h * SHADOW_DEPTH
}

/// The blot anchors the tree only where the sun casts no shadow.
fn contact_shade_shown(settings: &Settings) -> bool {
    !settings.shadows
}

#[derive(Component)]
struct TreeRoot;

#[derive(Component)]
struct KeyLight;

#[derive(Component)]
struct ContactShade;

#[derive(Component)]
struct Soil;

/// A near pebble: its transform at the soil floor, grown with the soil radius each frame.
#[derive(Component)]
struct Pebble {
    at_floor: Transform,
}

#[derive(Component)]
struct Land;

/// Small life that the low preset leaves out.
#[derive(Component)]
struct Extra;

/// Materials whose normal maps the "surface detail" switch turns on and off.
#[derive(Resource)]
struct Bumps(Vec<(Handle<StandardMaterial>, Handle<Image>)>);

/// Island radius as a share of the meadow.
const ISLAND: f32 = 0.17;
/// Radius of the meadow before the island shrinks it.
const MEADOW_RADIUS: f32 = 120.0;

/// Soil radius is the trunk foot, held between a floor of 0,24 and a ceiling of 0,25 of the tree height.
/// The ceiling applies from stage 2 and also holds at stage 3 (decided in ticket 15).
const SOIL_FLOOR: f32 = 0.24;
const SOIL_CEILING: f32 = 0.25;
/// Top of the soil dome. It stays under the contact shade, so the shade is never covered.
const SOIL_TOP: f32 = 0.02;
const CONTACT_SHADE_Y: f32 = 0.026;

fn soil_radius(foot: f32, h: f32) -> f32 {
    foot.min(SOIL_CEILING * h).max(SOIL_FLOOR)
}

fn current_soil_radius(shown: f32) -> f32 {
    let h = by_stage(DISPLAY_HEIGHT, shown);
    soil_radius(tree::foot_radius(shown) * h, h)
}

/// Moves a pebble out with the soil: position and size grow by the radius's share of the floor.
/// The position stops at the island rim, so no pebble ends up past the meadow.
fn pebble_transform(at_floor: &Transform, radius: f32, rim: f32) -> Transform {
    let k = radius / SOIL_FLOOR;
    let xz = (Vec2::new(at_floor.translation.x, at_floor.translation.z) * k).clamp_length_max(rim);
    Transform {
        translation: Vec3::new(xz.x, ground_height(xz.length()), xz.y),
        rotation: at_floor.rotation,
        scale: at_floor.scale * k,
    }
}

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

/// Motes gather around the crown, in tree heights, so the open sky stays clear.
const CROWN_CENTRE: Vec3 = Vec3::new(0.0, 1.1, 0.0);
const CROWN_REACH: f32 = 0.75;

fn mote_origin(rng: &mut Rng) -> Vec3 {
    let dir = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)).normalize_or_zero();
    CROWN_CENTRE + dir * CROWN_REACH * rng.next().cbrt()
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
    worlds: Handle<StandardMaterial>,
    blossom: (Handle<Mesh>, Handle<StandardMaterial>),
    built: Option<u32>,
    /// Smoothed growth, so scale, sky and camera glide between steps.
    pub shown: f32,
    /// Runs 1 down to 0 while a new stage is being celebrated.
    pub cheer: f32,
    /// Set after a long absence until the tree has grown back to its size.
    pub back: Option<Return>,
}

impl Look {
    /// Growing back has started, so the Skip button can end it.
    pub fn returning(&self) -> bool {
        self.back.is_some_and(|back| back.secs.is_some())
    }

    pub fn skip_return(&mut self) {
        if let Some(back) = &mut self.back {
            back.secs = Some(RETURN_SECS);
        }
    }
}

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Swing>().add_systems(Startup, setup).add_systems(
            Update,
            (graphics, ease, rebuild_tree, scale_tree, scale_soil, scale_pebbles, camera, cascade_reach, sky, island, glow, reveal, sway, drift).chain(),
        );
    }
}

pub fn to_mesh(d: MeshData) -> Mesh {
    let count = d.positions.len();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    if d.uvs.len() == count {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, d.uvs);
    }
    if d.tangents.len() == count {
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, d.tangents);
    }
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, d.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, d.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, d.colors)
        .with_inserted_indices(Indices::U32(d.indices))
}

fn linear(c: [u8; 3]) -> [f32; 4] {
    Color::srgb_u8(c[0], c[1], c[2]).to_linear().to_f32_array()
}

const GRASS: [[u8; 3]; 4] = [[96, 146, 56], [134, 168, 64], [74, 124, 58], [160, 162, 74]];

/// Soil dome, unit radius in X and Z so only the radius scales. Its lumpy rim and moss patches hide the edge.
fn soil() -> Mesh {
    const RINGS: u32 = 10;
    const SIDES: u32 = 40;
    let brown = linear([146, 106, 74]);
    let green = linear([96, 128, 60]);
    let moss = linear([70, 104, 46]);
    let mix = |from: [f32; 4], to: [f32; 4], t: f32| std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
    let mut d = MeshData::default();
    for ring in 0..=RINGS {
        let f = ring as f32 / RINGS as f32;
        for s in 0..SIDES {
            let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            let lump = 1.0 + 0.14 * (3.0 * a + 0.7).sin() + 0.07 * (7.0 * a + 2.1).sin();
            let (x, z) = (a.cos() * f * lump, a.sin() * f * lump);
            let edge = ((f - 0.5) * 2.0).clamp(0.0, 1.0);
            let patch = ((a * 4.0).sin() * (f * 6.0 + a).cos()).max(0.0) * edge * 0.8;
            d.positions.push([x, SOIL_TOP * (1.0 - f * f) - 0.003 * f, z]);
            d.normals.push([0.0, 1.0, 0.0]);
            d.colors.push(mix(mix(brown, green, edge), moss, patch));
            d.uvs.push([x * 0.5, z * 0.5]);
            d.tangents.push([1.0, 0.0, 0.0, -1.0]);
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

/// Flower heads per cluster: a cluster reads as a patch, a scatter reads as confetti.
const FLOWERS_PER_CLUSTER: usize = 24;

/// Thin triangles scattered on a disc: grass blades, or small flower heads.
#[allow(clippy::too_many_arguments)]
fn scatter(count: usize, inner: f32, radius: f32, height: f32, width: f32, palette: &[[u8; 3]], head: bool, seed: u64) -> Mesh {
    let mut rng = Rng(seed);
    let mut d = MeshData::default();
    // Flowers gather in clusters on the lush patches, one colour to each cluster.
    let spread = 0.4 + radius * 0.1;
    let clusters: Vec<Vec2> = if head {
        (0..count / FLOWERS_PER_CLUSTER + 1)
            .map(|_| loop {
                let p = Vec2::from_angle(rng.range(0.0, std::f32::consts::TAU)) * (inner + radius * rng.next().sqrt());
                if rng.next() < tuft_density(p.x, p.y) {
                    break p;
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    for _ in 0..count {
        let (r, a, cluster) = if head {
            let k = (rng.next() * clusters.len() as f32) as usize % clusters.len();
            let p = clusters[k] + Vec2::from_angle(rng.range(0.0, std::f32::consts::TAU)) * spread * rng.next().sqrt();
            (p.length(), p.y.atan2(p.x), k)
        } else {
            let (r, a) = loop {
                let r = inner + radius * rng.next();
                let a = rng.range(0.0, std::f32::consts::TAU);
                // Grass thins out on the bare soil between the patches.
                if rng.next() < tuft_density(r * a.cos(), r * a.sin()) {
                    break (r, a);
                }
            };
            (r, a, 0)
        };
        let base = Vec3::new(r * a.cos(), ground_height(r), r * a.sin());
        let h = height * rng.range(0.5, 1.4);
        let index = if head { cluster } else { (rng.next() * palette.len() as f32) as usize };
        let color = linear(palette[index % palette.len()]);
        let turn = rng.range(0.0, std::f32::consts::TAU);
        let side = Vec3::new(turn.cos(), 0.0, turn.sin()) * width;
        let lean = Vec3::new(rng.range(-0.3, 0.3), 1.0, rng.range(-0.3, 0.3)) * h;
        let n = d.positions.len() as u32;
        let mut vertex = |p: Vec3, c: [f32; 4]| {
            d.positions.push(p.to_array());
            d.normals.push([0.0, 1.0, 0.0]);
            d.colors.push(c);
        };
        if head {
            let color = [color[0], color[1], color[2], 0.6];
            let centre = base + lean;
            let heart = linear([255, 196, 60]);
            vertex(centre + Vec3::Y * width * 0.3, [heart[0], heart[1], heart[2], 0.6]);
            for k in 0..10 {
                let a = turn + k as f32 / 10.0 * std::f32::consts::TAU;
                let reach = if k % 2 == 0 { width * 1.15 } else { width * 0.62 };
                vertex(centre + Vec3::new(a.cos(), 0.0, a.sin()) * reach, color);
            }
            for k in 0..10 {
                d.indices.extend([n, n + 1 + k, n + 1 + (k + 1) % 10]);
            }
        } else {
            let ground = linear(meadow(base.x, base.z));
            // Halfway to the soil green, so the tips read less yellow.
            let tip = [0, 1, 2].map(|i| (color[i] + ground[i]) * 0.5);
            let across = side.cross(Vec3::Y);
            for (k, (shift, bend)) in [(Vec3::ZERO, Vec3::ZERO), (side * 2.5, side * 4.0 - across * 2.0), (across * 2.5 - side, across * 3.0 - side * 3.0)].into_iter().enumerate() {
                let tall = 1.0 - k as f32 * 0.2;
                vertex(base + shift - side, [ground[0], ground[1], ground[2], 0.0]);
                vertex(base + shift + side, [ground[0], ground[1], ground[2], 0.0]);
                vertex(base + shift + bend + lean * tall, [tip[0], tip[1], tip[2], 1.0]);
                let m = n + 3 * k as u32;
                d.indices.extend([m, m + 1, m + 2]);
            }
        }
    }
    to_mesh(d)
}

/// Flat under the tree, rolling into soft hills far away.
fn ground_height(r: f32) -> f32 {
    let t = ((r - 14.0) / 60.0).clamp(0.0, 1.0);
    t * t * 7.0
}

/// Broad lush and dry patches by position: per-vertex noise on a polar grid streaks into rays.
fn patch(x: f32, z: f32) -> (f32, f32) {
    let lush = (x * 0.31).sin() * (z * 0.27).cos() + (x * 0.09 + z * 0.13).sin();
    let dry = ((x * 0.47 + z * 0.21).sin() * (z * 0.39 - x * 0.12).sin()).max(0.0);
    (lush, dry)
}

/// The colour of the meadow at a point, in sRGB bytes. The ground and the base of every blade share it.
fn meadow(x: f32, z: f32) -> [u8; 3] {
    let (lush, dry) = patch(x, z);
    [(66.0 + lush * 4.0 + dry * 6.0) as u8, (106.0 + lush * 4.0 + dry * 4.0) as u8, (64.0 + dry * 4.0) as u8]
}

/// Chance that a grass tuft grows here: thick on the lush patches, sparse on the bare soil.
fn tuft_density(x: f32, z: f32) -> f32 {
    (0.5 + 0.25 * patch(x, z).0).clamp(0.15, 1.0)
}

fn ground() -> Mesh {
    const RINGS: u32 = 40;
    const SIDES: u32 = 72;
    let mut d = MeshData::default();
    for ring in 0..=RINGS {
        let r = (ring as f32 / RINGS as f32).powf(1.7) * MEADOW_RADIUS;
        for s in 0..SIDES {
            let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            // Slow, smooth undulation for the far hills; random jitter read as noise on the horizon.
            let wobble = if ring > 20 { 0.8 * (3.0 * a).sin() * (5.0 * a + r * 0.07).cos() } else { 0.0 };
            d.positions.push([r * a.cos(), ground_height(r) + wobble, r * a.sin()]);
            d.normals.push([0.0, 1.0, 0.0]);
            let (x, z) = (r * a.cos(), r * a.sin());
            d.colors.push(linear(meadow(x, z)));
            d.uvs.push([x / 10.0, z / 10.0]);
            d.tangents.push([1.0, 0.0, 0.0, -1.0]);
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

/// The underside of the island: a jagged, banded keel of rock hanging from y = 0.
fn keel(radius: f32, depth: f32) -> Mesh {
    const SIDES: usize = 22;
    // (share of the radius, share of the depth) from the rim to the point.
    const PROFILE: [(f32, f32); 7] = [(1.0, 0.0), (0.93, 0.1), (0.74, 0.2), (0.66, 0.38), (0.42, 0.5), (0.25, 0.74), (0.0, 1.0)];
    let bands = [[134, 104, 82], [152, 118, 90], [118, 92, 80], [142, 112, 98], [104, 84, 78], [126, 100, 96]];
    let mut rng = Rng(31);
    let rings: Vec<Vec<Vec3>> = PROFILE
        .iter()
        .enumerate()
        .map(|(row, &(r, y))| {
            (0..SIDES)
                .map(|s| {
                    let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
                    // The rim stays true, so it meets the meadow.
                    let (out, drop) = if row == 0 { (1.0, 0.0) } else { (rng.range(0.74, 1.04), rng.range(-0.05, 0.05)) };
                    Vec3::new(a.cos() * r * out, -(y + drop), a.sin() * r * out) * Vec3::new(radius, depth, radius)
                })
                .collect()
        })
        .collect();
    let mut d = MeshData::default();
    for row in 0..PROFILE.len() - 1 {
        for s in 0..SIDES {
            let t = (s + 1) % SIDES;
            let [p, q, u, v] = [rings[row][s], rings[row][t], rings[row + 1][s], rings[row + 1][t]];
            for triangle in [[p, q, u], [q, v, u]] {
                // Separate vertices keep the facets hard-edged.
                let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]).normalize_or(Vec3::NEG_Y);
                let shade = rng.range(0.9, 1.1);
                let c = linear(bands[row]).map(|v| v * shade);
                for point in triangle {
                    d.indices.push(d.positions.len() as u32);
                    d.positions.push(point.to_array());
                    d.normals.push((-normal).to_array());
                    d.colors.push([c[0], c[1], c[2], 1.0]);
                    d.uvs.push([(point.x + point.z) / 6.0, point.y / 6.0]);
                    let t = normal.cross(Vec3::Y).normalize_or(Vec3::X);
                    d.tangents.push([t.x, t.y, t.z, 1.0]);
                }
            }
        }
    }
    to_mesh(d)
}

/// A sphere painted in soft latitude bands.
fn banded(colour: [u8; 3], seed: u64) -> Mesh {
    let mut mesh = Sphere::new(1.0).mesh().uv(32, 24);
    let mut rng = Rng(seed);
    let shades: Vec<f32> = (0..9).map(|_| rng.range(0.6, 1.25)).collect();
    let base = linear(colour);
    let colours: Vec<[f32; 4]> = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|a| a.as_float3())
        .into_iter()
        .flatten()
        .map(|p| {
            let t = (p[2] * 0.5 + 0.5).clamp(0.0, 0.999) * 8.0 + (p[0] * 5.0).sin() * 0.18;
            let i = (t.max(0.0) as usize).min(7);
            let k = shades[i] + (shades[i + 1] - shades[i]) * t.fract();
            [base[0] * k, base[1] * k, base[2] * k, 1.0]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    mesh
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut meadows: ResMut<Assets<Meadow>>,
    game: Res<Game>,
) {
    let textures = Textures::paint(&mut images, game.mobile);
    let textured = |base: StandardMaterial, s: &Surface| StandardMaterial {
        base_color_texture: Some(s.color.clone()),
        normal_map_texture: Some(s.normal.clone()),
        ..base
    };
    let matte = StandardMaterial { perceptual_roughness: 1.0, reflectance: 0.08, ..default() };
    let soft = meadows.add(Meadow { base: StandardMaterial { cull_mode: None, ..matte.clone() }, extension: Wind::default() });
    // The textures average below white; the tint brings the palette back.
    let lift = Color::linear_rgb(1.18, 1.18, 1.18);
    let wood = materials.add(textured(StandardMaterial { base_color: lift, perceptual_roughness: 0.92, ..matte.clone() }, &textures.bark));
    let leaves = materials.add(StandardMaterial {
        cull_mode: None,
        perceptual_roughness: 0.8,
        base_color_texture: Some(textures.leaf.clone()),
        ..matte.clone()
    });
    // White emission lit by vertex colour would wash out, so the worlds are simply unlit.
    let worlds = materials.add(StandardMaterial { base_color: Color::linear_rgb(1.5, 1.5, 1.5), unlit: true, cull_mode: None, ..default() });
    let petals = materials.add(StandardMaterial { base_color: Color::linear_rgb(1.6, 1.6, 1.6), unlit: true, cull_mode: None, ..default() });
    let blossom = (meshes.add(blossom_mesh()), petals);
    let back = game.returned_from.map(|from| Return { from: from as f32, secs: None });
    let start = back.map_or(game.economy.growth() as f32, |back| back.from);
    let look_wood = wood.clone();
    commands.insert_resource(Look { wood, leaves, worlds, blossom, built: None, shown: start, cheer: 0.0, back });

    commands.spawn((
        Camera3d::default(),
        Tonemapping::TonyMcMapface,
        ColorGrading { global: ColorGradingGlobal { temperature: 0.01, post_saturation: 1.04, ..default() }, ..default() },
        Bloom { intensity: 0.12, ..Bloom::OLD_SCHOOL },
        DistanceFog::default(),
        Transform::from_xyz(0.0, 0.8, 2.0),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight {
            color: Color::srgb(1.0, 0.91, 0.76),
            illuminance: 10_000.0,
            shadow_maps_enabled: !game.mobile,
            ..default()
        },
        CascadeShadowConfigBuilder { num_cascades: 1, maximum_distance: 80.0, first_cascade_far_bound: 80.0, ..default() }.build(),
        Transform::from_xyz(5.2, 6.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((TreeRoot, Touchable { kind: Kind::Canopy, at: Vec3::new(0.0, 0.65, 0.0), reach: 0.4 }, Transform::default(), Visibility::default()));
    let land = commands.spawn((Land, Transform::default(), Visibility::default())).id();
    let turf = materials.add(textured(StandardMaterial { base_color: lift, cull_mode: None, ..matte.clone() }, &textures.ground));
    commands.spawn((Mesh3d(meshes.add(ground())), MeshMaterial3d(turf.clone()), ChildOf(land)));
    // Sky light cannot reach under the crown: a soft shade anchors the tree.
    let shade = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.55),
        base_color_texture: Some(textures.blot.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.spawn((
        ContactShade,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
        MeshMaterial3d(shade),
        Transform::from_xyz(0.0, CONTACT_SHADE_Y, 0.0),
        NotShadowCaster,
    ));
    // The rock underneath, revealed as the meadow lifts into the sky.
    let rock = materials.add(StandardMaterial {
        // Lit only from above, the underside would otherwise be a black wedge.
        emissive: LinearRgba::rgb(0.09, 0.065, 0.075),
        cull_mode: None,
        ..matte.clone()
    });
    let rock = materials.get(&rock).cloned().map(|m| materials.add(textured(m, &textures.stone))).unwrap_or(rock);
    let wood_bumps = (look_wood, textures.bark.normal.clone());
    commands.insert_resource(Bumps(vec![wood_bumps, (turf, textures.ground.normal.clone()), (rock.clone(), textures.stone.normal.clone())]));
    commands.spawn((
        Mesh3d(meshes.add(keel(119.0 * ISLAND, 13.0))),
        MeshMaterial3d(rock),
        Transform::from_xyz(0.0, -0.08, 0.0),
        FromGrowth { from: 3.3, height: 1.0 },
    ));

    let detail = if game.mobile { 3 } else { 1 };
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
    layer(scatter(1_100 / detail, 0.28, 4.0, 0.045, 0.005, &GRASS, false, 1), 0.0);
    layer(scatter(3_500 / detail, 2.2, 28.0, 0.11, 0.019, &GRASS, false, 2), 0.0);
    let tufts = commands
        .spawn((
            Mesh3d(meshes.add(scatter(3_000 / detail, 2.2, 20.0, 0.11, 0.019, &GRASS, false, 6))),
            MeshMaterial3d(soft.clone()),
            NotShadowCaster,
        ))
        .id();
    commands.spawn((Extra, Transform::default(), Visibility::default(), ChildOf(land))).add_child(tufts);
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
    let petals = [[255, 236, 160], [250, 250, 250], [242, 160, 190], [170, 170, 245]];
    layer(scatter(220 / detail, 0.3, 4.0, 0.05, 0.016, &petals, true, 3), 0.0);
    layer(scatter(700 / detail, 1.5, 14.0, 0.2, 0.04, &petals, true, 4), 0.9);
    layer(scatter(1_500 / detail, 4.0, 32.0, 0.35, 0.07, &petals, true, 5), 1.8);

    // A mound of fresh soil frames the trunk foot. Its rim fades into the meadow by colour, not alpha.
    let soil_mat = materials.add(textured(StandardMaterial { base_color: lift, cull_mode: None, ..matte.clone() }, &textures.ground));
    commands.spawn((Soil, Mesh3d(meshes.add(soil())), MeshMaterial3d(soil_mat), Transform::default()));

    // Pebbles give the sprout its sense of scale; the near ones sit together on one side.
    let stone = materials.add(StandardMaterial { base_color: Color::srgb_u8(184, 170, 150), base_color_texture: Some(textures.stone.color.clone()), ..matte.clone() });
    let pebble = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let mut rng = Rng(21);
    let cluster = rng.range(0.0, std::f32::consts::TAU);
    for i in 0..26 {
        let r = if i < 9 { rng.range(0.22, 0.8) } else { rng.range(2.0, 18.0) };
        let a = if i < 9 { cluster + rng.range(-0.5, 0.5) } else { rng.range(0.0, std::f32::consts::TAU) };
        let s = if i < 9 { rng.range(0.015, 0.05) } else { rng.range(0.1, 0.45) };
        let transform = Transform::from_xyz(r * a.cos(), ground_height(r), r * a.sin())
            .with_scale(Vec3::new(s, s * 0.6, s * rng.range(0.7, 1.3)))
            .with_rotation(Quat::from_rotation_y(a));
        let mut entity = commands.spawn((Mesh3d(pebble.clone()), MeshMaterial3d(stone.clone()), transform));
        // The near pebbles sit in world space, not under Land, so they keep their place as the soil grows.
        if i < 9 {
            entity.insert(Pebble { at_floor: transform });
        } else {
            entity.insert(ChildOf(land));
        }
    }

    // Drifting motes of light.
    let glow = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(2.5, 2.1, 0.9),
        ..default()
    });
    let orb = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    for i in 0..(24 / detail) {
        let origin = mote_origin(&mut rng);
        commands.spawn((
            Mesh3d(orb.clone()),
            MeshMaterial3d(glow.clone()),
            Transform::default(),
            Orb { origin, phase: i as f32 * 1.7 },
            Extra,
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
    let ring = materials.add(StandardMaterial {
        base_color: Color::srgba_u8(232, 206, 170, 150),
        alpha_mode: AlphaMode::Blend,
        emissive: LinearRgba::rgb(0.08, 0.06, 0.05),
        cull_mode: None,
        fog_enabled: false,
        ..matte.clone()
    });
    for (pos, size, color) in [
        (Vec3::new(-92.0, 50.0, -120.0), 13.0, [196, 140, 120]),
        (Vec3::new(85.0, 30.0, -140.0), 8.0, [120, 160, 220]),
        (Vec3::new(45.0, 90.0, -130.0), 4.0, [220, 200, 160]),
    ] {
        let planet = materials.add(StandardMaterial { fog_enabled: false, ..matte.clone() });
        commands.spawn((
            Mesh3d(meshes.add(banded(color, size as u64))),
            MeshMaterial3d(planet),
            // Poles up and a little tipped, so the bands read.
            Transform::from_translation(pos).with_scale(Vec3::splat(size)).with_rotation(Quat::from_rotation_x(-1.3) * Quat::from_rotation_y(0.3)),
            FromGrowth { from: 4.0, height: size },
            NotShadowCaster,
        ));
        if size > 10.0 {
            commands.spawn((
                Mesh3d(meshes.add(Annulus::new(1.35, 2.1).mesh().resolution(64))),
                MeshMaterial3d(ring.clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(size)).with_rotation(Quat::from_rotation_z(0.35) * Quat::from_rotation_x(-1.25)),
                FromGrowth { from: 4.0, height: size },
                NotShadowCaster,
            ));
        }
    }
}

/// Applies the graphics settings whenever they change.
#[allow(clippy::too_many_arguments)]
fn graphics(
    mut commands: Commands,
    settings: Res<Settings>,
    bumps: Res<Bumps>,
    mut look: ResMut<Look>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meadows: ResMut<Assets<Meadow>>,
    camera: Single<Entity, With<Camera3d>>,
    mut sun: Single<&mut DirectionalLight>,
    mut extras: Query<&mut Visibility, With<Extra>>,
    mut shade: Single<&mut Visibility, (With<ContactShade>, Without<Extra>)>,
    device: Res<settings::Device>,
    mut detailed: Local<Option<bool>>,
) {
    if !settings.is_changed() {
        return;
    }
    let low = settings.level == settings::Quality::Low;
    sun.shadow_maps_enabled = settings.shadows;
    **shade = if contact_shade_shown(&settings) { Visibility::Inherited } else { Visibility::Hidden };
    commands.entity(*camera).insert((
        if settings.smooth_edges(*device) { Msaa::Sample4 } else { Msaa::Off },
        Bloom { intensity: if low { 0.0 } else { 0.12 }, ..Bloom::OLD_SCHOOL },
    ));
    for (material, normal) in &bumps.0 {
        if let Some(mut m) = materials.get_mut(material) {
            m.normal_map_texture = settings.detail.then(|| normal.clone());
        }
    }
    let wind = if settings.reduce_motion { 0.0 } else { 0.022 };
    for (_, meadow) in meadows.iter_mut() {
        meadow.extension.strength.x = wind;
    }
    for mut visibility in &mut extras {
        *visibility = if low { Visibility::Hidden } else { Visibility::Inherited };
    }
    // The tree is only regrown when its level of detail changes.
    let full = settings.level == settings::Quality::High;
    if detailed.replace(full) != Some(full) {
        look.built = None;
    }
}

fn ease(
    mut look: ResMut<Look>,
    finale: Res<Finale>,
    game: Res<Game>,
    menu: Res<Menu>,
    settings: Res<Settings>,
    time: Res<Time>,
    mut generation: Local<u32>,
) {
    if *generation != game.generation {
        *generation = game.generation;
        look.built = None;
        look.shown = 0.0;
        look.cheer = 0.0;
        look.back = None;
    }
    look.cheer = (look.cheer - time.delta_secs() / 6.0).max(0.0);
    if let Some(g) = finale.replay_growth() {
        look.shown = g;
        return;
    }
    let target = game.economy.growth() as f32;
    if let Some(back) = look.back {
        // Holds the old size until play starts, then grows back over RETURN_SECS.
        if menu.playing() {
            let secs = back.secs.unwrap_or(0.0) + time.delta_secs();
            look.shown = if settings.reduce_motion { target } else { grown_back(back.from, target, secs) };
            look.back = (!settings.reduce_motion && secs < RETURN_SECS).then_some(Return { from: back.from, secs: Some(secs) });
        }
        return;
    }
    let k = 1.0 - (-time.delta_secs() * 3.0 / GROW_SECS).exp();
    look.shown = ease_toward(look.shown, target, k);
}

fn rebuild_tree(
    mut commands: Commands,
    mut look: ResMut<Look>,
    mut meshes: ResMut<Assets<Mesh>>,
    game: Res<Game>,
    settings: Res<Settings>,
    finale: Res<Finale>,
    root: Single<Entity, With<TreeRoot>>,
) {
    // Catch-up and loading jump straight to the latest step.
    let step = match finale.replay_growth() {
        // Half the rebuilds, since a replay crosses every step in half a minute.
        Some(g) => tree::step_of(f64::from(g)) & !1,
        // The geometry follows the growth on show, so a return draws the size it is scaled to.
        None => tree::step_of(f64::from(look.shown)),
    };
    if look.built == Some(step) {
        return;
    }
    look.built = Some(step);
    let quality = if settings.level == settings::Quality::High { Quality::DESKTOP } else { Quality::MOBILE };
    let t = tree::generate(game.seed, step as f64 / tree::REBUILD_STEPS_PER_STAGE, quality);
    commands.entity(*root).despawn_children().with_children(|root| {
        root.spawn((Mesh3d(meshes.add(to_mesh(t.wood))), MeshMaterial3d(look.wood.clone())));
        if !t.worlds.positions.is_empty() {
            root.spawn((Mesh3d(meshes.add(to_mesh(t.worlds))), MeshMaterial3d(look.worlds.clone()), NotShadowCaster));
        }
        // They wait, closed, for the finale.
        if step >= tree::step_of(6.0) {
            for (i, tip) in t.tips.into_iter().enumerate() {
                let turn = Quat::from_rotation_y((i as f32 * 2.4).sin() * 0.7) * Quat::from_rotation_x((i as f32 * 1.7).sin() * 0.5);
                root.spawn((
                    Blossom((i as f32 * 0.618).fract() * 4.0),
                    Mesh3d(look.blossom.0.clone()),
                    MeshMaterial3d(look.blossom.1.clone()),
                    Transform::from_translation(tip).with_rotation(turn).with_scale(Vec3::ZERO),
                    NotShadowCaster,
                ));
            }
        }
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

fn scale_tree(
    look: Res<Look>,
    time: Res<Time>,
    game: Res<Game>,
    mut root: Single<&mut Transform, With<TreeRoot>>,
    mut shade: Single<&mut Transform, (With<ContactShade>, Without<TreeRoot>)>,
) {
    // A short bounce on each click so the tree answers the player.
    let since = time.elapsed_secs() - game.last_click;
    let bounce = if since < 0.35 { (since / 0.35 * std::f32::consts::PI).sin() * 0.035 } else { 0.0 };
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    shade.scale = Vec3::splat((h * 0.3).max(0.22));
    root.scale = Vec3::new(h * (1.0 + bounce * 0.5), h * (1.0 + bounce), h * (1.0 + bounce * 0.5));
}

/// The sprout is framed 13% closer; the distance eases back to normal by the first stage.
fn sprout_closeness(g: f32) -> f32 {
    1.0 - 0.13 * (1.0 - ((g - 0.75) / 0.25).clamp(0.0, 1.0))
}

fn scale_soil(look: Res<Look>, mut soil: Single<&mut Transform, With<Soil>>) {
    let radius = current_soil_radius(look.shown);
    soil.scale = Vec3::new(radius, 1.0, radius);
}

fn scale_pebbles(look: Res<Look>, mut pebbles: Query<(&Pebble, &mut Transform)>) {
    let radius = current_soil_radius(look.shown);
    let rim = MEADOW_RADIUS * island_scale(look.shown);
    for (pebble, mut transform) in &mut pebbles {
        *transform = pebble_transform(&pebble.at_floor, radius, rim);
    }
}

fn camera(
    look: Res<Look>,
    time: Res<Time>,
    window: Single<&Window>,
    settings: Res<Settings>,
    finale: Res<Finale>,
    gestures: Res<Gestures>,
    mut swing: ResMut<Swing>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
) {
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    let aspect = window.width() / window.height().max(1.0);
    // Narrow screens back away so the crown still fits.
    let back = (0.78 / aspect).max(1.0);
    // The camera steps back to take in a new stage, then returns.
    let still = settings.reduce_motion;
    let swell = if still { 1.0 } else { 1.0 + (look.cheer * std::f32::consts::PI).sin() * 0.22 };
    let distance = (h * by_stage([2.1, 2.6, 2.75, 2.75, 3.15, 3.3, 3.4], look.shown) + 0.2) * back * swell * (1.0 + finale.pull() / back) * f32::from(settings.zoom) / 100.0 * sprout_closeness(look.shown);
    if !gestures.any_down() {
        swing.yaw = settle(swing.yaw, time.delta_secs());
    }
    let sway = if settings.sway && !still { (time.elapsed_secs() * 0.05).sin() * 0.35 } else { 0.0 };
    let yaw = sway + swing.yaw;
    let eye_y = h * by_stage([0.95, 0.7, 0.62, 0.55, 0.55, 0.55, 0.55], look.shown) + 0.08;
    camera.translation = Vec3::new(yaw.sin() * distance, eye_y, yaw.cos() * distance);
    // At the end the tree rises in the frame, leaving the lower half to the credits.
    let lift = finale.pull() * distance * 0.17 / back;
    camera.look_at(Vec3::Y * (h * by_stage([0.52, 0.5, 0.52, 0.53, 0.47, 0.46, 0.46], look.shown) - lift), Vec3::Y);
}

fn cascade_reach(
    look: Res<Look>,
    camera: Single<&Transform, With<Camera3d>>,
    mut sun: Single<&mut CascadeShadowConfig, With<KeyLight>>,
) {
    let h = by_stage(DISPLAY_HEIGHT, look.shown);
    if let Some(bound) = sun.bounds.first_mut() {
        *bound = shadow_reach(camera.translation.length(), h);
    }
}

#[allow(clippy::too_many_arguments)]
fn sky(
    look: Res<Look>,
    game: Res<Game>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut fog: Single<&mut DistanceFog>,
    mut sun: Single<&mut DirectionalLight, With<KeyLight>>,
    camera: Single<&Transform, With<Camera3d>>,
    settings: Res<Settings>,
) {
    const SKY: [[f32; 7]; 3] = [
        [0.80, 0.74, 0.66, 0.56, 0.43, 0.10, 0.06],
        [0.85, 0.82, 0.74, 0.68, 0.60, 0.08, 0.05],
        [0.87, 0.85, 0.77, 0.80, 0.89, 0.24, 0.20],
    ];
    let g = look.shown;
    let (golden, night) = daylight(if settings.day_cycle { game.played as f32 } else { 0.0 }, g);
    let color = Color::srgb(by_stage(SKY[0], g), by_stage(SKY[1], g), by_stage(SKY[2], g))
        .mix(&Color::srgb(0.96, 0.69, 0.52), golden * 0.75)
        .mix(&Color::srgb(0.20, 0.26, 0.46), night * 0.85);
    // Tone mapping greys out mid tones, so the sky and haze are pushed past them.
    // Night keeps its darkness.
    let lift = (by_stage([1.7, 1.7, 1.6, 1.5, 1.4, 1.0, 1.0], g) - 1.0) * (1.0 - night);
    let sky = color.to_linear() * (1.0 + lift);
    clear.0 = Color::LinearRgba(sky.with_alpha(1.0));
    let h = by_stage(DISPLAY_HEIGHT, g);
    fog.color = clear.0;
    let away = camera.translation.length();
    fog.falloff = FogFalloff::Linear { start: 6.0 + away, end: 110.0 + away + h * 6.0 };
    sun.color = Color::srgb(1.0, 0.87, 0.66)
        .mix(&Color::srgb(1.0, 0.66, 0.38), golden)
        .mix(&Color::srgb(0.55, 0.68, 1.0), night);
    sun.illuminance = 10_000.0 * (1.0 - night * 0.65);
    ambient.color = color;
    ambient.brightness = by_stage([750.0, 700.0, 700.0, 700.0, 750.0, 520.0, 600.0], g);
}

fn island_scale(shown: f32) -> f32 {
    let k = ((shown - 3.0) / 1.0).clamp(0.0, 1.0);
    1.0 + (ISLAND - 1.0) * k * k * (3.0 - 2.0 * k)
}

fn island(look: Res<Look>, mut land: Single<&mut Transform, With<Land>>) {
    let s = island_scale(look.shown);
    // Hills flatten with the island, so its rim stays level with the rock.
    land.scale = Vec3::new(s, s * s, s);
}

fn glow(look: Res<Look>, mut materials: ResMut<Assets<StandardMaterial>>, mut last: Local<f32>) {
    let k = by_stage([1.0, 1.0, 1.0, 1.0, 1.0, 1.2, 1.35], look.shown);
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

fn drift(look: Res<Look>, game: Res<Game>, time: Res<Time>, settings: Res<Settings>, mut q: Query<(&Orb, &mut Transform)>) {
    // The motes read as fireflies once it gets dark.
    let (_, night) = daylight(if settings.day_cycle { game.played as f32 } else { 0.0 }, look.shown);
    let h = by_stage(DISPLAY_HEIGHT, look.shown).max(0.9);
    let s = time.elapsed_secs() * 0.25;
    for (orb, mut t) in &mut q {
        let wander = Vec3::new((s + orb.phase).sin(), (s * 1.3 + orb.phase).cos() * 0.5, (s * 0.7 + orb.phase).cos());
        t.translation = (orb.origin + wander * 0.15) * h;
        let twinkle = 0.7 + 0.3 * (s * 8.0 + orb.phase).sin();
        t.scale = Vec3::splat(0.0035 * h.sqrt() * twinkle * (1.0 + night * 1.6));
    }
}

/// Growth closer than this to its target counts as arrived.
const SNAP_GAP: f32 = 1e-4;
/// Shorter absences leave the tree where it was.
const RETURN_AWAY_SECS: f64 = 60.0;
/// How long the tree takes to grow back to its size after an absence.
const RETURN_SECS: f32 = 4.0;

/// Where the tree stood before an absence that grew it by at least one geometry step.
pub fn returned_from(away_secs: f64, before: f64, after: f64) -> Option<f64> {
    (away_secs > RETURN_AWAY_SECS && tree::step_of(after) > tree::step_of(before)).then_some(before)
}

/// Moves the shown growth toward the real one. Snaps the last sliver, which would otherwise stall just short of a step boundary.
pub fn ease_toward(shown: f32, target: f32, k: f32) -> f32 {
    let gap = target - shown;
    if gap.abs() < SNAP_GAP { target } else { shown + gap * k }
}

/// A tree growing back to where it is, from where it stood before an absence.
#[derive(Clone, Copy, Debug)]
pub struct Return {
    pub from: f32,
    /// Seconds since Play; None until then.
    pub secs: Option<f32>,
}

/// Stage 1..=7 as the player has seen it. A return keeps the old stage until the tree has grown back.
pub fn stage_seen(back: Option<Return>, economy: &Economy) -> usize {
    match back {
        Some(back) => back.from.floor() as usize + 1,
        None => economy.stage() + usize::from(economy.ended()),
    }
}

/// Growth shown `secs` after Play while the tree grows back. Lands exactly on `target`.
pub fn grown_back(from: f32, target: f32, secs: f32) -> f32 {
    if secs >= RETURN_SECS {
        return target;
    }
    let x = (secs / RETURN_SECS).max(0.0);
    from + (target - from) * x * x * (3.0 - 2.0 * x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::THRESHOLDS;

    #[test]
    fn motes_gather_around_the_crown() {
        let mut rng = Rng(21);
        for _ in 0..500 {
            let origin = mote_origin(&mut rng);
            assert!((origin - CROWN_CENTRE).length() <= CROWN_REACH + 1e-4, "{origin}");
        }
    }

    #[test]
    fn only_a_long_absence_that_adds_a_geometry_step_comes_back() {
        assert_eq!(returned_from(61.0, 1.0, 1.05), Some(1.0));
        assert_eq!(returned_from(60.0, 1.0, 1.05), None, "a minute is not more than a minute");
        assert_eq!(returned_from(600.0, 1.0, 1.02), None, "no step was gained");
    }

    #[test]
    fn a_return_keeps_the_old_stage_until_the_tree_has_grown_back() {
        let grown = Economy { lifetime: THRESHOLDS[0] * 2.0, ..Default::default() };
        assert_eq!(stage_seen(None, &grown), 2);
        assert_eq!(stage_seen(Some(Return { from: 0.5, secs: None }), &grown), 1);
        let ended = Economy { lifetime: THRESHOLDS[5], ..Default::default() };
        assert_eq!(stage_seen(None, &ended), 7);
        assert_eq!(stage_seen(Some(Return { from: 5.5, secs: Some(1.0) }), &ended), 6);
    }

    #[test]
    fn the_camera_is_closer_only_while_the_tree_is_a_sprout() {
        assert!((0.85..=0.9).contains(&sprout_closeness(0.25)));
        assert_eq!(sprout_closeness(1.0), 1.0);
        assert_eq!(sprout_closeness(4.0), 1.0);
    }

    #[test]
    fn the_shown_growth_reaches_the_last_rebuild_step() {
        let k = 1.0 - (-3.0 / 60.0 / 1.5f32).exp();
        let mut shown = 0.0;
        for _ in 0..3000 {
            shown = ease_toward(shown, 6.0, k);
        }
        assert_eq!(tree::step_of(f64::from(shown)), tree::step_of(6.0), "shown {shown}");
    }

    #[test]
    fn the_shadow_reach_follows_the_camera_and_keeps_the_trunk_inside() {
        assert_eq!(shadow_reach(10.0, 20.0), 20.0, "trunk at 10, half the tree of 20 behind it");
        assert!(shadow_reach(120.0, 30.0) > 120.0, "a camera far away must still reach the trunk");
        assert!(shadow_reach(82.7, 25.0) > shadow_reach(63.2, 20.0), "stepping back extends the reach");
    }

    #[test]
    fn the_contact_blot_shows_only_where_the_sun_casts_no_shadow() {
        let low = Settings::decode("quality=0", settings::Device::DESKTOP);
        let high = Settings::decode("quality=2", settings::Device::DESKTOP);
        assert!(contact_shade_shown(&low), "Low has no sun shadow, so the blot anchors the tree");
        assert!(!contact_shade_shown(&high), "High casts the trunk shadow and hides the blot");
    }

    #[test]
    fn the_meadow_recedes_behind_the_crown_and_its_clearing_is_faint() {
        // The crown's greens, as tree.rs paints them in sRGB.
        let crown = [[108.0, 148.0, 46.0], [148.0, 176.0, 52.0], [82.0, 124.0, 48.0], [186.0, 186.0, 62.0]];
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let warmth = |c: [f32; 3]| c[0] - c[2];
        let mean = |f: &dyn Fn([f32; 3]) -> f32, cs: &[[f32; 3]]| cs.iter().map(|&c| f(c)).sum::<f32>() / cs.len() as f32;
        let meadow_pixels: Vec<[f32; 3]> = (-60..=60)
            .flat_map(|i| (-60..=60).map(move |j| (i as f32 * 2.0, j as f32 * 2.0)))
            .map(|(x, z)| meadow(x, z).map(f32::from))
            .collect();
        let crown_mean_luma = mean(&luma, &crown);
        let meadow_mean_luma = mean(&luma, &meadow_pixels);
        assert!(meadow_mean_luma + 30.0 <= crown_mean_luma, "value: meadow {meadow_mean_luma} crown {crown_mean_luma}");
        let (crown_warmth, meadow_warmth) = (mean(&warmth, &crown), mean(&warmth, &meadow_pixels));
        assert!(meadow_warmth + 30.0 <= crown_warmth, "temperature: meadow {meadow_warmth} crown {crown_warmth}");
        let lumas = meadow_pixels.iter().map(|&c| luma(c));
        let (lo, hi) = lumas.fold((f32::MAX, f32::MIN), |(lo, hi), l| (lo.min(l), hi.max(l)));
        assert!(hi - lo <= 20.0, "clearing: luma spans {lo}..{hi}");
    }

    #[test]
    fn the_tree_grows_back_in_four_seconds_without_overshoot() {
        assert_eq!(grown_back(1.0, 3.0, 0.0), 1.0);
        assert_eq!(grown_back(1.0, 3.0, 2.0), 2.0);
        assert_eq!(grown_back(1.0, 3.0, RETURN_SECS), 3.0);
        let mut last = 1.0;
        for i in 0..=400 {
            let g = grown_back(1.0, 3.0, i as f32 / 100.0);
            assert!((last..=3.0).contains(&g), "{i}: {g}");
            last = g;
        }
    }

    fn corners(mesh: &Mesh) -> (Vec<[f32; 3]>, Vec<[f32; 4]>) {
        let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).expect("positions").to_vec();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!("vertex colours");
        };
        (positions, colours.clone())
    }

    #[test]
    fn each_blade_starts_in_the_colour_of_the_ground_under_it() {
        let (positions, colours) = corners(&scatter(40, 2.2, 20.0, 0.11, 0.015, &GRASS, false, 6));
        for blade in 0..40 {
            let v = blade * 9;
            let base = (Vec3::from(positions[v]) + Vec3::from(positions[v + 1])) / 2.0;
            let ground = linear(meadow(base.x, base.z));
            for i in [0, 1, 3, 4, 6, 7] {
                assert_eq!(&colours[v + i][..3], &ground[..3], "blade {blade}, vertex {i}");
            }
        }
    }

    #[test]
    fn tufts_gather_where_the_soil_is_lush() {
        let count = 4_000;
        let (positions, _) = corners(&scatter(count, 2.2, 20.0, 0.11, 0.015, &GRASS, false, 6));
        let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len() as f32;
        let bases: Vec<f32> = (0..count)
            .map(|blade| {
                let v = blade * 9;
                let base = (Vec3::from(positions[v]) + Vec3::from(positions[v + 1])) / 2.0;
                tuft_density(base.x, base.z)
            })
            .collect();
        let even: Vec<f32> = (0..200)
            .flat_map(|i| (0..200).map(move |j| (2.2 + 20.0 * (i as f32 + 0.5) / 200.0, std::f32::consts::TAU * (j as f32 + 0.5) / 200.0)))
            .map(|(r, a)| tuft_density(r * a.cos(), r * a.sin()))
            .collect();
        assert!(mean(&bases) > mean(&even) * 1.1, "tufts {} against an even {}", mean(&bases), mean(&even));
    }

    #[test]
    fn a_blade_stays_three_flat_triangles_with_its_base_held_to_the_soil() {
        let count = 40;
        let mesh = scatter(count, 2.2, 20.0, 0.11, 0.015, &GRASS, false, 6);
        assert_eq!(mesh.count_vertices(), count * 9, "no vertex beyond the three triangles");
        assert_eq!(mesh.indices().map(|i| i.len()), Some(count * 9));
        let (_, colours) = corners(&mesh);
        for blade in 0..count {
            for k in 0..3 {
                let v = blade * 9 + k * 3;
                assert_eq!(colours[v][3], 0.0, "blade {blade}, triangle {k}: base is held");
                assert_eq!(colours[v + 1][3], 0.0, "blade {blade}, triangle {k}: base is held");
                assert_eq!(colours[v + 2][3], 1.0, "blade {blade}, triangle {k}: tip moves in the wind");
            }
        }
    }

    #[test]
    fn the_ground_is_painted_by_the_same_soil_as_the_blades() {
        let (positions, colours) = corners(&ground());
        for (p, c) in positions.iter().zip(&colours) {
            assert_eq!(*c, linear(meadow(p[0], p[2])), "at {p:?}");
        }
    }

    #[test]
    fn the_soil_keeps_its_floor_at_the_sprout_and_its_ceiling_from_stage_two() {
        assert_eq!(soil_radius(0.0066, 0.55), 0.24, "broto: o piso vale mesmo com teto menor");
        assert_eq!(soil_radius(100.0, 2.2), 0.55, "estágio 2: teto de 0,25 da altura");
        assert_eq!(soil_radius(0.8, 6.0), 0.8, "entre piso e teto, segue a base do tronco");
    }

    #[test]
    fn the_soil_follows_the_trunk_foot_at_the_final_stage() {
        let h = by_stage(DISPLAY_HEIGHT, 6.0);
        let foot = tree::foot_radius(6.0) * h;
        assert!((soil_radius(foot, h) - foot).abs() < 1e-6, "foot {foot}");
    }

    #[test]
    fn the_near_pebbles_grow_with_the_soil_radius() {
        let at_floor = Transform::from_xyz(0.5, 0.0, 0.0).with_scale(Vec3::splat(0.04));
        let start = pebble_transform(&at_floor, SOIL_FLOOR, f32::INFINITY);
        assert!(start.translation.distance(at_floor.translation) < 1e-6, "broto: mesma posição de antes");
        assert!(start.scale.distance(at_floor.scale) < 1e-6, "broto: mesmo tamanho de antes");
        let grown = pebble_transform(&at_floor, SOIL_FLOOR * 2.0, f32::INFINITY);
        assert!((grown.translation.x - 1.0).abs() < 1e-6, "{}", grown.translation);
        assert!((grown.scale.x - 0.08).abs() < 1e-6, "{}", grown.scale);
    }

    #[test]
    fn the_near_pebbles_stay_inside_the_island_at_the_final_stage() {
        let rim = MEADOW_RADIUS * island_scale(6.0);
        let far_out = Transform::from_xyz(0.8, 0.0, 0.0).with_scale(Vec3::splat(0.05));
        let placed = pebble_transform(&far_out, current_soil_radius(6.0), rim);
        assert!(placed.translation.xz().length() <= rim + 1e-4, "{} > {rim}", placed.translation.xz().length());
    }

    #[test]
    fn the_soil_stays_under_the_contact_shade() {
        assert!(SOIL_TOP < CONTACT_SHADE_Y);
    }
}
