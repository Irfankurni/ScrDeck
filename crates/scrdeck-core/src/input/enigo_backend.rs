use super::injector::InputInjector;
use crate::error::Result;
use crate::protocol::{
    ButtonState, KeyModifiers, MouseButton, SwipeDirection, TouchPhase, TouchpadGesture,
};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};

/// Cross-platform OS input injector backed by `enigo` (Windows SendInput, macOS CGEvent, Linux X11/Wayland)
pub struct EnigoInputInjector {
    inner: Option<Enigo>,
}

impl EnigoInputInjector {
    pub fn new() -> Self {
        match Enigo::new(&Settings::default()) {
            Ok(enigo) => Self { inner: Some(enigo) },
            Err(e) => {
                tracing::warn!("Could not initialize Enigo OS input injector (headless?): {e}");
                Self { inner: None }
            }
        }
    }
}

impl Default for EnigoInputInjector {
    fn default() -> Self {
        Self::new()
    }
}

fn map_mouse_button(btn: MouseButton) -> Button {
    match btn {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Back => Button::Back,
        MouseButton::Forward => Button::Forward,
        MouseButton::Other(_) => Button::Left,
    }
}

fn map_button_state(state: ButtonState) -> Direction {
    match state {
        ButtonState::Pressed => Direction::Press,
        ButtonState::Released => Direction::Release,
    }
}

impl InputInjector for EnigoInputInjector {
    fn inject_mouse_move(&mut self, x: f32, y: f32, is_relative: bool) -> Result<()> {
        if let Some(enigo) = self.inner.as_mut() {
            let coord = if is_relative {
                Coordinate::Rel
            } else {
                Coordinate::Abs
            };
            let _ = enigo.move_mouse(x as i32, y as i32, coord);
        } else {
            tracing::trace!("Headless input: mouse_move({x}, {y}, rel={is_relative})");
        }
        Ok(())
    }

    fn inject_mouse_button(&mut self, button: MouseButton, state: ButtonState) -> Result<()> {
        if let Some(enigo) = self.inner.as_mut() {
            let _ = enigo.button(map_mouse_button(button), map_button_state(state));
        } else {
            tracing::trace!("Headless input: mouse_button({button:?}, {state:?})");
        }
        Ok(())
    }

    fn inject_mouse_scroll(&mut self, delta_x: f32, delta_y: f32, is_precise: bool) -> Result<()> {
        if let Some(enigo) = self.inner.as_mut() {
            // Apply scale factor if precise smooth trackpad scroll
            let factor = if is_precise { 1.0 } else { 1.0 };
            if delta_y != 0.0 {
                let _ = enigo.scroll((delta_y * factor) as i32, Axis::Vertical);
            }
            if delta_x != 0.0 {
                let _ = enigo.scroll((delta_x * factor) as i32, Axis::Horizontal);
            }
        } else {
            tracing::trace!("Headless input: mouse_scroll(dx={delta_x}, dy={delta_y})");
        }
        Ok(())
    }

    fn inject_keyboard(
        &mut self,
        keycode: u32,
        _scancode: u32,
        state: ButtonState,
        _modifiers: KeyModifiers,
    ) -> Result<()> {
        if let Some(enigo) = self.inner.as_mut() {
            let direction = map_button_state(state);
            let key = match keycode {
                // ASCII & Standard Virtual Keycodes
                8 => Key::Backspace,
                9 => Key::Tab,
                13 => Key::Return,
                27 => Key::Escape,
                32 => Key::Space,
                37 => Key::LeftArrow,
                38 => Key::UpArrow,
                39 => Key::RightArrow,
                40 => Key::DownArrow,
                46 => Key::Delete,
                16 | 160 | 161 => Key::Shift,
                17 | 162 | 163 => Key::Control,
                18 | 164 | 165 => Key::Alt,
                91 | 92 => Key::Meta,

                // F1 - F12 (VK_F1: 112 .. VK_F12: 123)
                112 => Key::F1,
                113 => Key::F2,
                114 => Key::F3,
                115 => Key::F4,
                116 => Key::F5,
                117 => Key::F6,
                118 => Key::F7,
                119 => Key::F8,
                120 => Key::F9,
                121 => Key::F10,
                122 => Key::F11,
                123 => Key::F12,

                // USB HID Usage IDs fallback (Page 0x07)
                0x29 => Key::Escape,
                0x2A => Key::Backspace,
                0x2B => Key::Tab,
                0x2C => Key::Space,
                0x4C => Key::Delete,
                0x4F => Key::RightArrow,
                0x50 => Key::LeftArrow,
                0x51 => Key::DownArrow,
                0x52 => Key::UpArrow,
                0x3A => Key::F1,
                0x3B => Key::F2,
                0x3C => Key::F3,
                0x3D => Key::F4,
                0x3E => Key::F5,
                0x3F => Key::F6,
                0x40 => Key::F7,
                0x41 => Key::F8,
                0x42 => Key::F9,
                0x43 => Key::F10,
                0x44 => Key::F11,
                0x45 => Key::F12,
                0xE0 | 0xE4 => Key::Control,
                0xE1 | 0xE5 => Key::Shift,
                0xE2 | 0xE6 => Key::Alt,
                0xE3 | 0xE7 => Key::Meta,

                other => {
                    // USB HID 0x04-0x1D -> 'a' - 'z'
                    if (0x04..=0x1D).contains(&other) {
                        Key::Unicode(char::from_u32('a' as u32 + (other - 0x04)).unwrap_or('?'))
                    // USB HID 0x1E-0x27 -> '1' - '0'
                    } else if (0x1E..=0x26).contains(&other) {
                        Key::Unicode(char::from_u32('1' as u32 + (other - 0x1E)).unwrap_or('?'))
                    } else if other == 0x27 {
                        Key::Unicode('0')
                    // Standard ASCII printable
                    } else if (32..=126).contains(&other) {
                        Key::Unicode(char::from_u32(other).unwrap_or('?'))
                    } else {
                        Key::Other(other)
                    }
                }
            };
            let _ = enigo.key(key, direction);
        } else {
            tracing::trace!("Headless input: keyboard(key={keycode}, state={state:?})");
        }
        Ok(())
    }

    fn inject_gesture(&mut self, gesture: &TouchpadGesture) -> Result<()> {
        if let Some(enigo) = self.inner.as_mut() {
            match gesture {
                TouchpadGesture::PinchZoom { scale } => {
                    // Zoom simulation: Ctrl + Scroll
                    let scroll_ticks = if *scale > 1.0 { 1 } else { -1 };
                    let _ = enigo.key(Key::Control, Direction::Press);
                    let _ = enigo.scroll(scroll_ticks, Axis::Vertical);
                    let _ = enigo.key(Key::Control, Direction::Release);
                }
                TouchpadGesture::TwoFingerSwipe { dx, dy } => {
                    if *dy != 0.0 {
                        let _ = enigo.scroll(*dy as i32, Axis::Vertical);
                    }
                    if *dx != 0.0 {
                        let _ = enigo.scroll(*dx as i32, Axis::Horizontal);
                    }
                }
                TouchpadGesture::MultiFingerSwipe {
                    direction,
                    fingers: _,
                } => {
                    // 3/4 finger gesture simulation (e.g. switch desktop / app expose)
                    match direction {
                        SwipeDirection::Left => {
                            let _ = enigo.key(Key::Control, Direction::Press);
                            let _ = enigo.key(Key::Alt, Direction::Press);
                            let _ = enigo.key(Key::LeftArrow, Direction::Click);
                            let _ = enigo.key(Key::Alt, Direction::Release);
                            let _ = enigo.key(Key::Control, Direction::Release);
                        }
                        SwipeDirection::Right => {
                            let _ = enigo.key(Key::Control, Direction::Press);
                            let _ = enigo.key(Key::Alt, Direction::Press);
                            let _ = enigo.key(Key::RightArrow, Direction::Click);
                            let _ = enigo.key(Key::Alt, Direction::Release);
                            let _ = enigo.key(Key::Control, Direction::Release);
                        }
                        SwipeDirection::Up => {
                            let _ = enigo.key(Key::Meta, Direction::Click);
                        }
                        SwipeDirection::Down => {
                            let _ = enigo.key(Key::Meta, Direction::Press);
                            let _ = enigo.key(Key::Unicode('d'), Direction::Click);
                            let _ = enigo.key(Key::Meta, Direction::Release);
                        }
                    }
                }
            }
        } else {
            tracing::trace!("Headless input: gesture({gesture:?})");
        }
        Ok(())
    }

    fn inject_touch(
        &mut self,
        _touch_id: u64,
        x: f32,
        y: f32,
        phase: TouchPhase,
        _pressure: Option<f32>,
        _tilt_x: Option<f32>,
        _tilt_y: Option<f32>,
    ) -> Result<()> {
        // Fallback translation of touch events to mouse pointer for OS display mode
        if let Some(enigo) = self.inner.as_mut() {
            let _ = enigo.move_mouse(x as i32, y as i32, Coordinate::Abs);
            match phase {
                TouchPhase::Down => {
                    let _ = enigo.button(Button::Left, Direction::Press);
                }
                TouchPhase::Move => {}
                TouchPhase::Up | TouchPhase::Cancelled => {
                    let _ = enigo.button(Button::Left, Direction::Release);
                }
            }
        }
        Ok(())
    }
}
