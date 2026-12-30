//! Ambient sound synthesised at start-up, so there are no files to download.

use bevy::audio::Volume;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;

use crate::Game;
use crate::economy::HELPERS;
use crate::menu::{Menu, Screen};
use crate::settings::Settings;
use crate::tree::Rng;

const RATE: u32 = 22_050;
const LOOP_SECS: f32 = 24.0;
const LAYER_SECS: [f32; 4] = [24.0, 31.0, 37.0, 41.0];
/// Every chord tone is from C major pentatonic, so any mix of layers is consonant.
const LAYER_PITCHES: [[f32; 5]; 4] = [
    [130.81, 196.0, 261.63, 329.63, 440.0],
    [146.83, 220.0, 293.66, 392.0, 587.33],
    [97.99, 164.81, 261.63, 392.0, 659.25],
    [110.0, 146.83, 329.63, 523.25, 783.99],
];
/// Layers fade in and out over this many seconds.
const FADE: f32 = 8.0;
/// Nature-only rest, in seconds, between a layer leaving and the next one entering.
const REST: (f32, f32) = (20.0, 40.0);
/// Longest step a helper's clock takes in one frame, so a hidden tab does not ring every helper at once.
const MAX_CHIME_STEP: f32 = 0.5;
/// Helper chimes stay under the sound effects, so a few of them never drown the taps.
const HELPER_VOLUME: f32 = 0.4;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Resource)]
pub struct Sounds {
    layers: [Handle<AudioSource>; 4],
    nature: Handle<AudioSource>,
    pluck: [Handle<AudioSource>; 5],
    bell: Handle<AudioSource>,
    buy: Handle<AudioSource>,
    milestone: Handle<AudioSource>,
    menu: Handle<AudioSource>,
    next: usize,
    started: bool,
}

#[derive(Component)]
struct Looping {
    is_music: bool,
    layer: Option<usize>,
    gain: f32,
}

/// Which music layer is due, and when it may enter after the stage changes.
#[derive(Resource)]
struct Score {
    stage: usize,
    next: Option<usize>,
    audible: Option<usize>,
    wait: f32,
    chimes: [f32; HELPERS.len()],
    rng: Rng,
}

#[derive(Component)]
struct Effect;

/// A sound to play, in rising order of importance.
#[derive(Message, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chime {
    Menu,
    Tap,
    Bell,
    Buy,
    Milestone,
}

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Chime>()
            .add_systems(Startup, setup)
            .add_systems(Update, (start_loops, play, arrange, helper_chimes, mix));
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

fn loop_len() -> usize {
    (LOOP_SECS * RATE as f32) as usize
}

/// Whole cycles per loop keep every tone continuous at the seam.
fn tone(hz: f32, t: f32, secs: f32) -> f32 {
    (TAU * (hz * secs).round() / secs * t).sin()
}

/// A slow pad whose chord tones swell at their own pace.
fn pad(hzs: &[f32], secs: f32) -> Vec<f32> {
    (0..(secs * RATE as f32) as usize)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let mut out = 0.0;
            for (j, hz) in hzs.iter().enumerate() {
                let swell = 0.5 + 0.5 * tone((j + 1) as f32 / secs, t, secs);
                out += (tone(*hz, t, secs) + tone(hz * 1.003, t, secs)) * swell / (j + 2) as f32;
            }
            out * 0.05
        })
        .collect()
}

/// Wind and a few birds.
fn nature() -> Vec<f32> {
    let n = loop_len();
    let mut rng = Rng(5);
    let fade = RATE as usize;
    let mut wind = Vec::with_capacity(n + fade);
    let (mut low, mut lower) = (0.0f32, 0.0f32);
    for _ in 0..n + fade {
        low += (rng.range(-1.0, 1.0) - low) * 0.06;
        lower += (low - lower) * 0.02;
        wind.push(low - lower);
    }
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let w = if i < fade {
                let k = i as f32 / fade as f32;
                wind[i] * k + wind[n + i] * (1.0 - k)
            } else {
                wind[i]
            };
            w * (0.65 + 0.35 * tone(1.0 / 8.0, i as f32 / RATE as f32, LOOP_SECS)) * 0.7
        })
        .collect();
    for bird in 0..9 {
        let start = ((bird as f32 * 2.6 + rng.range(0.0, 1.2)) * RATE as f32) as usize;
        let pitch = rng.range(2200.0, 3600.0);
        let volume = rng.range(0.015, 0.05);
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

/// Soft struck notes, `gap` seconds apart.
fn notes(pitches: &[f32], gap: f32, decay: f32) -> Vec<f32> {
    let ring = 4.0 / decay;
    let len = ((gap * (pitches.len() - 1) as f32 + ring) * RATE as f32) as usize;
    let mut out = vec![0.0; len];
    for (n, hz) in pitches.iter().enumerate() {
        let from = (n as f32 * gap * RATE as f32) as usize;
        for (i, s) in out.iter_mut().skip(from).enumerate() {
            let t = i as f32 / RATE as f32;
            let env = (t * 200.0).min(1.0) * (-t * decay).exp();
            *s += ((TAU * hz * t).sin() + 0.3 * (TAU * hz * 2.0 * t).sin()) * env * 0.16;
        }
    }
    out
}

fn setup(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    commands.insert_resource(Sounds {
        layers: std::array::from_fn(|k| assets.add(wav(&pad(&LAYER_PITCHES[k], LAYER_SECS[k])))),
        nature: assets.add(wav(&nature())),
        // A pentatonic scale: rapid tapping never sounds wrong.
        pluck: [523.25, 587.33, 659.25, 783.99, 880.0].map(|hz| assets.add(wav(&notes(&[hz], 0.0, 6.0)))),
        bell: assets.add(wav(&notes(&[1046.5, 1568.0], 0.05, 4.0))),
        buy: assets.add(wav(&notes(&[659.25, 987.77], 0.09, 5.0))),
        milestone: assets.add(wav(&notes(&[523.25, 659.25, 783.99, 1046.5], 0.16, 2.5))),
        menu: assets.add(wav(&notes(&[392.0], 0.0, 18.0))),
        next: 0,
        started: false,
    });
    commands.insert_resource(Score::new(11));
}

/// Loudness of one channel after the master volume and the mute switch.
fn level(game: &Game, settings: &Settings, channel: u8) -> f32 {
    if game.muted { 0.0 } else { f32::from(settings.master) * f32::from(channel) / 100.0 }
}

/// Browsers only allow sound after a gesture, and not every gesture makes a chime, so any press starts the loops.
fn start_loops(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    mut keys: MessageReader<KeyboardInput>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut touches: MessageReader<TouchInput>,
) {
    let key = keys.read().any(|k| k.state.is_pressed());
    let button = buttons.read().any(|b| b.state.is_pressed());
    let touch = touches.read().any(|t| t.phase == TouchPhase::Started);
    if sounds.started || !(key || button || touch) {
        return;
    }
    sounds.started = true;
    // Silent at first; `arrange` and `mix` bring them in.
    let silent = || PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0));
    for (k, source) in sounds.layers.clone().into_iter().enumerate() {
        commands.spawn((Looping { is_music: true, layer: Some(k), gain: 0.0 }, AudioPlayer(source), silent()));
    }
    commands.spawn((Looping { is_music: false, layer: None, gain: 1.0 }, AudioPlayer(sounds.nature.clone()), silent()));
}

fn layer_for(stage: usize) -> Option<usize> {
    (2..=5).contains(&stage).then(|| stage - 2)
}

impl Score {
    fn new(seed: u64) -> Self {
        let chimes = std::array::from_fn(|helper| Rng(helper as u64 + 1).range(REST.0, REST.1));
        Self { stage: 0, next: None, audible: None, wait: 0.0, chimes, rng: Rng(seed) }
    }

    /// Whether a helper chimes this frame. Each chime is followed by a 20 to 40 s rest.
    fn chime_due(&mut self, helper: usize, dt: f32) -> bool {
        self.chimes[helper] -= dt.min(MAX_CHIME_STEP);
        if self.chimes[helper] > 0.0 {
            return false;
        }
        self.chimes[helper] = self.rng.range(REST.0, REST.1);
        true
    }

    /// The layer that is fully audible now. A stage change fades the old layer out, then rests before the new one.
    /// A stage that releases nothing keeps the current layer, except stage 1, which a restart returns to.
    fn layers(&mut self, stage: usize, dt: f32) -> Option<usize> {
        if stage != self.stage {
            self.stage = stage;
            if let Some(layer) = layer_for(stage) {
                self.audible = None;
                self.next = Some(layer);
                self.wait = FADE + self.rng.range(REST.0, REST.1);
            } else if stage == 1 {
                self.audible = None;
                self.next = None;
            }
        }
        if self.next.is_some() {
            self.wait -= dt;
            if self.wait <= 0.0 {
                self.audible = self.next.take();
            }
        }
        self.audible
    }
}

/// Moves a layer's gain toward its target, so every fade takes `FADE` seconds.
fn ramp(gain: f32, target: f32, dt: f32) -> f32 {
    let step = dt / FADE;
    if (target - gain).abs() <= step { target } else { gain + step * (target - gain).signum() }
}

/// Each joined helper sounds its own note of the pentatonic scale, now and then.
fn helper_chimes(
    mut commands: Commands,
    mut score: ResMut<Score>,
    sounds: Res<Sounds>,
    game: Res<Game>,
    settings: Res<Settings>,
    time: Res<Time<Real>>,
) {
    let loud = level(&game, &settings, settings.effects) * HELPER_VOLUME;
    for helper in 0..game.economy.helpers {
        if score.chime_due(helper, time.delta_secs()) && loud > 0.0 {
            let source = sounds.pluck[helper % sounds.pluck.len()].clone();
            commands.spawn((Effect, AudioPlayer(source), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loud))));
        }
    }
}

fn arrange(game: Res<Game>, mut score: ResMut<Score>, time: Res<Time<Real>>, mut loops: Query<&mut Looping>) {
    let dt = time.delta_secs();
    let audible = score.layers(game.economy.stage(), dt);
    for mut looping in &mut loops {
        if let Some(layer) = looping.layer {
            let target = if audible == Some(layer) { 1.0 } else { 0.0 };
            looping.gain = ramp(looping.gain, target, dt);
        }
    }
}

fn play(
    mut commands: Commands,
    mut sounds: ResMut<Sounds>,
    mut chimes: MessageReader<Chime>,
    game: Res<Game>,
    settings: Res<Settings>,
    ringing: Query<(), With<Effect>>,
) {
    let mut wanted = None;
    for chime in chimes.read() {
        // A milestone or a purchase outranks a tap made in the same frame.
        wanted = wanted.max(Some(*chime));
    }
    let Some(chime) = wanted else { return };
    let loud = level(&game, &settings, settings.effects);
    // Fast tapping must not stack into noise.
    if loud == 0.0 || (matches!(chime, Chime::Tap | Chime::Bell) && ringing.iter().count() >= 5) {
        return;
    }
    let source = match chime {
        Chime::Menu => sounds.menu.clone(),
        Chime::Tap => {
            sounds.next = (sounds.next + 2) % sounds.pluck.len();
            sounds.pluck[sounds.next].clone()
        }
        Chime::Bell => sounds.bell.clone(),
        Chime::Buy => sounds.buy.clone(),
        Chime::Milestone => sounds.milestone.clone(),
    };
    commands.spawn((Effect, AudioPlayer(source), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(loud))));
}

/// Loops glide to their volume, and soften while the game is paused.
fn mix(
    game: Res<Game>,
    settings: Res<Settings>,
    menu: Res<Menu>,
    time: Res<Time<Real>>,
    mut sinks: Query<(&Looping, &mut AudioSink)>,
) {
    let duck = if menu.screen == Screen::Paused { 0.5 } else { 1.0 };
    for (looping, mut sink) in &mut sinks {
        let channel = if looping.is_music { settings.music } else { settings.ambient };
        let wanted = level(&game, &settings, channel) * duck * looping.gain;
        let now = sink.volume().to_linear();
        if now != wanted {
            sink.set_volume(Volume::Linear(glide(now, wanted, time.delta_secs())));
        }
    }
}

fn glide(now: f32, wanted: f32, dt: f32) -> f32 {
    // Muting is immediate: silence asked for should not linger.
    if wanted == 0.0 || (wanted - now).abs() < 0.005 {
        return wanted;
    }
    now + (wanted - now) * (dt * 2.5).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;

    #[test]
    fn each_stage_from_two_to_five_releases_one_layer() {
        let released: Vec<_> = (1..=6).map(layer_for).collect();
        assert_eq!(released, [None, Some(0), Some(1), Some(2), Some(3), None]);
    }

    #[test]
    fn a_layer_fades_in_and_out_over_eight_seconds() {
        let mut gain = 0.0;
        for _ in 0..7 {
            gain = ramp(gain, 1.0, 1.0);
        }
        assert!((gain - 0.875).abs() < 1e-5, "gain {gain}");
        assert_eq!(ramp(gain, 1.0, 1.0), 1.0);
        for _ in 0..8 {
            gain = ramp(gain, 0.0, 1.0);
        }
        assert_eq!(gain, 0.0);
    }

    /// Seconds of silence, in one-second steps, before a layer is audible, and which layer it is.
    fn first_heard(score: &mut Score, stage: usize) -> (usize, usize) {
        (1..=100).find_map(|t| score.layers(stage, 1.0).map(|layer| (t, layer))).expect("a layer enters")
    }

    #[test]
    fn a_stage_change_fades_out_then_rests_before_the_next_layer() {
        let mut score = Score::new(3);
        score.layers(2, 0.0);
        let (silence, layer) = first_heard(&mut score, 2);
        assert_eq!(layer, 0);
        assert!((28..=48).contains(&silence), "silence {silence}");
        assert_eq!(score.layers(3, 0.0), None);
        let (silence, layer) = first_heard(&mut score, 3);
        assert_eq!(layer, 1);
        assert!((28..=48).contains(&silence), "silence {silence}");
    }

    #[test]
    fn a_helper_chimes_then_rests_20_to_40_seconds() {
        let mut score = Score::new(5);
        let first = (1..=200).find(|_| score.chime_due(0, 0.5)).expect("the helper chimes") as f32 * 0.5;
        assert!((20.0..=40.0).contains(&first), "first {first}");
        let rest = (1..=200).find(|_| score.chime_due(0, 0.5)).expect("the helper chimes again") as f32 * 0.5;
        assert!((20.0..=40.0).contains(&rest), "rest {rest}");
    }

    #[test]
    fn helpers_joined_together_do_not_all_chime_on_one_frame() {
        let mut score = Score::new(5);
        let frame = 1.0 / 60.0;
        let busiest = (0..2400).map(|_| (0..HELPERS.len()).filter(|&h| score.chime_due(h, frame)).count()).max();
        assert!(busiest.unwrap() <= 2, "busiest frame {busiest:?}");
    }

    #[test]
    fn a_long_frame_after_a_hidden_tab_does_not_ring_every_helper() {
        let mut score = Score::new(5);
        let rang = (0..HELPERS.len()).filter(|&h| score.chime_due(h, 600.0)).count();
        assert_eq!(rang, 0);
    }

    #[test]
    fn the_last_layer_plays_on_through_the_last_stage() {
        let mut score = Score::new(3);
        score.layers(5, 0.0);
        assert_eq!(first_heard(&mut score, 5).1, 3);
        assert!((0..100).all(|_| score.layers(6, 1.0) == Some(3)));
    }

    #[test]
    fn a_restart_to_the_first_stage_silences_the_last_layer() {
        let mut score = Score::new(3);
        score.layers(5, 0.0);
        first_heard(&mut score, 5);
        score.layers(6, 0.0);
        assert_eq!(score.layers(1, 0.0), None);
        assert!((0..100).all(|_| score.layers(1, 1.0).is_none()));
    }

    #[test]
    fn layers_last_24_31_37_and_41_seconds() {
        let seconds: Vec<usize> = LAYER_PITCHES.iter().zip(LAYER_SECS).map(|(hzs, secs)| pad(hzs, secs).len() / RATE as usize).collect();
        assert_eq!(seconds, [24, 31, 37, 41]);
    }

    #[test]
    fn loops_are_audible_and_seamless_without_clipping() {
        let loops = LAYER_PITCHES.iter().zip(LAYER_SECS).map(|(hzs, secs)| pad(hzs, secs)).chain([nature()]);
        for a in loops {
            let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((0.05..1.0).contains(&peak), "peak {peak}");
            assert!((a[0] - a[a.len() - 1]).abs() < 0.05);
        }
    }

    fn gesture_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<AudioSource>>()
            .add_message::<KeyboardInput>()
            .add_message::<MouseButtonInput>()
            .add_message::<TouchInput>()
            .add_systems(Startup, setup)
            .add_systems(Update, start_loops);
        app.update();
        app
    }

    fn loop_count(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&Looping>().iter(world).count()
    }

    #[test]
    fn a_press_starts_the_loops_once_even_without_a_chime() {
        let mut app = gesture_app();
        assert_eq!(loop_count(&mut app), 0);
        app.world_mut().write_message(MouseButtonInput { button: MouseButton::Left, state: ButtonState::Pressed, window: Entity::PLACEHOLDER });
        app.update();
        assert_eq!(loop_count(&mut app), 5);
        app.world_mut().write_message(MouseButtonInput { button: MouseButton::Left, state: ButtonState::Pressed, window: Entity::PLACEHOLDER });
        app.update();
        assert_eq!(loop_count(&mut app), 5);
    }

    #[test]
    fn a_touch_starts_the_loops() {
        let mut app = gesture_app();
        app.world_mut().write_message(TouchInput { phase: TouchPhase::Started, position: Vec2::ZERO, window: Entity::PLACEHOLDER, force: None, id: 1 });
        app.update();
        assert_eq!(loop_count(&mut app), 5);
    }

    #[test]
    fn volume_glides_to_its_target_and_mutes_at_once() {
        let mut v = 0.0;
        for _ in 0..200 {
            let next = glide(v, 0.5, 1.0 / 60.0);
            assert!(next >= v && next <= 0.5);
            v = next;
        }
        assert_eq!(v, 0.5);
        assert_eq!(glide(0.5, 0.0, 1.0 / 60.0), 0.0);
    }
}
