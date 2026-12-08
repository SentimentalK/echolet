use arboard::Clipboard;
use std::sync::Mutex;

/// X11/Wayland clipboard owner must keep its handle alive for the process lifetime.
pub struct LinuxClipboard {
    inner: Mutex<Option<Clipboard>>,
}

impl LinuxClipboard {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn write_text(&self, text: &str) -> Result<(), String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "clipboard lock poisoned".to_string())?;
        if guard.is_none() {
            *guard = Some(
                Clipboard::new().map_err(|e| format!("Failed to open clipboard: {e}"))?,
            );
        }
        guard
            .as_mut()
            .expect("clipboard handle initialized above")
            .set_text(text)
            .map_err(|e| format!("Failed to write to clipboard: {e}"))
    }
}
