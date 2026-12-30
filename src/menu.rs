//! Title, pause and settings screens, by pointer, touch or keyboard.

use bevy::picking::hover::Hovered;
use bevy::window::CursorMoved;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, observe};

use crate::audio::Chime;
use crate::economy::{self, STAGE_NAMES};
use crate::feel::Pop;
use crate::hud::stage_line;
use crate::settings::{ACTIONS, Device, Field, PAUSE, Settings, key_name};
use crate::{Game, save};

const VEIL: Color = Color::srgba(0.02, 0.04, 0.07, 0.34);
const CARD: Color = Color::srgba(0.03, 0.06, 0.09, 0.82);
const ITEM: Color = Color::srgba(1.0, 1.0, 1.0, 0.07);
const ITEM_FOCUS: Color = Color::srgba(1.0, 1.0, 1.0, 0.22);
const ITEM_ON: Color = Color::srgba(0.76, 0.87, 0.72, 0.20);
const TEXT: Color = Color::srgb(0.97, 0.96, 0.93);
const DIM: Color = Color::srgb(0.80, 0.83, 0.83);
const SAGE: Color = Color::srgb(0.76, 0.87, 0.72);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Graphics,
    Audio,
    Gameplay,
    Controls,
    Access,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::Graphics, Tab::Audio, Tab::Gameplay, Tab::Controls, Tab::Access];

    fn name(self) -> &'static str {
        match self {
            Tab::Access => "Accessibility",
            Tab::Graphics => "Graphics",
            Tab::Audio => "Audio",
            Tab::Gameplay => "Gameplay",
            Tab::Controls => "Controls",
        }
    }

    fn fields(self) -> &'static [Field] {
        match self {
            Tab::Graphics if cfg!(target_arch = "wasm32") => &[Field::Quality, Field::Resolution, Field::Shadows, Field::Detail],
            Tab::Graphics => &[Field::Quality, Field::Shadows, Field::Detail],
            Tab::Audio => &[Field::Master, Field::Music, Field::Effects, Field::Ambient],
            Tab::Gameplay => &[Field::Zoom, Field::Sway, Field::DayCycle],
            Tab::Controls => &[],
            Tab::Access => &[Field::UiSize, Field::Contrast, Field::ReduceMotion],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Playing,
    Paused,
    Settings(Tab),
    /// Pick a stage to start from; nothing is saved.
    Stages,
    /// Asking before the tree is replaced.
    Confirm,
    Farewell,
}

#[derive(Resource)]
pub struct Menu {
    pub screen: Screen,
    /// Where leaving the settings or the question goes back to.
    back: Screen,
    focus: usize,
    /// The action waiting for a key.
    listening: Option<usize>,
    pending: Vec<Action>,
    dirty: bool,
}

impl Menu {
    pub fn new(screen: Screen) -> Self {
        Self { screen, back: Screen::Title, focus: 0, listening: None, pending: Vec::new(), dirty: true }
    }

    pub fn playing(&self) -> bool {
        self.screen == Screen::Playing
    }

    pub fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.focus = 0;
        self.listening = None;
        self.dirty = true;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Play,
    Resume,
    OpenSettings,
    Open(Tab),
    Stages,
    Jump(usize),
    Back,
    AskNew,
    StartNew,
    ToTitle,
    Leave,
    Step(Field, i8),
    Rebind(usize),
    Defaults,
    Fullscreen,
}

#[derive(Component)]
struct MenuRoot;

/// The tab being shown.
#[derive(Component)]
struct Selected;

/// A focusable control, in keyboard order.
#[derive(Component)]
struct Item(usize, Action);

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (keyboard, act, draw, place, highlight).chain().in_set(MenuSystems));
    }
}

#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct MenuSystems;

fn keyboard(
    mut menu: ResMut<Menu>,
    mut settings: ResMut<Settings>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    items: Query<&Item>,
    mut chime: MessageWriter<Chime>,
) {
    if let Some(action) = menu.listening {
        let pressed = keys.get_just_pressed().next().copied();
        if let Some(key) = pressed {
            if settings.bind(action, key) {
                menu.listening = None;
                menu.dirty = true;
            }
            keys.clear();
        }
        return;
    }
    let pause = keys.just_pressed(settings.keys[PAUSE]);
    if menu.playing() {
        if pause {
            chime.write(Chime::Menu);
            menu.go(Screen::Paused);
            keys.clear();
        }
        return;
    }
    let count = items.iter().count();
    if count == 0 {
        return;
    }
    let current = items.iter().find(|i| i.0 == menu.focus).map(|i| i.1);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if keys.just_pressed(KeyCode::ArrowDown) || (keys.just_pressed(KeyCode::Tab) && !shift) {
        menu.focus = (menu.focus + 1) % count;
    }
    if keys.just_pressed(KeyCode::ArrowUp) || (keys.just_pressed(KeyCode::Tab) && shift) {
        menu.focus = (menu.focus + count - 1) % count;
    }
    // Left and right adjust the focused line.
    if let Some(Action::Step(field, _)) = current {
        let step = i8::from(keys.just_pressed(KeyCode::ArrowRight)) - i8::from(keys.just_pressed(KeyCode::ArrowLeft));
        if step != 0 {
            menu.pending.push(Action::Step(field, step));
        }
    }
    if keys.any_just_pressed([KeyCode::Enter, KeyCode::Space]) {
        menu.pending.extend(current);
    } else if keys.just_pressed(KeyCode::Escape) || pause {
        let out = match menu.screen {
            Screen::Paused => Some(Action::Resume),
            Screen::Settings(_) | Screen::Stages | Screen::Confirm => Some(Action::Back),
            Screen::Farewell => Some(Action::ToTitle),
            Screen::Title | Screen::Playing => None,
        };
        menu.pending.extend(out);
    }
    // A key that worked the menu must not also reach the game.
    keys.clear();
}

fn act(
    mut menu: ResMut<Menu>,
    mut settings: ResMut<Settings>,
    mut game: ResMut<Game>,
    device: Res<Device>,
    mut chime: MessageWriter<Chime>,
    mut exit: MessageWriter<AppExit>,
    mut windows: Query<&mut Window>,
) {
    if menu.pending.is_empty() {
        return;
    }
    for action in std::mem::take(&mut menu.pending) {
        chime.write(Chime::Menu);
        match action {
            Action::Play | Action::Resume => menu.go(Screen::Playing),
            Action::OpenSettings => {
                menu.back = menu.screen;
                menu.go(Screen::Settings(Tab::Graphics));
            }
            Action::Open(tab) => {
                menu.go(Screen::Settings(tab));
                menu.focus = Tab::ALL.iter().position(|&t| t == tab).unwrap_or(0);
            }
            Action::Stages => {
                menu.back = menu.screen;
                menu.go(Screen::Stages);
            }
            Action::Jump(stage) => {
                game.preview_at(economy::stage_start(stage));
                menu.go(Screen::Playing);
            }
            Action::Back => {
                let back = menu.back;
                menu.go(back);
            }
            Action::AskNew => {
                menu.back = menu.screen;
                menu.go(Screen::Confirm);
            }
            Action::StartNew => {
                game.restart();
                save::store(&game);
                menu.go(Screen::Playing);
            }
            Action::ToTitle => {
                save::store(&game);
                menu.go(Screen::Title);
            }
            Action::Leave => {
                save::store(&game);
                // A browser tab cannot be closed by the page, so say it is safe to.
                if cfg!(target_arch = "wasm32") {
                    menu.go(Screen::Farewell);
                } else {
                    exit.write(AppExit::Success);
                }
            }
            Action::Step(field, step) => {
                settings.change(field, step, *device);
                menu.dirty = true;
            }
            Action::Rebind(i) => {
                menu.listening = Some(i);
                menu.dirty = true;
            }
            Action::Defaults => {
                *settings = Settings::new(*device);
                menu.dirty = true;
            }
            Action::Fullscreen => toggle_fullscreen(&mut windows),
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn toggle_fullscreen(_: &mut Query<&mut Window>) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    if document.fullscreen_element().is_some() {
        document.exit_fullscreen();
    } else if let Some(root) = document.document_element()
        && root.request_fullscreen().is_err()
    {
        bevy::log::warn!("fullscreen was refused");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn toggle_fullscreen(windows: &mut Query<&mut Window>) {
    use bevy::window::{MonitorSelection, WindowMode};
    for mut window in windows {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

/// Phones such as the iPhone offer no fullscreen to pages.
fn can_fullscreen() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.fullscreen_enabled())
    }
    #[cfg(not(target_arch = "wasm32"))]
    true
}

fn words(words: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(words.into()),
        TextFont { font_size: FontSize::Px(size), ..default() },
        TextColor(color),
        TextLayout::justify(Justify::Center),
        Pickable::IGNORE,
    )
}

/// Builds the buttons of one screen, numbering them for the keyboard.
struct Page<'a, 'w> {
    card: &'a mut ChildSpawnerCommands<'w>,
    next: usize,
}

fn button<'a>(
    parent: &'a mut ChildSpawnerCommands,
    next: &mut usize,
    label: impl Into<String>,
    action: Action,
    min_width: f32,
) -> EntityCommands<'a> {
    let order = *next;
    *next += 1;
    let mut spawned = parent.spawn((
        Item(order, action),
        Node {
            min_width: px(min_width),
            min_height: px(40),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(12), px(6)),
            border_radius: BorderRadius::all(px(14)),
            ..default()
        },
        Button,
        Hovered::default(),
        BackgroundColor(ITEM),
        children![words(label, 16.0, TEXT)],
    ));
    spawned.insert(observe(move |_: On<Activate>, mut menu: ResMut<Menu>| menu.pending.push(action)));
    spawned
}

impl Page<'_, '_> {
    fn title(&mut self, text: &str, size: f32) {
        self.card.spawn(words(text, size, TEXT));
    }

    fn note(&mut self, text: impl Into<String>, color: Color) {
        self.card.spawn(words(text, 14.0, color));
    }

    fn button(&mut self, label: &str, action: Action) {
        button(self.card, &mut self.next, label, action, 220.0);
    }

    fn row(&mut self, label: &str, fill: impl FnOnce(&mut ChildSpawnerCommands, &mut usize)) {
        let next = &mut self.next;
        self.card
            .spawn(Node { width: px(310), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(8), ..default() })
            .with_children(|row| {
                row.spawn(words(label, 14.0, DIM));
                row.spawn(Node { column_gap: px(4), align_items: AlignItems::Center, ..default() })
                    .with_children(|controls| fill(controls, next));
            });
    }

    fn settings(&mut self, tab: Tab, settings: &Settings, listening: Option<usize>) {
        let next = &mut self.next;
        self.card
            .spawn(Node { width: px(330), flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, column_gap: px(4), row_gap: px(4), ..default() })
            .with_children(|tabs| {
                for t in Tab::ALL {
                    let mut spawned = button(tabs, next, t.name(), Action::Open(t), 0.0);
                    if t == tab {
                        spawned.insert(Selected);
                    }
                }
            });
        for &field in tab.fields() {
            self.row(field.label(), |controls, next| {
                button(controls, next, "<", Action::Step(field, -1), 40.0);
                controls.spawn((
                    Node { width: px(96), justify_content: JustifyContent::Center, ..default() },
                    children![words(settings.value(field), 14.0, TEXT)],
                ));
                button(controls, next, ">", Action::Step(field, 1), 40.0);
            });
        }
        if tab == Tab::Controls {
            for (i, name) in ACTIONS.iter().enumerate() {
                self.row(name, |controls, next| {
                    let key = if listening == Some(i) { "Press a key" } else { key_name(settings.keys[i]) };
                    button(controls, next, key, Action::Rebind(i), 100.0);
                });
            }
            self.note("Click or tap the scene to nurture the tree.\nMenus: arrows or Tab, Enter, Esc.", DIM);
        }
        if tab == Tab::Graphics && can_fullscreen() {
            self.button("Toggle fullscreen", Action::Fullscreen);
        }
        self.button("Restore defaults", Action::Defaults);
        self.button("Back", Action::Back);
    }
}

fn draw(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    settings: Res<Settings>,
    game: Res<Game>,
    old: Query<Entity, With<MenuRoot>>,
    mut shown: Local<Option<Screen>>,
) {
    // The automatic preset can change under an open menu.
    if !menu.dirty && !(settings.is_changed() && !menu.playing()) {
        return;
    }
    menu.dirty = false;
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let screen = menu.screen;
    // Only a new screen animates; adjusting a value redraws in place.
    let fresh = shown.replace(screen).is_none_or(|was| std::mem::discriminant(&was) != std::mem::discriminant(&screen));
    if screen == Screen::Playing {
        return;
    }
    let listening = menu.listening;
    let started = game.economy.lifetime > 0.0;
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(VEIL),
            GlobalZIndex(10),
        ))
        .with_children(|root| {
            let mut card = root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(8),
                    padding: UiRect::all(px(18)),
                    border_radius: BorderRadius::all(px(24)),
                    ..default()
                },
                BackgroundColor(CARD),
            ));
            if fresh {
                card.insert(Pop::default());
            }
            card.with_children(|card| {
                let mut page = Page { card, next: 0 };
                match screen {
                    Screen::Title => {
                        page.title("Infinitree", 32.0);
                        page.note("From a single leaf to infinity.", SAGE);
                        if let Some(notice) = game.notice {
                            page.note(notice, DIM);
                        }
                        if started {
                            page.note(stage_line(&game.economy), DIM);
                        }
                        page.button(if started { "Continue" } else { "Begin" }, Action::Play);
                        if started {
                            page.note("Another tree can be planted any time.", SAGE);
                            page.button("New tree", Action::AskNew);
                        }
                        page.button("Jump to stage", Action::Stages);
                        page.button("Settings", Action::OpenSettings);
                        page.button("Save and leave", Action::Leave);
                    }
                    Screen::Paused => {
                        page.title("Paused", 22.0);
                        // Pausing saves, so closing the tab here loses nothing.
                        if save::store(&game) {
                            page.note("Your tree is saved.", SAGE);
                        } else {
                            page.note("This browser is not keeping your progress.", DIM);
                        }
                        page.button("Resume", Action::Resume);
                        page.button("Settings", Action::OpenSettings);
                        page.button("Restart", Action::AskNew);
                        page.button("Main menu", Action::ToTitle);
                    }
                    Screen::Settings(tab) => page.settings(tab, &settings, listening),
                    Screen::Stages => {
                        page.title("Jump to a stage", 20.0);
                        page.note("Progress is not saved in this view.", DIM);
                        for (i, name) in STAGE_NAMES.iter().enumerate() {
                            page.button(&format!("{}. {name}", i + 1), Action::Jump(i + 1));
                        }
                        page.button("Back", Action::Back);
                    }
                    Screen::Confirm => {
                        page.title("Plant a new tree?", 20.0);
                        page.note("This tree and its progress will be gone for good.", DIM);
                        page.button("Keep my tree", Action::Back);
                        page.button("Plant a new one", Action::StartNew);
                    }
                    Screen::Farewell => {
                        page.title("Your tree is saved", 20.0);
                        page.note("It is safe to close this tab.", DIM);
                        page.button("Back", Action::ToTitle);
                    }
                    Screen::Playing => {}
                }
            });
            if screen == Screen::Title {
                root.spawn((
                    Node { position_type: PositionType::Absolute, left: px(16), bottom: px(12), ..default() },
                    children![words(concat!("v", env!("CARGO_PKG_VERSION")), 12.0, DIM)],
                ));
            }
        });
}

/// Title and pause stand aside so the tree stays in view.
fn place(menu: Res<Menu>, window: Single<&Window>, mut roots: Query<&mut Node, With<MenuRoot>>) {
    let aside = matches!(menu.screen, Screen::Title | Screen::Paused);
    let tall = window.width() < window.height() * 0.8;
    for mut root in &mut roots {
        // Every field is set each time, so turning the screen undoes the last shape.
        let (across, down, padding) = if aside && tall {
            (JustifyContent::Center, AlignItems::FlexEnd, UiRect::bottom(percent(6)))
        } else if aside && window.width() > window.height() * 1.1 {
            (JustifyContent::FlexStart, AlignItems::Center, UiRect::left(percent(7)))
        } else {
            (JustifyContent::Center, AlignItems::Center, UiRect::ZERO)
        };
        let mut wanted = root.clone();
        (wanted.justify_content, wanted.align_items, wanted.padding) = (across, down, padding);
        root.set_if_neq(wanted);
    }
}

fn highlight(
    mut menu: ResMut<Menu>,
    mut moved: MessageReader<CursorMoved>,
    mut items: Query<(&Item, &Hovered, Has<Selected>, &mut BackgroundColor)>,
) {
    // Mouse and keyboard share one highlight.
    if moved.read().count() > 0
        && let Some((item, ..)) = items.iter().find(|i| i.1.get())
        && menu.focus != item.0
    {
        menu.focus = item.0;
    }
    for (item, hovered, selected, mut color) in &mut items {
        let fill = match (item.0 == menu.focus || hovered.get(), selected) {
            (true, _) => ITEM_FOCUS,
            (false, true) => ITEM_ON,
            (false, false) => ITEM,
        };
        color.set_if_neq(BackgroundColor(fill));
    }
}
