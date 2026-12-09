use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HotkeyAction {
    ToggleListening,
    ToggleBuffer,
    FlushBuffer,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 3] = [
        HotkeyAction::ToggleListening,
        HotkeyAction::ToggleBuffer,
        HotkeyAction::FlushBuffer,
    ];

    pub fn config_key(self) -> &'static str {
        match self {
            HotkeyAction::ToggleListening => "toggle_listening",
            HotkeyAction::ToggleBuffer => "toggle_buffer",
            HotkeyAction::FlushBuffer => "flush_buffer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HotkeyAction::ToggleListening => "Real-time dictation",
            HotkeyAction::ToggleBuffer => "Background buffer",
            HotkeyAction::FlushBuffer => "Flush to clipboard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HotkeyModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl HotkeyModifiers {
    pub fn new(ctrl: bool, alt: bool, shift: bool, super_key: bool) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            super_key,
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.super_key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedKey {
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
}

impl NamedKey {
    pub fn canonical_name(self) -> &'static str {
        match self {
            NamedKey::Space => "Space",
            NamedKey::Enter => "Enter",
            NamedKey::Escape => "Escape",
            NamedKey::Tab => "Tab",
            NamedKey::Backspace => "Backspace",
            NamedKey::Delete => "Delete",
            NamedKey::Insert => "Insert",
            NamedKey::Home => "Home",
            NamedKey::End => "End",
            NamedKey::PageUp => "PageUp",
            NamedKey::PageDown => "PageDown",
            NamedKey::Up => "Up",
            NamedKey::Down => "Down",
            NamedKey::Left => "Left",
            NamedKey::Right => "Right",
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        match input.to_ascii_lowercase().as_str() {
            "space" => Some(NamedKey::Space),
            "enter" => Some(NamedKey::Enter),
            "escape" | "esc" => Some(NamedKey::Escape),
            "tab" => Some(NamedKey::Tab),
            "backspace" => Some(NamedKey::Backspace),
            "delete" | "del" => Some(NamedKey::Delete),
            "insert" | "ins" => Some(NamedKey::Insert),
            "home" => Some(NamedKey::Home),
            "end" => Some(NamedKey::End),
            "pageup" | "page_up" => Some(NamedKey::PageUp),
            "pagedown" | "page_down" => Some(NamedKey::PageDown),
            "up" => Some(NamedKey::Up),
            "down" => Some(NamedKey::Down),
            "left" => Some(NamedKey::Left),
            "right" => Some(NamedKey::Right),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumpadOperator {
    Multiply,
    Divide,
    Add,
    Subtract,
    Decimal,
}

impl NumpadOperator {
    pub fn canonical_name(self) -> &'static str {
        match self {
            NumpadOperator::Multiply => "NumpadMultiply",
            NumpadOperator::Divide => "NumpadDivide",
            NumpadOperator::Add => "NumpadAdd",
            NumpadOperator::Subtract => "NumpadSubtract",
            NumpadOperator::Decimal => "NumpadDecimal",
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        match input.to_ascii_lowercase().as_str() {
            "numpadmultiply" | "kp_multiply" => Some(NumpadOperator::Multiply),
            "numpaddivide" | "kp_divide" => Some(NumpadOperator::Divide),
            "numpadadd" | "kp_add" => Some(NumpadOperator::Add),
            "numpadsubtract" | "kp_subtract" => Some(NumpadOperator::Subtract),
            "numpaddecimal" | "kp_decimal" => Some(NumpadOperator::Decimal),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyKey {
    Function(u8),
    Char(char),
    Digit { digit: u8, numpad: bool },
    Named(NamedKey),
    NumpadOperator(NumpadOperator),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeySpec {
    pub modifiers: HotkeyModifiers,
    pub key: HotkeyKey,
}

impl HotkeySpec {
    pub fn parse(input: &str) -> Result<HotkeySpec, HotkeyError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(HotkeyError::Empty);
        }

        let mut modifiers = HotkeyModifiers::default();
        let mut key: Option<HotkeyKey> = None;

        for raw_token in trimmed.split('+') {
            let token = raw_token.trim();
            if token.is_empty() {
                return Err(HotkeyError::MissingKey);
            }
            if apply_modifier(&mut modifiers, token) {
                continue;
            }
            let parsed =
                parse_key(token).ok_or_else(|| HotkeyError::UnknownToken(token.to_string()))?;
            if key.is_some() {
                return Err(HotkeyError::UnknownToken(token.to_string()));
            }
            key = Some(parsed);
        }

        let Some(key) = key else {
            return Err(if modifiers.is_empty() {
                HotkeyError::Empty
            } else {
                HotkeyError::ModifierOnly
            });
        };

        if modifiers.is_empty() {
            match key {
                HotkeyKey::Function(_) | HotkeyKey::Named(_) | HotkeyKey::NumpadOperator(_) => {}
                HotkeyKey::Digit { numpad: true, .. } => {}
                HotkeyKey::Char(_) | HotkeyKey::Digit { numpad: false, .. } => {
                    return Err(HotkeyError::BareKey)
                }
            }
        }

        Ok(HotkeySpec { modifiers, key })
    }

    pub fn canonical(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        if self.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            parts.push("Alt".to_string());
        }
        if self.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if self.modifiers.super_key {
            parts.push("Super".to_string());
        }
        parts.push(match self.key {
            HotkeyKey::Function(n) => format!("F{n}"),
            HotkeyKey::Char(c) => c.to_ascii_uppercase().to_string(),
            HotkeyKey::Digit {
                digit,
                numpad: false,
            } => format!("Digit{digit}"),
            HotkeyKey::Digit {
                digit,
                numpad: true,
            } => format!("Numpad{digit}"),
            HotkeyKey::Named(named) => named.canonical_name().to_string(),
            HotkeyKey::NumpadOperator(operator) => operator.canonical_name().to_string(),
        });
        parts.join("+")
    }
}

impl fmt::Display for HotkeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

fn apply_modifier(modifiers: &mut HotkeyModifiers, token: &str) -> bool {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => {
            modifiers.ctrl = true;
            true
        }
        "alt" | "option" => {
            modifiers.alt = true;
            true
        }
        "shift" => {
            modifiers.shift = true;
            true
        }
        "super" | "meta" | "cmd" | "win" => {
            modifiers.super_key = true;
            true
        }
        _ => false,
    }
}

fn parse_key(token: &str) -> Option<HotkeyKey> {
    let lower = token.to_ascii_lowercase();

    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u8>() {
            if (1..=24).contains(&number) && !rest.is_empty() {
                return Some(HotkeyKey::Function(number));
            }
        }
    }

    if let Some(operator) = NumpadOperator::parse(token) {
        return Some(HotkeyKey::NumpadOperator(operator));
    }

    for prefix in ["numpad", "kp_"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if let Some(digit) = single_digit(rest) {
                return Some(HotkeyKey::Digit {
                    digit,
                    numpad: true,
                });
            }
        }
    }

    if let Some(rest) = lower.strip_prefix("digit") {
        if let Some(digit) = single_digit(rest) {
            return Some(HotkeyKey::Digit {
                digit,
                numpad: false,
            });
        }
    }

    if let Some(digit) = single_digit(&lower) {
        return Some(HotkeyKey::Digit {
            digit,
            numpad: false,
        });
    }

    let mut chars = token.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphabetic() {
            return Some(HotkeyKey::Char(c.to_ascii_uppercase()));
        }
    }

    NamedKey::parse(token).map(HotkeyKey::Named)
}

fn single_digit(input: &str) -> Option<u8> {
    let mut chars = input.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_digit() => Some(c as u8 - b'0'),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    UnknownToken(String),
    MissingKey,
    ModifierOnly,
    BareKey,
    Conflict {
        first: HotkeyAction,
        second: HotkeyAction,
    },
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeyError::Empty => write!(f, "Enter a hotkey"),
            HotkeyError::UnknownToken(token) => write!(f, "Unknown key: {token}"),
            HotkeyError::MissingKey => write!(f, "Add a key to the hotkey"),
            HotkeyError::ModifierOnly => write!(f, "Add a key, not just modifiers"),
            HotkeyError::BareKey => {
                write!(f, "Add a modifier, or use an F key or numpad digit")
            }
            HotkeyError::Conflict { first, .. } => {
                write!(f, "Already assigned to {}", first.label())
            }
        }
    }
}

impl std::error::Error for HotkeyError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotkeys {
    pub toggle_listening: HotkeySpec,
    pub toggle_buffer: HotkeySpec,
    pub flush_buffer: HotkeySpec,
}

impl Hotkeys {
    pub const DEFAULT_TOGGLE_LISTENING: &'static str = "F10";
    pub const DEFAULT_TOGGLE_BUFFER: &'static str = "Ctrl+Alt+B";
    pub const DEFAULT_FLUSH_BUFFER: &'static str = "Ctrl+Alt+V";

    pub fn get(&self, action: HotkeyAction) -> HotkeySpec {
        match action {
            HotkeyAction::ToggleListening => self.toggle_listening,
            HotkeyAction::ToggleBuffer => self.toggle_buffer,
            HotkeyAction::FlushBuffer => self.flush_buffer,
        }
    }

    pub fn set(&mut self, action: HotkeyAction, spec: HotkeySpec) {
        match action {
            HotkeyAction::ToggleListening => self.toggle_listening = spec,
            HotkeyAction::ToggleBuffer => self.toggle_buffer = spec,
            HotkeyAction::FlushBuffer => self.flush_buffer = spec,
        }
    }

    pub fn conflict(&self) -> Option<(HotkeyAction, HotkeyAction)> {
        let listening = self.toggle_listening.canonical();
        let buffer = self.toggle_buffer.canonical();
        let flush = self.flush_buffer.canonical();
        if listening == buffer {
            return Some((HotkeyAction::ToggleListening, HotkeyAction::ToggleBuffer));
        }
        if listening == flush {
            return Some((HotkeyAction::ToggleListening, HotkeyAction::FlushBuffer));
        }
        if buffer == flush {
            return Some((HotkeyAction::ToggleBuffer, HotkeyAction::FlushBuffer));
        }
        None
    }

    pub fn validate(&self) -> Result<(), HotkeyError> {
        match self.conflict() {
            Some((first, second)) => Err(HotkeyError::Conflict { first, second }),
            None => Ok(()),
        }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle_listening: HotkeySpec::parse(Self::DEFAULT_TOGGLE_LISTENING)
                .expect("default toggle_listening hotkey must parse"),
            toggle_buffer: HotkeySpec::parse(Self::DEFAULT_TOGGLE_BUFFER)
                .expect("default toggle_buffer hotkey must parse"),
            flush_buffer: HotkeySpec::parse(Self::DEFAULT_FLUSH_BUFFER)
                .expect("default flush_buffer hotkey must parse"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_canonicalizes_supported_shapes() {
        assert_eq!(HotkeySpec::parse("ctrl+alt+b").unwrap().canonical(), "Ctrl+Alt+B");
        assert_eq!(HotkeySpec::parse("F10").unwrap().canonical(), "F10");
        assert_eq!(
            HotkeySpec::parse("ctrl+alt+digit1").unwrap().canonical(),
            "Ctrl+Alt+Digit1"
        );
        assert_eq!(
            HotkeySpec::parse("shift+ctrl+numpad1").unwrap().canonical(),
            "Ctrl+Shift+Numpad1"
        );
        assert_eq!(
            HotkeySpec::parse("super+space").unwrap().canonical(),
            "Super+Space"
        );
    }

    #[test]
    fn rejects_bare_letters_and_main_keyboard_digits() {
        assert_eq!(HotkeySpec::parse("A"), Err(HotkeyError::BareKey));
        assert_eq!(HotkeySpec::parse("Digit1"), Err(HotkeyError::BareKey));
        assert_eq!(HotkeySpec::parse("1"), Err(HotkeyError::BareKey));
        assert!(HotkeySpec::parse("Numpad1").is_ok());
    }

    #[test]
    fn rejects_empty_modifier_only_and_missing_key() {
        assert_eq!(HotkeySpec::parse(""), Err(HotkeyError::Empty));
        assert_eq!(HotkeySpec::parse("Ctrl+Alt"), Err(HotkeyError::ModifierOnly));
        assert_eq!(HotkeySpec::parse("Ctrl+Alt+"), Err(HotkeyError::MissingKey));
        assert!(matches!(
            HotkeySpec::parse("Ctrl+Nope"),
            Err(HotkeyError::UnknownToken(_))
        ));
    }

    #[test]
    fn defaults_are_distinct_and_round_trip() {
        let hotkeys = Hotkeys::default();
        assert!(hotkeys.validate().is_ok());
        assert_eq!(hotkeys.toggle_listening.canonical(), "F10");
        for action in HotkeyAction::ALL {
            let canonical = hotkeys.get(action).canonical();
            assert_eq!(
                HotkeySpec::parse(&canonical).unwrap().canonical(),
                canonical
            );
        }
    }
}
