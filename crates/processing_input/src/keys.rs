//! The numeric key codes front ends expose (GLFW values, see
//! `processing_core::constants`) and their Bevy `KeyCode`s.

use bevy::input::keyboard::KeyCode;
use processing_core::constants as c;
use processing_core::error::{ProcessingError, Result};

macro_rules! key_table {
    ($($code:ident => $key:ident),* $(,)?) => {
        fn physical_from_u32(code: u32) -> Result<KeyCode> {
            match code {
                $(c::$code => Ok(KeyCode::$key),)*
                _ => Err(ProcessingError::InvalidArgument(format!("unknown key code: {code}"))),
            }
        }

        fn physical_to_u32(key: KeyCode) -> Option<u32> {
            match key {
                $(KeyCode::$key => Some(c::$code),)*
                _ => None,
            }
        }
    };
}

key_table! {
    KEY_A => KeyA,
    KEY_B => KeyB,
    KEY_C => KeyC,
    KEY_D => KeyD,
    KEY_E => KeyE,
    KEY_F => KeyF,
    KEY_G => KeyG,
    KEY_H => KeyH,
    KEY_I => KeyI,
    KEY_J => KeyJ,
    KEY_K => KeyK,
    KEY_L => KeyL,
    KEY_M => KeyM,
    KEY_N => KeyN,
    KEY_O => KeyO,
    KEY_P => KeyP,
    KEY_Q => KeyQ,
    KEY_R => KeyR,
    KEY_S => KeyS,
    KEY_T => KeyT,
    KEY_U => KeyU,
    KEY_V => KeyV,
    KEY_W => KeyW,
    KEY_X => KeyX,
    KEY_Y => KeyY,
    KEY_Z => KeyZ,
    KEY_0 => Digit0,
    KEY_1 => Digit1,
    KEY_2 => Digit2,
    KEY_3 => Digit3,
    KEY_4 => Digit4,
    KEY_5 => Digit5,
    KEY_6 => Digit6,
    KEY_7 => Digit7,
    KEY_8 => Digit8,
    KEY_9 => Digit9,
    SPACE => Space,
    QUOTE => Quote,
    COMMA => Comma,
    MINUS => Minus,
    PERIOD => Period,
    SLASH => Slash,
    SEMICOLON => Semicolon,
    EQUAL => Equal,
    BRACKET_LEFT => BracketLeft,
    BACKSLASH => Backslash,
    BRACKET_RIGHT => BracketRight,
    BACKQUOTE => Backquote,
    ESCAPE => Escape,
    ENTER => Enter,
    TAB => Tab,
    BACKSPACE => Backspace,
    INSERT => Insert,
    DELETE => Delete,
    RIGHT_ARROW => ArrowRight,
    LEFT_ARROW => ArrowLeft,
    DOWN_ARROW => ArrowDown,
    UP_ARROW => ArrowUp,
    PAGE_UP => PageUp,
    PAGE_DOWN => PageDown,
    HOME => Home,
    END => End,
    CAPS_LOCK => CapsLock,
    SCROLL_LOCK => ScrollLock,
    NUM_LOCK => NumLock,
    PRINT_SCREEN => PrintScreen,
    PAUSE => Pause,
    F1 => F1,
    F2 => F2,
    F3 => F3,
    F4 => F4,
    F5 => F5,
    F6 => F6,
    F7 => F7,
    F8 => F8,
    F9 => F9,
    F10 => F10,
    F11 => F11,
    F12 => F12,
    F13 => F13,
    F14 => F14,
    F15 => F15,
    F16 => F16,
    F17 => F17,
    F18 => F18,
    F19 => F19,
    F20 => F20,
    F21 => F21,
    F22 => F22,
    F23 => F23,
    F24 => F24,
    F25 => F25,
    NUMPAD_0 => Numpad0,
    NUMPAD_1 => Numpad1,
    NUMPAD_2 => Numpad2,
    NUMPAD_3 => Numpad3,
    NUMPAD_4 => Numpad4,
    NUMPAD_5 => Numpad5,
    NUMPAD_6 => Numpad6,
    NUMPAD_7 => Numpad7,
    NUMPAD_8 => Numpad8,
    NUMPAD_9 => Numpad9,
    NUMPAD_DECIMAL => NumpadDecimal,
    NUMPAD_DIVIDE => NumpadDivide,
    NUMPAD_MULTIPLY => NumpadMultiply,
    NUMPAD_SUBTRACT => NumpadSubtract,
    NUMPAD_ADD => NumpadAdd,
    NUMPAD_ENTER => NumpadEnter,
    NUMPAD_EQUAL => NumpadEqual,
    SHIFT_LEFT => ShiftLeft,
    CONTROL_LEFT => ControlLeft,
    ALT_LEFT => AltLeft,
    SUPER_LEFT => SuperLeft,
    SHIFT_RIGHT => ShiftRight,
    CONTROL_RIGHT => ControlRight,
    ALT_RIGHT => AltRight,
    SUPER_RIGHT => SuperRight,
    CONTEXT_MENU => ContextMenu,
}

/// The two keys an either-side modifier code stands for.
fn sides(code: u32) -> Option<(KeyCode, KeyCode)> {
    match code {
        c::SHIFT => Some((KeyCode::ShiftLeft, KeyCode::ShiftRight)),
        c::CONTROL => Some((KeyCode::ControlLeft, KeyCode::ControlRight)),
        c::ALT => Some((KeyCode::AltLeft, KeyCode::AltRight)),
        c::SUPER => Some((KeyCode::SuperLeft, KeyCode::SuperRight)),
        _ => None,
    }
}

/// The key a host reports as `code`; an either-side modifier code is its left key.
pub fn key_code_from_u32(code: u32) -> Result<KeyCode> {
    match sides(code) {
        Some((left, _)) => Ok(left),
        None => physical_from_u32(code),
    }
}

/// The code a sketch reads for `key`; both sides of a modifier read as its either-side code.
pub fn key_code_to_u32(key: KeyCode) -> Option<u32> {
    match key {
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some(c::SHIFT),
        KeyCode::ControlLeft | KeyCode::ControlRight => Some(c::CONTROL),
        KeyCode::AltLeft | KeyCode::AltRight => Some(c::ALT),
        KeyCode::SuperLeft | KeyCode::SuperRight => Some(c::SUPER),
        _ => physical_to_u32(key),
    }
}

/// The keys `code` asks about: both sides for an either-side modifier code.
pub fn keys_from_u32(code: u32) -> Result<(KeyCode, Option<KeyCode>)> {
    match sides(code) {
        Some((left, right)) => Ok((left, Some(right))),
        None => physical_from_u32(code).map(|key| (key, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_shift_keys_read_as_shift() {
        assert_eq!(key_code_to_u32(KeyCode::ShiftLeft), Some(c::SHIFT));
        assert_eq!(key_code_to_u32(KeyCode::ShiftRight), Some(c::SHIFT));
        assert_eq!(key_code_to_u32(KeyCode::AltRight), Some(c::ALT));
    }

    #[test]
    fn a_side_code_asks_about_one_key_and_shift_about_both() {
        let both = (KeyCode::ShiftLeft, Some(KeyCode::ShiftRight));
        assert_eq!(keys_from_u32(c::SHIFT).unwrap(), both);
        assert_eq!(
            keys_from_u32(c::SHIFT_RIGHT).unwrap(),
            (KeyCode::ShiftRight, None)
        );
        assert_eq!(
            keys_from_u32(c::SHIFT_LEFT).unwrap(),
            (KeyCode::ShiftLeft, None)
        );
    }

    #[test]
    fn hosts_report_each_side_by_its_own_code() {
        assert_eq!(
            key_code_from_u32(c::CONTROL_LEFT).unwrap(),
            KeyCode::ControlLeft
        );
        assert_eq!(
            key_code_from_u32(c::CONTROL_RIGHT).unwrap(),
            KeyCode::ControlRight
        );
    }
}
