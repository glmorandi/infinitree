//! Progress in the browser's localStorage (a file when run natively).

use crate::economy::{Economy, HELPERS, UPGRADES};

const KEY: &str = "infinitree.save";
const SETTINGS_KEY: &str = "infinitree.settings";
const VERSION: &str = "2";

#[derive(Debug, PartialEq)]
pub struct Save {
    pub seed: u64,
    pub economy: Economy,
    /// Unix seconds, for the away-time catch-up.
    pub at: f64,
    pub muted: bool,
    /// Seconds the game has been open.
    pub played: f64,
}

pub fn encode(s: &Save) -> String {
    let e = &s.economy;
    let levels = e.levels.map(|l| l.to_string()).join(",");
    let muted = u8::from(s.muted);
    format!("{VERSION};{};{};{};{levels};{};{muted};{};{}", s.seed, e.essence, e.lifetime, s.at, e.helpers, s.played)
}

/// Storage is user-editable, so anything malformed is rejected. Version 1 had no helpers or play time.
pub fn decode(text: &str) -> Option<Save> {
    let mut f = text.trim().split(';');
    let version = f.next()?;
    if version != VERSION && version != "1" {
        return None;
    }
    let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
    let seed = f.next()?.parse().ok()?;
    let essence = number(f.next()?)?;
    let lifetime = number(f.next()?)?;
    let mut levels = [0; 6];
    let mut parts = f.next()?.split(',');
    for (i, level) in levels.iter_mut().enumerate() {
        *level = parts.next()?.parse::<u32>().ok()?.min(UPGRADES[i].max);
    }
    let at = number(f.next()?)?;
    let muted = f.next()? == "1";
    let (mut helpers, mut played) = (0, 0.0);
    if version == VERSION {
        helpers = f.next()?.parse::<usize>().ok()?.min(HELPERS.len());
        played = number(f.next()?)?;
    }
    Some(Save { seed, economy: Economy { essence, lifetime, levels, helpers }, at, muted, played })
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn read_key(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

#[cfg(target_arch = "wasm32")]
fn write_key(key: &str, text: &str) -> bool {
    storage().is_some_and(|s| s.set_item(key, text).is_ok())
}

#[cfg(target_arch = "wasm32")]
pub fn now() -> f64 {
    js_sys::Date::now() / 1000.0
}

#[cfg(not(target_arch = "wasm32"))]
fn read_key(key: &str) -> Option<String> {
    std::fs::read_to_string(format!("target/{key}")).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn write_key(key: &str, text: &str) -> bool {
    std::fs::write(format!("target/{key}"), text).is_ok()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub fn read() -> Option<String> {
    read_key(KEY)
}

/// Keeps an unreadable save aside, so starting over does not destroy it.
pub fn set_aside(text: &str) {
    write_key(&format!("{KEY}.unreadable"), text);
}

pub fn read_settings() -> Option<String> {
    read_key(SETTINGS_KEY)
}

pub fn store_settings(text: &str) {
    write_key(SETTINGS_KEY, text);
}

/// False when the browser refused to keep the progress.
pub fn store(game: &crate::Game) -> bool {
    if game.preview {
        return true;
    }
    write_key(KEY, &encode(&Save { seed: game.seed, economy: game.economy.clone(), at: now(), muted: game.muted, played: game.played }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_survives_a_round_trip() {
        let s = Save {
            seed: 42,
            economy: Economy { essence: 12.5, lifetime: 9e6, levels: [20, 25, 3, 0, 0, 0], helpers: 4 },
            at: 1.8e9,
            muted: true,
            played: 90.0,
        };
        assert_eq!(decode(&encode(&s)), Some(s));
    }

    #[test]
    fn tampered_saves_are_rejected_or_clamped() {
        for bad in ["", "3;1;1;1;0,0,0,0,0,0;1;0", "2;1;1;1;0,0,0,0,0,0;1;0", "1;1;NaN;1;0,0,0,0,0,0;1;0", "1;1;1;-5;0,0,0,0,0,0;1;0", "1;1;1;1;0,0;1;0"] {
            assert_eq!(decode(bad), None, "{bad}");
        }
        assert_eq!(decode("1;1;1;1;999,0,0,0,0,0;1;0").map(|s| s.economy.levels[0]), Some(30));
        assert_eq!(decode("2;1;1;1;0,0,0,0,0,0;1;0;99;5").map(|s| s.economy.helpers), Some(10));
    }
}
