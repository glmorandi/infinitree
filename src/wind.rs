//! Grass and flowers that move with the breeze, bent on the GPU.

use bevy::asset::{embedded_asset, embedded_path};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

pub type Meadow = ExtendedMaterial<StandardMaterial, Wind>;

/// `x` is how strongly the wind bends; a vertex colour's alpha is how free that vertex is.
#[derive(Asset, AsBindGroup, Reflect, Clone, Default)]
pub struct Wind {
    #[uniform(100)]
    pub strength: Vec4,
}

impl MaterialExtension for Wind {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(bevy::asset::AssetPath::from_path_buf(embedded_path!("wind.wesl")).with_source("embedded"))
    }
}

pub struct WindPlugin;

impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "wind.wesl");
        app.add_plugins(MaterialPlugin::<Meadow>::default());
    }
}
