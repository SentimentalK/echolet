use crate::hotkey::{HotkeyKey, HotkeySpec, NamedKey, NumpadOperator};

/// GNOME custom-keybinding accelerator string, e.g. `<Control><Alt>b`.
pub fn gnome_binding(spec: &HotkeySpec) -> Option<String> {
    let mut binding = String::new();
    if spec.modifiers.ctrl {
        binding.push_str("<Control>");
    }
    if spec.modifiers.alt {
        binding.push_str("<Alt>");
    }
    if spec.modifiers.shift {
        binding.push_str("<Shift>");
    }
    if spec.modifiers.super_key {
        binding.push_str("<Super>");
    }
    binding.push_str(gnome_key_name(spec.key)?);
    Some(binding)
}

fn gnome_key_name(key: HotkeyKey) -> Option<&'static str> {
    let name = match key {
        HotkeyKey::Char(c) => match c.to_ascii_lowercase() {
            'a' => "a",
            'b' => "b",
            'c' => "c",
            'd' => "d",
            'e' => "e",
            'f' => "f",
            'g' => "g",
            'h' => "h",
            'i' => "i",
            'j' => "j",
            'k' => "k",
            'l' => "l",
            'm' => "m",
            'n' => "n",
            'o' => "o",
            'p' => "p",
            'q' => "q",
            'r' => "r",
            's' => "s",
            't' => "t",
            'u' => "u",
            'v' => "v",
            'w' => "w",
            'x' => "x",
            'y' => "y",
            'z' => "z",
            _ => return None,
        },
        HotkeyKey::Digit {
            digit,
            numpad: false,
        } => match digit {
            0 => "0",
            1 => "1",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            _ => return None,
        },
        HotkeyKey::Digit {
            digit,
            numpad: true,
        } => match digit {
            0 => "KP_0",
            1 => "KP_1",
            2 => "KP_2",
            3 => "KP_3",
            4 => "KP_4",
            5 => "KP_5",
            6 => "KP_6",
            7 => "KP_7",
            8 => "KP_8",
            9 => "KP_9",
            _ => return None,
        },
        HotkeyKey::Function(1) => "F1",
        HotkeyKey::Function(2) => "F2",
        HotkeyKey::Function(3) => "F3",
        HotkeyKey::Function(4) => "F4",
        HotkeyKey::Function(5) => "F5",
        HotkeyKey::Function(6) => "F6",
        HotkeyKey::Function(7) => "F7",
        HotkeyKey::Function(8) => "F8",
        HotkeyKey::Function(9) => "F9",
        HotkeyKey::Function(10) => "F10",
        HotkeyKey::Function(11) => "F11",
        HotkeyKey::Function(12) => "F12",
        HotkeyKey::Function(13) => "F13",
        HotkeyKey::Function(14) => "F14",
        HotkeyKey::Function(15) => "F15",
        HotkeyKey::Function(16) => "F16",
        HotkeyKey::Function(17) => "F17",
        HotkeyKey::Function(18) => "F18",
        HotkeyKey::Function(19) => "F19",
        HotkeyKey::Function(20) => "F20",
        HotkeyKey::Function(21) => "F21",
        HotkeyKey::Function(22) => "F22",
        HotkeyKey::Function(23) => "F23",
        HotkeyKey::Function(24) => "F24",
        HotkeyKey::Function(_) => return None,
        HotkeyKey::Named(named) => match named {
            NamedKey::Space => "space",
            NamedKey::Enter => "Return",
            NamedKey::Escape => "Escape",
            NamedKey::Tab => "Tab",
            NamedKey::Backspace => "BackSpace",
            NamedKey::Delete => "Delete",
            NamedKey::Insert => "Insert",
            NamedKey::Home => "Home",
            NamedKey::End => "End",
            NamedKey::PageUp => "Page_Up",
            NamedKey::PageDown => "Page_Down",
            NamedKey::Up => "Up",
            NamedKey::Down => "Down",
            NamedKey::Left => "Left",
            NamedKey::Right => "Right",
        },
        HotkeyKey::NumpadOperator(operator) => match operator {
            NumpadOperator::Multiply => "KP_Multiply",
            NumpadOperator::Divide => "KP_Divide",
            NumpadOperator::Add => "KP_Add",
            NumpadOperator::Subtract => "KP_Subtract",
            NumpadOperator::Decimal => "KP_Decimal",
        },
    };
    Some(name)
}

/// ANSI virtual key code for Carbon `RegisterEventHotKey`, or `None` when unsupported.
pub fn macos_keycode(spec: &HotkeySpec) -> Option<u32> {
    let code = match spec.key {
        HotkeyKey::Char(c) => match c.to_ascii_uppercase() {
            'A' => 0x00,
            'S' => 0x01,
            'D' => 0x02,
            'F' => 0x03,
            'H' => 0x04,
            'G' => 0x05,
            'Z' => 0x06,
            'X' => 0x07,
            'C' => 0x08,
            'V' => 0x09,
            'B' => 0x0B,
            'Q' => 0x0C,
            'W' => 0x0D,
            'E' => 0x0E,
            'R' => 0x0F,
            'Y' => 0x10,
            'T' => 0x11,
            'O' => 0x1F,
            'U' => 0x20,
            'I' => 0x22,
            'P' => 0x23,
            'L' => 0x25,
            'J' => 0x26,
            'K' => 0x28,
            'N' => 0x2D,
            'M' => 0x2E,
            _ => return None,
        },
        HotkeyKey::Digit {
            digit,
            numpad: false,
        } => match digit {
            0 => 0x1D,
            1 => 0x12,
            2 => 0x13,
            3 => 0x14,
            4 => 0x15,
            5 => 0x17,
            6 => 0x16,
            7 => 0x1A,
            8 => 0x1C,
            9 => 0x19,
            _ => return None,
        },
        HotkeyKey::Digit {
            digit,
            numpad: true,
        } => match digit {
            0 => 0x52,
            1 => 0x53,
            2 => 0x54,
            3 => 0x55,
            4 => 0x56,
            5 => 0x57,
            6 => 0x58,
            7 => 0x59,
            8 => 0x5B,
            9 => 0x5C,
            _ => return None,
        },
        HotkeyKey::Function(n) => *[
            0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B,
            0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A,
        ]
        .get(usize::from(n).checked_sub(1)?)?,
        HotkeyKey::Named(named) => match named {
            NamedKey::Space => 0x31,
            NamedKey::Enter => 0x24,
            NamedKey::Escape => 0x35,
            NamedKey::Tab => 0x30,
            NamedKey::Backspace => 0x33,
            NamedKey::Delete => 0x75,
            NamedKey::Insert => 0x72,
            NamedKey::Home => 0x73,
            NamedKey::End => 0x77,
            NamedKey::PageUp => 0x74,
            NamedKey::PageDown => 0x79,
            NamedKey::Left => 0x7B,
            NamedKey::Right => 0x7C,
            NamedKey::Down => 0x7D,
            NamedKey::Up => 0x7E,
        },
        HotkeyKey::NumpadOperator(operator) => match operator {
            NumpadOperator::Multiply => 0x43,
            NumpadOperator::Divide => 0x4B,
            NumpadOperator::Add => 0x45,
            NumpadOperator::Subtract => 0x4E,
            NumpadOperator::Decimal => 0x41,
        },
    };
    Some(code)
}

/// Carbon modifier mask (cmdKey/shiftKey/optionKey/controlKey).
pub fn macos_modifiers(spec: &HotkeySpec) -> u32 {
    let mut mask = 0;
    if spec.modifiers.super_key {
        mask |= 0x0100;
    }
    if spec.modifiers.shift {
        mask |= 0x0200;
    }
    if spec.modifiers.alt {
        mask |= 0x0800;
    }
    if spec.modifiers.ctrl {
        mask |= 0x1000;
    }
    mask
}

/// Win32 virtual-key code for `RegisterHotKey`, or `None` when unsupported.
pub fn win32_vk(spec: &HotkeySpec) -> Option<u32> {
    let vk = match spec.key {
        HotkeyKey::Char(c) => match c.to_ascii_uppercase() {
            'A'..='Z' => u32::from(c.to_ascii_uppercase() as u8),
            _ => return None,
        },
        HotkeyKey::Digit {
            digit: digit @ 0..=9,
            numpad: false,
        } => 0x30 + u32::from(digit),
        HotkeyKey::Digit {
            digit: digit @ 0..=9,
            numpad: true,
        } => 0x60 + u32::from(digit),
        HotkeyKey::Digit { .. } => return None,
        HotkeyKey::Function(n @ 1..=24) => 0x70 + u32::from(n) - 1,
        HotkeyKey::Function(_) => return None,
        HotkeyKey::Named(named) => match named {
            NamedKey::Space => 0x20,
            NamedKey::Enter => 0x0D,
            NamedKey::Escape => 0x1B,
            NamedKey::Tab => 0x09,
            NamedKey::Backspace => 0x08,
            NamedKey::Delete => 0x2E,
            NamedKey::Insert => 0x2D,
            NamedKey::Home => 0x24,
            NamedKey::End => 0x23,
            NamedKey::PageUp => 0x21,
            NamedKey::PageDown => 0x22,
            NamedKey::Up => 0x26,
            NamedKey::Down => 0x28,
            NamedKey::Left => 0x25,
            NamedKey::Right => 0x27,
        },
        HotkeyKey::NumpadOperator(operator) => match operator {
            NumpadOperator::Multiply => 0x6A,
            NumpadOperator::Divide => 0x6F,
            NumpadOperator::Add => 0x6B,
            NumpadOperator::Subtract => 0x6D,
            NumpadOperator::Decimal => 0x6E,
        },
    };
    Some(vk)
}

/// Win32 MOD_ALT/MOD_CONTROL/MOD_SHIFT/MOD_WIN mask.
pub fn win32_modifiers(spec: &HotkeySpec) -> u32 {
    let mut mask = 0;
    if spec.modifiers.alt {
        mask |= 0x1;
    }
    if spec.modifiers.ctrl {
        mask |= 0x2;
    }
    if spec.modifiers.shift {
        mask |= 0x4;
    }
    if spec.modifiers.super_key {
        mask |= 0x8;
    }
    mask
}
