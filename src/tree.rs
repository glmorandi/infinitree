//! Seeded tree geometry, independent of the engine's ECS.
//! Built in "tree units": the trunk tip sits near y = 1; the scene scales it.
//! Every branch draws from its own seed, so growing only lengthens and adds.

use bevy::math::{Quat, Vec3};

pub const REBUILD_STEPS_PER_STAGE: f64 = 20.0;

#[derive(Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    /// Empty for untextured meshes; `tangents` only where there is a normal map.
    pub uvs: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    fn vertex(&mut self, p: Vec3, n: Vec3, c: [f32; 4]) -> u32 {
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        self.colors.push(c);
        self.positions.len() as u32 - 1
    }
}

#[derive(Clone, Copy)]
pub struct Quality {
    pub max_leaves: usize,
    pub tertiary: usize,
    pub sides: u32,
    /// Fewer but larger leaves keep the same silhouette.
    pub density: f32,
}

impl Quality {
    pub const DESKTOP: Self = Self { max_leaves: 30_000, tertiary: 4, sides: 7, density: 1.0 };
    pub const MOBILE: Self = Self { max_leaves: 8_000, tertiary: 2, sides: 5, density: 0.7 };
}

/// Leaves grouped so each group can sway on its own around `pivot`.
pub struct Cluster {
    pub pivot: Vec3,
    pub mesh: MeshData,
}

#[derive(Default)]
pub struct Tree {
    pub wood: MeshData,
    pub clusters: Vec<Cluster>,
    /// Stage 6: small planets hanging from the branches.
    pub worlds: MeshData,
    pub world_count: usize,
    pub star_count: usize,
    /// Branch ends, where the last blossoms open.
    pub tips: Vec<Vec3>,
    pub branch_count: usize,
    pub leaf_count: usize,
}

/// SplitMix64: small, seedable and identical on every platform.
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

fn child_seed(seed: u64, index: usize) -> u64 {
    Rng(seed ^ (index as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93)).0
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Piecewise linear over growth 0..=6.
pub fn by_stage<const N: usize>(table: [f32; N], g: f32) -> f32 {
    let g = g.clamp(0.0, (N - 1) as f32);
    let i = (g as usize).min(N - 2);
    lerp(table[i], table[i + 1], g - i as f32)
}

/// Rebuild key: meshes are only rebuilt when this changes.
pub fn step_of(growth: f64) -> u32 {
    (growth * REBUILD_STEPS_PER_STAGE) as u32
}

fn hex(r: u8, g: u8, b: u8) -> Vec3 {
    let lin = |c: u8| (c as f32 / 255.0).powf(2.2);
    Vec3::new(lin(r), lin(g), lin(b))
}

/// Leaves whose base sits past this distance from the crown centre shrink, trimming the outer edge.
/// 0.70 is the 95th percentile of leaf distances in the mature crown (growth 3.5, measured on the desktop quality).
const CROWN_REACH: f32 = 0.7;

fn trim_factor(distance: f32) -> f32 {
    (CROWN_REACH / distance).min(1.0)
}

/// The crown's leaves fall into this many colour masses, cool at the base and warm at the top.
const MASSES: usize = 4;

fn mass_of(y: f32, centre_y: f32) -> usize {
    let warmth = smooth((y - centre_y + 0.4) / 0.8);
    (warmth * (MASSES - 1) as f32).round() as usize
}

/// Multiplies a leaf's colour: cool for the base mass, warm for the top one. Colour only, no alpha.
fn mass_tint(mass: usize) -> Vec3 {
    let t = mass as f32 / (MASSES - 1) as f32;
    Vec3::new(0.7, 1.0, 1.25).lerp(Vec3::new(1.25, 1.05, 0.7), t)
}

/// The full wheel of hues at `hue` (0..1), softened toward white so the crown stays cozy.
fn rainbow(hue: f32) -> Vec3 {
    let channel = |n: f32| {
        let k = (n + hue * 6.0).rem_euclid(6.0);
        k.min(4.0 - k).clamp(0.0, 1.0)
    };
    let srgb = Vec3::new(channel(5.0), channel(3.0), channel(1.0));
    let lin = |c: f32| (0.3 + 0.7 * c).powf(2.2);
    Vec3::new(lin(srgb.x), lin(srgb.y), lin(srgb.z))
}

/// Greens vary by tuft; as the tree grows each tuft turns to the rainbow hue of its side of the crown.
fn leaf_color(g: f32, hue: f32, rng: &mut Rng) -> [f32; 4] {
    let greens = [hex(108, 148, 46), hex(148, 176, 52), hex(82, 124, 48), hex(186, 186, 62)];
    let i = (rng.next() * 4.0) as usize % 4;
    let c = greens[i].lerp(rainbow(hue), smooth((g - 3.6) / 1.8));
    [c.x, c.y, c.z, 1.0]
}

fn bark_color(g: f32) -> [f32; 4] {
    // A sprout's stem is green and turns to bark as it grows.
    let c = hex(96, 140, 60)
        .lerp(hex(120, 82, 56), smooth(g / 0.9))
        .lerp(hex(92, 74, 120), smooth((g - 4.0) / 1.5));
    [c.x, c.y, c.z, 1.0]
}

struct Path {
    points: Vec<Vec3>,
    radius: [f32; 2],
}

impl Path {
    /// A curve from `start` along `dir`, bending toward `pull` as it goes.
    fn new(start: Vec3, dir: Vec3, pull: Vec3, length: f32, radius: [f32; 2], rng: &mut Rng) -> Self {
        const SEGMENTS: usize = 6;
        let mut points = vec![start];
        let mut d = dir.normalize_or(Vec3::Y);
        let mut p = start;
        for _ in 0..SEGMENTS {
            let jitter = Vec3::new(rng.range(-1.0, 1.0), rng.range(-0.5, 0.5), rng.range(-1.0, 1.0));
            d = (d + pull * 0.16 + jitter * 0.12).normalize_or(Vec3::Y);
            p += d * (length / SEGMENTS as f32);
            points.push(p);
        }
        Self { points, radius }
    }

    fn at(&self, t: f32) -> (Vec3, Vec3, f32) {
        let n = self.points.len() - 1;
        let x = t.clamp(0.0, 1.0) * n as f32;
        let i = (x as usize).min(n - 1);
        let (a, b) = (self.points[i], self.points[i + 1]);
        (a.lerp(b, x - i as f32), (b - a).normalize_or(Vec3::Y), lerp(self.radius[0], self.radius[1], t))
    }

    /// Appends a closed tube.
    fn tube(&self, mesh: &mut MeshData, sides: u32, color: [f32; 4], flare: f32) {
        let n = self.points.len() - 1;
        let base = mesh.positions.len() as u32;
        let mut side = self.at(0.0).1.any_orthonormal_vector();
        // Whole repeats round the girth, so the bark never shows a seam.
        let around = (self.radius[0] * std::f32::consts::TAU / 0.16).round().max(1.0);
        let mut along = 0.0;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let (_, dir, radius) = self.at(t);
            if i > 0 {
                along += self.points[i].distance(self.points[i - 1]);
            }
            side = (side - dir * side.dot(dir)).normalize_or(dir.any_orthonormal_vector());
            let other = dir.cross(side);
            let radius = radius * (1.0 + flare * (1.0 - t * 4.0).max(0.0).powi(2));
            for s in 0..=sides {
                let a = (s % sides) as f32 / sides as f32 * std::f32::consts::TAU;
                let normal = side * a.cos() + other * a.sin();
                let p = self.points[i] + normal * radius;
                let ao = 0.6 + 0.4 * smooth(p.y / 0.14);
                mesh.vertex(p, normal, [color[0] * ao, color[1] * ao, color[2] * ao, 1.0]);
                mesh.uvs.push([s as f32 / sides as f32 * around, along / 0.3]);
                let tangent = other * a.cos() - side * a.sin();
                mesh.tangents.push([tangent.x, tangent.y, tangent.z, 1.0]);
            }
        }
        let ring = sides + 1;
        for i in 0..n as u32 {
            for s in 0..sides {
                let a = base + i * ring + s;
                mesh.indices.extend([a, a + 1, a + ring, a + 1, a + ring + 1, a + ring]);
            }
        }
        let tip = mesh.vertex(self.points[n], self.at(1.0).1, color);
        mesh.uvs.push([0.0, along / 0.3]);
        mesh.tangents.push([1.0, 0.0, 0.0, 1.0]);
        for s in 0..sides {
            let a = base + n as u32 * ring;
            mesh.indices.extend([a + s, a + s + 1, tip]);
        }
    }
}

/// A drop-shaped leaf from `base` along `along`: broadest low down, pointed at the tip.
fn leaf(mesh: &mut MeshData, base: Vec3, along: Vec3, across: Vec3, size: f32, light: Vec3, color: [f32; 4]) {
    let widest = base + along * size * 0.35;
    let fold = along.cross(across).normalize_or(Vec3::Y) * size * 0.08;
    let a = mesh.vertex(base, light, color);
    let b = mesh.vertex(widest + across * size * 0.3 + fold, light, color);
    let c = mesh.vertex(base + along * size, light, color);
    let d = mesh.vertex(widest - across * size * 0.3 + fold, light, color);
    mesh.uvs.extend([[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]);
    mesh.indices.extend([a, b, c, a, c, d]);
}

/// Two thin crossed blades: what a leaf becomes among the stars.
fn star(mesh: &mut MeshData, centre: Vec3, along: Vec3, across: Vec3, size: f32, light: Vec3, color: [f32; 4]) {
    let bright = [color[0] * 1.3, color[1] * 1.3, color[2] * 1.3, color[3]];
    for (long, short) in [(along, across), (across, along)] {
        let (long, short) = (long * size * 0.65, short * size * 0.1);
        let n = mesh.positions.len() as u32;
        for p in [centre - long, centre + short, centre + long, centre - short] {
            mesh.vertex(p, light, bright);
            mesh.uvs.push([0.5, 0.5]);
        }
        mesh.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
    }
}

/// A small banded planet, ringed or not.
fn world(mesh: &mut MeshData, centre: Vec3, radius: f32, base: Vec3, ringed: bool) {
    const RINGS: u32 = 8;
    const SIDES: u32 = 12;
    let n = mesh.positions.len() as u32;
    for ring in 0..=RINGS {
        let up = ring as f32 / RINGS as f32 * std::f32::consts::PI;
        let shade = 0.65 + 0.5 * (ring % 3) as f32 / 2.0;
        let c = base * shade;
        for s in 0..SIDES {
            let a = s as f32 / SIDES as f32 * std::f32::consts::TAU;
            let normal = Vec3::new(up.sin() * a.cos(), up.cos(), up.sin() * a.sin());
            mesh.vertex(centre + normal * radius, normal, [c.x, c.y, c.z, 1.0]);
        }
    }
    for ring in 0..RINGS {
        for s in 0..SIDES {
            let a = n + ring * SIDES + s;
            let b = n + ring * SIDES + (s + 1) % SIDES;
            mesh.indices.extend([a, b, a + SIDES, b, b + SIDES, a + SIDES]);
        }
    }
    if ringed {
        let n = mesh.positions.len() as u32;
        for s in 0..SIDES * 2 {
            let a = s as f32 / (SIDES * 2) as f32 * std::f32::consts::TAU;
            let out = Vec3::new(a.cos(), a.cos() * 0.35, a.sin());
            for reach in [1.45, 2.0] {
                mesh.vertex(centre + out * radius * reach, Vec3::Y, [base.x, base.y, base.z, 1.0]);
            }
        }
        for s in 0..SIDES * 2 {
            let (a, b) = (n + s * 2, n + (s + 1) % (SIDES * 2) * 2);
            mesh.indices.extend([a, a + 1, b, b, a + 1, b + 1]);
        }
    }
}

/// A sprout's first leaf: broad, rounded and creased down the middle.
/// `fold` 1 is the full crease; it flattens toward the ordinary leaf's shape before the swap.
fn seed_leaf(mesh: &mut MeshData, base: Vec3, along: Vec3, across: Vec3, size: f32, fold: f32, color: [f32; 4]) {
    let up = across.cross(along).normalize_or(Vec3::Y);
    let at = |t: f32, side: f32| base + along * size * t + across * size * side + up * size * (side.abs() * 0.35 * fold - t * t * 0.12);
    let shade = [color[0] * 1.18, color[1] * 1.18, color[2] * 1.18, 1.0];
    let spine = [0.0, 0.3, 0.65, 1.0].map(|t| {
        mesh.uvs.push([0.5, t]);
        mesh.vertex(at(t, 0.0), Vec3::Y, shade)
    });
    for side in [1.0, -1.0] {
        let edge = [(0.22, 0.26), (0.6, 0.3), (0.88, 0.16)].map(|(t, w)| {
            mesh.uvs.push([0.5 + w * side / 0.6, t]);
            mesh.vertex(at(t, w * side), Vec3::Y, color)
        });
        mesh.indices.extend([spine[0], edge[0], spine[1], spine[1], edge[0], edge[1], spine[1], edge[1], spine[2]]);
        mesh.indices.extend([spine[2], edge[1], edge[2], spine[2], edge[2], spine[3]]);
    }
}

struct Builder {
    g: f32,
    quality: Quality,
    tree: Tree,
    leaf_size: f32,
}

impl Builder {
    fn foliage(&mut self, path: &Path, count: usize, cluster: usize, center: Vec3, seed: u64) {
        let mut rng = Rng(seed ^ 0x1EAF);
        for _ in 0..count {
            if self.tree.leaf_count + 2 >= self.quality.max_leaves {
                return;
            }
            let (p, dir, _) = path.at(rng.range(0.25, 1.0));
            // A tuft of three reads as foliage where a single blade reads as confetti.
            let tuft = Vec3::new(rng.range(-1.0, 1.0), rng.range(-0.7, 1.0), rng.range(-1.0, 1.0)) * self.leaf_size * 1.7;
            let offset = p + tuft - center;
            let hue = offset.z.atan2(offset.x) / std::f32::consts::TAU + 0.5;
            let color = leaf_color(self.g, hue, &mut rng);
            let trim = trim_factor((p + tuft).distance(center));
            for _ in 0..3 {
            if self.tree.leaf_count + 2 >= self.quality.max_leaves {
                return;
            }
            let out = Vec3::new(rng.range(-1.0, 1.0), rng.range(-0.6, 0.9), rng.range(-1.0, 1.0)).normalize_or(Vec3::Y);
            let along = (out + dir * 0.6).normalize_or(Vec3::Y);
            let across = along.cross(Vec3::Y).normalize_or(Vec3::X);
            let spread = tuft + out * rng.range(0.0, self.leaf_size * 0.7);
            let size = self.leaf_size * rng.range(0.7, 1.3);
            let base = p + spread;
            let size = size * trim;
            // Normals point away from the crown, so the canopy shades as one soft mass.
            let light = ((base - center).normalize_or(Vec3::Y) + Vec3::Y * 0.7).normalize();
            let ao = 0.55 + 0.45 * smooth((base.distance(center) - 0.08) / 0.3);
            let glint = rng.range(0.9, 1.12);
            let mass = mass_tint(mass_of(base.y, center.y));
            let color = [color[0] * ao * glint * mass.x, color[1] * ao * glint * mass.y, color[2] * ao * mass.z, 1.0];
            let mesh = &mut self.tree.clusters[cluster].mesh;
            // Chosen by count, not chance, so no other leaf shifts as stars appear.
            if (self.tree.leaf_count % 10) as f32 + 0.5 < smooth((self.g - 4.0) / 0.8) * 10.0 {
                star(mesh, base, along, across, size, light, color);
                self.tree.star_count += 1;
            } else {
                leaf(mesh, base, along, across, size, light, color);
            }
            self.tree.leaf_count += 1;
            }
        }
    }

    /// `level` 1 is a primary branch. `age` 0..1 is how grown it is.
    fn branch(&mut self, parent: &Path, t: f32, seed: u64, level: u32, born: f32, cluster: usize) {
        let age = smooth((self.g - born) / 1.1);
        if age <= 0.0 {
            return;
        }
        let mut rng = Rng(seed);
        let (start, along, parent_radius) = parent.at(t);
        let turn = Quat::from_axis_angle(along, rng.range(0.0, std::f32::consts::TAU));
        let out = turn * along.any_orthonormal_vector();
        let dir = (along * 0.45 + out + Vec3::Y * rng.range(0.1, 0.5)).normalize();
        let base_len = [0.62, 0.34, 0.18][level as usize - 1];
        // Lower primaries reach further, which rounds the crown.
        let reach = if level == 1 { 1.25 - t * 0.6 } else { 1.0 };
        let length = base_len * reach * rng.range(0.75, 1.15) * age;
        let radius = parent_radius * [0.62, 0.55, 0.5][level as usize - 1] * age.sqrt();
        let path = Path::new(start, dir, Vec3::Y * 0.7 + out * 0.15, length, [radius, radius * 0.2], &mut rng);
        let sides = self.quality.sides.saturating_sub(level - 1).max(3);
        path.tube(&mut self.tree.wood, sides, bark_color(self.g), 0.0);
        self.tree.branch_count += 1;
        if level < 3 {
            self.tree.tips.push(path.at(1.0).0);
        }
        // Every bough and one twig in three carries a world.
        if level == 1 || (level == 2 && seed.is_multiple_of(3)) {
            let ripe = smooth((self.g - 5.0 - (seed % 7) as f32 * 0.06) / 0.5);
            if ripe > 0.0 {
                let colours = [hex(90, 160, 235), hex(225, 140, 100), hex(120, 220, 170), hex(215, 160, 240), hex(245, 215, 140)];
                let size = if level == 1 { 0.042 } else { 0.022 };
                let at = path.at(1.0).0 - Vec3::Y * size * 0.6;
                world(&mut self.tree.worlds, at, size * ripe, colours[(seed % 5) as usize], seed.is_multiple_of(4));
                self.tree.world_count += 1;
            }
        }

        let (children, delay, gap) = match level {
            1 => (5, 0.35, 0.13),
            2 => (self.quality.tertiary, 0.4, 0.12),
            _ => (0, 0.0, 0.0),
        };
        for i in 0..children {
            let t = 0.25 + 0.7 * (i as f32 + 0.5) / children as f32;
            let born = born + delay + i as f32 * gap;
            self.branch(&path, t, child_seed(seed, i), level + 1, born, cluster);
        }
        let leaves = [10, 14, 12][level as usize - 1];
        let center = Vec3::new(0.0, 0.75, 0.0);
        self.foliage(&path, (leaves as f32 * age * self.quality.density) as usize, cluster, center, seed);
    }
}

const TRUNK_RADIUS: [f32; 7] = [0.012, 0.026, 0.048, 0.072, 0.085, 0.092, 0.1];
const TRUNK_FLARE: [f32; 7] = [0.2, 0.5, 0.9, 1.2, 1.2, 1.2, 1.2];

/// Trunk radius where it meets the ground, flare included, in tree units.
pub fn foot_radius(g: f32) -> f32 {
    by_stage(TRUNK_RADIUS, g) * (1.0 + by_stage(TRUNK_FLARE, g))
}

pub fn generate(seed: u64, growth: f64, quality: Quality) -> Tree {
    let g = growth as f32;
    let mut b = Builder {
        g,
        quality,
        tree: Tree::default(),
        leaf_size: by_stage([0.085, 0.062, 0.04, 0.03, 0.027, 0.027, 0.027], g) / quality.density.sqrt(),
    };
    let mut rng = Rng(seed);

    // Trunk
    let height = by_stage([0.55, 0.8, 0.95, 1.0, 1.05, 1.08, 1.1], g);
    let radius = by_stage(TRUNK_RADIUS, g);
    let trunk = Path::new(Vec3::ZERO, Vec3::Y, Vec3::Y, height, [radius, radius * 0.22], &mut rng);
    trunk.tube(&mut b.tree.wood, quality.sides + 4, bark_color(g), by_stage(TRUNK_FLARE, g));

    const PRIMARIES: usize = 14;
    for i in 0..=PRIMARIES {
        b.tree.clusters.push(Cluster { pivot: Vec3::Y * height, mesh: MeshData::default() });
        if i == PRIMARIES {
            break;
        }
        // Golden-ratio spacing keeps branches spread out whatever their birth order.
        let t = 0.3 + 0.68 * ((i as f32 + 1.0) * 0.618_034).fract();
        b.tree.clusters[i].pivot = trunk.at(t).0;
        // The sprout's second bough waits, and catches up by the first stage.
        let late = if i == 1 { 0.3 * (1.0 - smooth((g - 0.5) / 0.5)) } else { 0.0 };
        b.branch(&trunk, t, child_seed(seed, i), 1, 0.25 + i as f32 * 0.12 + late, i);
    }

    // The sprout's two first leaves ride the tip and become ordinary foliage later.
    let tip = trunk.at(1.0).0;
    let seed_size = by_stage([0.34, 0.14, 0.08, 0.05, 0.03, 0.03, 0.03], g);
    let fold = 1.0 - smooth((g - 0.5) / 0.5);
    for side in [Vec3::X, Vec3::NEG_X] {
        let along = (side + Vec3::Y * 0.55).normalize();
        let color = leaf_color(g, 0.0, &mut rng);
        let mesh = &mut b.tree.clusters[PRIMARIES].mesh;
        if g < 1.0 {
            seed_leaf(mesh, tip, along, Vec3::Z, seed_size, fold, color);
        } else {
            leaf(mesh, tip, along, Vec3::Z, seed_size, Vec3::Y, color);
        }
        b.tree.leaf_count += 1;
    }
    // The crown fills in with the sprout's own growth, so the first stage stays sparse.
    let crown = (g * 70.0 * smooth(g)) as usize;
    b.foliage(&trunk_top(&trunk), crown.min(220), PRIMARIES, Vec3::Y * 0.75, child_seed(seed, 99));

    // Roots
    for i in 0..7 {
        let age = smooth((g - 0.25 - i as f32 * 0.14) / 1.5);
        if age <= 0.0 {
            continue;
        }
        let mut rng = Rng(child_seed(seed, 200 + i));
        let angle = i as f32 * 0.898 + rng.range(-0.25, 0.25);
        let dir = Vec3::new(angle.cos(), -0.1, angle.sin());
        let start = dir * radius * 0.5 + Vec3::Y * radius * 1.3;
        let length = rng.range(0.2, 0.42) * age;
        let root = Path::new(start, dir, Vec3::NEG_Y * 0.6, length, [radius * 0.6 * age, radius * 0.08], &mut rng);
        root.tube(&mut b.tree.wood, quality.sides, bark_color(g), 0.0);
    }
    b.tree
}

/// The upper quarter of the trunk, for the leaves at the very top.
fn trunk_top(trunk: &Path) -> Path {
    Path { points: vec![trunk.at(0.8).0, trunk.at(0.9).0, trunk.at(1.0).0], radius: [0.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u64 = 7;

    #[test]
    fn textured_meshes_carry_a_uv_for_every_vertex() {
        let t = generate(SEED, 2.5, Quality::MOBILE);
        let n = t.wood.positions.len();
        assert_eq!((t.wood.uvs.len(), t.wood.tangents.len()), (n, n));
        assert!(t.clusters.iter().all(|c| c.mesh.uvs.len() == c.mesh.positions.len()));
        assert!(t.wood.indices.iter().all(|&i| (i as usize) < n));
    }

    #[test]
    fn same_seed_and_growth_give_the_same_tree() {
        let (a, b) = (generate(SEED, 2.5, Quality::DESKTOP), generate(SEED, 2.5, Quality::DESKTOP));
        assert_eq!(a.wood.positions, b.wood.positions);
        assert_eq!(a.leaf_count, b.leaf_count);
        assert_ne!(a.wood.positions, generate(SEED + 1, 2.5, Quality::DESKTOP).wood.positions);
    }

    #[test]
    fn a_sprout_has_two_leaves_and_no_branches() {
        let t = generate(SEED, 0.0, Quality::DESKTOP);
        assert_eq!((t.branch_count, t.leaf_count), (0, 2));
    }

    #[test]
    fn a_sprout_has_only_a_few_crown_leaves_at_a_quarter_growth() {
        let t = generate(SEED, 0.25, Quality::DESKTOP);
        assert!(t.leaf_count < 20, "{} leaves", t.leaf_count);
    }

    #[test]
    fn the_second_bough_waits_while_the_tree_is_a_sprout() {
        assert_eq!(generate(SEED, 0.5, Quality::DESKTOP).branch_count, 2);
    }

    #[test]
    fn growing_only_adds_branches_and_stays_in_budget() {
        for quality in [Quality::DESKTOP, Quality::MOBILE] {
            let mut previous = 0;
            for step in 0..=120 {
                let t = generate(SEED, step as f64 / REBUILD_STEPS_PER_STAGE, quality);
                assert!(t.branch_count >= previous);
                assert!(t.leaf_count <= quality.max_leaves);
                previous = t.branch_count;
            }
            assert!(previous > 200);
        }
    }

    #[test]
    fn stars_and_worlds_belong_to_the_last_stages() {
        let early = generate(SEED, 4.0, Quality::MOBILE);
        assert_eq!((early.star_count, early.world_count), (0, 0));
        let cosmic = generate(SEED, 5.0, Quality::MOBILE);
        assert!(cosmic.star_count > cosmic.leaf_count / 2);
        assert_eq!(cosmic.world_count, 0);
        assert!(generate(SEED, 6.0, Quality::MOBILE).world_count >= 14);
    }

    /// Crown vertex count, and a hash of every leaf's base point in draw order.
    fn crown_bases(g: f64) -> (usize, u64) {
        let t = generate(SEED, g, Quality::DESKTOP);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut count = 0;
        for c in &t.clusters {
            count += c.mesh.positions.len();
            for p in c.mesh.positions.iter().step_by(4) {
                for v in p {
                    hash ^= v.to_bits() as u64;
                    hash = hash.wrapping_mul(0x100_0000_01b3);
                }
            }
        }
        (count, hash)
    }

    /// Golden values from the build before the drop-shaped leaves: same vertex budget, same draws.
    #[test]
    fn crown_keeps_its_vertex_budget_and_draw_order() {
        for (g, vertices, bases) in [(1.5, 3548, 2918427169736213048), (2.5, 24188, 14332050906498813884), (3.5, 50840, 6295275220040125424)] {
            assert_eq!(crown_bases(g), (vertices, bases), "growth {g}");
        }
        assert_eq!(crown_bases(6.0).0, 112808);
    }

    #[test]
    fn a_leaf_is_a_drop_with_its_widest_part_low_and_a_tip() {
        let mut mesh = MeshData::default();
        leaf(&mut mesh, Vec3::ZERO, Vec3::Y, Vec3::X, 1.0, Vec3::Y, [1.0; 4]);
        let p: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from_array(*p)).collect();
        assert_eq!(p.len(), 4);
        assert!(p[2].distance(Vec3::Y) < 1e-6, "tip at base + along * size");
        for side in [p[1], p[3]] {
            assert!(side.y > 0.0 && side.y < 0.4, "widest part sits in the lower third, got {}", side.y);
        }
    }

    #[test]
    fn crown_has_three_to_five_masses_from_cool_base_to_warm_top() {
        assert_eq!(mass_of(0.0, 0.75), 0);
        assert_eq!(mass_of(2.0, 0.75), MASSES - 1);
        let t = generate(SEED, 3.5, Quality::DESKTOP);
        let mut warmth = [(0.0f32, 0u32); MASSES];
        for c in &t.clusters {
            for k in (0..c.mesh.positions.len()).step_by(4) {
                let [r, _, b, a] = c.mesh.colors[k];
                assert_eq!(a, 1.0, "warmth is colour, not transparency");
                let m = mass_of(c.mesh.positions[k][1], 0.75);
                warmth[m].0 += r - b;
                warmth[m].1 += 1;
            }
        }
        let used = warmth.iter().filter(|m| m.1 > 0).count();
        assert!((3..=5).contains(&used), "{used} masses used");
        let mean = |m: (f32, u32)| m.0 / m.1 as f32;
        assert!(mean(warmth[MASSES - 1]) > mean(warmth[0]) + 0.05, "top should be warmer than base");
    }

    #[test]
    fn leaves_past_the_crown_reach_shrink_and_the_rest_keep_their_size() {
        assert_eq!(trim_factor(CROWN_REACH * 0.5), 1.0);
        assert_eq!(trim_factor(CROWN_REACH), 1.0);
        assert!((trim_factor(CROWN_REACH * 2.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn indices_stay_inside_their_meshes() {
        let t = generate(SEED, 6.0, Quality::MOBILE);
        for m in t.clusters.iter().map(|c| &c.mesh).chain([&t.wood, &t.worlds]) {
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            assert!(m.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
        }
    }
}
