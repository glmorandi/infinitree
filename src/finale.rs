//! The ending: blossoms open, the camera draws back among other universes, the credits follow.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::Game;
use crate::menu::{Menu, MenuSystems};
use crate::scene::to_mesh;
use crate::settings::Settings;
use crate::tree::{MeshData, Rng};
use crate::world::spiral;

const PULL_FROM: f32 = 6.0;
const PULL_SECS: f32 = 18.0;
const CREDITS_AT: f32 = 18.0;
const REPLAY_SECS: f32 = 30.0;

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[derive(Resource, Default)]
pub struct Finale {
    /// Seconds of play since the ending was reached.
    t: Option<f32>,
    /// Seconds into watching the tree grow again.
    replay: Option<f32>,
    generation: u32,
}

impl Finale {
    fn advance(&mut self, dt: f32, ended: bool, still: bool) {
        if let Some(r) = self.replay {
            self.replay = Some(r + dt).filter(|&r| r < REPLAY_SECS);
        } else if ended {
            // With motion reduced the last frame is shown at once.
            self.t = Some(if still { PULL_FROM + PULL_SECS } else { self.t.map_or(0.0, |t| t + dt) });
        }
    }

    /// 0..=1, how far the camera has drawn back.
    pub fn pull(&self) -> f32 {
        self.live().map_or(0.0, |t| smooth((t - PULL_FROM) / PULL_SECS))
    }

    /// 0..=1, how open a blossom is that starts `delay` seconds in.
    fn bloom(&self, delay: f32) -> f32 {
        self.live().map_or(0.0, |t| smooth((t - delay) / 2.0))
    }

    pub fn credits(&self) -> bool {
        self.live().is_some_and(|t| t >= CREDITS_AT)
    }

    /// The finale's clock, stopped from view while the growth is replayed.
    fn live(&self) -> Option<f32> {
        self.t.filter(|_| self.replay.is_none())
    }

    pub fn watch_again(&mut self) {
        self.replay = Some(0.0);
    }

    pub fn skip(&mut self) {
        self.replay = None;
    }

    /// Growth 0..=6 to draw instead of the real one, while replaying.
    pub fn replay_growth(&self) -> Option<f32> {
        self.replay.map(|r| r / REPLAY_SECS * 6.0)
    }
}

/// A flower at the end of a branch, scaled in tree units.
#[derive(Component)]
pub struct Blossom(pub f32);

/// One of the other universes, seen only once the camera has drawn back.
#[derive(Component)]
struct Universe(f32);

pub fn blossom_mesh() -> Mesh {
    let mut d = MeshData::default();
    let heart = [1.0, 0.75, 0.2, 1.0];
    let petal = [1.0, 0.55, 0.75, 1.0];
    for i in 0..=10 {
        let a = i as f32 / 10.0 * std::f32::consts::TAU;
        let reach = if i % 2 == 0 { 1.0 } else { 0.45 };
        let (p, c) = if i == 0 { (Vec3::Z * 0.25, heart) } else { (Vec3::new(a.cos(), a.sin(), 0.0) * reach, petal) };
        d.positions.push(p.to_array());
        d.normals.push([0.0, 0.0, 1.0]);
        d.colors.push(c);
    }
    for k in 0..10 {
        d.indices.extend([0, 1 + k, 1 + (k + 1) % 10]);
    }
    to_mesh(d)
}

pub struct FinalePlugin;

impl Plugin for FinalePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Finale>()
            .add_systems(Startup, universes)
            .add_systems(Update, (advance, blossoms, reveal).chain().after(MenuSystems));
    }
}

fn universes(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, game: Res<Game>) {
    let glow = materials.add(StandardMaterial { base_color: Color::linear_rgb(2.2, 2.2, 2.2), unlit: true, fog_enabled: false, cull_mode: None, ..default() });
    let mut rng = Rng(91);
    let dots = if game.mobile { 300 } else { 700 };
    let rims = [Vec3::new(0.45, 0.6, 1.0), Vec3::new(0.8, 0.45, 1.0), Vec3::new(0.4, 0.95, 0.9), Vec3::new(1.0, 0.55, 0.6)];
    for i in 0..14 {
        // Spread along an arc around the tree, leaving its own space clear.
        let a = i as f32 / 13.0 * std::f32::consts::PI * 1.3 - 0.45;
        let r = rng.range(65.0, 135.0);
        let at = Vec3::new(a.cos() * r, a.sin() * r * 0.7 + 25.0, rng.range(-110.0, -50.0));
        let size = rng.range(7.0, 14.0);
        commands.spawn((
            Universe(size / 10.0),
            Mesh3d(meshes.add(spiral(&mut rng, dots, 10.0, rims[i % 4]))),
            MeshMaterial3d(glow.clone()),
            Transform::from_translation(at).with_rotation(Quat::from_rotation_x(rng.range(-0.9, 0.9)) * Quat::from_rotation_y(rng.range(-0.6, 0.6))),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
}

fn advance(mut finale: ResMut<Finale>, game: Res<Game>, menu: Res<Menu>, settings: Res<Settings>, time: Res<Time>) {
    if finale.generation != game.generation {
        *finale = Finale { generation: game.generation, ..default() };
    }
    if menu.playing() {
        finale.advance(time.delta_secs(), game.economy.ended(), settings.reduce_motion);
    }
}

fn blossoms(finale: Res<Finale>, mut q: Query<(&Blossom, &mut Transform)>) {
    for (blossom, mut t) in &mut q {
        t.scale = Vec3::splat(0.022 * finale.bloom(blossom.0));
    }
}

fn reveal(finale: Res<Finale>, time: Res<Time>, mut q: Query<(&Universe, &mut Transform, &mut Visibility)>) {
    let k = finale.pull();
    for (universe, mut t, mut visibility) in &mut q {
        visibility.set_if_neq(if k > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        t.scale = Vec3::splat(universe.0 * k.max(0.001));
        t.rotate_local_z(time.delta_secs() * 0.02);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blossoms_open_then_the_camera_draws_back_then_credits_roll() {
        let mut f = Finale::default();
        f.advance(100.0, false, false);
        assert_eq!((f.bloom(0.0), f.pull(), f.credits()), (0.0, 0.0, false));
        f.advance(0.0, true, false);
        f.advance(PULL_FROM, true, false);
        assert_eq!((f.bloom(0.0), f.pull(), f.credits()), (1.0, 0.0, false));
        f.advance(PULL_SECS, true, false);
        assert_eq!((f.pull(), f.credits()), (1.0, true));
    }

    #[test]
    fn a_replay_grows_from_the_sprout_and_returns_to_the_credits() {
        let mut f = Finale::default();
        f.advance(0.0, true, false);
        f.advance(60.0, true, false);
        f.watch_again();
        assert_eq!((f.replay_growth(), f.credits(), f.pull()), (Some(0.0), false, 0.0));
        f.advance(REPLAY_SECS / 2.0, true, false);
        assert_eq!(f.replay_growth(), Some(3.0));
        f.advance(REPLAY_SECS, true, false);
        assert_eq!((f.replay_growth(), f.credits()), (None, true));
    }

    #[test]
    fn reduced_motion_shows_the_last_frame_at_once() {
        let mut f = Finale::default();
        f.advance(0.0, true, true);
        assert_eq!((f.pull(), f.credits()), (1.0, true));
    }
}
