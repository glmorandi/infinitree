//! Infinitree: grow a sprout into an impossibly large tree. Design: docs/GDD.md.

mod audio;
mod economy;
mod feel;
mod finale;
mod hud;
mod menu;
mod moments;
mod quality;
mod save;
mod scene;
mod settings;
mod textures;
mod touch;
mod tree;
mod wind;
mod world;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::window::WindowResizeConstraints;

use economy::{CLICKS_PER_SEC_CAP, Economy};
use menu::{Menu, Screen};
use settings::{Device, Settings};
use std::collections::VecDeque;

const SAVE_EVERY_SECS: f64 = 5.0;
const TAP_WINDOW_SECS: f64 = 5.0;

#[derive(Resource)]
pub struct Game {
    pub economy: Economy,
    pub seed: u64,
    pub muted: bool,
    pub mobile: bool,
    /// Looking at a `?grow=` stage; nothing is saved.
    pub preview: bool,
    /// Essence credited for time away, announced once.
    pub welcome: f64,
    /// Growth before an absence that grew the tree; it grows back after Play.
    pub returned_from: Option<f64>,
    /// Something the player should know about their save.
    pub notice: Option<&'static str>,
    /// Counts restarts, so views know to forget the previous tree.
    pub generation: u32,
    pub played: f64,
    pub last_click: f32,
    taps: (f64, u32),
    recent_taps: VecDeque<f64>,
    seen_at: f64,
    saved_at: f64,
}

impl Game {
    fn load() -> Self {
        let now = save::now();
        let text = save::read();
        let loaded = text.as_deref().and_then(save::decode);
        let mut game = Self {
            economy: Economy::default(),
            seed: (now * 1000.0) as u64,
            muted: false,
            mobile: false,
            preview: false,
            welcome: 0.0,
            returned_from: None,
            notice: None,
            generation: 0,
            played: 0.0,
            last_click: -10.0,
            taps: (0.0, 0),
            recent_taps: VecDeque::new(),
            seen_at: now,
            saved_at: now,
        };
        if let Some(s) = loaded {
            game.seed = s.seed;
            game.muted = s.muted;
            game.economy = s.economy;
            game.played = s.played;
            let before = game.economy.growth();
            game.welcome = game.economy.away(now - s.at);
            game.returned_from = scene::returned_from(now - s.at, before, game.economy.growth());
        } else if let Some(text) = text {
            save::set_aside(&text);
            game.notice = Some("Your saved tree could not be read.\nA copy was kept; this is a new one.");
        }
        game
    }

    /// A new seed and nothing gathered; preferences stay.
    pub fn restart(&mut self) {
        let now = save::now();
        self.economy = Economy::default();
        self.seed = (now * 1000.0) as u64;
        self.played = 0.0;
        self.welcome = 0.0;
        self.returned_from = None;
        self.notice = None;
        self.generation += 1;
        self.taps = (0.0, 0);
        self.recent_taps.clear();
        self.seen_at = now;
        self.preview = false;
    }

    /// Plays from `lifetime` without saving, as `?grow=` does.
    pub fn preview_at(&mut self, lifetime: f64) {
        self.economy = Economy { essence: lifetime, lifetime, ..Default::default() };
        // Helpers from earlier stages have already joined.
        let stage = self.economy.stage();
        let ended = self.economy.ended();
        self.economy.helpers = economy::HELPERS.iter().filter(|h| h.stage < stage || ended).count();
        self.preview = true;
    }

    /// Returns the Essence gained, or nothing above the tap rate cap.
    pub fn tap(&mut self, now: f64) -> Option<f64> {
        if now - self.taps.0 >= 1.0 {
            self.taps = (now, 0);
        }
        if self.taps.1 >= CLICKS_PER_SEC_CAP {
            return None;
        }
        self.taps.1 += 1;
        self.recent_taps.push_back(now);
        self.recent_taps.retain(|&t| now - t < TAP_WINDOW_SECS);
        Some(self.economy.click())
    }

    /// Accepted taps per second over the last few seconds, for the time to the next stage.
    pub fn taps_per_sec(&self, now: f64) -> f64 {
        self.recent_taps.iter().filter(|&&t| now - t < TAP_WINDOW_SECS).count() as f64 / TAP_WINDOW_SECS
    }
}

/// Wall-clock time, so a hidden or sleeping tab is credited like any other absence.
fn earn(mut game: ResMut<Game>, menu: Res<Menu>) {
    let now = save::now();
    // Nothing grows while a menu is open, and nothing is owed for that time.
    if !menu.playing() {
        game.seen_at = now;
        return;
    }
    let gap = now - game.seen_at;
    game.seen_at = now;
    if gap > 5.0 {
        game.economy.away(gap);
    } else {
        game.economy.tick(gap);
        game.played += gap.max(0.0);
    }
    if now - game.saved_at >= SAVE_EVERY_SECS {
        game.saved_at = now;
        if !save::store(&game) {
            game.notice = Some("This browser is not keeping your progress.");
        }
    }
}

fn keep_settings(settings: Res<Settings>) {
    if settings.is_changed() && !settings.is_added() {
        save::store_settings(&settings.encode());
    }
}

/// The page shows its loading message until the first frames are on screen.
fn loaded(mut frames: Local<u32>) {
    if *frames > 4 {
        return;
    }
    *frames += 1;
    #[cfg(target_arch = "wasm32")]
    if *frames > 4
        && let Some(status) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("status"))
    {
        // The page fades it out.
        let _ = status.set_attribute("class", "gone");
    }
}

/// Smaller screens get a larger-looking HUD relative to the window.
fn fit_ui(window: Single<&Window>, settings: Res<Settings>, mut scale: ResMut<UiScale>) {
    let k = shrink(&settings);
    let (w, h) = (window.width() / k, window.height() / k);
    let chosen = (w.min(h) / 700.0).clamp(0.75, 1.15) * f32::from(settings.ui_size) / 100.0;
    // Never so large that the tallest menu leaves the screen.
    let s = chosen.min(h / 480.0).min(w / 360.0).max(0.5) * k;
    if scale.0 != s {
        scale.0 = s;
    }
}

fn is_mobile() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .is_some_and(|w| {
                let n = w.navigator();
                // iPadOS calls itself a Mac, but has a multi-touch screen.
                let ua = n.user_agent().unwrap_or_default();
                ["Mobi", "Android", "iPhone", "iPad"].iter().any(|k| ua.contains(k))
                    || (ua.contains("Macintosh") && n.max_touch_points() > 1)
            })
    }
    #[cfg(not(target_arch = "wasm32"))]
    false
}

fn cores() -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().map_or(8, |w| w.navigator().hardware_concurrency() as u32)
    }
    #[cfg(not(target_arch = "wasm32"))]
    8
}

fn pixel_ratio() -> f32 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().map_or(1.0, |w| w.device_pixel_ratio() as f32)
    }
    #[cfg(not(target_arch = "wasm32"))]
    1.0
}

/// Draws fewer pixels by laying the page out smaller and stretching it back to full size.
fn resize_canvas(settings: Res<Settings>, mut applied: Local<u8>) {
    if *applied == settings.resolution {
        return;
    }
    *applied = settings.resolution;
    #[cfg(target_arch = "wasm32")]
    apply_resolution(settings.resolution);
}

#[cfg(target_arch = "wasm32")]
fn apply_resolution(percent: u8) {
    let Some(main) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector("main").ok()?) else { return };
    let k = f32::from(percent) / 100.0;
    let style = format!("width:{0}%;height:{0}%;transform:scale({1});transform-origin:0 0", k * 100.0, 1.0 / k);
    if main.set_attribute("style", &style).is_err() {
        bevy::log::warn!("the resolution could not be changed");
    }
}

/// How much smaller than the screen the canvas is laid out.
fn shrink(settings: &Settings) -> f32 {
    if cfg!(target_arch = "wasm32") { f32::from(settings.resolution) / 100.0 } else { 1.0 }
}

/// `?grow=<lifetime Essence>` previews a later stage without touching the save.
/// Debug builds only, so the published game has no cheat.
#[cfg(all(debug_assertions, target_arch = "wasm32"))]
fn preview() -> Option<f64> {
    let query = web_sys::window()?.location().search().ok()?;
    query.strip_prefix("?grow=")?.parse().ok()
}

fn main() {
    let mut game = Game::load();
    game.mobile = is_mobile();
    #[cfg(all(debug_assertions, target_arch = "wasm32"))]
    if let Some(lifetime) = preview() {
        game.preview_at(lifetime);
        game.returned_from = None;
    }
    let device = Device { mobile: game.mobile, cores: cores(), pixel_ratio: pixel_ratio() };
    let settings = save::read_settings().map_or_else(|| Settings::new(device), |t| Settings::decode(&t, device));
    let menu = Menu::new(if game.preview { Screen::Playing } else { Screen::Title });
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Infinitree".into(),
                        canvas: Some("#game".into()),
                        fit_canvas_to_parent: true,
                        // The default minimum (180 px) is wider than a small phone's reduced canvas.
                        resize_constraints: WindowResizeConstraints { min_width: 1.0, min_height: 1.0, ..default() },
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin { meta_check: AssetMetaCheck::Never, ..default() }),
        )
        .insert_resource(game)
        .insert_resource(settings)
        .insert_resource(device)
        .insert_resource(menu)
        .add_plugins((scene::ScenePlugin, world::WorldPlugin, hud::HudPlugin, audio::AudioPlugin, menu::MenuPlugin, feel::FeelPlugin, quality::QualityPlugin, wind::WindPlugin, finale::FinalePlugin, moments::MomentsPlugin))
        .add_systems(Update, (earn, fit_ui, keep_settings, loaded, resize_canvas))

        .run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_are_capped_per_second() {
        let mut game = Game::load();
        game.economy = Economy::default();
        let accepted = (0..50).filter(|_| game.tap(100.0).is_some()).count();
        assert_eq!(accepted as u32, CLICKS_PER_SEC_CAP);
        assert!(game.tap(101.0).is_some());
    }

    #[test]
    fn taps_per_sec_averages_the_last_five_seconds() {
        let mut game = Game::load();
        game.economy = Economy::default();
        for _ in 0..10 {
            game.tap(100.0);
        }
        assert_eq!(game.taps_per_sec(104.9), 2.0);
        assert_eq!(game.taps_per_sec(105.0), 0.0);
    }
}
