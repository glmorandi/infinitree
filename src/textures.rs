//! Tiling textures painted at start-up, so there is still nothing to download.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Smooth value noise that repeats every `px` by `py` cells.
fn noise(x: f32, y: f32, px: i32, py: i32) -> f32 {
    let at = |i: i32, j: i32| {
        let n = (i.rem_euclid(px) as u32).wrapping_mul(0x8da6_b343) ^ (j.rem_euclid(py) as u32).wrapping_mul(0xd816_3841);
        let n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
        ((n ^ (n >> 15)) & 0xffff) as f32 / 65535.0
    };
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - x.floor()), ease(y - y.floor()));
    let top = at(i, j) + (at(i + 1, j) - at(i, j)) * u;
    let low = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * u;
    top + (low - top) * v
}

/// Octaves of noise over the unit square, 0..1, seamless.
fn fbm(u: f32, v: f32, cells_u: i32, cells_v: i32, octaves: u32) -> f32 {
    let (mut sum, mut weight, mut total) = (0.0, 0.5, 0.0);
    for o in 0..octaves {
        let (cu, cv) = (cells_u << o, cells_v << o);
        sum += noise(u * cu as f32, v * cv as f32, cu, cv) * weight;
        total += weight;
        weight *= 0.5;
    }
    sum / total
}

/// Deep vertical furrows broken into plates.
fn bark_height(u: f32, v: f32) -> f32 {
    let warp = fbm(u, v, 4, 4, 3) * 0.09;
    let ridge = 1.0 - (fbm(u + warp, v, 9, 2, 3) * 2.0 - 1.0).abs();
    let crack = 1.0 - (fbm(u, v + warp, 3, 11, 2) * 2.0 - 1.0).abs();
    (1.0 - ridge.powi(3)) * 0.8 + (1.0 - crack.powi(6)) * 0.2
}

/// Tufts, soil and fine litter.
fn ground_height(u: f32, v: f32) -> f32 {
    fbm(u, v, 6, 6, 3) * 0.55 + fbm(u, v, 48, 48, 2) * 0.45
}

fn stone_height(u: f32, v: f32) -> f32 {
    fbm(u, v, 5, 5, 5)
}

/// An image with its whole mip chain, without which fine detail crawls as the camera moves.
fn image(size: u32, format: TextureFormat, paint: impl Fn(f32, f32) -> [f32; 4]) -> Image {
    let mut level: Vec<u8> = (0..size * size)
        .flat_map(|i| {
            let (u, v) = ((i % size) as f32 / size as f32, (i / size) as f32 / size as f32);
            paint(u, v).map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
        })
        .collect();
    let mut image = Image::new(
        Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        TextureDimension::D2,
        level.clone(),
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut data = level.clone();
    let (mut side, mut mips) = (size as usize, 1);
    while side > 1 {
        let half = side / 2;
        level = (0..half * half * 4)
            .map(|i| {
                let (x, y, c) = (i / 4 % half * 2, i / 4 / half * 2, i % 4);
                let sum: u32 = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].iter().map(|&(x, y)| level[(y * side + x) * 4 + c] as u32).sum();
                (sum / 4) as u8
            })
            .collect();
        data.extend_from_slice(&level);
        side = half;
        mips += 1;
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mips;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// Grey-scale detail that multiplies the vertex colour, so palettes stay where they are.
fn shade(size: u32, value: impl Fn(f32, f32) -> [f32; 3]) -> Image {
    image(size, TextureFormat::Rgba8UnormSrgb, |u, v| {
        let [r, g, b] = value(u, v);
        [r, g, b, 1.0]
    })
}

fn normals(size: u32, strength: f32, height: fn(f32, f32) -> f32) -> Image {
    let step = 1.0 / size as f32;
    image(size, TextureFormat::Rgba8Unorm, |u, v| {
        let dx = height(u + step, v) - height(u - step, v);
        let dy = height(u, v + step) - height(u, v - step);
        let n = Vec3::new(-dx * strength, -dy * strength, 1.0).normalize() * 0.5 + 0.5;
        [n.x, n.y, n.z, 1.0]
    })
}

#[derive(Clone)]
pub struct Surface {
    pub color: Handle<Image>,
    pub normal: Handle<Image>,
}

#[derive(Resource)]
pub struct Textures {
    pub bark: Surface,
    pub ground: Surface,
    pub stone: Surface,
    pub leaf: Handle<Image>,
    /// A soft round shadow.
    pub blot: Handle<Image>,
}

impl Textures {
    pub fn paint(images: &mut Assets<Image>, mobile: bool) -> Self {
        let size = if mobile { 256 } else { 512 };
        let bark = shade(256, |u, v| {
            let h = bark_height(u, v);
            let moss = (fbm(u, v, 3, 3, 3) - 0.62).max(0.0) * 1.6;
            let k = 0.5 + h * 0.62;
            [k * (1.04 - moss * 0.3), k, k * (0.93 - moss * 0.3)]
        });
        let ground = shade(size, |u, v| {
            let h = ground_height(u, v);
            // Warm and cool flecks, as brush dabs would.
            let warm = fbm(u, v, 12, 12, 3) - 0.5;
            let k = 0.55 + h * 0.85;
            [k * (1.0 + warm * 0.45), k, k * (0.92 - warm * 0.25)]
        });
        let stone = shade(256, |u, v| {
            let k = 0.6 + stone_height(u, v) * 0.75;
            let speck = if fbm(u, v, 64, 64, 1) > 0.8 { 0.85 } else { 1.0 };
            [k * speck * 1.03, k * speck, k * speck * 0.95]
        });
        let leaf = shade(64, |u, v| {
            let midrib = (1.0 - (u - 0.5).abs() * 22.0).max(0.0);
            let veins = (((v - (u - 0.5).abs() * 0.9) * 7.0).fract() - 0.5).abs();
            let veins = (1.0 - veins * 9.0).max(0.0);
            let k = 0.86 + fbm(u, v, 5, 5, 3) * 0.26 + midrib * 0.22 + veins * 0.1;
            [k, k, k * 0.92]
        });
        let blot = image(64, TextureFormat::Rgba8UnormSrgb, |u, v| {
            let d = Vec2::new(u - 0.5, v - 0.5).length() * 2.0;
            [0.0, 0.0, 0.0, (1.0 - d).max(0.0).powf(1.5)]
        });
        Self {
            bark: Surface { color: images.add(bark), normal: images.add(normals(256, 7.0, bark_height)) },
            ground: Surface { color: images.add(ground), normal: images.add(normals(size, 5.0, ground_height)) },
            stone: Surface { color: images.add(stone), normal: images.add(normals(256, 6.0, stone_height)) },
            leaf: images.add(leaf),
            blot: images.add(blot),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_tiles_and_mips_reach_one_pixel() {
        for v in [0.0, 0.3, 0.77] {
            assert!((fbm(0.0, v, 6, 6, 3) - fbm(1.0, v, 6, 6, 3)).abs() < 1e-5);
            assert!((fbm(v, 0.0, 6, 6, 3) - fbm(v, 1.0, 6, 6, 3)).abs() < 1e-5);
        }
        let img = shade(8, |_, _| [0.5; 3]);
        assert_eq!(img.texture_descriptor.mip_level_count, 4);
        assert_eq!(img.data.map(|d| d.len()), Some((64 + 16 + 4 + 1) * 4));
    }
}
