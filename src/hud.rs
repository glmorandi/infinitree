//! Essence, progress, upgrades and the tap surface.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, observe};

use crate::audio::Chime;
use crate::economy::{self, Economy, HELPERS, STAGE_NAMES, UPGRADES};
use crate::tree::by_stage;
use crate::world::Bought;
use crate::{Game, save};

const PANEL: Color = Color::srgba(0.06, 0.10, 0.08, 0.62);
const BUTTON: Color = Color::srgba(0.16, 0.27, 0.20, 0.9);
const BUTTON_HOVER: Color = Color::srgba(0.25, 0.42, 0.30, 0.95);
const BUTTON_OFF: Color = Color::srgba(0.12, 0.14, 0.13, 0.75);
const TEXT: Color = Color::srgb(0.96, 0.97, 0.92);
const DIM: Color = Color::srgb(0.68, 0.73, 0.66);
const GOLD: Color = Color::srgba(0.42, 0.31, 0.08, 0.93);
const GOLD_HOVER: Color = Color::srgba(0.56, 0.42, 0.11, 0.97);
const ACCENT: Color = Color::srgb(0.78, 0.93, 0.50);

#[derive(Component, Clone, Copy)]
enum Label {
    Essence,
    Rate,
    Stage,
    Height,
    Next,
    Hint,
    Toast,
    Sound,
    Upgrade(usize),
    Helper,
    Ending,
}

#[derive(Component)]
struct HelperButton;

#[derive(Component)]
struct EndingCard;

#[derive(Component)]
struct ProgressFill;

#[derive(Component)]
struct UpgradeButton(usize);

#[derive(Component)]
struct Floating(f32);

#[derive(Resource, Default)]
struct Toast {
    text: String,
    until: f32,
    stage: usize,
    helpers: usize,
    ended: bool,
    /// The ending card was closed.
    admiring: bool,
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Toast>()
            .add_systems(Startup, setup)
            .add_systems(Update, (key_tap, announce, labels, upgrade_buttons, helper_button, ending, progress, float_text));
    }
}

/// Height in metres the player should perceive, per docs/features/procedural-tree/design.md.
fn height_label(growth: f64) -> String {
    let g = growth as f32;
    if g >= 5.0 {
        return "beyond the universe".into();
    }
    if g >= 4.0 {
        return "planetary".into();
    }
    // Interpolate the exponent so the number climbs steadily.
    let metres = 10f32.powf(by_stage([-1.0, 0.0, 0.903, 1.903, 3.301], g));
    if metres < 1.0 {
        format!("{:.0} cm tall", metres * 100.0)
    } else if metres < 1000.0 {
        format!("{metres:.1} m tall")
    } else {
        format!("{:.1} km tall", metres / 1000.0)
    }
}

fn shadow() -> TextShadow {
    TextShadow { offset: Vec2::splat(1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.55) }
}

fn text(size: f32, color: Color) -> impl Bundle {
    (Text::default(), TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color), shadow())
}

fn setup(mut commands: Commands, game: Res<Game>) {
    // Everything behind the panels counts as tapping the tree, by mouse or finger.
    commands.spawn((
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        GlobalZIndex(-1),
        observe(tap),
    ));

    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            left: px(12),
            width: px(230),
            padding: UiRect::all(px(12)),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(PANEL),
        children![
            (Label::Essence, text(32.0, ACCENT)),
            (Label::Rate, text(14.0, DIM)),
            (Label::Stage, text(16.0, TEXT)),
            (Label::Height, text(14.0, DIM)),
            (Label::Next, text(13.0, DIM)),
            (
                Node { width: percent(100), height: px(6), border_radius: BorderRadius::MAX, ..default() },
                BackgroundColor(BUTTON_OFF),
                children![(
                    ProgressFill,
                    Node { height: percent(100), border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(ACCENT),
                )],
            ),
        ],
    ));

    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            right: px(12),
            padding: UiRect::axes(px(12), px(10)),
            border_radius: BorderRadius::all(px(10)),
            ..default()
        },
        Button,
        BackgroundColor(PANEL),
        children![(
            Label::Sound,
            Text::default(),
            TextFont { font_size: FontSize::Px(14.0), ..default() },
            TextColor(TEXT),
            Pickable::IGNORE,
        )],
        observe(|_: On<Activate>, mut game: ResMut<Game>| {
            game.muted = !game.muted;
            save::store(&game);
        }),
    ));

    // Upgrades wrap along the bottom edge, which suits both wide and narrow screens.
    let mut bar = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: px(12),
            left: px(8),
            right: px(8),
            flex_wrap: FlexWrap::WrapReverse,
            justify_content: JustifyContent::Center,
            column_gap: px(8),
            row_gap: px(8),
            ..default()
        },
        Pickable::IGNORE,
    ));
    bar.with_children(|bar| {
        bar.spawn((
            Node {
                width: px(if game.mobile { 328 } else { 260 }),
                min_height: px(56),
                padding: UiRect::all(px(9)),
                border_radius: BorderRadius::all(px(10)),
                display: Display::None,
                ..default()
            },
            Button,
            Hovered::default(),
            HelperButton,
            BackgroundColor(BUTTON_OFF),
            children![(Label::Helper, text(14.0, TEXT), Pickable::IGNORE)],
            observe(|_: On<Activate>, mut game: ResMut<Game>, mut chime: MessageWriter<Chime>, mut bought: MessageWriter<Bought>| {
                if game.economy.invite_helper() {
                    chime.write(Chime);
                    bought.write(Bought);
                    save::store(&game);
                }
            }),
        ));
        for i in 0..UPGRADES.len() {
            bar.spawn((
                Node {
                    width: px(if game.mobile { 160 } else { 182 }),
                    min_height: px(56),
                    padding: UiRect::all(px(9)),
                    border_radius: BorderRadius::all(px(10)),
                    display: Display::None,
                    ..default()
                },
                Button,
                Hovered::default(),
                UpgradeButton(i),
                BackgroundColor(BUTTON_OFF),
                children![(Label::Upgrade(i), text(14.0, TEXT), Pickable::IGNORE)],
                observe(move |_: On<Activate>, mut game: ResMut<Game>, mut chime: MessageWriter<Chime>, mut bought: MessageWriter<Bought>| {
                    if game.economy.buy(i) {
                        chime.write(Chime);
                        bought.write(Bought);
                        save::store(&game);
                    }
                }),
            ));
        }
    });

    commands.spawn((
        EndingCard,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            bottom: px(40),
            justify_content: JustifyContent::Center,
            display: Display::None,
            ..default()
        },
        Pickable::IGNORE,
        children![(
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(12),
                padding: UiRect::all(px(20)),
                max_width: percent(92),
                border_radius: BorderRadius::all(px(16)),
                ..default()
            },
            BackgroundColor(PANEL),
            children![
                (Label::Ending, text(18.0, TEXT), TextLayout::justify(Justify::Center)),
                (
                    Node { padding: UiRect::axes(px(16), px(10)), border_radius: BorderRadius::all(px(10)), ..default() },
                    Button,
                    BackgroundColor(BUTTON),
                    children![(Text::new("Keep admiring"), TextFont { font_size: FontSize::Px(15.0), ..default() }, TextColor(TEXT), Pickable::IGNORE)],
                    observe(|_: On<Activate>, mut toast: ResMut<Toast>| toast.admiring = true),
                ),
            ],
        )],
    ));

    // Centred messages that never block taps.
    for (label, top, size, color) in [(Label::Toast, 22.0, 24.0, TEXT), (Label::Hint, 80.0, 17.0, TEXT)] {
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: percent(top),
                left: px(16),
                right: px(16),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            children![(label, text(size, color), TextLayout::justify(Justify::Center), Pickable::IGNORE)],
        ));
    }
}

fn key_tap(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    mut chime: MessageWriter<Chime>,
    time: Res<Time<Real>>,
) {
    if keys.any_just_pressed([KeyCode::Space, KeyCode::Enter]) && game.tap(time.elapsed_secs_f64()).is_some() {
        game.last_click = time.elapsed_secs();
        chime.write(Chime);
    }
}

fn tap(
    press: On<PointerPress>,
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut chime: MessageWriter<Chime>,
    time: Res<Time<Real>>,
    scale: Res<UiScale>,
) {
    let now = time.elapsed_secs_f64();
    let Some(gained) = game.tap(now) else { return };
    game.last_click = time.elapsed_secs();
    chime.write(Chime);
    let at = press.pointer.position / scale.0;
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: px(at.x - 10.0), top: px(at.y - 34.0), ..default() },
        Text::new(format!("+{}", economy::format(gained))),
        TextFont { font_size: FontSize::Px(20.0), ..default() },
        TextColor(ACCENT),
        shadow(),
        Floating(0.0),
        Pickable::IGNORE,
    ));
}

fn float_text(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Floating, &mut Node, &mut TextColor)>,
) {
    for (entity, mut f, mut node, mut color) in &mut q {
        f.0 += time.delta_secs();
        if let Val::Px(y) = node.top {
            node.top = px(y - 45.0 * time.delta_secs());
        }
        color.0 = ACCENT.with_alpha(1.0 - f.0);
        if f.0 >= 1.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn announce(mut toast: ResMut<Toast>, game: Res<Game>, time: Res<Time>) {
    let now = time.elapsed_secs();
    let e = &game.economy;
    let (stage, helpers) = (e.stage(), e.helpers);
    let message = if toast.stage == 0 {
        (game.welcome > 0.0).then(|| format!("Welcome back.\nYour tree gathered {} Essence.", economy::format(game.welcome)))
    } else if stage > toast.stage && !e.ended() {
        Some(format!("{}\nThe world changes around your tree.", STAGE_NAMES[stage - 1]))
    } else if helpers > toast.helpers {
        Some(format!("{}\njoined your tree.", HELPERS[helpers - 1].name))
    } else {
        None
    };
    toast.stage = stage;
    toast.helpers = helpers;
    toast.ended = e.ended();
    if let Some(m) = message {
        toast.text = m;
        toast.until = now + 5.0;
    } else if now > toast.until || toast.ended {
        toast.text.clear();
    }
}

fn ending(toast: Res<Toast>, mut card: Single<&mut Node, With<EndingCard>>) {
    let display = if toast.ended && !toast.admiring { Display::Flex } else { Display::None };
    if card.display != display {
        card.display = display;
    }
}

fn duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

/// The price, and how long until it is affordable at the current rate.
fn price(e: &Economy, cost: f64) -> String {
    let wait = (cost - e.essence) / e.rate();
    let tag = economy::format(cost);
    if wait > 0.0 && wait.is_finite() { format!("{tag}  in {}", duration(wait.ceil())) } else { tag }
}

fn labels(game: Res<Game>, toast: Res<Toast>, mut q: Query<(&Label, &mut Text)>) {
    let e = &game.economy;
    for (label, mut text) in &mut q {
        let value = match *label {
            Label::Essence => economy::format(e.essence),
            Label::Rate => format!("{}/s   +{} per tap", economy::format(e.rate()), economy::format(e.click_value())),
            Label::Stage if e.ended() => "Complete".into(),
            Label::Stage => STAGE_NAMES[e.stage() - 1].into(),
            Label::Height => height_label(e.growth()),
            Label::Next if e.ended() => String::new(),
            Label::Next if e.stage() < 6 => format!("Next: {}", STAGE_NAMES[e.stage()]),
            Label::Next => "Next: infinity".into(),
            Label::Helper => e.next_helper().map_or(String::new(), |h| {
                let effect = if h.tap > 1.0 { format!("taps x{}", h.tap) } else { format!("all growth x{}", h.passive) };
                format!("Invite {}\n{effect}   {}", h.name, price(e, h.cost))
            }),
            Label::Ending => format!(
                "Infinitree\nFrom a single leaf to infinity.\nYou nurtured it for {}.",
                duration(game.played)
            ),
            Label::Hint if e.lifetime < 1.0 => "Tap the sprout to help it grow".into(),
            Label::Hint if e.levels[0] == 0 && e.can_buy(0) && e.lifetime < 200.0 => "Buy the watering can below".into(),
            Label::Hint => String::new(),
            Label::Toast => toast.text.clone(),
            Label::Sound => if game.muted { "Sound off" } else { "Sound on" }.into(),
            Label::Upgrade(i) => {
                let u = &UPGRADES[i];
                let effect = if i == 0 {
                    format!("+{} per tap", u.output)
                } else {
                    format!("+{}/s", economy::format(u.output))
                };
                let price = e.cost(i).map_or("max".into(), |c| price(e, c));
                format!("{}  {}/{}\n{effect}   {price}", u.name, e.levels[i], u.max)
            }
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

fn upgrade_buttons(
    game: Res<Game>,
    mut q: Query<(&UpgradeButton, &Hovered, &mut Node, &mut BackgroundColor)>,
) {
    let e = &game.economy;
    for (button, hovered, mut node, mut color) in &mut q {
        // The watering can stays hidden until it is nearly affordable, to keep the first screen calm.
        let i = button.0;
        // Finished upgrades leave the shop, so it never fills the screen.
        let show = !e.ended() && e.unlocked(i) && e.cost(i).is_some() && (e.levels[i] > 0 || i > 0 || e.lifetime >= 10.0);
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        color.0 = match (e.can_buy(i), hovered.get()) {
            (true, true) => BUTTON_HOVER,
            (true, false) => BUTTON,
            _ => BUTTON_OFF,
        };
    }
}

fn helper_button(
    game: Res<Game>,
    button: Single<(&Hovered, &mut Node, &mut BackgroundColor), With<HelperButton>>,
) {
    let e = &game.economy;
    let (hovered, mut node, mut color) = button.into_inner();
    // Offered once it is within reach of the imagination.
    let offer = e.next_helper().filter(|h| !e.ended() && e.lifetime >= h.cost * 0.3);
    let display = if offer.is_some() { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
    color.0 = match (offer.is_some_and(|h| e.essence >= h.cost), hovered.get()) {
        (true, true) => GOLD_HOVER,
        (true, false) => GOLD,
        _ => BUTTON_OFF,
    };
}

fn progress(game: Res<Game>, mut fill: Single<&mut Node, With<ProgressFill>>) {
    let g = game.economy.growth();
    let k = if g >= 6.0 { 1.0 } else { g.fract() as f32 };
    fill.width = percent(k * 100.0);
}
