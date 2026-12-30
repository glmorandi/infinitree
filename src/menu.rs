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
use crate::theme::{self, BODY, CAPTION, EMBER, INK, INK_SOFT, LABEL, LEAF, PAPER, PAPER_DEEP, TITLE, VEIL};
use crate::{Game, save, shrink};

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
    /// Asking before the settings return to their defaults; remembers the tab to come back to.
    ConfirmDefaults(Tab),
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
    AskDefaults(Tab),
    RestoreDefaults(Tab),
    ToTitle,
    Leave,
    Step(Field, i8),
    Rebind(usize),
    Fullscreen,
}

impl Action {
    /// The one thing a screen invites the player to do.
    fn primary(self) -> bool {
        matches!(self, Action::Play | Action::Resume)
    }

    /// A choice that throws progress or settings away.
    fn danger(self) -> bool {
        matches!(self, Action::AskNew | Action::StartNew | Action::AskDefaults(_) | Action::RestoreDefaults(_))
    }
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
            Screen::ConfirmDefaults(tab) => Some(Action::Open(tab)),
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
            Action::AskDefaults(tab) => menu.go(Screen::ConfirmDefaults(tab)),
            Action::RestoreDefaults(tab) => {
                *settings = Settings::new(*device);
                menu.go(Screen::Settings(tab));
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
    (Text::new(words.into()), theme::text(size, color), TextLayout::justify(Justify::Center))
}

/// Builds the buttons of one screen, numbering them for the keyboard.
struct Page<'a, 'w> {
    card: &'a mut ChildSpawnerCommands<'w>,
    next: usize,
    /// Node height of a button, grown on phones so a finger can hit it.
    target: f32,
    serif: Handle<Font>,
}

fn button<'a>(parent: &'a mut ChildSpawnerCommands, next: &mut usize, label: impl Into<String>, action: Action, min_width: f32, height: f32, font: Handle<Font>) -> EntityCommands<'a> {
    let order = *next;
    *next += 1;
    let ink = if action.primary() {
        PAPER
    } else if action.danger() {
        EMBER
    } else {
        INK
    };
    let mut spawned = parent.spawn((
        Item(order, action),
        theme::button_frame(height, min_width),
        Button,
        Hovered::default(),
        BackgroundColor(Color::NONE),
        children![(Text::new(label), theme::face(font, BODY, ink), TextLayout::justify(Justify::Center))],
    ));
    spawned.insert(observe(move |_: On<Activate>, mut menu: ResMut<Menu>| menu.pending.push(action)));
    spawned
}

impl Page<'_, '_> {
    fn title(&mut self, text: &str, size: f32) {
        self.card.spawn((
            Text::new(text),
            TextFont { font: self.serif.clone().into(), font_size: FontSize::Px(size), ..default() },
            TextColor(INK),
            TextLayout::justify(Justify::Center),
            Pickable::IGNORE,
        ));
    }

    fn note(&mut self, text: impl Into<String>, color: Color) {
        self.card.spawn(words(text, LABEL, color));
    }

    fn button(&mut self, label: &str, action: Action) {
        button(self.card, &mut self.next, label, action, 220.0, self.target, self.serif.clone());
    }

    fn row(&mut self, label: &str, fill: impl FnOnce(&mut ChildSpawnerCommands, &mut usize)) {
        let next = &mut self.next;
        self.card
            .spawn(Node { width: px(310), justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: px(8), ..default() })
            .with_children(|row| {
                row.spawn(words(label, LABEL, INK_SOFT));
                row.spawn(Node { column_gap: px(4), align_items: AlignItems::Center, ..default() })
                    .with_children(|controls| fill(controls, next));
            });
    }

    fn settings(&mut self, tab: Tab, settings: &Settings, listening: Option<usize>) {
        let target = self.target;
        let serif = self.serif.clone();
        let next = &mut self.next;
        self.card
            .spawn(Node { width: px(330), flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, column_gap: px(4), row_gap: px(4), ..default() })
            .with_children(|tabs| {
                for t in Tab::ALL {
                    let mut spawned = button(tabs, next, t.name(), Action::Open(t), 0.0, target, serif.clone());
                    if t == tab {
                        spawned.insert(Selected);
                    }
                }
            });
        for &field in tab.fields() {
            self.row(field.label(), |controls, next| {
                button(controls, next, "<", Action::Step(field, -1), 40.0, target, serif.clone());
                controls.spawn((
                    Node { width: px(96), justify_content: JustifyContent::Center, ..default() },
                    children![words(settings.value(field), LABEL, INK)],
                ));
                button(controls, next, ">", Action::Step(field, 1), 40.0, target, serif.clone());
            });
        }
        if tab == Tab::Controls {
            for (i, name) in ACTIONS.iter().enumerate() {
                self.row(name, |controls, next| {
                    let key = if listening == Some(i) { "Press a key" } else { key_name(settings.keys[i]) };
                    button(controls, next, key, Action::Rebind(i), 100.0, target, serif.clone());
                });
            }
            self.note("Click or tap the scene to nurture the tree.\nMenus: arrows or Tab, Enter, Esc.", INK_SOFT);
        }
        if tab == Tab::Graphics && can_fullscreen() {
            self.button("Toggle fullscreen", Action::Fullscreen);
        }
        let next = &mut self.next;
        self.card.spawn(Node { flex_direction: FlexDirection::Row, column_gap: px(16), ..default() }).with_children(|footer| {
            button(footer, next, "Restore defaults", Action::AskDefaults(tab), 0.0, target, serif.clone());
            button(footer, next, "Back", Action::Back, 0.0, target, serif.clone());
        });
    }
}

fn draw(
    mut commands: Commands,
    mut menu: ResMut<Menu>,
    settings: Res<Settings>,
    game: Res<Game>,
    scale: Res<UiScale>,
    device: Res<Device>,
    serif: Res<theme::Serif>,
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
    let target = theme::target(40.0, scale.0, shrink(&settings), device.mobile);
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
                    padding: UiRect::all(px(22)),
                    border_radius: BorderRadius::all(px(4)),
                    ..default()
                },
                BackgroundColor(PAPER),
            ));
            if fresh {
                card.insert(Pop::default());
            }
            card.with_children(|card| {
                let mut page = Page { card, next: 0, target, serif: serif.0.clone() };
                match screen {
                    Screen::Title => {
                        page.title("Infinitree", TITLE);
                        page.note("From a single leaf to infinity.", LEAF);
                        if let Some(notice) = game.notice {
                            page.note(notice, INK_SOFT);
                        }
                        if started {
                            page.note(stage_line(&game.economy), INK_SOFT);
                        }
                        page.button(if started { "Continue" } else { "Begin" }, Action::Play);
                        if started {
                            page.note("Another tree can be planted any time.", LEAF);
                            page.button("New tree", Action::AskNew);
                        }
                        page.button("Jump to stage", Action::Stages);
                        page.button("Settings", Action::OpenSettings);
                        page.button("Save and leave", Action::Leave);
                    }
                    Screen::Paused => {
                        page.title("Paused", TITLE);
                        // Pausing saves, so closing the tab here loses nothing.
                        if game.preview {
                            page.note("This view is not saved.", INK_SOFT);
                        } else if save::store(&game) {
                            page.note("Your tree is saved.", LEAF);
                        } else {
                            page.note("This browser is not keeping your progress.", INK_SOFT);
                        }
                        page.button("Resume", Action::Resume);
                        page.button("Settings", Action::OpenSettings);
                        page.button("Restart", Action::AskNew);
                        page.button("Main menu", Action::ToTitle);
                    }
                    Screen::Settings(tab) => page.settings(tab, &settings, listening),
                    Screen::Stages => {
                        page.title("Jump to a stage", TITLE);
                        page.note("Progress is not saved in this view.", INK_SOFT);
                        for (i, name) in STAGE_NAMES.iter().enumerate() {
                            page.button(&format!("{}. {name}", i + 1), Action::Jump(i + 1));
                        }
                        page.button("Back", Action::Back);
                    }
                    Screen::Confirm => {
                        page.title("Plant a new tree?", TITLE);
                        page.note("This tree and its progress will be gone for good.", INK_SOFT);
                        page.button("Keep my tree", Action::Back);
                        page.button("Plant a new one", Action::StartNew);
                    }
                    Screen::ConfirmDefaults(tab) => {
                        page.title("Restore default settings?", TITLE);
                        page.note("Key bindings, volumes and graphics go back to their starting values.", INK_SOFT);
                        page.button("Keep my settings", Action::Open(tab));
                        page.button("Restore defaults", Action::RestoreDefaults(tab));
                    }
                    Screen::Farewell => {
                        if game.preview {
                            page.title("This view was not saved", TITLE);
                            page.note("Your saved tree is as you left it.", INK_SOFT);
                        } else {
                            page.title("Your tree is saved", TITLE);
                            page.note("It is safe to close this tab.", INK_SOFT);
                        }
                        page.button("Back", Action::ToTitle);
                    }
                    Screen::Playing => {}
                }
            });
            if screen == Screen::Title {
                root.spawn((
                    Node { position_type: PositionType::Absolute, left: px(16), bottom: px(12), ..default() },
                    Text::new(concat!("v", env!("CARGO_PKG_VERSION"))),
                    theme::text(CAPTION, INK_SOFT),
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
    mut items: Query<(&Item, &Hovered, Has<Selected>, &mut BackgroundColor, &mut Outline, &mut BorderColor)>,
) {
    // Mouse and keyboard share one highlight.
    if moved.read().count() > 0
        && let Some((item, ..)) = items.iter().find(|i| i.1.get())
        && menu.focus != item.0
    {
        menu.focus = item.0;
    }
    for (item, hovered, selected, mut fill, mut ring, mut rule) in &mut items {
        let focused = item.0 == menu.focus;
        let lit = focused || hovered.get();
        let wanted_fill = if item.1.primary() {
            LEAF
        } else if lit {
            PAPER_DEEP
        } else {
            Color::NONE
        };
        fill.set_if_neq(BackgroundColor(wanted_fill));
        let ring_color = if focused { INK } else { Color::NONE };
        if ring.color != ring_color {
            ring.color = ring_color;
        }
        let underline = if selected { LEAF } else { theme::RULE };
        if rule.bottom != underline {
            rule.bottom = underline;
        }
    }
}
