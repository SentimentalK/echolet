use crate::hotkey::{HotkeyAction, HotkeySpec, Hotkeys};
use crate::platform::keymap;
use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT,
};

/// Registers the three Echolet hotkeys, replacing any previously registered set.
pub fn apply_hotkeys(hwnd: HWND, hotkeys: &Hotkeys) -> Result<(), String> {
    unregister_all(hwnd);

    for (index, action) in HotkeyAction::ALL.iter().enumerate() {
        let spec = hotkeys.get(*action);
        if let Err(e) = register_one(hwnd, index as i32 + 1, &spec) {
            unregister_all(hwnd);
            return Err(e);
        }
    }
    Ok(())
}

pub fn unregister_all(hwnd: HWND) {
    unsafe {
        for id in 1..=3 {
            UnregisterHotKey(hwnd, id);
        }
    }
}

fn register_one(hwnd: HWND, id: i32, spec: &HotkeySpec) -> Result<(), String> {
    let virtual_key =
        keymap::win32_vk(spec).ok_or_else(|| format!("unsupported hotkey: {}", spec.canonical()))?;
    let modifiers = keymap::win32_modifiers(spec) | MOD_NOREPEAT;

    let registered = unsafe { RegisterHotKey(hwnd, id, modifiers, virtual_key) };
    if registered == 0 {
        return Err(format!(
            "RegisterHotKey failed: {}",
            unsafe { GetLastError() }
        ));
    }
    Ok(())
}
