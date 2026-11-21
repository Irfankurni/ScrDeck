use super::injector::InputInjector;
use crate::error::Result;
use crate::protocol::{
    ButtonState, InputPacket, KeyModifiers, MouseButton, TouchPhase, TouchpadGesture,
};
use std::sync::{Arc, Mutex};

/// Mock input injector that records all received events in memory for testing and headless verification
#[derive(Debug, Default, Clone)]
pub struct MockInputInjector {
    pub events: Arc<Mutex<Vec<InputPacket>>>,
}

impl MockInputInjector {
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn recorded_events(&self) -> Vec<InputPacket> {
        self.events.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

impl InputInjector for MockInputInjector {
    fn inject_mouse_move(&mut self, x: f32, y: f32, is_relative: bool) -> Result<()> {
        self.events.lock().unwrap().push(InputPacket::MouseMove {
            x,
            y,
            is_relative,
        });
        Ok(())
    }

    fn inject_mouse_button(&mut self, button: MouseButton, state: ButtonState) -> Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(InputPacket::MouseButton { button, state });
        Ok(())
    }

    fn inject_mouse_scroll(&mut self, delta_x: f32, delta_y: f32, is_precise: bool) -> Result<()> {
        self.events.lock().unwrap().push(InputPacket::MouseScroll {
            delta_x,
            delta_y,
            is_precise,
        });
        Ok(())
    }

    fn inject_keyboard(
        &mut self,
        keycode: u32,
        scancode: u32,
        state: ButtonState,
        modifiers: KeyModifiers,
    ) -> Result<()> {
        self.events.lock().unwrap().push(InputPacket::Keyboard {
            keycode,
            scancode,
            state,
            modifiers,
        });
        Ok(())
    }

    fn inject_gesture(&mut self, gesture: &TouchpadGesture) -> Result<()> {
        self.events
            .lock()
            .unwrap()
            .push(InputPacket::Gesture(gesture.clone()));
        Ok(())
    }

    fn inject_touch(
        &mut self,
        touch_id: u64,
        x: f32,
        y: f32,
        phase: TouchPhase,
        pressure: Option<f32>,
        tilt_x: Option<f32>,
        tilt_y: Option<f32>,
    ) -> Result<()> {
        self.events.lock().unwrap().push(InputPacket::Touch {
            touch_id,
            x,
            y,
            phase,
            pressure,
            tilt_x,
            tilt_y,
        });
        Ok(())
    }
}
