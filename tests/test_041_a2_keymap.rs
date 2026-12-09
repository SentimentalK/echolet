//! Pure-function tests for the platform hotkey keymaps.
//! They never invoke gsettings or the OS hotkey registration APIs.

use echolet::hotkey::{HotkeySpec, Hotkeys};
use echolet::platform::keymap;

fn spec(input: &str) -> HotkeySpec {
    HotkeySpec::parse(input).expect("test hotkey must parse")
}

#[test]
fn r5_gnome_binding_distinguishes_digit_and_numpad() {
    let digit = keymap::gnome_binding(&spec("Ctrl+Alt+Digit1")).expect("digit key is supported");
    let numpad = keymap::gnome_binding(&spec("Ctrl+Alt+Numpad1")).expect("numpad key is supported");
    assert_eq!(digit, "<Control><Alt>1");
    assert_eq!(numpad, "<Control><Alt>KP_1");
    assert_ne!(digit, numpad);
}

#[test]
fn r5_win32_vk_distinguishes_digit_and_numpad() {
    assert_eq!(keymap::win32_vk(&spec("Ctrl+Alt+Digit1")), Some(0x31));
    assert_eq!(keymap::win32_vk(&spec("Ctrl+Alt+Numpad1")), Some(0x61));
    assert_eq!(keymap::win32_modifiers(&spec("Ctrl+Alt+Digit1")), 0x3);
    assert_eq!(keymap::win32_modifiers(&spec("Ctrl+Alt+Numpad1")), 0x3);
}

#[test]
fn r5_macos_keycode_distinguishes_digit_and_numpad() {
    assert_eq!(keymap::macos_keycode(&spec("Ctrl+Alt+Digit1")), Some(0x12));
    assert_eq!(keymap::macos_keycode(&spec("Ctrl+Alt+Numpad1")), Some(0x53));
    assert_eq!(keymap::macos_modifiers(&spec("Ctrl+Alt+Digit1")), 0x1800);
}

#[test]
fn r4_linux_binding_strings_for_all_three_actions() {
    let hotkeys = Hotkeys::default();
    assert_eq!(
        keymap::gnome_binding(&hotkeys.toggle_listening).as_deref(),
        Some("F10")
    );
    assert_eq!(
        keymap::gnome_binding(&hotkeys.toggle_buffer).as_deref(),
        Some("<Control><Alt>b")
    );
    assert_eq!(
        keymap::gnome_binding(&hotkeys.flush_buffer).as_deref(),
        Some("<Control><Alt>v")
    );
}

#[test]
fn r5_keymap_covers_function_keys_and_shift_modifier() {
    let shift_f5 = spec("Shift+F5");
    assert_eq!(keymap::gnome_binding(&shift_f5).as_deref(), Some("<Shift>F5"));
    assert_eq!(keymap::win32_vk(&shift_f5), Some(0x74));
    assert_eq!(keymap::win32_modifiers(&shift_f5), 0x4);
    assert_eq!(keymap::macos_keycode(&shift_f5), Some(0x60));
    assert_eq!(keymap::macos_modifiers(&shift_f5), 0x0200);

    assert_eq!(keymap::macos_keycode(&spec("F21")), None);
    assert_eq!(keymap::win32_vk(&spec("F24")), Some(0x87));
}

#[test]
fn r5_keymap_covers_named_keys_and_super_modifier() {
    let super_space = spec("Super+Space");
    assert_eq!(
        keymap::gnome_binding(&super_space).as_deref(),
        Some("<Super>space")
    );
    assert_eq!(keymap::win32_vk(&super_space), Some(0x20));
    assert_eq!(keymap::win32_modifiers(&super_space), 0x8);
    assert_eq!(keymap::macos_keycode(&super_space), Some(0x31));
    assert_eq!(keymap::macos_modifiers(&super_space), 0x0100);

    let page_up = spec("Ctrl+Alt+PageUp");
    assert_eq!(
        keymap::gnome_binding(&page_up).as_deref(),
        Some("<Control><Alt>Page_Up")
    );
    assert_eq!(keymap::win32_vk(&page_up), Some(0x21));
    assert_eq!(keymap::macos_keycode(&page_up), Some(0x74));

    let alt_enter = spec("Alt+Enter");
    assert_eq!(
        keymap::gnome_binding(&alt_enter).as_deref(),
        Some("<Alt>Return")
    );
    assert_eq!(keymap::win32_vk(&alt_enter), Some(0x0D));
    assert_eq!(keymap::macos_keycode(&alt_enter), Some(0x24));
}

#[test]
fn r1_numpad_operator_keymaps() {
    let cases = [
        ("NumpadMultiply", "KP_Multiply", 0x6A, 0x43),
        ("NumpadDivide", "KP_Divide", 0x6F, 0x4B),
        ("NumpadAdd", "KP_Add", 0x6B, 0x45),
        ("NumpadSubtract", "KP_Subtract", 0x6D, 0x4E),
        ("NumpadDecimal", "KP_Decimal", 0x6E, 0x41),
    ];
    for (input, gnome, vk, macos) in cases {
        let spec = spec(input);
        assert_eq!(
            keymap::gnome_binding(&spec).as_deref(),
            Some(gnome),
            "gnome binding for {input}"
        );
        assert_eq!(keymap::win32_vk(&spec), Some(vk), "win32 vk for {input}");
        assert_eq!(
            keymap::macos_keycode(&spec),
            Some(macos),
            "macos keycode for {input}"
        );
    }

    assert_eq!(
        keymap::gnome_binding(&spec("Ctrl+NumpadDivide")).as_deref(),
        Some("<Control>KP_Divide")
    );
}
