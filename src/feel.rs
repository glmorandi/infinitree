//! Small motions that make the interface answer back.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use crate::settings::Settings;

const POP_SECS: f32 = 0.22;

/// Swells into place, then removes itself.
#[derive(Component, Default)]
pub struct Pop(f32);

pub struct FeelPlugin;

impl Plugin for FeelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, (buttons, pop));
    }
}

/// Buttons lift under the pointer and give way under a press.
#[allow(clippy::type_complexity)]
fn buttons(
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    mut q: Query<(&mut UiTransform, Option<&Hovered>, Has<Pressed>), (With<Button>, Without<Pop>)>,
) {
    let step = (time.delta_secs() * 18.0).min(1.0);
    for (mut transform, hovered, pressed) in &mut q {
        let target = if settings.reduce_motion {
            1.0
        } else if pressed {
            0.95
        } else if hovered.is_some_and(|h| h.get()) {
            1.03
        } else {
            1.0
        };
        let now = transform.scale.x;
        if now != target {
            let next = if (target - now).abs() < 0.002 { target } else { now + (target - now) * step };
            transform.scale = Vec2::splat(next);
        }
    }
}

fn pop(
    mut commands: Commands,
    time: Res<Time<Real>>,
    settings: Res<Settings>,
    mut q: Query<(Entity, &mut Pop, &mut UiTransform)>,
) {
    for (entity, mut pop, mut transform) in &mut q {
        // A slow first frame must not swallow the whole motion.
        pop.0 += time.delta_secs().min(0.05);
        let k = if settings.reduce_motion { 1.0 } else { (pop.0 / POP_SECS).min(1.0) };
        transform.scale = Vec2::splat(1.0 - 0.08 * (1.0 - k).powi(2));
        if k >= 1.0 {
            commands.entity(entity).remove::<Pop>();
        }
    }
}
