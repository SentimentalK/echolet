pub mod clipboard;
pub mod control;
pub mod hotkey;
pub mod injector;
pub mod setup;
pub mod tray;

use crate::actions::AppAction;
use crate::hotkey::Hotkeys;
use crate::platform::{PlatformHandle, PlatformRuntime, PlatformView};
use crossbeam_channel::Sender;
use std::path::Path;

struct LinuxRuntimeHandle {
    tray: tray::LinuxPlatformHandle,
    clipboard: clipboard::LinuxClipboard,
}

impl PlatformHandle for LinuxRuntimeHandle {
    fn set_listening(&self, listening: bool) {
        self.tray.set_listening(listening);
    }

    fn shutdown(&self) {
        self.tray.shutdown();
    }

    fn update_models(&self, view: &PlatformView) {
        self.tray.update_models(view);
    }

    fn update_history_state(&self, enabled: bool) {
        self.tray.update_history_state(enabled);
    }

    fn open_history_folder(&self, history_dir: &Path) {
        self.tray.open_history_folder(history_dir);
    }

    fn write_clipboard(&self, text: &str) -> Result<(), String> {
        self.clipboard.write_text(text)
    }

    fn apply_hotkeys(&self, hotkeys: &Hotkeys) -> Result<(), String> {
        hotkey::apply_hotkeys(hotkeys)
    }
}

pub fn handle_subcommand(args: &[String]) -> Result<bool, Box<dyn std::error::Error>> {
    if args.len() > 1 {
        match args[1].as_str() {
            "toggle" => {
                if let Err(e) = control::send_toggle_signal() {
                    eprintln!("[Error] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            "buffer-toggle" => {
                if let Err(e) = control::send_command("BUFFER_TOGGLE") {
                    eprintln!("[Error] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            "buffer-flush" => {
                if let Err(e) = control::send_command("BUFFER_FLUSH") {
                    eprintln!("[Error] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            "stop" | "quit" => {
                if let Err(e) = control::send_stop_signal() {
                    eprintln!("[Error] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            "status" => {
                if let Err(e) = control::send_status_signal() {
                    eprintln!("[Status] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            "setup-uinput" => {
                if let Err(e) = setup::handle_setup_uinput_subcommand() {
                    eprintln!("[Setup Error] {}", e);
                    std::process::exit(1);
                }
                return Ok(true);
            }
            _ => {}
        }
    }
    Ok(false)
}

pub fn init(action_tx: Sender<AppAction>) -> Result<Option<PlatformRuntime>, Box<dyn std::error::Error>> {
    // 1. Start Unix socket control listener (Single Instance check)
    let control_handle = match control::start_control_listener(action_tx.clone())? {
        Some(handle) => handle,
        None => return Ok(None), // Duplicate instance, exit cleanly
    };

    // 2. Initialize Linux uinput virtual keyboard & clipboard injector
    let injector = injector::LinuxInjector::new();

    // 3. Spawn system tray icon & menu
    let tray_handle = tray::spawn_linux_tray(action_tx);

    let handle = LinuxRuntimeHandle {
        tray: tray_handle,
        clipboard: clipboard::LinuxClipboard::new(),
    };

    Ok(Some(PlatformRuntime {
        injector: Box::new(injector),
        handle: Box::new(handle),
        _resources: Box::new(control_handle),
    }))
}
