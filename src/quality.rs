//! Graphics presets: what each device starts with, and backing off when frames get slow.

use bevy::prelude::*;

use crate::settings::{Device, Quality, Settings};

/// Frames slower than this, on average, step the automatic preset down.
const SLOW: f32 = 1.0 / 40.0;
const WINDOW_SECS: f32 = 4.0;
/// Start-up and a fresh preset both stutter; neither says anything about the device.
const SETTLE_SECS: f32 = 6.0;

#[derive(Default)]
struct Meter {
    wait: f32,
    time: f32,
    frames: u32,
}

impl Meter {
    /// True when a whole window of frames was slow.
    fn frame(&mut self, dt: f32) -> bool {
        // A gap this long is a hidden tab or a hitch, not the frame rate.
        if dt > 0.25 {
            *self = Self { wait: SETTLE_SECS.min(2.0), ..default() };
            return false;
        }
        if self.wait > 0.0 {
            self.wait -= dt;
            return false;
        }
        self.time += dt;
        self.frames += 1;
        if self.time < WINDOW_SECS {
            return false;
        }
        let slow = self.time / self.frames as f32 > SLOW;
        (self.time, self.frames) = (0.0, 0);
        slow
    }
}

pub struct QualityPlugin;

impl Plugin for QualityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, adapt);
    }
}

fn adapt(time: Res<Time<Real>>, device: Res<Device>, mut settings: ResMut<Settings>, mut meter: Local<Option<Meter>>) {
    let meter = meter.get_or_insert_with(|| Meter { wait: SETTLE_SECS, ..default() });
    if settings.quality != Quality::Auto || settings.level == Quality::Low {
        return;
    }
    if meter.frame(time.delta_secs()) {
        settings.step_down(*device);
        meter.wait = SETTLE_SECS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(meter: &mut Meter, dt: f32, secs: f32) -> bool {
        (0..(secs / dt) as u32).any(|_| meter.frame(dt))
    }

    #[test]
    fn only_sustained_slow_frames_lower_the_preset() {
        assert!(run(&mut Meter::default(), 1.0 / 30.0, 5.0));
        assert!(!run(&mut Meter::default(), 1.0 / 45.0, 60.0));
        assert!(!run(&mut Meter::default(), 1.0 / 60.0, 60.0));
        // A hidden tab delivers huge gaps.
        assert!(!run(&mut Meter::default(), 0.5, 60.0));
    }
}
