use super::handshake::DisplayMode;
use serde::{Deserialize, Serialize};

/// Mouse button types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u8),
}

/// Generic button or key state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonState {
    Pressed,
    Released,
}

/// Touch phase lifecycle
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancelled,
}

/// Swipe direction for multi-finger gestures
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwipeDirection {
    Up,
    Down,
    Left,
    Right,
}

/// Touchpad gesture variations
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TouchpadGesture {
    PinchZoom { scale: f32 },
    TwoFingerSwipe { dx: f32, dy: f32 },
    MultiFingerSwipe { fingers: u8, direction: SwipeDirection },
}

/// Keyboard modifier bitflags
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool, // Win / Cmd / Super key
}

impl KeyModifiers {
    pub const fn empty() -> Self {
        Self {
            shift: false,
            ctrl: false,
            alt: false,
            meta: false,
        }
    }
}

/// Unified HID input packet transmitted over reliable ordered streams
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputPacket {
    /// Cursor movement: either absolute coordinates (normalized 0.0..1.0 or pixel) or relative deltas
    MouseMove {
        x: f32,
        y: f32,
        is_relative: bool,
    },
    /// Mouse / Trackpad button press or release
    MouseButton {
        button: MouseButton,
        state: ButtonState,
    },
    /// Scroll action (smooth trackpad or discrete wheel ticks)
    MouseScroll {
        delta_x: f32,
        delta_y: f32,
        is_precise: bool,
    },
    /// Multi-touch or stylus event with optional pressure and tilt
    Touch {
        touch_id: u64,
        x: f32,
        y: f32,
        phase: TouchPhase,
        pressure: Option<f32>,
        tilt_x: Option<f32>,
        tilt_y: Option<f32>,
    },
    /// Keyboard key event with keycode and scancode
    Keyboard {
        keycode: u32,
        scancode: u32,
        state: ButtonState,
        modifiers: KeyModifiers,
    },
    /// High-level precision trackpad gesture
    Gesture(TouchpadGesture),
    /// Dynamic session display mode switch (Extend, Mirror, Input-Only)
    SetDisplayMode(DisplayMode),
}
