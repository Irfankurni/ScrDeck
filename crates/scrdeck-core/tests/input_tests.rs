use scrdeck_core::input::{EnigoInputInjector, InputInjector, MockInputInjector};
use scrdeck_core::protocol::{
    ButtonState, InputPacket, KeyModifiers, MouseButton, TouchpadGesture,
};

#[test]
fn test_mock_input_injector_recording() {
    let mut injector = MockInputInjector::new();

    let packets = vec![
        InputPacket::MouseMove {
            x: 250.0,
            y: 350.0,
            is_relative: true,
        },
        InputPacket::MouseButton {
            button: MouseButton::Right,
            state: ButtonState::Pressed,
        },
        InputPacket::MouseScroll {
            delta_x: 0.0,
            delta_y: -5.0,
            is_precise: true,
        },
        InputPacket::Keyboard {
            keycode: 65,
            scancode: 30,
            state: ButtonState::Pressed,
            modifiers: KeyModifiers {
                shift: true,
                ctrl: false,
                alt: false,
                meta: false,
            },
        },
        InputPacket::Gesture(TouchpadGesture::PinchZoom { scale: 1.5 }),
    ];

    for packet in &packets {
        injector.handle_packet(packet).expect("Failed to handle packet");
    }

    let recorded = injector.recorded_events();
    assert_eq!(recorded.len(), 5);
    assert_eq!(recorded, packets);
}

#[test]
fn test_enigo_input_injector_safety() {
    // Tests that EnigoInputInjector handles packets without panicking (even in headless environments)
    let mut enigo = EnigoInputInjector::new();

    let packet = InputPacket::MouseMove {
        x: 10.0,
        y: 20.0,
        is_relative: true,
    };
    assert!(enigo.handle_packet(&packet).is_ok());

    let scroll = InputPacket::MouseScroll {
        delta_x: 1.0,
        delta_y: 2.0,
        is_precise: false,
    };
    assert!(enigo.handle_packet(&scroll).is_ok());
}
