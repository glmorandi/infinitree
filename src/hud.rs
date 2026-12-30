//! Essence, progress, upgrades and the tap surface.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, observe};

use crate::audio::Chime;
use crate::feel::Pop;
use crate::economy::{self, Economy, HELPERS, STAGE_NAMES, UPGRADES};
use crate::finale::Finale;
use crate::scene::{Look, stage_seen};
use crate::tree::by_stage;
use crate::menu::{Menu, MenuSystems, Screen};
use crate::settings::{ADMIRE, PAUSE, Settings, TAP, key_name};
use crate::touch::{Gesture, Kind, Reactions, Swing, Touches, is_tap, swing_after};
use crate::world::Bought;
use crate::{Game, save};

// One translucent ink over whatever sky is behind it, and very little colour.
const INK: Color = Color::srgba(0.03, 0.06, 0.09, 0.58);
const INK_SOFT: Color = Color::srgba(0.03, 0.06, 0.09, 0.42);
const INK_READY: Color = Color::srgba(0.03, 0.06, 0.09, 0.74);
const INK_HOVER: Color = Color::srgba(0.08, 0.14, 0.18, 0.84);
const TRACK: Color = Color::srgba(1.0, 1.0, 1.0, 0.16);
const TEXT: Color = Color::srgb(0.97, 0.96, 0.93);
const DIM: Color = Color::srgb(0.80, 0.83, 0.83);
const SAGE: Color = Color::srgb(0.76, 0.87, 0.72);
const SAND: Color = Color::srgb(0.92, 0.83, 0.62);
/// Shop slot of the helper, after the upgrades.
const HELPER: usize = UPGRADES.len();

#[derive(Component, Clone, Copy)]
enum Label {
    Essence,
    Rate,
    Stage,
    Hint,
    Toast,
    Sound,
    Admire,
    Pause,
    Name(usize),
    Detail(usize),
    Ending,
    Encore,
}

/// Menus that step aside while the player just admires the tree.
#[derive(Component)]
struct Chrome;

#[derive(Resource, Default)]
struct Admiring(bool);

/// Belongs to play: gone while any menu is open.
#[derive(Component)]
struct InGame;

/// A backing that grows more solid when the player asks for it.
#[derive(Component)]
struct Backing(Color);

#[derive(Component)]
struct ShopBar;

#[derive(Component)]
struct Corner;

#[derive(Component)]
struct ShopButton(usize);

/// How close the player is to affording a shop slot.
#[derive(Component)]
struct Saving(usize);

/// One of the six segments of the journey.
#[derive(Component)]
struct Segment(usize);

#[derive(Component)]
struct EndingCard;

/// Brings the credits back, or cuts a replay short.
#[derive(Component)]
struct Encore;

#[derive(Component)]
struct Floating(f32);

#[derive(Resource, Default)]
struct Toast {
    text: String,
    since: f32,
    until: f32,
    stage: usize,
    helpers: usize,
    ended: bool,
    generation: u32,
    /// The ending card was closed.
    admiring: bool,
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Toast>()
            .init_resource::<Admiring>()
            .init_resource::<Reactions>()
            .init_resource::<Gesture>()
            .add_systems(Startup, setup)
            .add_systems(Update, (key_tap, announce, labels, shop, layout, ending, journey, float_text, fade, admire, backing).after(MenuSystems));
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
        format!("{:.0} cm", metres * 100.0)
    } else if metres < 1000.0 {
        format!("{metres:.1} m")
    } else {
        format!("{:.1} km", metres / 1000.0)
    }
}

/// The stage name and height of the tree, or that it is complete.
pub fn stage_line(e: &Economy) -> String {
    if e.ended() {
        return "Complete".into();
    }
    format!("{}   {}", STAGE_NAMES[e.stage() - 1], height_label(e.growth()))
}

fn shadow() -> TextShadow {
    TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.35) }
}

fn text(size: f32, color: Color) -> impl Bundle {
    (Text::default(), TextFont { font_size: FontSize::Px(size), ..default() }, TextColor(color), shadow())
}

fn rounded(radius: f32, padding: UiRect) -> Node {
    Node { padding, border_radius: BorderRadius::all(px(radius)), ..default() }
}

/// A quiet word in the corner, tall enough to touch.
fn corner(label: Label) -> impl Bundle {
    (
        Node { min_height: px(40), align_items: AlignItems::Center, ..rounded(20.0, UiRect::axes(px(14), px(8))) },
        Button,
        Hovered::default(),
        BackgroundColor(INK_SOFT),
        children![(label, text(15.0, TEXT), Pickable::IGNORE)],
    )
}

fn setup(mut commands: Commands) {
    // Everything behind the panels counts as tapping the tree, by mouse or finger.
    commands.spawn((
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        GlobalZIndex(-1),
        observe(press_tree),
        observe(drag_tree),
        observe(lift_tree),
        observe(cancel_tree),
        observe(tap),
    ));

    commands.spawn((
        Chrome,
        InGame,
        Backing(INK_SOFT),
        Node {
            position_type: PositionType::Absolute,
            top: px(14),
            left: px(14),
            min_width: px(170),
            max_width: percent(55),
            flex_direction: FlexDirection::Column,
            row_gap: px(5),
            ..rounded(18.0, UiRect::axes(px(16), px(12)))
        },
        BackgroundColor(INK_SOFT),
        Pickable::IGNORE,
        children![
            (Label::Essence, text(34.0, TEXT), Pickable::IGNORE),
            (Label::Rate, text(14.0, DIM), Pickable::IGNORE),
            (Label::Stage, text(15.0, SAGE), Pickable::IGNORE),
            (
                Node { column_gap: px(4), margin: UiRect::top(px(3)), ..default() },
                Pickable::IGNORE,
                Children::spawn(SpawnIter((0..6).map(|i| (
                    Node { flex_grow: 1.0, height: px(5), border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(TRACK),
                    children![(Segment(i), Node { height: percent(100), border_radius: BorderRadius::MAX, ..default() }, BackgroundColor(SAGE))],
                )))),
            ),
        ],
    ));

    // Admire stays when everything else steps aside.
    commands
        .spawn((
            InGame,
            Corner,
            Node { position_type: PositionType::Absolute, top: px(14), right: px(14), column_gap: px(8), row_gap: px(8), ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            row.spawn((
                Chrome,
                corner(Label::Sound),
                Backing(INK_SOFT),
                observe(|_: On<Activate>, mut game: ResMut<Game>, mut chime: MessageWriter<Chime>| {
                    chime.write(Chime::Menu);
                    game.muted = !game.muted;
                    save::store(&game);
                }),
            ));
            row.spawn((corner(Label::Admire), Backing(INK_SOFT), observe(
                |_: On<Activate>, mut admiring: ResMut<Admiring>, mut chime: MessageWriter<Chime>| {
                    chime.write(Chime::Menu);
                    admiring.0 = !admiring.0;
                },
            )));
            row.spawn((
                Chrome,
                Encore,
                corner(Label::Encore),
                Backing(INK_SOFT),
                observe(|_: On<Activate>, mut finale: ResMut<Finale>, mut look: ResMut<Look>, mut toast: ResMut<Toast>, mut chime: MessageWriter<Chime>| {
                    chime.write(Chime::Menu);
                    if finale.replay_growth().is_some() {
                        finale.skip();
                    } else if look.returning() {
                        look.skip_return();
                    } else {
                        toast.admiring = false;
                    }
                }),
            ));
            row.spawn((
                Chrome,
                corner(Label::Pause),
                Backing(INK_SOFT),
                observe(|_: On<Activate>, mut menu: ResMut<Menu>, mut chime: MessageWriter<Chime>| {
                    chime.write(Chime::Menu);
                    menu.go(Screen::Paused);
                }),
            ));
        });

    // Placed by `layout`: a column beside the tree, or rows under it.
    commands
        .spawn((
            Chrome,
            InGame,
            ShopBar,
            Node { position_type: PositionType::Absolute, column_gap: px(6), row_gap: px(6), ..default() },
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            for i in [HELPER].into_iter().chain(0..UPGRADES.len()) {
                bar.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        row_gap: px(3),
                        min_height: px(50),
                        display: Display::None,
                        ..rounded(14.0, UiRect::axes(px(12), px(8)))
                    },
                    Button,
                    Hovered::default(),
                    ShopButton(i),
                    BackgroundColor(INK_SOFT),
                    children![
                        (Label::Name(i), text(15.0, TEXT), Pickable::IGNORE),
                        (Label::Detail(i), text(13.0, DIM), Pickable::IGNORE),
                        (
                            Node { height: px(2), border_radius: BorderRadius::MAX, ..default() },
                            BackgroundColor(TRACK),
                            Pickable::IGNORE,
                            children![(Saving(i), Node { height: percent(100), ..default() }, BackgroundColor(if i == HELPER { SAND } else { SAGE }), Pickable::IGNORE)],
                        ),
                    ],
                    observe(move |_: On<Activate>, mut game: ResMut<Game>, mut chime: MessageWriter<Chime>, mut bought: MessageWriter<Bought>| {
                        let done = if i == HELPER { game.economy.invite_helper() } else { game.economy.buy(i) };
                        if done {
                            chime.write(Chime::Buy);
                            bought.write(Bought);
                            save::store(&game);
                        }
                    }),
                ));
            }
        });

    commands.spawn((
        EndingCard,
        Chrome,
        InGame,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            bottom: px(16),
            padding: UiRect::horizontal(px(12)),
            justify_content: JustifyContent::Center,
            display: Display::None,
            ..default()
        },
        Pickable::IGNORE,
        children![(
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(10),
                max_width: px(560),
                ..rounded(24.0, UiRect::all(px(18)))
            },
            BackgroundColor(INK),
            children![
                (Label::Ending, text(16.0, TEXT), TextLayout::justify(Justify::Center)),
                (
                    corner_text("Watch it grow again"),
                    observe(|_: On<Activate>, mut finale: ResMut<Finale>| finale.watch_again()),
                ),
                (
                    corner_text("Keep admiring"),
                    observe(|_: On<Activate>, mut toast: ResMut<Toast>| toast.admiring = true),
                ),
            ],
        )],
    ));

    // Centred messages that never block taps.
    // Under the essence panel, clear of the canopy; its veil fades with the words.
    commands.spawn((
        InGame,
        Label::Toast,
        Node {
            position_type: PositionType::Absolute,
            top: px(158),
            left: px(14),
            max_width: px(280),
            ..rounded(16.0, UiRect::axes(px(14), px(9)))
        },
        Text::default(),
        TextFont { font_size: FontSize::Px(20.0), ..default() },
        TextColor(TEXT),
        TextLayout::justify(Justify::Left),
        shadow(),
        BackgroundColor(INK.with_alpha(0.0)),
        Pickable::IGNORE,
    ));

    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            top: percent(76.0),
            left: px(24),
            right: px(24),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
        children![(Label::Hint, text(17.0, TEXT), TextLayout::justify(Justify::Center), Pickable::IGNORE)],
    ));
}

fn corner_text(words: &'static str) -> impl Bundle {
    (
        Node { min_height: px(40), align_items: AlignItems::Center, ..rounded(20.0, UiRect::axes(px(18), px(8))) },
        Button,
        Hovered::default(),
        BackgroundColor(INK_HOVER),
        children![(Text::new(words), TextFont { font_size: FontSize::Px(15.0), ..default() }, TextColor(TEXT), Pickable::IGNORE)],
    )
}

fn key_tap(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    mut chime: MessageWriter<Chime>,
    time: Res<Time<Real>>,
    menu: Res<Menu>,
    settings: Res<Settings>,
) {
    if menu.playing() && keys.just_pressed(settings.keys[TAP]) && game.tap(time.elapsed_secs_f64()).is_some() {
        game.last_click = time.elapsed_secs();
        chime.write(Chime::Tap);
    }
}

fn press_tree(press: On<PointerPress>, mut gesture: ResMut<Gesture>) {
    *gesture = Gesture { origin: press.pointer.position, travel: 0.0, down: true };
}

/// Dragging in admire mode turns the camera; in any mode it can stop the touch from counting as a tap.
fn drag_tree(dragged: On<PointerDrag>, mut gesture: ResMut<Gesture>, mut swing: ResMut<Swing>, admiring: Res<Admiring>, menu: Res<Menu>) {
    gesture.travel = gesture.travel.max(dragged.distance.length());
    if admiring.0 && menu.playing() {
        swing.yaw = swing_after(swing.yaw, dragged.delta.x);
    }
}

fn lift_tree(_: On<PointerDragEnd>, mut gesture: ResMut<Gesture>) {
    gesture.down = false;
}

fn cancel_tree(_: On<PointerCancel>, mut gesture: ResMut<Gesture>) {
    gesture.down = false;
}

#[allow(clippy::too_many_arguments)]
fn tap(
    _: On<PointerRelease>,
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut chime: MessageWriter<Chime>,
    time: Res<Time<Real>>,
    scale: Res<UiScale>,
    menu: Res<Menu>,
    mut count: Local<u32>,
    mut touches: Touches<'_, '_>,
    mut gesture: ResMut<Gesture>,
) {
    let tapped = gesture.down && is_tap(gesture.travel);
    gesture.down = false;
    if !tapped || !menu.playing() {
        return;
    }
    let now = time.elapsed_secs_f64();
    // Visitors are only watched: a tap on one counts for whatever is behind it, with no reward or reaction of its own.
    let Some(gained) = game.tap(now) else { return };
    game.last_click = time.elapsed_secs();
    let touched = touches.answer(gesture.origin, time.elapsed_secs());
    chime.write(if touched == Kind::Mushrooms { Chime::Bell } else { Chime::Tap });
    let at = gesture.origin / scale.0;
    // Fan the numbers out so fast taps stay readable.
    *count = count.wrapping_add(1);
    let aside = (*count * 17 % 41) as f32 - 20.0;
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: px(at.x - 8.0 + aside), top: px(at.y - 30.0), ..default() },
        Text::new(format!("+{}", economy::format(gained))),
        TextFont { font_size: FontSize::Px(15.0), ..default() },
        TextColor(TEXT),
        shadow(),
        Floating(0.0),
        InGame,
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
            node.top = px(y - 26.0 * time.delta_secs());
        }
        color.0 = TEXT.with_alpha(1.0 - f.0 / 1.4);
        if f.0 >= 1.4 {
            commands.entity(entity).despawn();
        }
    }
}

fn announce(
    mut toast: ResMut<Toast>,
    mut admiring: ResMut<Admiring>,
    mut chime: MessageWriter<Chime>,
    menu: Res<Menu>,
    game: Res<Game>,
    look: Res<Look>,
    time: Res<Time>,
) {
    if toast.generation != game.generation {
        *toast = Toast { generation: game.generation, ..default() };
        admiring.0 = false;
    }
    if !menu.playing() {
        return;
    }
    let now = time.elapsed_secs();
    let e = &game.economy;
    let (stage, helpers) = (stage_seen(look.back, e), e.helpers);
    let ended = e.ended() && look.back.is_none();
    let message = if toast.stage == 0 {
        (game.welcome > 0.0).then(|| format!("Welcome back.\nYour tree gathered {} Essence.", economy::format(game.welcome)))
    } else if stage > toast.stage && !ended {
        chime.write(Chime::Milestone);
        Some(STAGE_NAMES[stage - 1].to_string())
    } else if helpers > toast.helpers {
        Some(format!("{} joined your tree", HELPERS[helpers - 1].name))
    } else {
        None
    };
    if toast.stage != 0 && ended && !toast.ended {
        chime.write(Chime::Milestone);
    }
    toast.stage = stage;
    toast.helpers = helpers;
    toast.ended = ended;
    if let Some(m) = message {
        toast.text = m;
        toast.since = now;
        toast.until = now + 5.0;
    } else if now > toast.until || toast.ended {
        toast.text.clear();
    }
}

/// Messages breathe in and out instead of popping, veil included.
fn fade(toast: Res<Toast>, time: Res<Time>, mut q: Query<(&Label, &mut TextColor, &mut TextShadow, &mut BackgroundColor)>) {
    let now = time.elapsed_secs();
    let alpha = ((now - toast.since) / 0.8).min((toast.until - now) / 1.2).clamp(0.0, 1.0);
    for (label, mut color, mut shade, mut veil) in &mut q {
        if matches!(label, Label::Toast) {
            color.0 = TEXT.with_alpha(alpha);
            shade.color = Color::srgba(0.0, 0.0, 0.0, 0.5 * alpha);
            veil.0 = INK.with_alpha(INK.alpha() * alpha);
        }
    }
}

fn ending(
    toast: Res<Toast>,
    finale: Res<Finale>,
    look: Res<Look>,
    mut card: Single<&mut Node, With<EndingCard>>,
    mut encore: Single<&mut Node, (With<Encore>, Without<EndingCard>)>,
) {
    let wanted = if finale.replay_growth().is_some() || look.returning() || (finale.credits() && toast.admiring) { Display::Flex } else { Display::None };
    if encore.display != wanted {
        encore.display = wanted;
    }
    let display = if finale.credits() && !toast.admiring { Display::Flex } else { Display::None };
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

/// The helpers that joined, for the credits.
fn company(e: &Economy) -> String {
    let names: Vec<_> = e.joined().map(|h| h.name).collect();
    if names.is_empty() {
        return "the meadow".into();
    }
    names.join(", ")
}

/// How long until a price is in reach at the current rate, for the end of a shop line.
fn wait(cost: f64, essence: f64, rate: f64) -> String {
    if essence >= cost || rate <= 0.0 {
        return String::new();
    }
    format!("    {}", duration(((cost - essence) / rate).ceil()))
}

fn labels(game: Res<Game>, finale: Res<Finale>, look: Res<Look>, toast: Res<Toast>, admiring: Res<Admiring>, settings: Res<Settings>, mut q: Query<(&Label, &mut Text)>) {
    let e = &game.economy;
    for (label, mut text) in &mut q {
        let value = match *label {
            Label::Essence => economy::format(e.essence),
            Label::Rate if e.rate() == 0.0 => String::new(),
            Label::Rate => format!("{} per second", economy::format(e.rate())),
            Label::Stage => stage_line(e),
            Label::Ending => format!(
                "Infinitree\nFrom a single leaf to infinity.\nWith you along the way: {}.\nYou nurtured it for {}. Thank you.",
                company(e),
                duration(game.played)
            ),
            Label::Hint if e.lifetime < 1.0 => format!("Tap the sprout (or press {}) to help it grow", key_name(settings.keys[TAP])),
            Label::Hint if e.levels[0] == 0 && e.can_buy(0) && e.lifetime < 200.0 => "The watering can is ready".into(),
            Label::Hint => String::new(),
            Label::Toast => toast.text.clone(),
            Label::Encore => if finale.replay_growth().is_some() || look.returning() { "Skip" } else { "Credits" }.into(),
            Label::Admire => if admiring.0 { "Show menu" } else { "Admire" }.into(),
            Label::Pause => format!("Menu ({})", key_name(settings.keys[PAUSE])),
            Label::Sound => if game.muted { "Sound off" } else { "Sound on" }.into(),
            Label::Name(HELPER) => e.next_helper().map_or(String::new(), |h| format!("Invite {}", h.name)),
            Label::Name(i) if e.levels[i] == 0 => UPGRADES[i].name.into(),
            Label::Name(i) => format!("{}  x{}", UPGRADES[i].name, e.levels[i]),
            Label::Detail(HELPER) => e.next_helper().map_or(String::new(), |h| {
                let effect = if h.tap > 1.0 { format!("taps x{}", h.tap) } else { format!("growth x{}", h.passive) };
                format!("{effect}    {}{}", economy::format(h.cost), wait(h.cost, e.essence, e.rate()))
            }),
            Label::Detail(i) => {
                let unit = if i == 0 { "per tap" } else { "/s" };
                let gap = if i == 0 { " " } else { "" };
                let price = e.cost(i).map_or("max".into(), |c| economy::format(c) + &wait(c, e.essence, e.rate()));
                format!("+{}{gap}{unit}    {price}", economy::format(UPGRADES[i].output))
            }
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

/// The price of a shop slot, if it is on offer. Offers wait until nearly in reach, to stay calm.
fn offer(e: &Economy, i: usize) -> Option<f64> {
    if e.ended() {
        return None;
    }
    if i == HELPER {
        return e.next_helper().filter(|h| e.lifetime >= h.cost * 0.3).map(|h| h.cost);
    }
    let near = e.levels[i] > 0 || e.lifetime >= UPGRADES[i].base_cost * if i == 0 { 0.8 } else { 0.3 };
    e.cost(i).filter(|_| e.unlocked(i) && near)
}

fn shop(
    mut commands: Commands,
    game: Res<Game>,
    settings: Res<Settings>,
    mut buttons: Query<(Entity, &ShopButton, &Hovered, &mut Node, &mut BackgroundColor), Without<Saving>>,
    mut savings: Query<(&Saving, &mut Node), Without<ShopButton>>,
    mut names: Query<(&Label, &mut TextColor)>,
) {
    let e = &game.economy;
    let ready = |i| offer(e, i).is_some_and(|cost| e.essence >= cost);
    for (entity, button, hovered, mut node, mut color) in &mut buttons {
        let i = button.0;
        let display = if offer(e, i).is_some() { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
            if display == Display::Flex {
                commands.entity(entity).insert(Pop::default());
            }
        }
        let fill = match (ready(i), hovered.get()) {
            (true, true) => INK_HOVER,
            (true, false) => INK_READY,
            _ => INK_SOFT,
        };
        color.set_if_neq(BackgroundColor(backed(fill, &settings)));
    }
    for (saving, mut node) in &mut savings {
        let share = offer(e, saving.0).map_or(0.0, |cost| (e.essence / cost).min(1.0));
        let width = percent((share * 100.0) as f32);
        if node.width != width {
            node.width = width;
        }
    }
    for (label, mut color) in &mut names {
        if let Label::Name(i) = *label {
            color.set_if_neq(TextColor(match (ready(i), i == HELPER) {
                (true, true) => SAND,
                (true, false) => TEXT,
                _ => DIM,
            }));
        }
    }
}

fn backed(ink: Color, settings: &Settings) -> Color {
    if settings.contrast { ink.with_alpha(0.92) } else { ink }
}

fn backing(settings: Res<Settings>, mut q: Query<(&Backing, Option<&Hovered>, &mut BackgroundColor)>) {
    for (base, hovered, mut color) in &mut q {
        let ink = if hovered.is_some_and(|h| h.get()) { INK_HOVER } else { base.0 };
        color.set_if_neq(BackgroundColor(backed(ink, &settings)));
    }
}

/// Landscape keeps the shop in a column beside the tree; portrait puts it underneath.
#[allow(clippy::type_complexity)]
fn layout(
    window: Single<&Window>,
    mut bar: Single<&mut Node, (With<ShopBar>, Without<ShopButton>)>,
    mut buttons: Query<&mut Node, (With<ShopButton>, Without<Corner>)>,
    mut corner: Single<&mut Node, (With<Corner>, Without<ShopBar>, Without<ShopButton>)>,
) {
    let tall = window.width() < window.height() * 0.8;
    // Side by side, the corner buttons would run into the essence panel on a phone.
    let stack = if tall { FlexDirection::Column } else { FlexDirection::Row };
    if corner.flex_direction != stack {
        corner.flex_direction = stack;
        corner.align_items = if tall { AlignItems::FlexEnd } else { AlignItems::Stretch };
    }
    let mut wanted = (**bar).clone();
    wanted.right = px(14);
    wanted.bottom = px(if tall { 18 } else { 14 });
    wanted.left = if tall { px(14) } else { auto() };
    wanted.width = if tall { auto() } else { px(208) };
    wanted.flex_direction = if tall { FlexDirection::Row } else { FlexDirection::Column };
    wanted.flex_wrap = if tall { FlexWrap::WrapReverse } else { FlexWrap::NoWrap };
    wanted.justify_content = if tall { JustifyContent::Center } else { JustifyContent::FlexEnd };
    if **bar != wanted {
        **bar = wanted;
    }
    for mut node in &mut buttons {
        let width = if tall { percent(48) } else { percent(100) };
        if node.width != width {
            node.width = width;
        }
    }
}

/// Menus hide the whole HUD; admiring hides all but its own button.
fn admire(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    menu: Res<Menu>,
    mut admiring: ResMut<Admiring>,
    mut chime: MessageWriter<Chime>,
    mut parts: Query<(&mut Visibility, Has<Chrome>, Has<InGame>)>,
) {
    if menu.playing() && keys.just_pressed(settings.keys[ADMIRE]) {
        chime.write(Chime::Menu);
        admiring.0 = !admiring.0;
    }
    for (mut visibility, chrome, in_game) in &mut parts {
        if !chrome && !in_game {
            continue;
        }
        let hidden = (in_game && !menu.playing()) || (chrome && admiring.0);
        visibility.set_if_neq(if hidden { Visibility::Hidden } else { Visibility::Inherited });
    }
}

fn journey(game: Res<Game>, mut segments: Query<(&Segment, &mut Node)>) {
    let g = game.economy.growth() as f32;
    for (segment, mut node) in &mut segments {
        let width = percent((g - segment.0 as f32).clamp(0.0, 1.0) * 100.0);
        if node.width != width {
            node.width = width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_shows_only_when_time_alone_will_pay() {
        assert_eq!(wait(100.0, 100.0, 5.0), "");
        assert_eq!(wait(100.0, 0.0, 0.0), "");
        assert_eq!(wait(100.0, 1.0, 10.0), "    10s");
        assert_eq!(wait(7200.0, 0.0, 1.0), "    2h 00m");
    }

    #[test]
    fn the_stage_line_names_the_stage_until_the_tree_is_complete() {
        let young = Economy { lifetime: 0.0, ..Default::default() };
        assert!(stage_line(&young).starts_with("The Beginning   "));
        let complete = Economy { lifetime: economy::THRESHOLDS[5], ..Default::default() };
        assert_eq!(stage_line(&complete), "Complete");
    }
}
