//! Infinitree: grow a sprout into an impossibly large tree. Design: docs/GDD.md.

mod audio;
mod economy;
mod hud;
mod save;
mod scene;
mod tree;
mod world;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;

use economy::{CLICKS_PER_SEC_CAP, Economy};

const SAVE_EVERY_SECS: f64 = 5.0;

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
    pub played: f64,
    pub last_click: f32,
    taps: (f64, u32),
    seen_at: f64,
    saved_at: f64,
}

impl Game {
    fn load() -> Self {
        let now = save::now();
        let loaded = save::read().and_then(|t| save::decode(&t));
        let mut game = Self {
            economy: Economy::default(),
            seed: (now * 1000.0) as u64,
            muted: false,
            mobile: false,
            preview: false,
            welcome: 0.0,
            played: 0.0,
            last_click: -10.0,
            taps: (0.0, 0),
            seen_at: now,
            saved_at: now,
        };
        if let Some(s) = loaded {
            game.seed = s.seed;
            game.muted = s.muted;
            game.economy = s.economy;
            game.played = s.played;
            game.welcome = game.economy.away(now - s.at);
        }
        game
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
        Some(self.economy.click())
    }
}

/// Wall-clock time, so a hidden or sleeping tab is credited like any other absence.
fn earn(mut game: ResMut<Game>) {
    let now = save::now();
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
        save::store(&game);
    }
}

/// Smaller screens get a larger-looking HUD relative to the window.
fn fit_ui(window: Single<&Window>, mut scale: ResMut<UiScale>) {
    let s = (window.width().min(window.height()) / 700.0).clamp(0.75, 1.15);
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
        game.economy = Economy { essence: lifetime, lifetime, ..Default::default() };
        // Helpers from earlier stages have already joined.
        let stage = game.economy.stage();
        game.economy.helpers = economy::HELPERS.iter().filter(|h| h.stage < stage || game.economy.ended()).count();
        game.preview = true;
    }
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Infinitree".into(),
                        canvas: Some("#game".into()),
                        fit_canvas_to_parent: true,
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin { meta_check: AssetMetaCheck::Never, ..default() }),
        )
        .insert_resource(game)
        .add_plugins((scene::ScenePlugin, world::WorldPlugin, hud::HudPlugin, audio::AudioPlugin))
        .add_systems(Update, (earn, fit_ui))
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
}
