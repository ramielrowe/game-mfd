//! UI rendering for MFD windows. Each MFD window has its own 2D camera and UI
//! root; pages are rebuilt as Bevy UI nodes when `CurrentPage` changes.

use std::time::Duration;

use bevy::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::ecs::{schedule::ScheduleConfigs, system::ScheduleSystem};
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::WindowRef;

use crate::buttons::ButtonKind;
use crate::classic::layout::{Horizontal, SlotPos, UI_AREA, UI_FRAME_LEFT, UI_FRAME_TOP, Vertical, slot_position};
use crate::classic::prompts;
use crate::classic::readout::{Gauge, Line, MAX_CHARS};
use crate::classic::settings::{ColorClass, MfdSettings};
use crate::classic::trade_text::{self, Sheet, Shown, TradeFace};
use crate::design::{Design, Designs};
use crate::f16::{CurrentPage, InitPage, Page, PageRegistry};
use crate::f16::formats::Formats;
use crate::input::{BoundJoystick, Held, HoldPrompt, HoldStage};
use crate::limits::Level;
use crate::mfd_window::MfdWindow;
use crate::ship::{ALERTS, Controls, Warning};
use crate::telemetry::{Outcome, Ship};
use crate::trade::{Trade, TradeKey};

/// The MFD display font, loaded once at startup. Cascadia Mono — the monospace
/// face the Python implementation names in `mfd_settings.py`. Bundled under
/// `assets/fonts/` (SIL OFL, redistributable).
///
/// Note: this is the variable font's default (Regular) weight. Bevy 0.16's
/// `TextFont` has no weight selector, so the bold buttons of the Python UI
/// render at regular weight here — bundling a static `CascadiaMono-Bold.ttf`
/// and a second handle is the way to restore bold if it's wanted.
#[derive(Resource, Debug, Clone, Default)]
pub struct MfdFont {
    pub text: Handle<Font>,
    /// A solid triangle pointing up, in white. It stands in for `▲` and, upside
    /// down, for `▼` on a button, which the font draws too small to stand out.
    pub triangle: Handle<Image>,
    /// The parts of a gauge, in white and of the same size. The needle and the
    /// mark are those of an empty one.
    pub dial: Handle<Image>,
    /// A dial with room for the marks of its limits.
    pub dial_with_limits: Handle<Image>,
    pub needle: Handle<Image>,
    pub mark: Handle<Image>,
    /// The ring of the compass when it is heading north, and the pointer above it.
    pub compass: Handle<Image>,
    pub pointer: Handle<Image>,
}

/// The size of the triangle in pixels: equilateral, about as tall as a capital.
const TRIANGLE: UVec2 = UVec2::new(24, 21);

/// The size of a gauge in pixels, without its name.
const GAUGE: UVec2 = UVec2::splat(96);
/// Thickness of a gauge's lines.
const GAUGE_LINE: f32 = 4.0;
/// Outer radius of the dial, and the length of the marks around it.
const GAUGE_RADIUS: f32 = 42.0;
const GAUGE_MARK: f32 = 5.0;
/// How far the needle turns from empty, at the top, to full, at the left. The
/// quarter that is left open is for the figure.
const GAUGE_SWEEP: f32 = 270.0;

/// Space between the figure and the middle, where the needle of an empty gauge is.
const FIGURE_GAP: f32 = 5.0;

/// The size of the compass in pixels, which its ring fills.
const COMPASS: UVec2 = UVec2::splat(156);
/// Empty pixels around the ring in its image, so that its edge stays smooth when
/// it turns.
const COMPASS_MARGIN: u32 = 2;
const COMPASS_RADIUS: f32 = 78.0;
/// Length of the marks inside the ring.
const COMPASS_MARK: f32 = 8.0;
/// How far the letters are from the middle.
const COMPASS_LETTERS: f32 = 58.0;
/// The size of the pointer above the ring, and the space between them.
const POINTER: UVec2 = UVec2::new(20, 17);
const POINTER_GAP: f32 = 3.0;

/// Draws a white shape with smooth edges. `inside` tells whether a point is part
/// of it, in pixels from the top left.
fn draw_shape(size: UVec2, inside: impl Fn(Vec2) -> bool) -> Image {
    /// Samples per pixel in each direction.
    const SAMPLES: u32 = 8;
    let mut pixels = Vec::new();
    for y in 0..size.y {
        for x in 0..size.x {
            let at = |pixel: u32, i: u32| pixel as f32 + (i as f32 + 0.5) / SAMPLES as f32;
            let hits = (0..SAMPLES * SAMPLES)
                .filter(|i| inside(Vec2::new(at(x, i % SAMPLES), at(y, i / SAMPLES))))
                .count() as u32;
            pixels.extend([255, 255, 255, (hits * 255 / (SAMPLES * SAMPLES)) as u8]);
        }
    }
    let size = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
    let format = TextureFormat::Rgba8UnormSrgb;
    Image::new(size, TextureDimension::D2, pixels, format, RenderAssetUsages::RENDER_WORLD)
}

fn triangle_image() -> Image {
    let (width, height) = (TRIANGLE.x as f32, TRIANGLE.y as f32);
    draw_shape(TRIANGLE, |p| (p.x - width / 2.0).abs() <= p.y / height * width / 2.0)
}

/// Whether `p`, seen from the middle of a gauge, is on a line that leaves it at
/// `degrees` clockwise from the top, between two distances from the middle.
fn on_spoke(p: Vec2, degrees: f32, from: f32, to: f32) -> bool {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let along = p.dot(Vec2::new(sin, -cos));
    (from..=to).contains(&along) && p.dot(Vec2::new(cos, sin)).abs() <= GAUGE_LINE / 2.0
}

/// Three quarters of a ring, with a mark outside it at every quarter of the scale
/// from the `first` on.
fn dial_image(first: u8) -> Image {
    draw_shape(GAUGE, |p| {
        let from_middle = p - GAUGE.as_vec2() / 2.0;
        let open_quarter = from_middle.x < 0.0 && from_middle.y < 0.0;
        let radius = from_middle.length();
        let ring = (GAUGE_RADIUS - GAUGE_LINE..=GAUGE_RADIUS).contains(&radius) && !open_quarter;
        let mark = |quarter: u8| {
            let degrees = GAUGE_SWEEP * f32::from(quarter) / 4.0;
            on_spoke(from_middle, degrees, GAUGE_RADIUS - GAUGE_LINE, GAUGE_RADIUS + GAUGE_MARK)
        };
        ring || (first..=4).any(mark)
    })
}

/// The mark of a limit, across the ring so that it isn't taken for a quarter.
fn mark_image() -> Image {
    let (from, to) = (GAUGE_RADIUS - GAUGE_LINE - GAUGE_MARK, GAUGE_RADIUS + GAUGE_MARK);
    draw_shape(GAUGE, |p| on_spoke(p - GAUGE.as_vec2() / 2.0, 0.0, from, to))
}

/// The needle of an empty gauge: from the middle straight up to the ring.
fn needle_image() -> Image {
    let (from, to) = (-GAUGE_LINE / 2.0, GAUGE_RADIUS - GAUGE_LINE / 2.0);
    draw_shape(GAUGE, |p| on_spoke(p - GAUGE.as_vec2() / 2.0, 0.0, from, to))
}

/// A whole ring with a mark every 30 degrees, but for where the letters go.
fn compass_image() -> Image {
    let inner = COMPASS_RADIUS - GAUGE_LINE;
    let size = COMPASS + 2 * COMPASS_MARGIN;
    draw_shape(size, |p| {
        let p = p - size.as_vec2() / 2.0;
        let mark = |i: u8| {
            !i.is_multiple_of(3) && on_spoke(p, f32::from(i) * 30.0, inner - COMPASS_MARK, inner)
        };
        (inner..=COMPASS_RADIUS).contains(&p.length()) || (0..12).any(mark)
    })
}

/// Points down at the top of the compass.
fn pointer_image() -> Image {
    let (width, height) = (POINTER.x as f32, POINTER.y as f32);
    draw_shape(POINTER, |p| (p.x - width / 2.0).abs() <= (1.0 - p.y / height) * width / 2.0)
}

/// Startup system: kicks off loading the MFD font and draws the symbols.
/// Runs in `Startup`, so `MfdFont` exists before the first `rebuild_pages`.
pub fn load_mfd_font(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let text = assets.load("fonts/CascadiaMono.ttf");
    commands.insert_resource(MfdFont {
        text,
        triangle: images.add(triangle_image()),
        dial: images.add(dial_image(1)),
        dial_with_limits: images.add(dial_image(2)),
        needle: images.add(needle_image()),
        mark: images.add(mark_image()),
        compass: images.add(compass_image()),
        pointer: images.add(pointer_image()),
    });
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

/// Draws the pages, and then what moves on them. In this order, or a rebuilt hold
/// bar shows empty for a frame, and a rebuilt light is lit out of step.
pub fn draw_pages() -> ScheduleConfigs<ScheduleSystem> {
    (rebuild_pages, (animate_hold_bars, flash_warnings)).chain()
}

/// Rebuilds button nodes for any window whose page content changed.
///
/// A rebuild is triggered when the window's `CurrentPage`, `Formats`, `Trade` or
/// `MfdSettings` change, when SWAP comes or goes because an MFD did, when an alert does, or when the shared `PageRegistry` / per-window `InitPage` change —
/// the latter two cover in-place button-state edits (e.g. toggling a button),
/// which mutate the page data without changing which page is shown. So does
/// coming back from another design. A press or
/// release rebuilds its own window, and a change in the ship state rebuilds the
/// windows whose page shows any of it.
pub fn rebuild_pages(
    mut commands: Commands,
    registry: Res<PageRegistry>,
    ship: Res<Ship>,
    font: Res<MfdFont>,
    design: Res<Design>,
    designs: Res<Designs>,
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
    mut last_alerts: Local<Vec<(&'static str, Warning)>>,
) {
    let registry_changed = registry.is_changed();
    // SWAP shows only while there are two MFDs to swap, on every page that has it.
    let can_swap = windows.iter().filter(|w| w.7).count() > 1;
    let can_swap_changed = std::mem::replace(&mut *could_swap, can_swap) != can_swap;

    let alerts = ship.0.readouts.alerts();
    let alerts_changed = *last_alerts != alerts;

    for (window_entity, current, settings, held, formats, trade, init_page, _) in windows.iter() {
        let page: Option<&Page> = match *current {
            CurrentPage::Init => init_page.as_deref().map(|p| &p.0),
            CurrentPage::Registered(id) => registry.get(id),
        };
        let init_changed = init_page.as_ref().is_some_and(|p| p.is_changed());
        let ship_changed = ship.is_changed() && page.is_some_and(Page::is_live);
        if !(registry_changed
            || design.is_changed()
            || current.is_changed()
            || settings.is_changed()
            || held.is_changed()
            || formats.is_changed()
            || trade.is_changed()
            || can_swap_changed
            || alerts_changed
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
                    if let ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _) = button
                        && let Some(caption) = face(&ship.0.controls).and_then(|f| f.caption)
                    {
                        spawn_caption(frame, *slot, caption, &settings, &font);
                    }
                    let mut trade_button = |key: &TradeKey| {
                        let TradeFace { label, highlighted, caption } = trade_text::face(&trade, *key)?;
                        if let Some(caption) = caption {
                            spawn_caption(frame, *slot, caption, &settings, &font);
                        }
                        Some(ButtonVisual::new(&label, highlighted, is_held))
                    };
                    let visual = match button {
                        ButtonKind::Format(key) => formats
                            .face(*key, can_swap)
                            .map(|(label, on)| ButtonVisual::new(label, on, is_held)),
                        ButtonKind::Trade(key) => trade_button(key),
                        ButtonKind::Design => designs.choice().then(|| {
                            let name = design.name().to_uppercase();
                            ButtonVisual::new(&format!("DESIGN\n{name}"), false, is_held)
                        }),
                        ButtonKind::LiveOrTrade(_, key) => {
                            button_visual(button, is_held, &ship.0.controls)
                                .or_else(|| trade_button(key))
                        }
                        _ => button_visual(button, is_held, &ship.0.controls),
                    };
                    if let Some(visual) = visual {
                        spawn_button(frame, *slot, visual, &settings, &font);
                    }
                }
                if let Some((above, text)) = page.caption {
                    spawn_caption(frame, above, text, &settings, &font);
                }
                if !current.is_init() {
                    spawn_alerts(frame, &alerts, &settings, &font);
                }
                // The prompt takes over the centre, as the F-16's jettison page does.
                if let Some(prompt) = &held.prompt {
                    spawn_prompt(frame, prompt, &settings, &font);
                    return;
                }
                if let Some(panel) = page.shown_panel(&ship.0.controls)
                    && !trade.hides(panel)
                {
                    match trade_text::show(&trade, panel) {
                        Shown::Sheet(sheet) => {
                            spawn_sheet(frame, &sheet, &settings, &font);
                        }
                        Shown::Lines(lines) => {
                            spawn_centre(frame, |c| spawn_lines(c, &lines, &settings, &font));
                        }
                    }
                }
                if let Some(readout) = page.readout {
                    let lines = readout(&ship.0);
                    spawn_centre(frame, |c| spawn_lines(c, &lines, &settings, &font));
                }
            });
        });
    }
    if alerts_changed {
        *last_alerts = alerts;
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
        TextFont { font: font.text.clone(), font_size: MFD_FONT_SIZE, ..default() },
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
    let primary = settings.color(ColorClass::Primary);
    // A primary outline would vanish against the primary fill.
    let (label_color, background, outline_color) = if v.highlighted {
        (INVERSE_TEXT, primary, settings.color(ColorClass::Highlight))
    } else {
        (primary, Color::NONE, primary)
    };

    // The border is always 1px so the node's box (border-box sized) is the same
    // whether or not it's outlined — selecting a button only changes the border
    // colour, never its layout. An unselected button just has a transparent
    // border occupying that reserved 1px.
    let base_node = Node {
        padding: UiRect::axes(Val::Px(7.0), Val::Px(4.0)),
        border: UiRect::all(Val::Px(1.0)),
        // Don't let the fixed-width centering wrapper squeeze the button:
        // flex-shrink would otherwise cap its width and force long labels
        // (e.g. "LEAD EACH") to wrap. Python renders these on a single
        // line; flex_shrink: 0 keeps the button at its natural width.
        flex_shrink: 0.0,
        ..default()
    };
    let border = BorderColor(if v.outlined { outline_color } else { Color::NONE });
    let background = BackgroundColor(background);
    let triangle = match v.label.as_str() {
        "▲" => Some(false),
        "▼" => Some(true),
        _ => None,
    };
    let symbol = triangle.map(|flip_y| {
        let gap = Val::Px((LABEL_LINE_HEIGHT - TRIANGLE.y as f32) / 2.0);
        (
            Name::new(v.label.clone()),
            ImageNode {
                image: font.triangle.clone(),
                color: label_color,
                flip_y,
                ..default()
            },
            Node {
                width: Val::Px(TRIANGLE.x as f32),
                height: Val::Px(TRIANGLE.y as f32),
                // As tall as a line of text, so that the button is too.
                margin: UiRect::vertical(gap),
                ..default()
            },
        )
    });
    let text = (
        mfd_text(v.label, label_color, font),
        // Second lines line up with the edge the label sits on.
        TextLayout::new_with_justify(match pos.anchor.horizontal {
            Horizontal::Left => JustifyText::Left,
            Horizontal::Center => JustifyText::Center,
            Horizontal::Right => JustifyText::Right,
        }),
    );

    let contents = |button: &mut ChildSpawnerCommands| {
        match symbol {
            Some(symbol) => button.spawn(symbol),
            None => button.spawn(text),
        };
    };

    let needs_wrapper = matches!(pos.anchor.horizontal, Horizontal::Center)
        || matches!(pos.anchor.vertical, Vertical::Center);

    if needs_wrapper {
        let wrapper = centering_wrapper(pos);
        parent.spawn(wrapper).with_children(|w| {
            w.spawn((base_node, border, background, BezelSlot(slot))).with_children(contents);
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
        parent.spawn((node, border, background, BezelSlot(slot))).with_children(contents);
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

/// How to draw one button.
struct ButtonVisual {
    label: String,
    /// Black text on a filled background: on, or selected.
    highlighted: bool,
    /// Whether to draw the 1px border: held, or selected.
    outlined: bool,
}

impl ButtonVisual {
    fn new(label: &str, highlighted: bool, outlined: bool) -> Self {
        Self { label: label.to_string(), highlighted, outlined }
    }
}

/// How to draw `button`, or `None` to leave its slot blank. Format and trade
/// buttons aren't handled here: they depend on the window.
fn button_visual(button: &ButtonKind, held: bool, controls: &Controls) -> Option<ButtonVisual> {
    let plain = |label: &str, outlined| ButtonVisual::new(label, false, outlined);
    Some(match button {
        ButtonKind::Static { label }
        | ButtonKind::PageSelect { label, .. }
        | ButtonKind::MfdConfig { label }
        | ButtonKind::Exit { label } => plain(label, false),
        ButtonKind::Toggle { label, selected } => plain(label, *selected),
        ButtonKind::Momentary { label }
        | ButtonKind::VJoy { label, .. }
        | ButtonKind::GameAction { label, .. } => plain(label, held),
        ButtonKind::Live(face) | ButtonKind::LiveOrTrade(face, _) => {
            let face = face(controls)?;
            ButtonVisual::new(&face.label, face.highlighted, held)
        }
        ButtonKind::Format(_) | ButtonKind::Trade(_) | ButtonKind::Design => return None,
    })
}

/// Draws an increment/decrement pair's caption between the slot `above` and the
/// next one down the same side.
fn spawn_caption(
    parent: &mut ChildSpawnerCommands,
    above: u8,
    text: &str,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    // The slots run down the left side and up the right.
    let on_left = above < 5;
    let below = if on_left { above + 1 } else { above - 1 };
    let (upper, lower) = (slot_position(above), slot_position(below));
    // In line with the text of the labels above and below, past their padding.
    let (left, right) = if on_left {
        (Val::Px(upper.x + 8.0), Val::Auto)
    } else {
        (Val::Auto, Val::Px(UI_AREA - upper.x + 8.0))
    };
    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            left,
            right,
            bottom: Val::Px(UI_AREA - (upper.y + lower.y) / 2.0 + 5.0),
            ..default()
        },
        mfd_text(text, settings.color(ColorClass::Primary), font),
    ));
}

/// Top of the centre. It is below the labels at the top, and ends at the alerts.
const CENTRE_TOP: f32 = 100.0;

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
            top: Val::Px(CENTRE_TOP),
            width: Val::Px(width),
            height: Val::Px(ALERTS_TOP - CENTRE_TOP),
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

/// An outlined bar that [`animate_hold_bars`] fills.
fn spawn_bar(parent: &mut ChildSpawnerCommands, color: Color, fill: HoldBar) {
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
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..default()
            };
            bar.spawn((node, BackgroundColor(color), fill));
        });
}

/// Marks the needle of a gauge.
#[derive(Component, Debug, Clone, Copy)]
struct Needle;

/// A round gauge like those of the F-22's engine pages: the needle turns
/// clockwise from the top, and the figure is in the quarter that it never enters.
fn spawn_gauge(
    parent: &mut ChildSpawnerCommands,
    gauge: &Gauge,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let color_of = |level| {
        settings.color(match level {
            Level::Fine => ColorClass::Primary,
            Level::Low => ColorClass::Highlight,
            Level::Critical => ColorClass::Negative,
        })
    };
    let color = color_of(gauge.level);
    // The screen's Y axis points down, so this turns clockwise.
    let turned_to = |percent: u8| {
        let degrees = f32::from(percent.min(100)) / 100.0 * GAUGE_SWEEP;
        Transform::from_rotation(Quat::from_rotation_z(degrees.to_radians()))
    };
    let size = GAUGE.as_vec2();
    let cell = Node {
        width: Val::Px(size.x),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    };
    parent.spawn(cell).with_children(|cell| {
        cell.spawn(Node { width: Val::Px(size.x), height: Val::Px(size.y), ..default() })
            .with_children(|face| {
                let part = |image: &Handle<Image>, color| {
                    let node = Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(size.x),
                        height: Val::Px(size.y),
                        ..default()
                    };
                    (node, ImageNode { image: image.clone(), color, ..default() })
                };
                let limited = !gauge.limits.is_empty();
                let dial = if limited { &font.dial_with_limits } else { &font.dial };
                face.spawn(part(dial, color));
                for (limit, level) in gauge.limits {
                    face.spawn((part(&font.mark, color_of(*level)), turned_to(*limit)));
                }
                face.spawn((part(&font.needle, color), Needle, turned_to(gauge.percent)));
                let figure = Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(size.x / 2.0 + FIGURE_GAP),
                    ..default()
                };
                face.spawn(figure).with_children(|figure| {
                    spawn_inline(figure, &gauge.percent.to_string(), false, color, font);
                });
            });
        let name = match gauge.level {
            Level::Low | Level::Critical if gauge.says_low => format!("{} LOW", gauge.name),
            _ => gauge.name.to_string(),
        };
        let critical = gauge.level == Level::Critical;
        cell.spawn(Node { height: Val::Px(MFD_ROW_HEIGHT), flex_shrink: 0.0, ..default() })
            .with_children(|row| spawn_inline(row, &name, critical, color, font));
    });
}

/// Marks the ring of a compass, which turns.
#[derive(Component, Debug, Clone, Copy)]
struct CompassRing;

/// Where a direction in degrees is on a compass with this heading, seen from the
/// middle, with Y down as on the screen.
fn on_compass(degrees: u16, heading: u16) -> Vec2 {
    let (sin, cos) = (f32::from(degrees) - f32::from(heading)).to_radians().sin_cos();
    Vec2::new(sin, -cos)
}

/// Height of a compass with its pointer above it, and space below.
const COMPASS_HEIGHT: f32 = 210.0;
/// Space between the middle of the ring and the lines in the corners.
const CORNER_GAP: f32 = 10.0;

/// The heading as a figure, in a ring that turns under a fixed pointer, with other
/// figures in the corners that the ring leaves free.
fn spawn_compass(
    parent: &mut ChildSpawnerCommands,
    heading: u16,
    corners: &[Option<(&'static str, String)>; 4],
    color: Color,
    font: &MfdFont,
) {
    let absolute = || Node { position_type: PositionType::Absolute, ..default() };
    let area = Node {
        height: Val::Px(COMPASS_HEIGHT),
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    };
    parent.spawn(area).with_children(|area| {
        area.spawn(Node {
            height: Val::Px(MFD_ROW_HEIGHT),
            flex_shrink: 0.0,
            align_items: AlignItems::End,
            padding: UiRect::bottom(Val::Px(POINTER_GAP)),
            ..default()
        })
        .with_children(|row| {
            let node = Node {
                width: Val::Px(POINTER.x as f32),
                height: Val::Px(POINTER.y as f32),
                ..default()
            };
            row.spawn((node, ImageNode { image: font.pointer.clone(), color, ..default() }));
        });
        let size = COMPASS.as_vec2();
        let ring = Node {
            width: Val::Px(size.x),
            height: Val::Px(size.y),
            flex_shrink: 0.0,
            ..default()
        };
        area.spawn(ring).with_children(|ring| {
            // The screen's Y axis points down, so this turns counterclockwise.
            let turned = Quat::from_rotation_z(-f32::from(heading).to_radians());
            let margin = COMPASS_MARGIN as f32;
            ring.spawn((
                Node {
                    left: Val::Px(-margin),
                    top: Val::Px(-margin),
                    width: Val::Px(size.x + 2.0 * margin),
                    height: Val::Px(size.y + 2.0 * margin),
                    ..absolute()
                },
                ImageNode { image: font.compass.clone(), color, ..default() },
                CompassRing,
                Transform::from_rotation(turned),
            ));
            // The letters go around with the ring, but stay upright.
            let letters = [("N", 0), ("E", 90), ("S", 180), ("W", 270)]
                .map(|(letter, degrees)| (letter, on_compass(degrees, heading) * COMPASS_LETTERS));
            let figure = format!("{heading:03}");
            for (text, from_middle) in letters.into_iter().chain([(figure.as_str(), Vec2::ZERO)]) {
                let width = text.len() as f32 * MFD_CHAR_WIDTH;
                let corner = (size - Vec2::new(width, LABEL_LINE_HEIGHT)) / 2.0 + from_middle;
                ring.spawn(Node {
                    left: Val::Px(corner.x),
                    top: Val::Px(corner.y),
                    ..absolute()
                })
                .with_children(|node| spawn_inline(node, text, false, color, font));
            }
        });
        // Each pair of lines is as far from the middle of the ring as the other.
        let middle = MFD_ROW_HEIGHT + size.y / 2.0;
        let (upper, lower) = (middle - CORNER_GAP - 2.0 * MFD_ROW_HEIGHT, middle + CORNER_GAP);
        let places = [(true, upper), (false, upper), (true, lower), (false, lower)];
        for (corner, (at_left, top)) in corners.iter().zip(places) {
            let Some((name, value)) = corner else { continue };
            let (left, right, align_items) = if at_left {
                (Val::Px(0.0), Val::Auto, AlignItems::Start)
            } else {
                (Val::Auto, Val::Px(0.0), AlignItems::End)
            };
            let node = Node {
                left,
                right,
                top: Val::Px(top),
                flex_direction: FlexDirection::Column,
                align_items,
                ..absolute()
            };
            area.spawn(node).with_children(|lines| {
                for text in [*name, value] {
                    lines
                        .spawn(Node { height: Val::Px(MFD_ROW_HEIGHT), ..default() })
                        .with_children(|row| spawn_inline(row, text, false, color, font));
                }
            });
        }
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
            Line::Pair { name, value, unit, inverse_name } => {
                parent.spawn(row(JustifyContent::SpaceBetween)).with_children(|r| {
                    spawn_inline(r, name, *inverse_name, primary, font);
                    r.spawn(Node::default()).with_children(|r| {
                        spawn_inline(r, value, false, primary, font);
                        if !unit.is_empty() {
                            let color = settings.color(ColorClass::Secondary);
                            spawn_inline(r, unit, false, color, font);
                        }
                    });
                });
            }
            Line::Fill => {
                parent.spawn(Node { flex_grow: 1.0, ..default() });
            }
            Line::Gauges(gauges) => {
                let row = Node { justify_content: JustifyContent::SpaceEvenly, ..default() };
                parent.spawn(row).with_children(|r| {
                    for gauge in gauges {
                        spawn_gauge(r, gauge, settings, font);
                    }
                });
            }
            Line::Compass { heading, corners } => {
                spawn_compass(parent, *heading, corners, primary, font);
            }
            Line::Flanked { left, light, right } => {
                let node = Node {
                    margin: UiRect::vertical(Val::Px(4.0)),
                    height: Val::Px(LIGHT_HEIGHT),
                    ..row(JustifyContent::SpaceBetween)
                };
                parent.spawn(node).with_children(|r| {
                    spawn_inline(r, left, false, primary, font);
                    spawn_inline(r, right, false, primary, font);
                    // In the middle, however long the words are.
                    let width = MAX_CHARS as f32 * MFD_CHAR_WIDTH;
                    let middle = Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px((width - LIGHT_WIDTH) / 2.0),
                        ..default()
                    };
                    if let Some((name, warning)) = light {
                        r.spawn(middle).with_children(|m| {
                            spawn_warning(m, name, *warning, LIGHT_WIDTH, settings, font);
                        });
                    }
                });
            }
            Line::Warnings(lights) => {
                for lights in lights.chunks(LIGHTS_IN_ROW) {
                    let node = Node {
                        column_gap: Val::Px(10.0),
                        margin: UiRect::vertical(Val::Px(4.0)),
                        height: Val::Px(LIGHT_HEIGHT),
                        ..row(JustifyContent::Center)
                    };
                    parent.spawn(node).with_children(|r| {
                        for (name, warning) in lights {
                            spawn_warning(r, name, *warning, LIGHT_WIDTH, settings, font);
                        }
                    });
                }
            }
        }
    }
}

/// Width of a warning light on the panel, with room for OFF after its name.
const LIGHT_WIDTH: f32 = 120.0;
const LIGHT_HEIGHT: f32 = MFD_ROW_HEIGHT + 2.0;
const LIGHTS_IN_ROW: usize = 3;

/// How long a flashing light is lit, and then unlit: two flashes a second. More
/// than three can be harmful to people with photosensitive epilepsy.
const FLASH_HALF: Duration = Duration::from_millis(250);

/// The colours of a warning light.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LightLook {
    fill: Color,
    border: Color,
    text: Color,
}

/// A warning light that flashes between two looks. Its name shows in both.
#[derive(Component, Debug, Clone, Copy)]
pub struct Flashing {
    lit: LightLook,
    unlit: LightLook,
}

/// Flashes the warning lights, all in step. Like the hold bar they are animated
/// in place, and by the clock, so that a rebuilt page doesn't disturb them.
pub fn flash_warnings(
    time: Res<Time<Real>>,
    mut lights: Query<(&Flashing, &mut BackgroundColor, &mut BorderColor, &Children)>,
    mut texts: Query<&mut TextColor>,
) {
    let lit = (time.elapsed().as_millis() / FLASH_HALF.as_millis()).is_multiple_of(2);
    for (light, mut fill, mut border, children) in &mut lights {
        let look = if lit { light.lit } else { light.unlit };
        fill.set_if_neq(BackgroundColor(look.fill));
        border.set_if_neq(BorderColor(look.border));
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.set_if_neq(TextColor(look.text));
            }
        }
    }
}

/// One warning light: outlined when normal, coloured by severity, filled when
/// major, and with OFF after its name when the system has no power. What flashes
/// is the fill of a major light, and the outline of a minor one.
fn spawn_warning(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    warning: Warning,
    width: f32,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let plain = |class| {
        let color = settings.color(class);
        LightLook { fill: Color::NONE, border: Color::NONE, text: color }
    };
    let outlined = |class| LightLook { border: settings.color(class), ..plain(class) };
    let filled = |class| LightLook { fill: settings.color(class), text: INVERSE_TEXT, ..outlined(class) };
    let (minor, major) = (ColorClass::Highlight, ColorClass::Negative);
    let (look, unlit) = match warning {
        Warning::Nominal => (outlined(ColorClass::Primary), None),
        Warning::Off => (plain(ColorClass::Primary), None),
        Warning::Minor => (outlined(minor), None),
        Warning::MinorFlashing => (outlined(minor), Some(plain(minor))),
        Warning::Major => (filled(major), None),
        Warning::MajorFlashing => (filled(major), Some(outlined(major))),
    };
    let text = if warning == Warning::Off { format!("{name} OFF") } else { name.to_string() };
    let mut light = parent.spawn((
        Node {
            width: Val::Px(width),
            height: Val::Px(LIGHT_HEIGHT),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor(look.border),
        BackgroundColor(look.fill),
    ));
    if let Some(unlit) = unlit {
        light.insert(Flashing { lit: look, unlit });
    }
    light.with_children(|light| {
        light.spawn(mfd_text(text, look.text, font));
    });
}

/// Top of the alerts, between the last line of a sheet and the format row.
const ALERTS_TOP: f32 = 640.0;
/// Width of one, and the space between two. Together they end before the last
/// button of the bottom row, whose label can have a second line at their height.
const ALERT_WIDTH: f32 = 74.0;
const ALERTS_GAP: f32 = 6.0;

/// The warnings shown on every page, each in a place of its own, so that none
/// moves when another comes or goes.
fn spawn_alerts(
    parent: &mut ChildSpawnerCommands,
    alerts: &[(&'static str, Warning)],
    settings: &MfdSettings,
    font: &MfdFont,
) {
    parent
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(ALERTS_TOP),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(ALERTS_GAP),
            ..default()
        })
        .with_children(|row| {
            for place in ALERTS {
                match alerts.iter().find(|(name, _)| *name == place) {
                    Some((name, warning)) => spawn_warning(row, name, *warning, ALERT_WIDTH, settings, font),
                    None => {
                        row.spawn(Node { width: Val::Px(ALERT_WIDTH), ..default() });
                    }
                }
            }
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
        let words = prompts::words(prompt.what);
        let head = [Line::text(words.heading), Line::inverse(words.title), Line::Gap];
        spawn_lines(c, &head, settings, font);
        match prompt.stage {
            HoldStage::Holding => {
                spawn_bar(c, color, HoldBar { since: prompt.since, hold: prompt.hold });
                let help = [Line::text("LET GO TO"), Line::text(words.let_go)];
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

/// Fixed character advance of the MFD's monospace font, in logical pixels:
/// 1200/2048 em at [`MFD_FONT_SIZE`].
const MFD_CHAR_WIDTH: f32 = 14.0625;

/// Vertical pitch of one line of text, in logical pixels. Comfortably larger than
/// the 24px glyph box.
const MFD_ROW_HEIGHT: f32 = 30.0;

/// Top of a sheet's first line: clear of two-line labels along the top.
const SHEET_TOP: f32 = 84.0;

/// Vertical pitch of a sheet's lines: just small enough for a full page of prices
/// to end above the alerts, which can stay on for as long as fuel is low.
const SHEET_ROW_HEIGHT: f32 = 29.0;

/// How far the fill of a selected line reaches past its text on either side.
const FILL_MARGIN: f32 = 4.0;

/// Draws text in columns straight onto the page. Every cell is placed by its
/// column, so nothing can push the rest of a line aside.
fn spawn_sheet(
    parent: &mut ChildSpawnerCommands,
    sheet: &Sheet,
    settings: &MfdSettings,
    font: &MfdFont,
) {
    let primary = settings.color(ColorClass::Primary);
    for row in &sheet.rows {
        let (width, fill) = match row.filled {
            Some(chars) => (chars as f32 * MFD_CHAR_WIDTH + 2.0 * FILL_MARGIN, primary),
            None => (0.0, Color::NONE),
        };
        let line = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(sheet.left - FILL_MARGIN),
            top: Val::Px(SHEET_TOP + row.line * SHEET_ROW_HEIGHT),
            width: Val::Px(width),
            height: Val::Px(SHEET_ROW_HEIGHT),
            ..default()
        };
        parent.spawn((line, BackgroundColor(fill))).with_children(|line| {
            for cell in &row.cells {
                // What needs attention keeps its colour, cut out of the fill.
                let color = if row.filled.is_some() && cell.color == ColorClass::Primary {
                    INVERSE_TEXT
                } else {
                    settings.color(cell.color)
                };
                let cut_out = row.filled.is_some() && cell.color != ColorClass::Primary;
                // Padding on the left isn't part of what to cut out.
                let text = cell.text.trim_start();
                let column = cell.column + cell.text.chars().count() - text.chars().count();
                line.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(FILL_MARGIN + column as f32 * MFD_CHAR_WIDTH),
                        height: Val::Px(SHEET_ROW_HEIGHT),
                        ..default()
                    },
                    BackgroundColor(if cut_out { Color::BLACK } else { Color::NONE }),
                    mfd_text(text, color, font),
                    TextLayout::new_with_no_wrap(),
                ));
            }
        });
    }
    if let Some(why) = sheet.empty {
        spawn_centre(parent, |c| spawn_lines(c, &[Line::text(why)], settings, font));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::{Face, GameAction};
    use crate::f16::PageId;
    use crate::ship::{Flight, Reading};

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
        let label = |entity: &Entity| {
            let text = world.get::<Text>(*entity).map(|text| text.0.clone());
            text.or_else(|| world.get::<Name>(*entity).map(|name| name.to_string()))
        };
        let label = text.map(|text| text.0).or_else(|| children?.iter().find_map(label));
        Some((label?, inverse))
    }

    #[test]
    fn a_live_button_is_redrawn_when_the_ship_changes() {
        let live = ButtonKind::Live(|c| {
            let on = match c.lights {
                Reading::Is(on) => on,
                _ => return None,
            };
            let action = Some(GameAction::tap("v_lights"));
            Some(Face { label: "LIGHTS".into(), highlighted: on, action, goes_to: None, caption: None })
        });
        let mut registry = PageRegistry::default();
        registry.register(PAGE, Page::new().with(3, live).with(7, live_format(1)));
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(MfdFont::default())
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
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
        formats.press(crate::f16::formats::FormatKey::Slot(1), CurrentPage::Registered(PAGE));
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

    #[test]
    fn the_design_key_shows_only_when_there_is_a_choice() {
        let (mut app, _) = game(PageId::SYS);
        app.insert_resource(Designs::of(&[Design::Classic]));
        assert_eq!(shown(&mut app, Design::SLOT), None);
        app.insert_resource(Designs::of(crate::design::tests::ALL_READY));
        app.world_mut().resource_mut::<Design>().set_changed();
        let label = "DESIGN\nCLASSIC".to_string();
        assert_eq!(shown(&mut app, Design::SLOT), Some((label, false)));
    }

    /// The real pages on one window, and the MFD that drives it.
    fn game(page: PageId) -> (App, Entity) {
        let mut registry = PageRegistry::default();
        crate::f16::builtin::register_all(&mut registry);
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(MfdFont::default())
            .init_resource::<Ship>()
            .init_resource::<Design>()
            .init_resource::<Designs>()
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
                    crate::trade::fill_lists,
                    draw_pages(),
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

    /// The alerts lie between the lowest line that can be next to them and the
    /// format row, and tell their severity by colour.
    #[test]
    fn alerts_have_a_place_and_a_colour_of_their_own() {
        use crate::f16::star_citizen::PG_NAV_OPS;
        let centre_bottom = SHEET_TOP + (crate::classic::trade_text::LAST_LINE + 1.0) * SHEET_ROW_HEIGHT;
        let format_row = slot_position(5).y - LABEL_LINE_HEIGHT - 10.0;
        assert!(ALERTS_TOP >= centre_bottom, "{centre_bottom}");
        assert!(ALERTS_TOP + MFD_ROW_HEIGHT + 2.0 <= format_row, "{format_row}");
        let places = ALERTS.len() as f32;
        let right = (UI_AREA + places * ALERT_WIDTH + (places - 1.0) * ALERTS_GAP) / 2.0;
        // ALL HEADS, with the padding and the border of a button.
        let last_button = slot_position(9).x - 5.0 * MFD_CHAR_WIDTH / 2.0 - 8.0;
        assert!(right <= last_button, "{right} {last_button}");

        let (mut app, _) = game(PG_NAV_OPS);
        let mut fill = |warning| {
            app.world_mut().resource_mut::<Ship>().0.readouts.warnings = vec![("MISL", warning)];
            app.update();
            let world = app.world_mut();
            let mut texts = world.query::<(&Text, &ChildOf)>();
            let (_, light) = texts.iter(world).find(|(text, _)| text.0 == "MISL").unwrap();
            let light = light.parent();
            (world.get::<BackgroundColor>(light).unwrap().0, world.get::<BorderColor>(light).unwrap().0)
        };
        let settings = MfdSettings::default();
        let (red, yellow) =
            (settings.color(ColorClass::Negative), settings.color(ColorClass::Highlight));
        assert_eq!(fill(Warning::Major), (red, red));
        assert_eq!(fill(Warning::Minor), (Color::NONE, yellow));
    }

    /// Only the lights that the game flashes do, and their names stay readable. A
    /// page that is rebuilt in between doesn't put them out of step.
    #[test]
    fn a_launched_missile_flashes_and_a_lock_does_not() {
        use crate::f16::star_citizen::PG_NAV_OPS;
        let (mut app, window) = game(PG_NAV_OPS);
        let mut look = |warning, millis, rebuild| {
            let mut time = Time::<Real>::default();
            time.advance_to(Duration::ZERO);
            time.advance_to(Duration::from_millis(millis));
            app.insert_resource(time);
            let light_of = |app: &mut App| {
                let world = app.world_mut();
                let mut names = world.query::<(&Text, &TextColor, &ChildOf)>();
                let light = names.iter(world).find(|(t, ..)| t.0 == "MISL");
                light.map(|(_, text, light)| (*text, light.parent()))
            };
            let before = light_of(&mut app).map(|(_, light)| light);
            if rebuild {
                app.world_mut().resource_mut::<Ship>().0.readouts.warnings = vec![("MISL", warning)];
                app.world_mut().get_mut::<MfdSettings>(window).unwrap().set_changed();
            }
            app.update();
            let (text, light) = light_of(&mut app).unwrap();
            assert_eq!(before != Some(light), rebuild, "{warning:?} at {millis}");
            let world = app.world();
            let fill = world.get::<BackgroundColor>(light).unwrap().0;
            LightLook { fill, border: world.get::<BorderColor>(light).unwrap().0, text: text.0 }
        };
        let settings = MfdSettings::default();
        let red = settings.color(ColorClass::Negative);
        let yellow = settings.color(ColorClass::Highlight);
        let none = Color::NONE;
        let filled = LightLook { fill: red, border: red, text: INVERSE_TEXT };
        let outlined = LightLook { fill: none, border: red, text: red };
        // Drawn once, it flashes by itself; drawn again at any time, it keeps the beat.
        for again in [false, true] {
            let mut flash = |at| look(Warning::MajorFlashing, at, again || at == 0);
            let looks = [0, 240, 260, 490, 510, 760].map(&mut flash);
            assert_eq!(looks, [filled, filled, outlined, outlined, filled, outlined]);
        }
        let mut two = |warning| [0, 260].map(|at| look(warning, at, at == 0));
        assert_eq!(two(Warning::Major), [filled; 2]);
        let minor = LightLook { fill: none, border: yellow, text: yellow };
        let unlit = LightLook { border: none, ..minor };
        assert_eq!(two(Warning::MinorFlashing), [minor, unlit]);
        assert_eq!(two(Warning::Minor), [minor; 2]);
    }

    #[test]
    fn a_pair_that_changes_with_the_mode_is_captioned_only_then() {
        use crate::f16::star_citizen::PG_UTIL_OPS;
        use crate::ship::SeatMode;
        let (mut app, window) = game(PG_UTIL_OPS);
        let mut captioned = |mode| {
            app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(mode);
            let shown = texts(&mut app, window);
            ["FOCUS", "SPACE"].map(|caption| shown.contains(&caption.to_string()))
        };
        assert_eq!(captioned(SeatMode::Scan), [true, false]);
        assert_eq!(captioned(SeatMode::Mining), [false, false]);
        assert_eq!(captioned(SeatMode::Salvage), [false, true]);
    }

    /// Pages that show nothing else of the ship get them too.
    #[test]
    fn a_missile_warning_comes_and_goes_on_every_page() {
        use crate::f16::star_citizen::{PG_BINDS, PG_COMMODITY, PG_ROOT, PG_WEAPON_OPS};
        for page in [PG_WEAPON_OPS, PG_COMMODITY, PG_BINDS, PG_ROOT, PageId::SYS] {
            let (mut app, window) = game(page);
            let mut warned = |state| {
                let ship = &mut app.world_mut().resource_mut::<Ship>().0;
                ship.readouts.warnings = vec![("THR", Warning::Major), ("MISL", state)];
                let shown = texts(&mut app, window);
                assert!(!shown.contains(&"THR".to_string()), "only urgent ones");
                shown.contains(&"MISL".to_string())
            };
            assert!(!warned(Warning::Nominal), "{page:?}");
            assert!(warned(Warning::Major), "{page:?}");
            assert!(!warned(Warning::Nominal), "{page:?}");

            let mut fuel_warned = |percent| {
                set_fuel(&mut app, percent);
                texts(&mut app, window).contains(&"FUEL".to_string())
            };
            assert!(!fuel_warned(31), "{page:?}");
            assert!(fuel_warned(30), "{page:?}");
            assert!(!fuel_warned(31), "{page:?}");
        }
    }

    fn set_fuel(app: &mut App, percent: u8) {
        let flight = Flight { hydrogen_fuel: Some(percent), ..Default::default() };
        app.world_mut().resource_mut::<Ship>().0.readouts.flight = Some(flight);
    }

    /// Low fuel can stay on for long, so it may not hide the end of a list.
    #[test]
    fn a_list_ends_above_the_alerts() {
        use crate::f16::star_citizen::PG_COMMODITY;
        let (mut app, window) = game(PG_COMMODITY);
        app.insert_resource(gold());
        set_fuel(&mut app, 10);
        let shown = texts(&mut app, window);
        assert!(shown.contains(&"FUEL".to_string()));
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &ChildOf)>();
        let (_, line) = texts.iter(world).find(|(text, _)| text.0 == "PG 1/1").unwrap();
        let line = world.get::<Node>(line.parent()).unwrap();
        let (Val::Px(top), Val::Px(height)) = (line.top, line.height) else { panic!("{line:?}") };
        assert!(top + height <= ALERTS_TOP, "{top} {height}");
    }

    /// Three to a row, inside the middle of the page.
    #[test]
    fn a_row_of_lights_fits() {
        let gaps = (LIGHTS_IN_ROW - 1) as f32 * 10.0;
        let width = LIGHTS_IN_ROW as f32 * LIGHT_WIDTH + gaps;
        assert!(width <= MAX_CHARS as f32 * MFD_CHAR_WIDTH, "{width}");
    }

    #[test]
    fn the_weapon_page_draws_the_radar_light() {
        let (mut app, window) = game(crate::f16::star_citizen::PG_WEAPON_OPS);
        let shown = texts(&mut app, window);
        assert!(!shown.contains(&"RADR".to_string()));
        app.world_mut().resource_mut::<Ship>().0.readouts.warnings =
            vec![(crate::ship::RADAR, Warning::Nominal)];
        let shown = texts(&mut app, window);
        assert!(shown.contains(&"RADR".to_string()));
    }

    /// A light that comes on next to another doesn't push it aside.
    #[test]
    fn every_alert_keeps_its_place() {
        use crate::f16::star_citizen::PG_NAV_OPS;
        let (mut app, _) = game(PG_NAV_OPS);
        let mut place = |name: &str, lit: &[&'static str]| {
            set_fuel(&mut app, if lit.contains(&"FUEL") { 10 } else { 100 });
            app.world_mut().resource_mut::<Ship>().0.readouts.warnings =
                lit.iter().map(|name| (*name, Warning::Major)).collect();
            app.update();
            let world = app.world_mut();
            let mut texts = world.query::<(&Text, &ChildOf)>();
            let light = texts.iter(world).find(|(text, _)| text.0 == name).unwrap().1.parent();
            let row = world.get::<ChildOf>(light).unwrap().parent();
            let places = world.get::<Children>(row).unwrap();
            assert_eq!(places.len(), ALERTS.len());
            places.iter().position(|child| child == light)
        };
        for (i, name) in ALERTS.into_iter().enumerate() {
            assert_eq!(place(name, &[name]), Some(i));
            assert_eq!(place(name, &ALERTS), Some(i));
        }
    }

    /// Empty is at the top, half at the lower right and full at the left.
    #[test]
    fn a_needle_turns_clockwise_from_the_top() {
        use crate::f16::star_citizen::PG_NAV_OPS;
        let (mut app, window) = game(PG_NAV_OPS);
        let mut needle = |percent, figure: &str| {
            set_fuel(&mut app, percent);
            let shown = texts(&mut app, window);
            let name = if percent > 30 { "H2" } else { "H2 LOW" };
            assert!([figure, name].iter().all(|text| shown.contains(&text.to_string())));
            let world = app.world_mut();
            let turn = world.query_filtered::<&Transform, With<Needle>>().single(world).unwrap();
            // Where its tip points, with Y down as on the screen.
            turn.rotation * Vec3::NEG_Y
        };
        let diagonal = std::f32::consts::FRAC_1_SQRT_2;
        assert!(needle(0, "0").abs_diff_eq(Vec3::NEG_Y, 1e-4));
        assert!(needle(50, "50").abs_diff_eq(Vec3::new(diagonal, diagonal, 0.0), 1e-4));
        assert!(needle(100, "100").abs_diff_eq(Vec3::NEG_X, 1e-4));
    }

    /// The heading is under the pointer: the ring and its letters turn the other
    /// way, together.
    #[test]
    fn the_compass_turns_the_heading_to_the_top() {
        use crate::f16::star_citizen::PG_NAV_OPS;
        use crate::ship::Flight;
        let (mut app, window) = game(PG_NAV_OPS);
        let mut north = |heading, figure: &str| {
            let flight = Flight {
                speed: 0,
                radar_altitude: None,
                altitude: None,
                climb: None,
                boost: None,
                heading,
                hydrogen_fuel: Some(80),
                quantum_fuel: None,
                g: None,
            };
            app.world_mut().resource_mut::<Ship>().0.readouts.flight = Some(flight);
            let shown = texts(&mut app, window);
            assert!([figure, "N", "E", "S", "W"].iter().all(|t| shown.contains(&t.to_string())));
            let world = app.world_mut();
            let mut rings = world.query_filtered::<&Transform, With<CompassRing>>();
            let on_ring = (rings.single(world).unwrap().rotation * Vec3::NEG_Y).truncate();
            // The letters are where the ring has their directions.
            for (letter, degrees) in [("N", 0.0_f32), ("E", 90.0), ("S", 180.0), ("W", 270.0)] {
                let mut texts = world.query::<(&Text, &ChildOf)>();
                let text = texts.iter(world).find(|(text, _)| text.0 == letter).unwrap().1.parent();
                let node = world.get::<ChildOf>(text).unwrap().parent();
                let node = world.get::<Node>(node).unwrap();
                let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else { panic!("{node:?}") };
                let size = Vec2::new(MFD_CHAR_WIDTH, LABEL_LINE_HEIGHT);
                let from_middle = Vec2::new(left, top) + (size - COMPASS.as_vec2()) / 2.0;
                let direction = Vec2::from_angle(degrees.to_radians()).rotate(on_ring);
                assert!(from_middle.abs_diff_eq(direction * COMPASS_LETTERS, 1e-3), "{letter}");
            }
            on_ring
        };
        assert!(north(0, "000").abs_diff_eq(Vec2::NEG_Y, 1e-4), "heading north, it is ahead");
        assert!(north(90, "090").abs_diff_eq(Vec2::NEG_X, 1e-4), "heading east, on the left");
        assert!(north(270, "270").abs_diff_eq(Vec2::X, 1e-4), "heading west, on the right");
    }

    /// The letters stay between the figure and the ring at every heading, and the
    /// longest figures in the corners stop short of the ring.
    #[test]
    fn nothing_on_the_compass_overlaps() {
        // From the middle of a letter to its corner: a capital is about as tall as
        // the triangle.
        let letter = Vec2::new(MFD_CHAR_WIDTH, TRIANGLE.y as f32).length() / 2.0;
        assert!(COMPASS_LETTERS + letter < COMPASS_RADIUS - GAUGE_LINE);
        let figure = Vec2::new(3.0 * MFD_CHAR_WIDTH, TRIANGLE.y as f32).length() / 2.0;
        assert!(figure < COMPASS_LETTERS - letter);
        assert!(POINTER.y as f32 + POINTER_GAP <= MFD_ROW_HEIGHT);
        let column = MAX_CHARS as f32 * MFD_CHAR_WIDTH;
        let beside = (column - COMPASS.x as f32) / 2.0;
        assert!(8.0 * MFD_CHAR_WIDTH < beside, "speed and altitude, next to the widest part");
        // The climb has a sign too, but its line is further down.
        let down = CORNER_GAP + MFD_ROW_HEIGHT;
        let half_ring = (COMPASS_RADIUS * COMPASS_RADIUS - down * down).sqrt();
        assert!(9.0 * MFD_CHAR_WIDTH < column / 2.0 - half_ring);
    }

    /// The needle's image points where the turning starts, and the dial is open
    /// where the figure is.
    #[test]
    fn a_gauge_leaves_its_open_quarter_to_the_figure() {
        let alpha = |image: &Image, x: u32, y: u32| {
            image.data.as_ref().unwrap()[((y * GAUGE.x + x) * 4 + 3) as usize]
        };
        let (dial, needle) = (dial_image(1), needle_image());
        let (middle, ring) = (GAUGE.x / 2, (GAUGE.x as f32 / 2.0 - GAUGE_RADIUS) as u32 + 2);
        assert_eq!(alpha(&needle, middle, ring + 10), 255, "up");
        assert_eq!(alpha(&needle, middle, middle + 10), 0, "not down");
        assert_eq!(alpha(&dial, middle, GAUGE.y - 1 - ring), 255, "bottom");
        assert_eq!(alpha(&dial, GAUGE.x - 1 - ring, middle), 255, "right");
        for y in 0..middle - GAUGE_LINE as u32 {
            for x in 0..middle {
                assert_eq!(alpha(&dial, x, y), 0, "{x} {y}");
            }
        }
        let widest = "100".len() as f32 * MFD_CHAR_WIDTH;
        assert!(widest + FIGURE_GAP <= GAUGE.x as f32 / 2.0, "the figure fits beside the needle");
    }

    #[test]
    fn swap_shows_on_every_mfd_while_there_are_two() {
        use crate::f16::star_citizen::PG_NAV_OPS;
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
        use crate::f16::star_citizen::PG_SHIP_OPS;
        use crate::telemetry::{ConfirmResult, TelemetryHandle};
        use crate::winwing::SentAction;

        let (mut app, window) = game(PG_SHIP_OPS);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let registry = app.world().resource::<PageRegistry>();
        let button = registry.get(PG_SHIP_OPS).unwrap().get(4).unwrap();
        let Some(GameOutput::Action(action)) = button.output(&Controls::default()) else {
            panic!("slot 4 isn't an action")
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
        let input = MfdInput::SlotPressed { gamepad, slot: 4, alone: true, page: Some(PG_SHIP_OPS), sent };
        app.world_mut().send_event(input);
        assert_eq!(centre(&mut app, 5000), ["LET GO TO", "CANCEL"]);
        assert_eq!(centre(&mut app, 6600), ["STAND BY"]);
        app.world_mut().send_event(ConfirmResult { press, outcome: Outcome::Accepted });
        assert_eq!(centre(&mut app, 6700), ["REL", "COMMAND SENT"]);
        assert_eq!(centre(&mut app, 8800), ["NO DATA"]);
    }

    /// Gold at a gateway, sold there and bought there.
    fn gold() -> crate::uex::UexData {
        use crate::uex::{Terminal, TerminalCommodity, UexData, UexStatus};
        let row = serde_json::json!({
            "terminal_name": "Pyro Gateway (Nyx)", "price_sell": 31000, "status_sell": 6, "scu_sell": 40,
            "price_buy": 29000, "status_buy": 7, "scu_buy": 250000,
        });
        let mut tc = TerminalCommodity {
            prices: serde_json::from_value(row).unwrap(),
            commodity: Default::default(),
            terminal: Some(Terminal { star_system_name: "Nyx".into(), ..Default::default() }),
        };
        tc.commodity.name = "Gold".into();
        tc.commodity.is_refined_ore = true;
        UexData {
            terminal_commodities: vec![tc],
            fetched: Some(std::time::SystemTime::now()),
            status: UexStatus::Ready,
        }
    }

    #[test]
    fn the_commodity_page_shows_what_its_own_buttons_select() {
        use crate::input::MfdInput;
        use crate::f16::star_citizen::PG_COMMODITY;
        let (mut app, window) = game(PG_COMMODITY);
        assert!(texts(&mut app, window).contains(&"LOADING".to_string()));
        app.insert_resource(gold());
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let has = |app: &mut App, wanted: &[&str]| {
            let shown = texts(app, window);
            for text in wanted {
                assert!(shown.iter().any(|s| s.trim() == *text), "{text} not in {shown:?}");
            }
        };
        let press = |app: &mut App, slot| {
            let page = Some(PG_COMMODITY);
            app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, alone: true, page, sent: None });
            app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
        };
        has(&mut app, &["BEST\nSELL", "LINE", "DMND", "GOLD", "PYRO GATEWAY", "N", "40", "31,000"]);
        has(&mut app, &["PG 1/1", "FETCHED 0 MIN AGO"]);
        // A warning has a place of its own, and hides nothing.
        let warn = |app: &mut App, warnings| {
            app.world_mut().resource_mut::<Ship>().0.readouts.warnings = warnings;
        };
        warn(&mut app, vec![("MISL", Warning::Major)]);
        has(&mut app, &["MISL", "GOLD", "31,000", "PG 1/1"]);
        warn(&mut app, vec![]);
        press(&mut app, 19);
        has(&mut app, &["BEST\nBUY", "STOCK", "250K", "29,000"]);
        press(&mut app, 17);
        has(&mut app, &["EXP", "SELL AT", "BUY AT", "MARGIN  2,000 PER SCU", "1/1"]);
        press(&mut app, 17);
        app.update();
        // The arrows move the line down and up again.
        use crate::trade::tests::offers;
        use crate::trade::Panel;
        app.world_mut()
            .get_mut::<Trade>(window)
            .unwrap()
            .list_mut(Panel::Goods)
            .unwrap()
            .refill(offers(0..5), false);
        for (slot, line) in [(1, 1), (1, 2), (0, 1)] {
            press(&mut app, slot);
            app.update();
            let trade = app.world().get::<Trade>(window).unwrap();
            assert_eq!(trade.list(Panel::Goods).unwrap().line(), line);
        }
    }

    /// CNTL and PLNT open a page each, and the same button goes back.
    #[test]
    fn the_pages_below_the_prices_go_back_up_with_the_same_button() {
        use crate::input::MfdInput;
        use crate::f16::star_citizen::{
            PG_COMMODITY, PG_COMMODITY_CONTROL, PG_COMMODITY_PLANETS,
        };
        let (mut app, window) = game(PG_COMMODITY);
        app.insert_resource(gold());
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        for (slot, below) in [(15, PG_COMMODITY_CONTROL), (16, PG_COMMODITY_PLANETS)] {
            for (from, to) in [(PG_COMMODITY, below), (below, PG_COMMODITY)] {
                let page = Some(from);
                app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, alone: true, page, sent: None });
                app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
                app.update();
                let page = *app.world().get::<CurrentPage>(window).unwrap();
                assert_eq!(page, CurrentPage::Registered(to));
                assert_eq!(shown(&mut app, slot).unwrap().1, to == below, "highlighted while open");
            }
        }
    }

    /// The same two buttons move the line and work the salvage tools.
    #[test]
    fn the_ore_line_moves_with_buttons_that_salvage_takes_over() {
        use crate::buttons::GameOutput;
        use crate::input::MfdInput;
        use crate::f16::star_citizen::PG_UTIL_OPS;
        use crate::ship::SeatMode;
        use crate::trade::tests::offers;
        use crate::telemetry::TelemetryHandle;
        use crate::trade::Panel;
        use crate::winwing::SentAction;

        let (mut app, window) = game(PG_UTIL_OPS);
        app.insert_resource(gold());
        app.update();
        let mut trade = app.world_mut().get_mut::<Trade>(window).unwrap();
        for panel in [Panel::Ore, Panel::Goods] {
            trade.list_mut(panel).unwrap().refill(offers(0..5), false);
        }
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let telemetry = TelemetryHandle::recording().0;
        let mode = |app: &mut App, mode| {
            app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(mode);
        };
        // Pressed in one mode and let go in another. Gives what was sent.
        let press = |app: &mut App, slot, [down, up]: [SeatMode; 2]| {
            mode(app, down);
            let controls = app.world().resource::<Ship>().0.controls;
            let page = app.world().resource::<PageRegistry>().get(PG_UTIL_OPS).unwrap();
            let sent = page.get(slot).unwrap().output(&controls).map(|output| {
                let GameOutput::Action(action) = output else { panic!("not an action") };
                SentAction { press: telemetry.press(action), action, at: std::time::Instant::now() }
            });
            let page = Some(PG_UTIL_OPS);
            app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, alone: true, page, sent });
            app.update();
            mode(app, up);
            app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
            app.update();
            sent.map(|sent| sent.action.name)
        };
        let lines = |app: &App| {
            let trade = app.world().get::<Trade>(window).unwrap();
            [Panel::Ore, Panel::Goods].map(|panel| trade.list(panel).unwrap().line())
        };
        let (mining, salvage) = (SeatMode::Mining, SeatMode::Salvage);
        for (slot, modes, sent, line) in [
            (13, [mining; 2], None, 1),
            (13, [mining; 2], None, 2),
            (14, [mining; 2], None, 1),
            (13, [salvage; 2], Some("v_salvage_cycle_modifiers_right"), 1),
            (14, [salvage; 2], Some("v_salvage_focus_right"), 1),
            (13, [salvage, mining], Some("v_salvage_cycle_modifiers_right"), 1),
        ] {
            assert_eq!(press(&mut app, slot, modes), sent, "{slot} in {modes:?}");
            assert_eq!(lines(&app), [line, 0], "{slot} in {modes:?}");
        }
        mode(&mut app, mining);
        assert_eq!(shown(&mut app, 14), Some(("▲".into(), false)));
        mode(&mut app, salvage);
        assert_eq!(shown(&mut app, 14), Some(("RIGHT".into(), false)));
    }

    /// Hidden, the prices take their arrows along, and nothing turns the page.
    #[test]
    fn a_button_hides_the_ore_prices_and_shows_them_again() {
        use crate::input::MfdInput;
        use crate::f16::star_citizen::PG_UTIL_OPS;
        use crate::ship::SeatMode;
        use crate::trade::tests::offers;
        use crate::trade::Panel;
        let (mut app, window) = game(PG_UTIL_OPS);
        app.insert_resource(gold());
        app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(SeatMode::Mining);
        app.update();
        let mut trade = app.world_mut().get_mut::<Trade>(window).unwrap();
        trade.list_mut(Panel::Ore).unwrap().refill(offers(0..99), false);
        let gamepad = app.world().get::<BoundJoystick>(window).unwrap().gamepad;
        let press = |app: &mut App| {
            let (slot, page) = (16, Some(PG_UTIL_OPS));
            app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, alone: true, page, sent: None });
            app.update();
            app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot });
            app.update();
        };
        // The button is lit, the list is there, and the page that GAIN leads to.
        let state = |app: &mut App| {
            app.world_mut().send_event(MfdInput::GainDownPressed { gamepad });
            app.update();
            let shown = texts(app, window);
            let list = ["REFINED ORE", "LINE"].map(|text| shown.contains(&text.to_string()));
            let trade = app.world().get::<Trade>(window).unwrap();
            let page = trade.list(Panel::Ore).unwrap().page(crate::classic::trade_text::LINES);
            (self::shown(app, 16).unwrap(), list, page)
        };
        assert_eq!(state(&mut app), (("ORES".into(), true), [true; 2], 1));
        press(&mut app);
        assert_eq!(state(&mut app), (("ORES".into(), false), [false; 2], 1));
        app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(SeatMode::Salvage);
        assert_eq!(self::shown(&mut app, 16), Some(("AXIS".into(), false)));
        app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(SeatMode::Mining);
        press(&mut app);
        assert_eq!(state(&mut app), (("ORES".into(), true), [true; 2], 2));
    }

    #[test]
    fn the_ore_prices_make_way_for_the_salvage_tools() {
        use crate::f16::star_citizen::PG_UTIL_OPS;
        use crate::ship::SeatMode;
        let (mut app, window) = game(PG_UTIL_OPS);
        app.insert_resource(gold());
        let mut has_ore = |mode| {
            app.world_mut().resource_mut::<Ship>().0.controls.seat_mode = Some(mode);
            let shown = texts(&mut app, window);
            ["REFINED ORE", "GOLD", "LINE"].map(|text| shown.contains(&text.to_string()))
        };
        assert_eq!(has_ore(SeatMode::Mining), [true; 3]);
        assert_eq!(has_ore(SeatMode::Salvage), [false; 3]);
    }

    #[test]
    fn the_triangle_is_solid_and_points_up() {
        let image = triangle_image();
        let alpha = |x, y| image.get_color_at(x, y).unwrap().alpha();
        let (right, bottom) = (TRIANGLE.x - 1, TRIANGLE.y - 1);
        let middle = TRIANGLE.x / 2;
        assert_eq!([alpha(0, 0), alpha(right, 0), alpha(0, bottom / 2)], [0.0; 3]);
        assert!((1..=right).all(|x| alpha(x, bottom) > 0.5));
        assert!((4..=bottom).all(|y| alpha(middle, y) == 1.0));
    }

    #[test]
    fn a_button_is_outlined_while_it_is_held() {
        use crate::input::MfdInput;
        use crate::f16::star_citizen::PG_NAV_OPS;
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
            app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot, alone: true, page: None, sent: None });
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
        app.world_mut().send_event(MfdInput::SlotPressed { gamepad, slot: 0, alone: true, page: None, sent: None });
        app.world_mut().send_event(MfdInput::SlotReleased { gamepad, slot: 0 });
        app.update();
        let last = app.world().get::<Formats>(window).unwrap().current();
        assert_eq!(*app.world().get::<CurrentPage>(window).unwrap(), CurrentPage::Registered(last));
    }

    fn live_format(slot: usize) -> ButtonKind {
        ButtonKind::Format(crate::f16::formats::FormatKey::Slot(slot))
    }
}
