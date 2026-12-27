//! Player preferences: what they are, how they change and how they are stored.

use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Medium,
    High,
    /// Picks a preset for the device and lowers it if frames are slow.
    Auto,
}

const CHOICES: [Quality; 4] = [Quality::Auto, Quality::Low, Quality::Medium, Quality::High];

/// What is known about the machine before the first frame.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Device {
    pub mobile: bool,
    pub cores: u32,
    pub pixel_ratio: f32,
}

impl Device {
    #[cfg(test)]
    pub const DESKTOP: Self = Self { mobile: false, cores: 8, pixel_ratio: 1.0 };

    /// The preset to start from.
    fn tier(self) -> Quality {
        match (self.mobile, self.cores <= 4) {
            (true, true) => Quality::Low,
            (true, false) | (false, true) => Quality::Medium,
            (false, false) => Quality::High,
        }
    }

    /// Percent of the screen's own pixels to draw: dense screens do not need them all.
    fn resolution(self, level: Quality) -> u8 {
        let most: f32 = match level {
            Quality::Low => 1.25,
            Quality::Medium => 1.5,
            _ if self.mobile => 2.0,
            _ => 1.6,
        };
        (((most / self.pixel_ratio) * 10.0).round() * 10.0).clamp(40.0, 100.0) as u8
    }
}

/// The actions that can be remapped, in the order of `Settings::keys`.
pub const ACTIONS: [&str; 3] = ["Nurture the tree", "Admire (hide menus)", "Pause"];
pub const TAP: usize = 0;
pub const ADMIRE: usize = 1;
pub const PAUSE: usize = 2;

/// Keys a binding may use. Arrows and Tab stay free for moving through menus.
pub const KEYS: [(KeyCode, &str); 39] = {
    use KeyCode as K;
    [
        (K::Space, "Space"), (K::Enter, "Enter"), (K::Escape, "Esc"),
        (K::KeyA, "A"), (K::KeyB, "B"), (K::KeyC, "C"), (K::KeyD, "D"), (K::KeyE, "E"), (K::KeyF, "F"), (K::KeyG, "G"),
        (K::KeyH, "H"), (K::KeyI, "I"), (K::KeyJ, "J"), (K::KeyK, "K"), (K::KeyL, "L"), (K::KeyM, "M"), (K::KeyN, "N"),
        (K::KeyO, "O"), (K::KeyP, "P"), (K::KeyQ, "Q"), (K::KeyR, "R"), (K::KeyS, "S"), (K::KeyT, "T"), (K::KeyU, "U"),
        (K::KeyV, "V"), (K::KeyW, "W"), (K::KeyX, "X"), (K::KeyY, "Y"), (K::KeyZ, "Z"),
        (K::Digit0, "0"), (K::Digit1, "1"), (K::Digit2, "2"), (K::Digit3, "3"), (K::Digit4, "4"),
        (K::Digit5, "5"), (K::Digit6, "6"), (K::Digit7, "7"), (K::Digit8, "8"), (K::Digit9, "9"),
    ]
};

pub fn key_name(key: KeyCode) -> &'static str {
    KEYS.iter().find(|k| k.0 == key).map_or("?", |k| k.1)
}

/// One adjustable line of the settings menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Quality,
    Resolution,
    Shadows,
    Detail,
    Master,
    Music,
    Effects,
    Ambient,
    Zoom,
    Sway,
    DayCycle,
    UiSize,
    Contrast,
    ReduceMotion,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::Quality => "Quality",
            Self::Resolution => "Resolution",
            Self::Shadows => "Shadows",
            Self::Detail => "Surface detail",
            Self::Master => "Master volume",
            Self::Music => "Music",
            Self::Effects => "Sound effects",
            Self::Ambient => "Nature sounds",
            Self::Zoom => "Camera distance",
            Self::Sway => "Camera sway",
            Self::DayCycle => "Day and night",
            Self::UiSize => "Interface size",
            Self::Contrast => "Stronger text backing",
            Self::ReduceMotion => "Reduce motion",
        }
    }
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Settings {
    pub quality: Quality,
    /// The preset in force: `quality`, or what `Auto` settled on.
    pub level: Quality,
    /// Percent of the screen's pixels that are drawn.
    pub resolution: u8,
    pub shadows: bool,
    /// Normal maps on bark, ground and rock.
    pub detail: bool,
    /// Volumes in tenths.
    pub master: u8,
    pub music: u8,
    pub effects: u8,
    pub ambient: u8,
    /// Percent of the usual camera distance.
    pub zoom: u8,
    pub sway: bool,
    pub day_cycle: bool,
    /// Percent of the usual interface size.
    pub ui_size: u8,
    pub contrast: bool,
    pub reduce_motion: bool,
    pub keys: [KeyCode; 3],
}

impl Settings {
    pub fn new(device: Device) -> Self {
        let mut s = Self {
            quality: Quality::Auto,
            level: Quality::High,
            resolution: 100,
            shadows: true,
            detail: true,
            master: 8,
            music: 7,
            effects: 7,
            ambient: 7,
            zoom: 100,
            sway: true,
            day_cycle: true,
            ui_size: 100,
            contrast: false,
            reduce_motion: false,
            keys: [KeyCode::Space, KeyCode::KeyH, KeyCode::Escape],
        };
        s.choose(Quality::Auto, device);
        s
    }

    fn choose(&mut self, quality: Quality, device: Device) {
        self.quality = quality;
        self.preset(if quality == Quality::Auto { device.tier() } else { quality }, device);
    }

    /// A preset also moves the switches it covers.
    fn preset(&mut self, level: Quality, device: Device) {
        self.level = level;
        self.shadows = level == Quality::High;
        self.detail = level != Quality::Low;
        self.resolution = device.resolution(level);
    }

    /// Multisampling costs about a third of the frame on a dense screen, where edges are fine without it.
    pub fn smooth_edges(&self, device: Device) -> bool {
        self.level != Quality::Low && device.pixel_ratio * f32::from(self.resolution) / 100.0 < 1.5
    }

    /// One preset lighter, staying automatic.
    pub fn step_down(&mut self, device: Device) {
        let lighter = if self.level == Quality::High { Quality::Medium } else { Quality::Low };
        self.preset(lighter, device);
    }

    /// Touching a single switch keeps the preset in force as a manual choice.
    fn manual(&mut self) {
        self.quality = self.level;
    }

    pub fn value(&self, field: Field) -> String {
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        match field {
            Field::Quality if self.quality == Quality::Auto => format!("Auto: {:?}", self.level),
            Field::Quality => format!("{:?}", self.quality),
            Field::Resolution => format!("{}%", self.resolution),
            Field::Shadows => on(self.shadows),
            Field::Detail => on(self.detail),
            Field::Master => format!("{}%", self.master * 10),
            Field::Music => format!("{}%", self.music * 10),
            Field::Effects => format!("{}%", self.effects * 10),
            Field::Ambient => format!("{}%", self.ambient * 10),
            Field::Zoom => format!("{}%", self.zoom),
            Field::Sway => on(self.sway),
            Field::DayCycle => on(self.day_cycle),
            Field::UiSize => format!("{}%", self.ui_size),
            Field::Contrast => on(self.contrast),
            Field::ReduceMotion => on(self.reduce_motion),
        }
    }

    /// Moves a field one step down (`-1`) or up (`1`). Switches flip either way.
    pub fn change(&mut self, field: Field, step: i8, device: Device) {
        let volume = |v: u8| v.saturating_add_signed(step).min(10);
        let percent = |v: u8, lo: u8, hi: u8| v.saturating_add_signed(step * 10).clamp(lo, hi);
        match field {
            Field::Quality => {
                let i = CHOICES.iter().position(|&q| q == self.quality).unwrap_or(0) as i8;
                self.choose(CHOICES[(i + step).clamp(0, 3) as usize], device);
            }
            Field::Resolution => {
                self.manual();
                self.resolution = percent(self.resolution, 40, 100);
            }
            Field::Shadows => {
                self.manual();
                self.shadows = !self.shadows;
            }
            Field::Detail => {
                self.manual();
                self.detail = !self.detail;
            }
            Field::Master => self.master = volume(self.master),
            Field::Music => self.music = volume(self.music),
            Field::Effects => self.effects = volume(self.effects),
            Field::Ambient => self.ambient = volume(self.ambient),
            Field::Zoom => self.zoom = percent(self.zoom, 80, 130),
            Field::Sway => self.sway = !self.sway,
            Field::DayCycle => self.day_cycle = !self.day_cycle,
            Field::UiSize => self.ui_size = percent(self.ui_size, 80, 140),
            Field::Contrast => self.contrast = !self.contrast,
            Field::ReduceMotion => self.reduce_motion = !self.reduce_motion,
        }
    }

    /// Binds a key; whoever held it takes the old one, so no two actions share a key.
    pub fn bind(&mut self, action: usize, key: KeyCode) -> bool {
        if !KEYS.iter().any(|k| k.0 == key) {
            return false;
        }
        if let Some(other) = self.keys.iter().position(|&k| k == key) {
            self.keys[other] = self.keys[action];
        }
        self.keys[action] = key;
        true
    }

    pub fn encode(&self) -> String {
        let b = u8::from;
        let q = self.quality as u8;
        let (level, res) = (self.level as u8, self.resolution);
        let [tap, admire, pause] = self.keys.map(key_name);
        format!(
            "quality={q};level={level};res={res};shadows={};detail={};master={};music={};effects={};ambient={};zoom={};sway={};day={};ui={};contrast={};still={};tap={tap};admire={admire};pause={pause}",
            b(self.shadows), b(self.detail), self.master, self.music, self.effects, self.ambient, self.zoom,
            b(self.sway), b(self.day_cycle), self.ui_size, b(self.contrast), b(self.reduce_motion),
        )
    }

    /// Storage is user-editable: anything unknown or out of range keeps its default.
    pub fn decode(text: &str, device: Device) -> Self {
        let mut s = Self::new(device);
        let preset = |value: &str| value.parse::<u8>().ok().and_then(|q| CHOICES.into_iter().find(|&c| c as u8 == q));
        // The choice first: it sets the switches that the other entries then restore.
        let stored = |name: &str| text.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0 == name).and_then(|p| preset(p.1));
        if let Some(quality) = stored("quality") {
            s.choose(quality, device);
        }
        if let Some(level) = stored("level").filter(|&l| l != Quality::Auto && s.quality == Quality::Auto) {
            s.preset(level, device);
        }
        for (name, value) in text.split(';').filter_map(|p| p.split_once('=')) {
            let flag = || match value {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            };
            let within = |lo: u8, hi: u8| value.parse::<u8>().ok().map(|v| v.clamp(lo, hi));
            let key = KEYS.iter().find(|k| k.1 == value).map(|k| k.0);
            match name {
                "res" => s.resolution = within(40, 100).unwrap_or(s.resolution),
                "shadows" => s.shadows = flag().unwrap_or(s.shadows),
                "detail" => s.detail = flag().unwrap_or(s.detail),
                "master" => s.master = within(0, 10).unwrap_or(s.master),
                "music" => s.music = within(0, 10).unwrap_or(s.music),
                "effects" => s.effects = within(0, 10).unwrap_or(s.effects),
                "ambient" => s.ambient = within(0, 10).unwrap_or(s.ambient),
                "zoom" => s.zoom = within(80, 130).unwrap_or(s.zoom),
                "sway" => s.sway = flag().unwrap_or(s.sway),
                "day" => s.day_cycle = flag().unwrap_or(s.day_cycle),
                "ui" => s.ui_size = within(80, 140).unwrap_or(s.ui_size),
                "contrast" => s.contrast = flag().unwrap_or(s.contrast),
                "still" => s.reduce_motion = flag().unwrap_or(s.reduce_motion),
                "tap" => _ = key.map(|k| s.bind(TAP, k)),
                "admire" => _ = key.map(|k| s.bind(ADMIRE, k)),
                "pause" => _ = key.map(|k| s.bind(PAUSE, k)),
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: Device = Device { mobile: true, cores: 6, pixel_ratio: 3.0 };
    const PC: Device = Device::DESKTOP;

    #[test]
    fn settings_survive_a_restart() {
        let mut s = Settings::new(PC);
        s.change(Field::Quality, 1, PC);
        s.change(Field::Master, -1, PC);
        s.change(Field::UiSize, 1, PC);
        s.change(Field::ReduceMotion, 1, PC);
        assert!(s.bind(TAP, KeyCode::KeyF));
        assert_eq!(Settings::decode(&s.encode(), PC), s);
    }

    #[test]
    fn each_device_starts_from_a_fitting_preset() {
        let pc = Settings::new(PC);
        assert_eq!((pc.level, pc.resolution, pc.shadows), (Quality::High, 100, true));
        let dense = Device { pixel_ratio: 2.0, ..PC };
        let retina = Settings::new(dense);
        assert_eq!((retina.resolution, retina.smooth_edges(dense), pc.smooth_edges(PC)), (80, false, true));
        let phone = Settings::new(PHONE);
        assert_eq!((phone.level, phone.resolution, phone.shadows), (Quality::Medium, 50, false));
        let old = Settings::new(Device { cores: 4, ..PHONE });
        assert_eq!((old.level, old.resolution, old.detail), (Quality::Low, 40, false));
    }

    #[test]
    fn a_step_down_is_remembered_while_automatic() {
        let mut s = Settings::new(PC);
        s.step_down(PC);
        assert_eq!((s.quality, s.level), (Quality::Auto, Quality::Medium));
        assert_eq!(Settings::decode(&s.encode(), PC), s);
        s.change(Field::Shadows, 1, PC);
        assert_eq!((s.quality, s.shadows), (Quality::Medium, true));
        assert_eq!(Settings::decode(&s.encode(), PC), s);
    }

    #[test]
    fn values_stay_in_range_and_bad_storage_is_ignored() {
        let mut s = Settings::new(PC);
        for _ in 0..30 {
            s.change(Field::Master, -1, PC);
            s.change(Field::Zoom, 1, PC);
            s.change(Field::Resolution, -1, PC);
            s.change(Field::Quality, 1, PC);
        }
        assert_eq!((s.master, s.zoom, s.quality), (0, 130, Quality::High));
        let bad = Settings::decode("master=999;ui=x;tap=Nope;junk;quality=9;res=1", PC);
        assert_eq!((bad.ui_size, bad.keys[TAP], bad.quality, bad.resolution), (100, KeyCode::Space, Quality::Auto, 40));
    }

    #[test]
    fn two_actions_never_share_a_key() {
        let mut s = Settings::new(PC);
        assert!(s.bind(TAP, KeyCode::KeyH));
        assert_eq!(s.keys, [KeyCode::KeyH, KeyCode::Space, KeyCode::Escape]);
        assert!(!s.bind(TAP, KeyCode::ArrowUp));
    }
}
