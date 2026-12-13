use crate::key::{Button, Key, Keyboard};
use crate::rel::RelAxis;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(super) enum NativeKey {
    Keyboard(u16),
    Button(u8),
}

pub(super) fn native_key(key: Key) -> Option<NativeKey> {
    let key = match key {
        Key::Button(button) => {
            return Some(NativeKey::Button(match button {
                Button::Left => 0,
                Button::Right => 1,
                Button::Middle => 2,
                Button::Side | Button::Back => 3,
                Button::Extra | Button::Forward => 4,
                _ => return None,
            }))
        }
        Key::Key(key) => key,
    };
    // Physical positions from HIToolbox/Events.h (kVK_*). Let the Mac's
    // selected keyboard layout and input method interpret them.
    use crate::key::Keyboard::*;
    Some(NativeKey::Keyboard(match key {
        A => 0x00,
        S => 0x01,
        D => 0x02,
        F => 0x03,
        H => 0x04,
        G => 0x05,
        Z => 0x06,
        X => 0x07,
        C => 0x08,
        V => 0x09,
        N102nd => 0x0a,
        B => 0x0b,
        Q => 0x0c,
        W => 0x0d,
        E => 0x0e,
        R => 0x0f,
        Y => 0x10,
        T => 0x11,
        N1 => 0x12,
        N2 => 0x13,
        N3 => 0x14,
        N4 => 0x15,
        N6 => 0x16,
        N5 => 0x17,
        Equal => 0x18,
        N9 => 0x19,
        N7 => 0x1a,
        Minus => 0x1b,
        N8 => 0x1c,
        N0 => 0x1d,
        RightBrace => 0x1e,
        O => 0x1f,
        U => 0x20,
        LeftBrace => 0x21,
        I => 0x22,
        P => 0x23,
        Enter => 0x24,
        L => 0x25,
        J => 0x26,
        Apostrophe => 0x27,
        K => 0x28,
        Semicolon => 0x29,
        Backslash => 0x2a,
        Comma => 0x2b,
        Slash => 0x2c,
        N => 0x2d,
        M => 0x2e,
        Dot => 0x2f,
        Tab => 0x30,
        Space => 0x31,
        Grave => 0x32,
        Backspace => 0x33,
        Esc => 0x35,
        RightMeta => 0x36,
        LeftMeta => 0x37,
        LeftShift => 0x38,
        CapsLock => 0x39,
        LeftAlt => 0x3a,
        LeftCtrl => 0x3b,
        RightShift => 0x3c,
        RightAlt => 0x3d,
        RightCtrl => 0x3e,
        Fn => 0x3f,
        F17 => 0x40,
        KpDot => 0x41,
        KpAsterisk => 0x43,
        KpPlus => 0x45,
        NumLock => 0x47,
        VolumeUp => 0x48,
        VolumeDown => 0x49,
        Mute => 0x4a,
        KpSlash => 0x4b,
        KpEnter => 0x4c,
        KpMinus => 0x4e,
        F18 => 0x4f,
        F19 => 0x50,
        KpEqual => 0x51,
        Kp0 => 0x52,
        Kp1 => 0x53,
        Kp2 => 0x54,
        Kp3 => 0x55,
        Kp4 => 0x56,
        Kp5 => 0x57,
        Kp6 => 0x58,
        Kp7 => 0x59,
        F20 => 0x5a,
        Kp8 => 0x5b,
        Kp9 => 0x5c,
        KpComma => 0x5f,
        F5 => 0x60,
        F6 => 0x61,
        F7 => 0x62,
        F3 => 0x63,
        F8 => 0x64,
        F9 => 0x65,
        F11 => 0x67,
        F13 => 0x69,
        F16 => 0x6a,
        F14 => 0x6b,
        F10 => 0x6d,
        F12 => 0x6f,
        F15 => 0x71,
        Insert => 0x72,
        Home => 0x73,
        PageUp => 0x74,
        Delete => 0x75,
        F4 => 0x76,
        End => 0x77,
        F2 => 0x78,
        PageDown => 0x79,
        F1 => 0x7a,
        Left => 0x7b,
        Right => 0x7c,
        Down => 0x7d,
        Up => 0x7e,
        _ => return None,
    }))
}

pub(super) fn repeatable(key: Key) -> bool {
    !matches!(key, Key::Key(Keyboard::Mute | Keyboard::NumLock))
        && matches!(native_key(key), Some(NativeKey::Keyboard(code)) if !(54..=63).contains(&code))
}

#[derive(Default, Clone, Copy)]
struct State {
    modifiers: u16,
    buttons: u8,
}

impl State {
    fn flags(&mut self, code: u16, down: bool) -> u64 {
        if (54..=63).contains(&code) {
            let bit = 1 << (code - 54);
            if code == 57 {
                if down {
                    self.modifiers ^= bit;
                }
            } else if down {
                self.modifiers |= bit;
            } else {
                self.modifiers &= !bit;
            }
        }
        self.current_flags()
    }

    fn current_flags(&self) -> u64 {
        // Each side has separate ownership, Quartz has one flag per pair.
        let held = |code: u16| self.modifiers & (1u16 << (code - 54)) != 0;
        (u64::from(held(57)) << 16)
            | (u64::from(held(56) || held(60)) << 17)
            | (u64::from(held(59) || held(62)) << 18)
            | (u64::from(held(58) || held(61)) << 19)
            | (u64::from(held(54) || held(55)) << 20)
            | (u64::from(held(63)) << 23)
    }

    fn drag_button(&self) -> Option<u8> {
        (self.buttons != 0).then(|| self.buttons.trailing_zeros() as u8)
    }
}

fn scroll(axis: RelAxis, value: i32) -> Option<(i32, i32)> {
    match axis {
        RelAxis::Wheel => Some((value, 0)),
        RelAxis::HWheel => Some((0, value.saturating_neg())),
        // evdev also reports the same steps as high-resolution events.
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(super) use quartz::MacSink;
#[cfg(target_os = "macos")]
pub use quartz::{next_input_source, post_event_access};

#[cfg(target_os = "macos")]
mod quartz {
    use super::*;
    use crate::writer::desktop::InputSink;
    use std::io::{self, Error};

    extern "C" {
        fn rkvm_next_input_source() -> bool;
        fn rkvm_post_access(request: bool) -> bool;
        fn rkvm_keyboard(code: u16, down: bool, repeat: bool, flags: u64) -> bool;
        fn rkvm_button(button: u8, down: bool, flags: u64) -> bool;
        fn rkvm_motion(x: i32, y: i32, drag: i32, flags: u64) -> bool;
        fn rkvm_scroll(vertical: i32, horizontal: i32, flags: u64) -> bool;
    }

    pub fn post_event_access(request: bool) -> bool {
        unsafe { rkvm_post_access(request) }
    }

    pub fn next_input_source() -> bool {
        unsafe { rkvm_next_input_source() }
    }

    fn posted(ok: bool) -> io::Result<()> {
        if ok {
            Ok(())
        } else {
            Err(Error::other(
                "Core Graphics could not create an input event",
            ))
        }
    }

    #[derive(Default)]
    pub(crate) struct MacSink {
        state: State,
        dx: i32,
        dy: i32,
    }

    impl MacSink {
        pub(crate) fn new() -> Self {
            Self::default()
        }
    }

    impl InputSink for MacSink {
        fn key(&mut self, key: NativeKey, down: bool) -> io::Result<()> {
            self.sync()?;
            let mut state = self.state;
            match key {
                NativeKey::Keyboard(code) => {
                    let flags = state.flags(code, down);
                    posted(unsafe { rkvm_keyboard(code, down, false, flags) })?;
                }
                NativeKey::Button(button) => {
                    posted(unsafe { rkvm_button(button, down, state.current_flags()) })?;
                    if down {
                        state.buttons |= 1 << button;
                    } else {
                        state.buttons &= !(1 << button);
                    }
                }
            }
            self.state = state;
            Ok(())
        }

        fn repeat_key(&mut self, key: NativeKey) -> io::Result<()> {
            if let NativeKey::Keyboard(code) = key {
                posted(unsafe { rkvm_keyboard(code, true, true, self.state.current_flags()) })?;
            }
            Ok(())
        }

        fn relative(&mut self, axis: RelAxis, value: i32) -> io::Result<()> {
            match axis {
                RelAxis::X => self.dx = self.dx.saturating_add(value),
                RelAxis::Y => self.dy = self.dy.saturating_add(value),
                _ => {
                    if let Some((v, h)) = scroll(axis, value) {
                        self.sync()?;
                        posted(unsafe { rkvm_scroll(v, h, self.state.current_flags()) })?;
                    }
                }
            }
            Ok(())
        }

        fn sync(&mut self) -> io::Result<()> {
            if (self.dx, self.dy) != (0, 0) {
                let drag = self.state.drag_button().map(i32::from).unwrap_or(-1);
                let (x, y) = (std::mem::take(&mut self.dx), std::mem::take(&mut self.dy));
                posted(unsafe { rkvm_motion(x, y, drag, self.state.current_flags()) })?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_and_hhkb_keys_use_physical_mac_positions() {
        use crate::key::Keyboard::*;
        for (key, code) in [
            (A, 0),
            (L, 37),
            (N, 45),
            (M, 46),
            (Comma, 43),
            (Dot, 47),
            (Slash, 44),
            (KpDot, 65),
            (Enter, 36),
            (Backspace, 51),
            (Delete, 117),
            (LeftMeta, 55),
            (LeftAlt, 58),
            (RightAlt, 61),
            (RightCtrl, 62),
            (Left, 123),
            (Up, 126),
            (KpEnter, 76),
            (F12, 111),
            (VolumeUp, 72),
            (Mute, 74),
        ] {
            assert_eq!(
                native_key(Key::Key(key)),
                Some(NativeKey::Keyboard(code)),
                "{key:?}"
            );
        }
        assert!(repeatable(Key::Key(Backspace)));
        assert!(!repeatable(Key::Key(Mute)));
        assert!(!repeatable(Key::Key(LeftMeta)));
        assert_eq!(native_key(Key::Key(Power)), None);
    }

    #[test]
    fn modifiers_survive_the_other_side_being_released() {
        let mut s = State::default();
        assert_eq!(s.flags(55, true), 1 << 20);
        s.flags(54, true);
        assert_eq!(s.flags(55, false), 1 << 20);
        assert_eq!(s.flags(37, true), 1 << 20);
        assert_eq!(s.flags(58, true), (1 << 20) | (1 << 19));
        assert_eq!(s.flags(54, false), 1 << 19);
        assert_eq!(s.flags(58, false), 0);
    }

    #[test]
    fn held_buttons_drag_and_aliases_share_ownership() {
        let mut s = State::default();
        assert_eq!(s.drag_button(), None);
        s.buttons = 1 << 1;
        assert_eq!(s.drag_button(), Some(1));
        s.buttons |= 1;
        assert_eq!(s.drag_button(), Some(0));
        assert_eq!(
            native_key(Key::Button(Button::Back)),
            Some(NativeKey::Button(3))
        );
        assert_eq!(
            native_key(Key::Button(Button::Side)),
            native_key(Key::Button(Button::Back))
        );
    }

    #[test]
    fn scroll_is_signed_and_does_not_double_count_hires_reports() {
        assert_eq!(scroll(RelAxis::Wheel, -1), Some((-1, 0)));
        assert_eq!(scroll(RelAxis::HWheel, 1), Some((0, -1)));
        assert_eq!(scroll(RelAxis::WheelHiRes, 120), None);
        assert_eq!(scroll(RelAxis::HWheelHiRes, -120), None);
    }
}
