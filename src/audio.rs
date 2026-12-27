//! Ambient sound synthesised at start-up, so there are no files to download.

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::tree::Rng;

const RATE: u32 = 22_050;
const LOOP_SECS: f32 = 24.0;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Resource)]
pub struct Sounds {
    ambient: Handle<AudioSource>,
    pluck: [Handle<AudioSource>; 5],
    next: usize,
    started: bool,
}

#[derive(Component)]
struct Ambient;

/// Sent on every accepted tap and purchase.
#[derive(Message)]
pub struct Chime;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Chime>()
            .add_systems(Startup, setup)
            .add_systems(Update, (play, mute));
    }
}

fn wav(samples: &[f32]) -> AudioSource {
    let data = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(RATE.to_le_bytes());
    b.extend((RATE * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for s in samples {
        b.extend(((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
    }
    AudioSource { bytes: b.into() }
}

/// Wind, a slow pad and a few birds, seamless at the loop point.
fn ambient() -> Vec<f32> {
    let n = (LOOP_SECS * RATE as f32) as usize;
    let mut rng = Rng(5);
    let fade = RATE as usize;
    let mut wind = Vec::with_capacity(n + fade);
    let (mut low, mut lower) = (0.0f32, 0.0f32);
    for _ in 0..n + fade {
        low += (rng.range(-1.0, 1.0) - low) * 0.06;
        lower += (low - lower) * 0.02;
        wind.push(low - lower);
    }
    // Whole cycles per loop keep every tone continuous at the seam.
    let tone = |hz: f32, t: f32| (TAU * (hz * LOOP_SECS).round() / LOOP_SECS * t).sin();
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = if i < fade {
                let k = i as f32 / fade as f32;
                wind[i] * k + wind[n + i] * (1.0 - k)
            } else {
                wind[i]
            };
            let gust = 0.65 + 0.35 * tone(1.0 / 8.0, t);
            let mut pad = 0.0;
            for (j, hz) in [130.81, 196.0, 261.63, 329.63, 440.0].iter().enumerate() {
                let swell = 0.5 + 0.5 * tone((j + 1) as f32 / LOOP_SECS, t);
                pad += (tone(*hz, t) + tone(hz * 1.003, t)) * swell / (j + 2) as f32;
            }
            w * gust * 0.55 + pad * 0.028
        })
        .collect();
    for bird in 0..9 {
        let start = ((bird as f32 * 2.6 + rng.range(0.0, 1.2)) * RATE as f32) as usize;
        let pitch = rng.range(2200.0, 3600.0);
        let volume = rng.range(0.012, 0.04);
        for chirp in 0..(2 + (rng.next() * 3.0) as usize) {
            let len = (0.09 * RATE as f32) as usize;
            let at = start + chirp * (len + 900);
            for i in 0..len {
                let k = i as f32 / len as f32;
                let hz = pitch * (1.0 + 0.25 * (k * 9.0).sin());
                let env = (k * std::f32::consts::PI).sin().powi(2);
                if let Some(s) = out.get_mut(at + i) {
                    *s += (TAU * hz * i as f32 / RATE as f32).sin() * env * volume;
                }
            }
        }
    }
    out
}

fn pluck(hz: f32) -> Vec<f32> {
    (0..(RATE as f32 * 0.9) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let env = (t * 200.0).min(1.0) * (-t * 6.0).exp();
            ((TAU * hz * t).sin() + 0.3 * (TAU * hz * 2.0 * t).sin()) * env * 0.16
        })
        .collect()
}

fn setup(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    commands.insert_resource(Sounds {
        ambient: assets.add(wav(&ambient())),
        // A pentatonic scale: rapid tapping never sounds wrong.
        pluck: [523.25, 587.33, 659.25, 783.99, 880.0].map(|hz| assets.add(wav(&pluck(hz)))),
        next: 0,
        started: false,
    });
}

/// Browsers only allow sound after a gesture, so the ambience starts with the first tap.
fn play(mut commands: Commands, mut sounds: ResMut<Sounds>, mut chimes: MessageReader<Chime>, game: Res<crate::Game>) {
    if chimes.read().count() == 0 {
        return;
    }
    if !sounds.started {
        sounds.started = true;
        commands.spawn((Ambient, AudioPlayer(sounds.ambient.clone()), PlaybackSettings::LOOP));
    }
    if !game.muted {
        sounds.next = (sounds.next + 2) % sounds.pluck.len();
        commands.spawn((
            AudioPlayer(sounds.pluck[sounds.next].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.7)),
        ));
    }
}

fn mute(game: Res<crate::Game>, mut sinks: Query<&mut AudioSink, With<Ambient>>) {
    for mut sink in &mut sinks {
        if game.muted { sink.mute() } else { sink.unmute() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambience_is_audible_and_loops_without_clipping_or_a_jump() {
        let a = ambient();
        let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.05..1.0).contains(&peak), "peak {peak}");
        assert!((a[0] - a[a.len() - 1]).abs() < 0.05);
    }
}
