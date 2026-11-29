use crate::error::Result;
use crate::protocol::{
    ButtonState, InputPacket, KeyModifiers, MouseButton, TouchPhase, TouchpadGesture,
};

/// Abstraction for injecting user input events into the host operating system.
/// Methods take `&mut self` and implementations (e.g. macOS `CGEventSource`) are guarded by a `Mutex`.
pub trait InputInjector: Send {
    fn inject_mouse_move(&mut self, x: f32, y: f32, is_relative: bool) -> Result<()>;
    fn inject_mouse_button(&mut self, button: MouseButton, state: ButtonState) -> Result<()>;
    fn inject_mouse_scroll(&mut self, delta_x: f32, delta_y: f32, is_precise: bool) -> Result<()>;
    fn inject_keyboard(
        &mut self,
        keycode: u32,
        scancode: u32,
        state: ButtonState,
        modifiers: KeyModifiers,
    ) -> Result<()>;
    fn inject_gesture(&mut self, gesture: &TouchpadGesture) -> Result<()>;
    fn inject_touch(
        &mut self,
        touch_id: u64,
        x: f32,
        y: f32,
        phase: TouchPhase,
        pressure: Option<f32>,
        tilt_x: Option<f32>,
        tilt_y: Option<f32>,
    ) -> Result<()>;

    /// Dispatches an InputPacket to the appropriate injector method
    fn handle_packet(&mut self, packet: &InputPacket) -> Result<()> {
        match packet {
            InputPacket::MouseMove { x, y, is_relative } => {
                self.inject_mouse_move(*x, *y, *is_relative)
            }
            InputPacket::MouseButton { button, state } => {
                self.inject_mouse_button(*button, *state)
            }
            InputPacket::MouseScroll {
                delta_x,
                delta_y,
                is_precise,
            } => self.inject_mouse_scroll(*delta_x, *delta_y, *is_precise),
            InputPacket::Keyboard {
                keycode,
                scancode,
                state,
                modifiers,
            } => self.inject_keyboard(*keycode, *scancode, *state, *modifiers),
            InputPacket::Gesture(gesture) => self.inject_gesture(gesture),
            InputPacket::Touch {
                touch_id,
                x,
                y,
                phase,
                pressure,
                tilt_x,
                tilt_y,
            } => self.inject_touch(*touch_id, *x, *y, *phase, *pressure, *tilt_x, *tilt_y),
            InputPacket::SetDisplayMode(_) => Ok(()),
        }
    }
}
