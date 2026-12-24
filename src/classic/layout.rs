//! Screen-space positions for the 20 bezel slots on a 768x768 MFD UI area.
//!
//! Mirrors the absolute pixel positions used in `mfd_pages/__init__.py`'s
//! `SimpleButtonPage.draw_at`. The Python code drew on a 768x768 area inset by
//! 20px from a 768x1024 window; we replicate the same geometry inside Bevy UI.

/// The MFD's active LCD content area, inset 20px on all sides from the 768x768
/// region (matching Python's `right_x = 768 - 20*2`). The MFD's physical bezel
/// controls overlap the LCD edges slightly, so this margin keeps content
/// visible.
pub const UI_AREA: f32 = 728.0;
/// Vertical offset from the top of the 768x1024 window to where the active
/// 728x728 content frame starts. (1024 - 728 - 20 bottom-margin = 276.)
pub const UI_FRAME_TOP: f32 = 276.0;
/// Horizontal offset from the left of the window to the content frame.
pub const UI_FRAME_LEFT: f32 = 20.0;
pub const PADDING: f32 = 20.0;

#[derive(Debug, Clone, Copy)]
pub struct SlotAnchor {
    pub horizontal: Horizontal,
    pub vertical: Vertical,
}

#[derive(Debug, Clone, Copy)]
pub enum Horizontal {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub enum Vertical {
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, Copy)]
pub struct SlotPos {
    /// X offset from the UI area's left edge, in pixels.
    pub x: f32,
    /// Y offset from the UI area's top edge, in pixels (Bevy UI is top-down).
    pub y: f32,
    pub anchor: SlotAnchor,
}

/// Returns the pixel position and anchor for bezel slot `slot` (0..20).
/// Positions are computed in a top-left origin coordinate system so they map
/// directly onto Bevy `Node` `left`/`top` values.
pub fn slot_position(slot: u8) -> SlotPos {
    let s = |x, y, h, v| SlotPos { x, y, anchor: SlotAnchor { horizontal: h, vertical: v } };
    use Horizontal as H;
    use Vertical as V;

    // All coordinates are relative to the 728x728 content frame's top-left.
    // Translated from `SimpleButtonPage.draw_at` in mfd_pages/__init__.py.
    //
    // The Python coords were measured against a `top_y = 728` and `right_x = 728`
    // which are actually 20px inside the frame's true top/right edges (because
    // pyglet draws the frame from window (20, 20) to (748, 748)). So the literal
    // Python offsets need a +20 shift on bottom-anchored Y and a -20 shift on
    // right-anchored X to land at the correct frame-local pixel.
    // All four bezel rows are anchored to their respective frame edge with a
    // 10px outer margin from the frame border. Inside the bordered button the
    // padding (set in render.rs) gives a consistent text-to-border gap.
    //
    // Cross-axis positions (the 121/242/... stride) are kept from the Python
    // implementation so labels line up with the physical bezel buttons.
    match slot {
        // Left side, top-to-bottom — anchor: left edge / bottom edge of label box
        0 => s(10.0, 141.0, H::Left, V::Bottom),
        1 => s(10.0, 262.0, H::Left, V::Bottom),
        2 => s(10.0, 383.0, H::Left, V::Bottom),
        3 => s(10.0, 504.0, H::Left, V::Bottom),
        4 => s(10.0, 625.0, H::Left, V::Bottom),
        // Bottom side, left-to-right — anchor: horizontal center / bottom edge
        5 => s(121.0, 718.0, H::Center, V::Bottom),
        6 => s(242.0, 718.0, H::Center, V::Bottom),
        7 => s(363.0, 718.0, H::Center, V::Bottom),
        8 => s(484.0, 718.0, H::Center, V::Bottom),
        9 => s(605.0, 718.0, H::Center, V::Bottom),
        // Right side, bottom-to-top — anchor: right edge / bottom edge
        10 => s(718.0, 625.0, H::Right, V::Bottom),
        11 => s(718.0, 504.0, H::Right, V::Bottom),
        12 => s(718.0, 383.0, H::Right, V::Bottom),
        13 => s(718.0, 262.0, H::Right, V::Bottom),
        14 => s(718.0, 141.0, H::Right, V::Bottom),
        // Top side, right-to-left — anchor: horizontal center / top edge
        15 => s(605.0, 10.0, H::Center, V::Top),
        16 => s(484.0, 10.0, H::Center, V::Top),
        17 => s(363.0, 10.0, H::Center, V::Top),
        18 => s(242.0, 10.0, H::Center, V::Top),
        19 => s(121.0, 10.0, H::Center, V::Top),
        _ => s(0.0, 0.0, H::Left, V::Top),
    }
}
