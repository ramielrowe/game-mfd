//! UI rendering for MFD windows. Each MFD window has its own 2D camera and UI
//! root; pages are rebuilt as Bevy UI nodes when `CurrentPage` changes.

use std::time::Duration;

use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::ui::ComputedNode;
use bevy::window::WindowRef;

use crate::buttons::ButtonKind;
use crate::formats::Formats;
use crate::input::{BoundJoystick, Held, HoldPrompt, HoldStage};
use crate::layout::{Horizontal, SlotPos, UI_AREA, UI_FRAME_LEFT, UI_FRAME_TOP, Vertical, slot_position};
use crate::pages::{CurrentPage, InitPage, Page, PageRegistry};
use crate::readout::{Line, MAX_CHARS};
use crate::settings::{ColorClass, MfdSettings};
use crate::ship::{Controls, Warning};
use crate::telemetry::{Outcome, Ship};
use crate::trade::{FilterFace, Setting, TableView, Trade};

/// Marker placed on the MFD window entity itself.
#[derive(Component, Debug, Clone, Copy)]
pub struct MfdWindow {
    pub index: u32,
}

/// The MFD display font, loaded once at startup. Cascadia Mono — the monospace
/// face the Python implementation names in `mfd_settings.py`. Bundled under
/// `assets/fonts/` (SIL OFL, redistributable).
///
/// Note: this is the variable font's default (Regular) weight. Bevy 0.16's
/// `TextFont` has no weight selector, so the bold buttons of the Python UI
/// render at regular weight here — bundling a static `CascadiaMono-Bold.ttf`
/// and a second handle is the way to restore bold if it's wanted.
#[derive(Resource, Debug, Clone)]
pub struct MfdFont(pub Handle<Font>);

/// Startup system: kicks off loading the MFD font into a `Handle<Font>`.
/// Runs in `Startup`, so `MfdFont` exists before the first `rebuild_pages`.
pub fn load_mfd_font(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(MfdFont(assets.load("fonts/CascadiaMono.ttf")));
}

/// UI root node for an MFD window — children are the bezel buttons for the
/// current page, plus the outer screen frame.
#[derive(Component, Debug, Clone, Copy)]
pub struct MfdUiRoot {
    pub window: Entity,
}

/// Spawns a camera + UI root for each newly-added MFD window.
pub fn setup_mfd_ui(
    mut commands: Commands,
    windows: Query<Entity, Added<MfdWindow>>,
) {
    for window in windows.iter() {
        let camera = commands
            .spawn((
                Camera2d,
                Camera {
                    target: RenderTarget::Window(WindowRef::Entity(window)),
                    ..default()
                },
            ))
            .id();

        // The UI root fills the full 768x1024 window. The actual MFD content
        // frame is anchored to the bottom 768px using explicit absolute
        // positioning (the physical MFD's active LCD region sits in the
        // bottom-square portion of the 768x1024 reported surface).
        commands.spawn((
            MfdUiRoot { window },
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                ..default()
            },
            BackgroundColor(Color::BLACK),
            UiTargetCamera(camera),
        ));
    }
}

/// Rebuilds button nodes for any window whose page content changed.
///
/// A rebuild is triggered when the window's `CurrentPage`, `Formats`, `Trade` or
/// `MfdSettings` change, when SWAP comes or goes because an MFD did, or when the shared `PageRegistry` / per-window `InitPage` change —
/// the latter two cover in-place button-state edits (e.g. toggling a button),
/// which mutate the page data without changing which page is shown. A press or
/// release rebuilds its own window, and a change in the ship state rebuilds the
/// windows whose page shows any of it.
pub fn rebuild_pages(
    mut commands: Commands,
    registry: Res<PageRegistry>,
    ship: Res<Ship>,
    font: Res<MfdFont>,
    windows: Query<(
        Entity,
        Ref<CurrentPage>,
        Ref<MfdSettings>,
        Ref<Held>,
        Ref<Formats>,
        Ref<Trade>,
        Option<Ref<InitPage>>,
        Has<BoundJoystick>,
    )>,
    roots: Query<(Entity, &MfdUiRoot, Option<&Children>)>,
    mut could_swap: Local<bool>,
) {
    let registry_changed = registry.is_changed();
    // SWAP shows only while there are two MFDs to swap, on every page that has it.
    let can_swap = windows.iter().filter(|w| w.7).count() > 1;
    let can_swap_changed = std::mem::replace(&mut *could_swap, can_swap) != can_swap;

    for (window_entity, current, settings, held, formats, trade, init_page, _) in windows.iter() {
        let page: Option<&Page> = match *current {
            CurrentPage::Init => init_page.as_deref().map(|p| &p.0),
            CurrentPage::Registered(id) => registry.get(id),
        };
        let init_changed = init_page.as_ref().is_some_and(|p| p.is_changed());
        let ship_changed = ship.is_changed() && page.is_some_and(Page::is_live);
        if !(registry_changed
            || current.is_changed()
            || settings.is_changed()
            || held.is_changed()
            || formats.is_changed()
            || trade.is_changed()
            || can_swap_changed
            || init_changed
            || ship_changed)
        {
            continue;
        }

        let Some((root_entity, _, children)) =
            roots.iter().find(|(_, r, _)| r.window == window_entity)
        else {
            continue;
        };

        // Despawn previous children.
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }

        let Some(page) = page else { continue };

        // 728x728 content frame, inset 20px from each visible edge of the
        // 768x1024 window's bottom-768 region so the MFD bezel buttons (which
        // overlap the LCD edges) don't clip our content.
        commands.entity(root_entity).with_children(|root| {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(UI_FRAME_LEFT),
                    top: Val::Px(UI_FRAME_TOP),
                    width: Val::Px(UI_AREA),
                    height: Val::Px(UI_AREA),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor(settings.color(ColorClass::Primary)),
            ))
            .with_children(|frame| {
                for (slot, button) in page.buttons.iter() {
                    let is_held = held.is_held(*slot, *current);
                    let visual = match button {
                        ButtonKind::Format(key) => formats
                            .face(*key, can_swap)
                            .map(|(label, on)| ButtonVisual::face(label, on, is_held)),
                        ButtonKind::Filter(key) => {
                            trade.face(*key).map(|face| ButtonVisual::filter(face, is_held))
                        },
                        _ => button_visual(button, is_held, &ship.0.controls),
                    };
                    if let Some(visual) = visual {
                        spawn_button(frame, *slot, visual, &settings, &font);
                    }
                }
                if let Some((above, text)) = page.caption {
                    spawn_caption(frame, above, text, &settings, &font);
                }
                // The prompt takes over the centre, as the F-16's jettison page does.
                if let Some(prompt) = &held.prompt {
                    spawn_prompt(frame, prompt, &settings, &font);
                    return;
                }
                if let Some(table) = page.shown_table(&ship.0.controls) {
                    spawn_table(frame, &trade.view(table), &settings, &font);
                }
                if let Some(readout) = page.readout {
                    let lines = readout(&ship.0);
                    spawn_centre(frame, |c| spawn_lines(c, &lines, &settings, &font));
                }
            });
        });
    }
}

/// Fixed dimensions for the invisible centering wrapper used by center-anchored
/// slots. The bordered button auto-sizes within this; the wrapper just gives
/// Bevy UI a known size around which we can center the slot's anchor point.
const CENTER_WRAPPER_W: f32 = 100.0;
const CENTER_WRAPPER_H: f32 = 30.0;

/// MFD text size in logical pixels. The Python implementation specifies
/// `font_size=18` in *points*; pyglet rasterises at its default 96 DPI, so an
/// 18 pt glyph is `18 * 96/72 = 24` px tall. Bevy's `TextFont::font_size` is
/// already in pixels, so we use 24 here to match the pyglet visual size.
const MFD_FONT_SIZE: f32 = 24.0;

/// Text on a filled background, whatever the palette.
const INVERSE_TEXT: Color = Color::BLACK;

/// Vertical pitch of a multi-line label. Bevy's default line height is 1.2 em.
const LABEL_LINE_HEIGHT: f32 = MFD_FONT_SIZE * 1.2;

fn mfd_text(text: impl Into<String>, color: Color, font: &MfdFont) -> impl Bundle {
    (
        Text::new(text),
        TextFont { font: font.0.clone(), font_size: MFD_FONT_SIZE, ..default() },
        TextColor(color),
    )
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    slot: u8,
    v: ButtonVisual,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let mut pos = slot_position(slot);
    // The label positions are for one line. Beside the screen, let a longer
    // label grow both ways so it stays level with its bezel button.
    if !matches!(pos.anchor.horizontal, Horizontal::Center) {
        pos.y += v.label.matches('\n').count() as f32 * LABEL_LINE_HEIGHT / 2.0;
    }
    let (label_color, background) = if v.inverse {
        (INVERSE_TEXT, settings.color(v.label_color))
    } else {
        (settings.color(v.label_color), Color::NONE)
    };
    let outline_color = settings.color(v.outline_color);

    // The border is always 1px so the node's box (border-box sized) is the same
    // whether or not it's outlined — selecting a button only changes the border
    // colour, never its layout. An unselected button just has a transparent
    // border occupying that reserved 1px.
    let base_node = Node {
        padding: UiRect::axes(Val::Px(7.0), Val::Px(4.0)),
        border: UiRect::all(Val::Px(1.0)),
        // Don't let the fixed-width centering wrapper squeeze the button:
        // flex-shrink would otherwise cap its width and force long labels
        // (e.g. "WPN MAX", "QD ENG") to wrap. Python renders these on a single
        // line; flex_shrink: 0 keeps the button at its natural width.
        flex_shrink: 0.0,
        ..default()
    };
    let border = BorderColor(if v.outlined { outline_color } else { Color::NONE });
    let background = BackgroundColor(background);
    let text = (
        mfd_text(v.label, label_color, font),
        // Second lines line up with the edge the label sits on.
        TextLayout::new_with_justify(match pos.anchor.horizontal {
            Horizontal::Left => JustifyText::Left,
            Horizontal::Center => JustifyText::Center,
            Horizontal::Right => JustifyText::Right,
        }),
    );

    // Populates a bordered button node: the label, plus — for a crossed cycle
    // state — two diagonal lines. The lines start zero-sized; `size_cross_lines`
    // stretches and rotates them to the box's diagonals once layout has run.
    let crossed = v.crossed;
    let spawn_contents = move |b: &mut ChildSpawnerCommands| {
        b.spawn(text);
        if crossed {
            for _ in 0..2 {
                b.spawn((
                    Node { position_type: PositionType::Absolute, ..default() },
                    BackgroundColor(outline_color),
                    Transform::default(),
                    CrossLine,
                ));
            }
        }
    };

    let needs_wrapper = matches!(pos.anchor.horizontal, Horizontal::Center)
        || matches!(pos.anchor.vertical, Vertical::Center);

    if needs_wrapper {
        let wrapper = centering_wrapper(pos);
        parent.spawn(wrapper).with_children(|w| {
            let mut bx = w.spawn((base_node, border, background, BezelSlot(slot)));
            if crossed {
                bx.insert(CrossBox);
            }
            bx.with_children(spawn_contents);
        });
    } else {
        // Single auto-sized node anchored by corner.
        let mut node = base_node;
        node.position_type = PositionType::Absolute;
        match pos.anchor.horizontal {
            Horizontal::Left => node.left = Val::Px(pos.x),
            Horizontal::Right => node.right = Val::Px(UI_AREA - pos.x),
            Horizontal::Center => unreachable!(),
        }
        match pos.anchor.vertical {
            Vertical::Top => node.top = Val::Px(pos.y),
            Vertical::Bottom => node.bottom = Val::Px(UI_AREA - pos.y),
            Vertical::Center => unreachable!(),
        }
        let mut bx = parent.spawn((node, border, background, BezelSlot(slot)));
        if crossed {
            bx.insert(CrossBox);
        }
        bx.with_children(spawn_contents);
    }
}

/// Invisible wrapper used whenever a slot has at least one `Center` anchor.
/// Always fixes the wrapper's width (so horizontal centering has something to
/// center against); height is auto when the vertical anchor is Top/Bottom (so
/// the wrapper sizes to the bordered node and anchors cleanly to that edge),
/// and fixed when the vertical anchor is Center (so we have a known center
/// y to position the wrapper around).
fn centering_wrapper(pos: SlotPos) -> Node {
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: Val::Px(CENTER_WRAPPER_W),
        ..default()
    };
    match (pos.anchor.horizontal, pos.anchor.vertical) {
        (Horizontal::Center, Vertical::Top) => {
            node.left = Val::Px(pos.x - CENTER_WRAPPER_W / 2.0);
            node.top = Val::Px(pos.y);
            node.justify_content = JustifyContent::Center;
            node.align_items = AlignItems::FlexStart;
        }
        (Horizontal::Center, Vertical::Bottom) => {
            node.left = Val::Px(pos.x - CENTER_WRAPPER_W / 2.0);
            node.bottom = Val::Px(UI_AREA - pos.y);
            node.justify_content = JustifyContent::Center;
            node.align_items = AlignItems::FlexEnd;
        }
        (Horizontal::Center, Vertical::Center) => {
            node.left = Val::Px(pos.x - CENTER_WRAPPER_W / 2.0);
            node.top = Val::Px(pos.y - CENTER_WRAPPER_H / 2.0);
            node.height = Val::Px(CENTER_WRAPPER_H);
            node.justify_content = JustifyContent::Center;
            node.align_items = AlignItems::Center;
        }
        (Horizontal::Left, Vertical::Center) => {
            node.left = Val::Px(pos.x);
            node.top = Val::Px(pos.y - CENTER_WRAPPER_H / 2.0);
            node.height = Val::Px(CENTER_WRAPPER_H);
            node.justify_content = JustifyContent::FlexStart;
            node.align_items = AlignItems::Center;
        }
        (Horizontal::Right, Vertical::Center) => {
            node.left = Val::Px(pos.x - CENTER_WRAPPER_W);
            node.top = Val::Px(pos.y - CENTER_WRAPPER_H / 2.0);
            node.height = Val::Px(CENTER_WRAPPER_H);
            node.justify_content = JustifyContent::FlexEnd;
            node.align_items = AlignItems::Center;
        }
        _ => unreachable!(
            "centering_wrapper only handles slots with at least one Center anchor"
        ),
    }
    node
}

/// Marker tying a UI node to its bezel slot (for later input → highlight wiring).
#[derive(Component, Debug, Clone, Copy)]
pub struct BezelSlot(pub u8);

/// The render-relevant facts about a button, extracted from its `ButtonKind`.
struct ButtonVisual {
    label: String,
    /// Colour class of the label text, or of its background when `inverse`.
    label_color: ColorClass,
    /// Colour class of the outline (and of the cross, when crossed).
    outline_color: ColorClass,
    /// Whether to draw the 1px border.
    outlined: bool,
    /// Whether to draw a diagonal cross over the button.
    crossed: bool,
    /// Black text on a filled background: on, or selected.
    inverse: bool,
}

impl ButtonVisual {
    /// A label in inverse video if `highlighted`, outlined while held.
    fn face(label: &str, highlighted: bool, held: bool) -> Self {
        Self {
            label: label.to_string(),
            label_color: ColorClass::Primary,
            // A primary outline would vanish against the primary fill.
            outline_color: if highlighted { ColorClass::Highlight } else { ColorClass::Primary },
            outlined: held,
            crossed: false,
            inverse: highlighted,
        }
    }

    /// Highlighted for what is included, crossed out for what is excluded.
    fn filter(face: FilterFace, held: bool) -> Self {
        let visual = Self::face(&face.label, face.setting == Setting::Only, held);
        match face.setting {
            Setting::Unset | Setting::Only => visual,
            Setting::Named => Self { label_color: ColorClass::Secondary, ..visual },
            Setting::Not => {
                Self { outline_color: ColorClass::Negative, outlined: true, crossed: true, ..visual }
            }
        }
    }
}

/// How to draw `button`, or `None` to leave its slot blank. Format and filter
/// buttons aren't handled here: they depend on the window.
fn button_visual(button: &ButtonKind, held: bool, controls: &Controls) -> Option<ButtonVisual> {
    /// Most kinds: a label plus an optional outline, both in one colour and
    /// never crossed.
    fn plain(label: &str, color: ColorClass, outlined: bool) -> ButtonVisual {
        ButtonVisual {
            label: label.to_string(),
            label_color: color,
            outline_color: color,
            outlined,
            crossed: false,
            inverse: false,
        }
    }
    let primary = ColorClass::Primary;
    Some(match button {
        ButtonKind::Static { label, color } | ButtonKind::PageSelect { label, color, .. } => {
            plain(label, color.unwrap_or(primary), false)
        }
        ButtonKind::Toggle { label, selected } => plain(label, primary, *selected),
        ButtonKind::MfdConfig { label } | ButtonKind::Exit { label } => plain(label, primary, false),
        ButtonKind::Momentary { label }
        | ButtonKind::VJoy { label, .. }
        | ButtonKind::GameAction { label, .. } => plain(label, primary, held),
        ButtonKind::Live(face) => {
            let face = face(controls)?;
            ButtonVisual::face(&face.label, face.highlighted, held)
        }
        ButtonKind::Format(_) | ButtonKind::Filter(_) => return None,
    })
}

/// Draws an increment/decrement pair's caption between two left-side slots.
fn spawn_caption(
    parent: &mut ChildSpawnerCommands,
    above: u8,
    text: &str,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let (upper, lower) = (slot_position(above), slot_position(above + 1));
    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            // Level with the text of the labels above and below, past their padding.
            left: Val::Px(upper.x + 8.0),
            bottom: Val::Px(UI_AREA - (upper.y + lower.y) / 2.0 + 5.0),
            ..default()
        },
        mfd_text(text, settings.color(ColorClass::Primary), font),
    ));
}

/// Spawns the column that status text goes in: clear of the labels on all four
/// sides, its contents centred vertically.
fn spawn_centre(
    parent: &mut ChildSpawnerCommands,
    contents: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let width = MAX_CHARS as f32 * MFD_CHAR_WIDTH;
    parent
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px((UI_AREA - width) / 2.0),
            top: Val::Px(90.0),
            width: Val::Px(width),
            height: Val::Px(560.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(contents);
}

/// A filled background sized to the text, for inverse video in the centre.
fn spawn_inline(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    inverse: bool,
    color: Color,
    font: &MfdFont,
) {
    let (text_color, background) =
        if inverse { (INVERSE_TEXT, color) } else { (color, Color::NONE) };
    parent.spawn((Node::default(), BackgroundColor(background))).with_children(|n| {
        n.spawn((mfd_text(text, text_color, font), TextLayout::new_with_no_wrap()));
    });
}

/// An outlined bar, filled to `percent`.
fn spawn_bar(parent: &mut ChildSpawnerCommands, percent: f32, color: Color, fill: impl Bundle) {
    parent
        .spawn((
            Node {
                height: Val::Px(18.0),
                margin: UiRect::vertical(Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor(color),
        ))
        .with_children(|bar| {
            let node = Node {
                width: Val::Percent(percent),
                height: Val::Percent(100.0),
                ..default()
            };
            bar.spawn((node, BackgroundColor(color), fill));
        });
}

fn spawn_lines(
    parent: &mut ChildSpawnerCommands,
    lines: &[Line],
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let primary = settings.color(ColorClass::Primary);
    let row = |justify_content| Node {
        height: Val::Px(MFD_ROW_HEIGHT),
        justify_content,
        ..default()
    };
    for line in lines {
        match line {
            Line::Gap => {
                parent.spawn(Node { height: Val::Px(MFD_ROW_HEIGHT / 2.0), ..default() });
            }
            Line::Text { text, inverse } => {
                parent.spawn(row(JustifyContent::Center)).with_children(|r| {
                    spawn_inline(r, text, *inverse, primary, font);
                });
            }
            Line::Pair { name, value, inverse_name } => {
                parent.spawn(row(JustifyContent::SpaceBetween)).with_children(|r| {
                    spawn_inline(r, name, *inverse_name, primary, font);
                    spawn_inline(r, value, false, primary, font);
                });
            }
            Line::Bar(percent) => spawn_bar(parent, f32::from(*percent), primary, ()),
            Line::Warnings(lights) => {
                for pair in lights.chunks(2) {
                    let node = Node { column_gap: Val::Px(10.0), ..row(JustifyContent::Center) };
                    parent.spawn(Node { margin: UiRect::vertical(Val::Px(4.0)), ..node }).with_children(
                        |r| {
                            for (name, warning) in pair {
                                spawn_warning(r, name, *warning, settings, font);
                            }
                        },
                    );
                }
            }
        }
    }
}

/// One warning light: outlined when normal, coloured by severity, filled when
/// major, and with OFF after its name when the system has no power.
fn spawn_warning(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    warning: Warning,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let (color, outlined, filled) = match warning {
        Warning::Nominal => (ColorClass::Primary, true, false),
        Warning::Off => (ColorClass::Primary, false, false),
        Warning::Minor => (ColorClass::Highlight, true, false),
        Warning::Major => (ColorClass::Negative, true, true),
    };
    let color = settings.color(color);
    let text = if warning == Warning::Off { format!("{name} OFF") } else { name.to_string() };
    parent
        .spawn((
            Node {
                width: Val::Px(130.0),
                height: Val::Px(MFD_ROW_HEIGHT + 2.0),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BorderColor(if outlined { color } else { Color::NONE }),
            BackgroundColor(if filled { color } else { Color::NONE }),
        ))
        .with_children(|light| {
            let text_color = if filled { INVERSE_TEXT } else { color };
            light.spawn(mfd_text(text, text_color, font));
        });
}

/// Marks the fill of the bar that runs while a button is being held.
#[derive(Component, Debug, Clone, Copy)]
pub struct HoldBar {
    since: Duration,
    hold: Duration,
}

/// Fills the hold bar as time passes. It moves every frame, so it is animated in
/// place instead of rebuilding the page.
pub fn animate_hold_bars(time: Res<Time<Real>>, mut bars: Query<(&HoldBar, &mut Node)>) {
    for (bar, mut node) in &mut bars {
        let held = time.elapsed().saturating_sub(bar.since);
        let done = held.div_duration_f32(bar.hold).min(1.0);
        node.width = Val::Percent(done * 100.0);
    }
}

fn spawn_prompt(
    parent: &mut ChildSpawnerCommands,
    prompt: &HoldPrompt,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let color = settings.color(ColorClass::Primary);
    spawn_centre(parent, |c| {
        let head = [Line::text(prompt.prompt.heading), Line::inverse(prompt.prompt.title), Line::Gap];
        spawn_lines(c, &head, settings, font);
        match prompt.stage {
            HoldStage::Holding => {
                spawn_bar(c, 0.0, color, HoldBar { since: prompt.since, hold: prompt.hold });
                let help = [Line::text("LET GO TO"), Line::text(prompt.prompt.let_go)];
                spawn_lines(c, &help, settings, font);
            }
            // Let go early: gone again as soon as that is confirmed.
            HoldStage::Due { at } if at < prompt.since + prompt.hold => {}
            HoldStage::Due { .. } => spawn_lines(c, &[Line::text("STAND BY")], settings, font),
            HoldStage::Ended { outcome, .. } => {
                // REL is the F-16's word for "a release signal was sent".
                let (word, detail) = match outcome {
                    Outcome::Accepted => ("REL", "COMMAND SENT"),
                    Outcome::Cancelled => ("CANCELLED", ""),
                    Outcome::NotConnected => ("NOT SENT", "NO CONNECTION"),
                    Outcome::TooSoon => ("NOT SENT", "TOO SOON"),
                    Outcome::Refused => ("NOT SENT", "GAME REFUSED"),
                    Outcome::NoAnswer => ("NO ANSWER", "MAY HAVE BEEN SENT"),
                };
                spawn_lines(c, &[Line::text(word), Line::text(detail)], settings, font);
            }
        }
    });
}

/// Thickness, in logical pixels, of the diagonal lines of a crossed-out button.
const CROSS_LINE_THICKNESS: f32 = 1.5;

/// Marker on a bordered button node that should be crossed out. Its two
/// `CrossLine` children are sized + rotated after layout by [`size_cross_lines`].
#[derive(Component, Debug, Clone, Copy)]
pub struct CrossBox;

/// Marker on each of the two diagonal line nodes forming a cross-out.
#[derive(Component, Debug, Clone, Copy)]
pub struct CrossLine;

/// Post-layout system: sizes and rotates the two diagonal lines of every
/// crossed-out button so they span its box corner-to-corner — the Bevy-UI
/// equivalent of the two `pyglet.shapes.Line`s `CycleTextButton.draw_at` draws.
///
/// A box's pixel size isn't known until layout has run, so the lines can't be
/// sized at spawn time; this reads each `CrossBox`'s `ComputedNode` and runs in
/// `PostUpdate` after `UiSystem::Layout`. It writes the line nodes only when
/// their geometry actually changes, so it costs nothing once a page settles.
pub fn size_cross_lines(
    boxes: Query<(&ComputedNode, &Children), With<CrossBox>>,
    mut lines: Query<(&mut Node, &mut Transform), With<CrossLine>>,
) {
    for (computed, children) in boxes.iter() {
        // `ComputedNode` is in physical pixels; `Node`'s `Val::Px` is logical.
        let size = computed.size() * computed.inverse_scale_factor();
        let (w, h) = (size.x, size.y);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let diag = (w * w + h * h).sqrt();
        let angle = h.atan2(w);
        let want_width = Val::Px(diag);
        let want_height = Val::Px(CROSS_LINE_THICKNESS);
        let want_left = Val::Px((w - diag) / 2.0);
        let want_top = Val::Px((h - CROSS_LINE_THICKNESS) / 2.0);

        // The first line runs top-left → bottom-right, the second the other
        // way; screen-space y grows downward, so the two z-rotations are
        // mirror-signed.
        let mut sign = 1.0_f32;
        for child in children.iter() {
            let Ok((mut node, mut transform)) = lines.get_mut(child) else { continue };
            if node.width != want_width
                || node.height != want_height
                || node.left != want_left
                || node.top != want_top
            {
                node.width = want_width;
                node.height = want_height;
                node.left = want_left;
                node.top = want_top;
            }
            let want_rotation = Quat::from_rotation_z(sign * angle);
            if transform.rotation != want_rotation {
                transform.rotation = want_rotation;
            }
            sign = -1.0;
        }
    }
}

/// Fixed character advance of the MFD's monospace font, in logical pixels.
/// Cascadia Mono advances ~0.586 em per glyph; at [`MFD_FONT_SIZE`] (24px)
/// that is ~14.06px, so 14 lines table columns up exactly. Mirrors the Python
/// table's `CHARACTER_WIDTH = 14` (its 18pt font rasterised to the same 24px).
const MFD_CHAR_WIDTH: f32 = 14.0;

/// Vertical pitch of one table row, in logical pixels. Comfortably larger than
/// the 24px glyph box, and small enough for a full page of prices.
const MFD_ROW_HEIGHT: f32 = 30.0;

/// Spawns a table's outer box with its headers and current page of cells inside
/// the content frame, and the text around it.
///
/// The box is given an explicit width (so it stays put even when the table
/// holds no rows) and `page_row_count` row slots of fixed height (so its
/// height does not jump as pagination lands on a short final page). Each cell
/// is a fixed-width text node — monospace, so the character-count column
/// widths translate to exact pixel widths.
fn spawn_table(
    parent: &mut ChildSpawnerCommands,
    view: &TableView,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let table = view.table;
    let n_cols = table.column_widths.len();
    let char_cells: usize = table.column_widths.iter().sum();
    let gap_chars = n_cols.saturating_sub(1) * table.column_spacing;
    let content_width = (char_cells + gap_chars) as f32 * MFD_CHAR_WIDTH;
    let column_gap = table.column_spacing as f32 * MFD_CHAR_WIDTH;
    let primary = settings.color(ColorClass::Primary);

    let width = content_width + (table.padding + 1.0) * 2.0;
    let height = (table.page_row_count() + 1) as f32 * MFD_ROW_HEIGHT + (table.padding + 1.0) * 2.0;

    // The text above and below, in line with the box.
    let line = |top: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(table.left),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(MFD_ROW_HEIGHT),
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    };
    let no_wrap = TextLayout::new_with_no_wrap;
    parent.spawn(line(table.top - MFD_ROW_HEIGHT)).with_children(|l| {
        l.spawn((mfd_text(view.title.clone(), primary, font), no_wrap()));
    });
    parent.spawn(line(table.top + height + 4.0)).with_children(|l| {
        l.spawn(Node { column_gap: Val::Px(2.0 * MFD_CHAR_WIDTH), ..default() }).with_children(|l| {
            if let Some(alert) = view.alert {
                l.spawn((mfd_text(alert, settings.color(ColorClass::Negative), font), no_wrap()));
            }
            if let Some(age) = view.age {
                l.spawn((mfd_text(age, primary, font), no_wrap()));
            }
        });
        if let Some(page) = &view.page {
            l.spawn((mfd_text(page.clone(), primary, font), no_wrap()));
        }
    });

    let box_node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(table.left),
        top: Val::Px(table.top),
        width: Val::Px(width),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(Val::Px(table.padding)),
        border: UiRect::all(Val::Px(1.0)),
        ..default()
    };

    let visible = table.visible_rows();
    parent
        .spawn((box_node, BorderColor(primary)))
        .with_children(|bx| {
            let headers = table.headers.iter().map(|text| (text, primary)).collect();
            // Slots past the current page's row count stay empty — blank rows
            // that hold the box's height steady across pages.
            let rows = (0..table.page_row_count()).map(|slot| {
                let cells = visible.get(slot).into_iter().flatten();
                cells.map(|cell| (&cell.content, settings.color(cell.color))).collect()
            });
            for cells in std::iter::once::<Vec<_>>(headers).chain(rows) {
                bx.spawn(Node {
                    height: Val::Px(MFD_ROW_HEIGHT),
                    column_gap: Val::Px(column_gap),
                    ..default()
                })
                .with_children(|r| {
                    for ((text, color), chars) in cells.into_iter().zip(&table.column_widths) {
                        // Never wider than its column, or it would push the rest.
                        let text: String = text.chars().take(*chars).collect();
                        r.spawn((
                            Node { width: Val::Px(*chars as f32 * MFD_CHAR_WIDTH), ..default() },
                            mfd_text(text, color, font),
                            TextLayout::new(JustifyText::Left, LineBreak::NoWrap),
                        ));
                    }
                });
            }
            if let Some(why) = view.empty {
                bx.spawn(Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|c| {
                    c.spawn((mfd_text(why, primary, font), no_wrap()));
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{Face, GameAction};
    use crate::pages::PageId;
    use crate::ship::Reading;

    const PAGE: PageId = PageId("test_page");

    /// What the screen shows at a slot: the label, and whether it is inverse.
    fn shown(app: &mut App, slot: u8) -> Option<(String, bool)> {
        app.update();
        let world = app.world_mut();
        let buttons: Vec<_> = world
            .query::<(&BezelSlot, &BackgroundColor, Option<&Text>, Option<&Children>)>()
            .iter(world)
            .filter(|(at, ..)| at.0 == slot)
            .map(|(_, fill, text, children)| {
                (text.cloned(), children.map(|c| c.to_vec()), fill.0 != Color::NONE)
            })
            .collect();
        assert!(buttons.len() <= 1, "slot {slot} is drawn {} times", buttons.len());
        let (text, children, inverse) = buttons.into_iter().next()?;
        let text = text.or_else(|| children?.iter().find_map(|c| world.get::<Text>(*c).cloned()));
        Some((text?.0, inverse))
    }

    #[test]
    fn a_live_button_is_redrawn_when_the_ship_changes() {
        let live = ButtonKind::Live(|c| {
            let on = match c.lights {
                Reading::Is(on) => on,
                _ => return None,
            };
            let action = Some(GameAction::tap("v_lights"));
            Some(Face { label: "LIGHTS".into(), highlighted: on, action, goes_to: None })
        });
        let mut registry = PageRegistry::default();
        registry.register(PAGE, Page::new().with(3, live).with(7, live_format(1)));
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(MfdFont(Handle::default()))
            .init_resource::<Ship>()
            .add_systems(Update, rebuild_pages);
        let window = app
            .world_mut()
            .spawn((
                CurrentPage::Registered(PAGE),
                MfdSettings::default(),
                Held::default(),
                Formats::default(),
                Trade::default(),
            ))
            .id();
        app.world_mut().spawn((MfdUiRoot { window }, Node::default()));

        assert_eq!(shown(&mut app, 3), None);
        assert_eq!(shown(&mut app, 7), Some(("WPN".into(), false)));
        app.world_mut().resource_mut::<Ship>().0.controls.lights = Reading::Is(true);
        assert_eq!(shown(&mut app, 3), Some(("LIGHTS".into(), true)));
        app.world_mut().resource_mut::<Ship>().0.controls.lights = Reading::Is(false);
        assert_eq!(shown(&mut app, 3), Some(("LIGHTS".into(), false)));

        let formats = &mut *app.world_mut().get_mut::<Formats>(window).unwrap();
        formats.press(crate::formats::FormatKey::Slot(1), CurrentPage::Registered(PAGE));
        assert_eq!(shown(&mut app, 7), Some(("WPN".into(), true)));
    }

    /// Everything written on the screen of one window.
    fn texts(app: &mut App, window: Entity) -> Vec<String> {
        app.update();
        let world = app.world_mut();
        let root = world
            .query::<(Entity, &MfdUiRoot)>()
            .iter(world)
            .find(|(_, root)| root.window == window)
            .unwrap()
            .0;
        let mut found = Vec::new();
        let mut nodes = vec![root];
        while let Some(node) = nodes.pop() {
            found.extend(world.get::<Text>(node).map(|text| text.0.clone()));
            nodes.extend(world.get::<Children>(node).into_iter().flatten().rev());
        }
        found
    }

    /// The real pages on one window, and the MFD that drives it.
    fn game(page: PageId) -> (App, Entity) {
        let mut registry = PageRegistry::default();
        crate::pages::builtin::register_all(&mut registry);
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(MfdFont(Handle::default()))
            .init_resource::<Ship>()
            .init_resource::<crate::uex::UexData>()
            .init_resource::<Time<Real>>()
            .init_resource::<crate::input::ClaimedJoysticks>()
            .add_event::<crate::input::MfdInput>()
            .add_event::<crate::telemetry::ConfirmResult>()
            .add_event::<AppExit>()
            .add_systems(
                Update,
                (
                    crate::input::update_prompts,
                    crate::input::handle_mfd_input,
                    crate::trade::fill_tables,
                    rebuild_pages,
                )
                    .chain(),
            );
        let window = add_mfd(&mut app, page);
        (app, window)
    }

    fn add_mfd(app: &mut App, page: PageId) -> Entity {
        let gamepad = app.world_mut().spawn(Name::new("mfd")).id();
        let window = app
            .world_mut()
            .spawn((
                MfdWindow { index: 1 },
                CurrentPage::Registered(page),
                InitPage(Page::new()),
                MfdSettings::default(),
                Held::default(),
                Formats::default(),
                Trade::default(),
                BoundJoystick { gamepad, name: "mfd".into() },
            ))
            .id();
        app.world_mut().spawn((MfdUiRoot { window }, Node::default()));
        window
    }

    #[test]
    fn swap_shows_on_every_mfd_while_there_are_two() {
        use crate::pages::star_citizen::PG_NAV_OPS;
        let (mut app, first) = game(PG_NAV_OPS);
        let has_swap = |app: &mut App, window| texts(app, window).contains(&"SWAP".to_string());
        assert!(!has_swap(&mut app, first));
        let second = add_mfd(&mut app, PG_NAV_OPS);
        assert!(has_swap(&mut app, first) && has_swap(&mut app, second));
        let gamepad = app.world().get::<BoundJoystick>(second).unwrap().gamepad;
        app.world_mut().send_event(crate::input::MfdInput::Unplugged { gamepad });
        assert!(!has_swap(&mut app, first));
    }

    #[test]
    fn the_prompt_says_what_letting_go_does_only_while_it_does() {
        use crate::buttons::GameOutput;
        use crate::input::MfdInput;
        use crate::pages::star_citizen::PG_HULL_OPS;
        use crate::telemetry::{ConfirmResult, TelemetryHandle};
        use crate::winwing::SentAction;

        let (mut app, window) = game(PG_HULL_OPS);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let registry = app.world().resource::<PageRegistry>();
        let button = registry.get(PG_HULL_OPS).unwrap().get(10).unwrap();
        let Some(GameOutput::Action(action)) = button.output(&Controls::default()) else {
            panic!("slot 10 isn't an action")
        };
        let press = TelemetryHandle::recording().0.press(action);
        let at = std::time::Instant::now();
        let centre = |app: &mut App, millis| {
            let mut time = Time::<Real>::default();
            time.advance_to(Duration::from_millis(millis));
            app.insert_resource(time);
            let all = texts(app, window);
            let lines = ["LET GO TO", "CANCEL", "STAND BY", "REL", "COMMAND SENT", "NO DATA"];
            all.into_iter().filter(|t| lines.contains(&t.as_str())).collect::<Vec<_>>()
        };
        assert_eq!(centre(&mut app, 0), ["NO DATA"]);
        let sent = Some(SentAction { press, action, at });
        let input = MfdInput::SlotPressed { gamepad, slot: 10, page: Some(PG_HULL_OPS), sent };
        app.world_mut().send_event(input);
        assert_eq!(centre(&mut app, 5000), ["LET GO TO", "CANCEL"]);
        assert_eq!(centre(&mut app, 6600), ["STAND BY"]);
        app.world_mut().send_event(ConfirmResult { press, outcome: Outcome::Accepted });
        assert_eq!(centre(&mut app, 6700), ["REL", "COMMAND SENT"]);
        assert_eq!(centre(&mut app, 8800), ["NO DATA"]);
    }

    #[test]
    fn the_goods_table_shows_what_the_filters_of_its_mfd_select() {
        use crate::input::MfdInput;
        use crate::pages::star_citizen::{PG_COMMODITY, PG_COMMODITY_CONFIG};
        use crate::uex::{Terminal, TerminalCommodity, UexData, UexStatus};
        let (mut app, window) = game(PG_COMMODITY);
        assert!(texts(&mut app, window).contains(&"LOADING".to_string()));

        let row = serde_json::json!({
            "terminal_name": "Pyro Gateway (Nyx)", "price_sell": 31000, "status_sell": 6, "scu_sell": 40,
            "price_buy": 29000, "status_buy": 7, "scu_buy": 250000,
        });
        let mut tc = TerminalCommodity {
            prices: serde_json::from_value(row).unwrap(),
            commodity: Default::default(),
            terminal: Some(Terminal { star_system_name: "Nyx".into(), ..Default::default() }),
        };
        tc.commodity.name = "Ship Ammunition - Size 1".into();
        (tc.commodity.is_buyable, tc.commodity.is_sellable) = (1, 1);
        app.insert_resource(UexData {
            terminal_commodities: vec![tc],
            fetched: Some(std::time::SystemTime::now()),
            status: UexStatus::Ready,
        });
        let shown = texts(&mut app, window);
        let sell = ["BEST SELL", "DMND", "Ship Ammo S1", "Pyro Gateway", "N", "   40", " 31,000", "PG 1/1"];
        for text in sell.iter().chain(&["FETCHED 0 MIN AGO"]) {
            assert!(shown.iter().any(|s| s.trim() == text.trim()), "{text} not in {shown:?}");
        }

        *app.world_mut().get_mut(window).unwrap() = CurrentPage::Registered(PG_COMMODITY_CONFIG);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot: 4 });
        app.update();
        *app.world_mut().get_mut(window).unwrap() = CurrentPage::Registered(PG_COMMODITY);
        let shown = texts(&mut app, window);
        for text in ["BEST BUY", "STOCK", " 250K", " 29,000"] {
            assert!(shown.contains(&text.to_string()), "{text} not in {shown:?}");
        }
    }

    #[test]
    fn the_ore_table_makes_way_for_the_salvage_tools() {
        use crate::pages::star_citizen::PG_UTIL_OPS;
        use crate::ship::SeatMode;
        let (mut app, window) = game(PG_UTIL_OPS);
        let mut has_ore = |mode| {
            app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(mode);
            texts(&mut app, window).contains(&"REFINED ORE  BEST SELL".to_string())
        };
        assert!(has_ore(SeatMode::Mining));
        assert!(!has_ore(SeatMode::Salvage));
    }

    #[test]
    fn a_button_is_outlined_while_it_is_held() {
        use crate::input::MfdInput;
        use crate::pages::star_citizen::PG_NAV_OPS;
        let (mut app, window) = game(PG_NAV_OPS);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let outlined = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut slots: Vec<u8> = world
                .query::<(&BezelSlot, &BorderColor)>()
                .iter(world)
                .filter(|(_, border)| border.0 != Color::NONE)
                .map(|(slot, _)| slot.0)
                .collect();
            slots.sort();
            slots
        };
        assert_eq!(outlined(&mut app), [0; 0]);
        for slot in [7, 12] {
            app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, page: None, sent: None });
        }
        assert_eq!(outlined(&mut app), [7, 12]);
        app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot: 12 });
        assert_eq!(outlined(&mut app), [7]);
    }

    #[test]
    fn star_citizen_on_the_games_page_goes_back_to_the_last_format() {
        use crate::input::MfdInput;
        let (mut app, window) = game(PageId::GAMES);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot: 0, page: None, sent: None });
        app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot: 0 });
        app.update();
        let last = app.world().get::<Formats>(window).unwrap().current();
        assert_eq!(*app.world().get::<CurrentPage>(window).unwrap(), CurrentPage::Registered(last));
    }

    fn live_format(slot: usize) -> ButtonKind {
        ButtonKind::Format(crate::formats::FormatKey::Slot(slot))
    }
}
