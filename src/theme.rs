//! The interface's one visual language: opaque paper, ink and a single leaf accent.
//! Shapes are square and flat; hierarchy comes from type size and ink tone, never from shadows or glass.

use bevy::prelude::*;

pub const PAPER: Color = Color::srgba(0.965, 0.941, 0.882, 0.94);
pub const PAPER_DEEP: Color = Color::srgb(0.914, 0.878, 0.796);
pub const INK: Color = Color::srgb(0.165, 0.133, 0.098);
pub const INK_SOFT: Color = Color::srgb(0.365, std::f32::consts::FRAC_1_PI, 0.251);
pub const LEAF: Color = Color::srgb(0.239, 0.369, 0.212);
pub const EMBER: Color = Color::srgb(0.604, 0.290, 0.169);
pub const RULE: Color = Color::srgba(0.165, 0.133, 0.098, 0.25);
/// The flat scrim behind menus; it never gets a box of its own.
pub const VEIL: Color = Color::srgba(0.02, 0.04, 0.07, 0.34);

pub const DISPLAY: f32 = 44.0;
pub const TITLE: f32 = 26.0;
pub const BODY: f32 = 17.0;
pub const LABEL: f32 = 15.0;
pub const CAPTION: f32 = 13.0;

/// Newsreader, for screen titles only (SIL Open Font License; see assets/fonts/Newsreader-OFL.txt).
#[derive(Resource)]
pub struct Serif(pub Handle<Font>);

pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_serif);
    }
}

pub fn load_serif(mut fonts: ResMut<Assets<Font>>, mut commands: Commands) {
    let bytes = include_bytes!("../assets/fonts/Newsreader-Variable.ttf").to_vec();
    commands.insert_resource(Serif(fonts.add(Font::from_bytes(bytes))));
}

/// Type for controls: the serif, so buttons and titles read as one face.
pub fn face(font: Handle<Font>, size: f32, color: Color) -> impl Bundle {
    (TextFont { font: font.into(), font_size: FontSize::Px(size), ..default() }, TextColor(color), Pickable::IGNORE)
}

/// Smallest comfortable hit height in node px. On phones a finger needs 44 CSS px, and the
/// interface scale shrinks node px to CSS px by `ui_scale / shrink`.
pub fn target(min: f32, ui_scale: f32, shrink: f32, mobile: bool) -> f32 {
    if mobile { min.max(44.0 * shrink / ui_scale) } else { min }
}

/// Type for words on paper or on the scene: no shadow, and the pointer passes through.
pub fn text(size: f32, color: Color) -> impl Bundle {
    (TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color), Pickable::IGNORE)
}

/// A button's shape: no fill, a hairline under its words, and a square focus ring when pointed at.
pub fn button_frame(min_height: f32, min_width: f32) -> (Node, BorderColor, Outline) {
    (
        Node {
            min_width: px(min_width),
            min_height: px(min_height),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(12), px(6)),
            border: UiRect::bottom(px(1)),
            border_radius: BorderRadius::all(px(4)),
            ..default()
        },
        BorderColor { top: Color::NONE, right: Color::NONE, bottom: RULE, left: Color::NONE },
        Outline::new(px(2), px(2), Color::NONE),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_get_a_finger_sized_target_and_desktop_keeps_its_own() {
        assert_eq!(target(40.0, 1.15, 1.0, false), 40.0);
        assert!((target(40.0, 0.75, 1.0, true) - 44.0 / 0.75).abs() < 1e-4);
        assert_eq!(target(40.0, 1.0, 1.0, true), 44.0);
        assert_eq!(target(60.0, 0.75, 1.0, true), 60.0);
    }
}
