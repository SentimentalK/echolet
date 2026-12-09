#![allow(deprecated)]

use crate::actions::AppAction;
use crate::hotkey::Hotkeys;
use crate::paths;
use crate::platform::macos::hotkey;
use crate::platform::macos::injector::{
    execute_diff, execute_press_enter, remember_frontmost_app, warn_if_accessibility_missing,
};
use crate::platform::{PlatformHandle, PlatformView};
use crate::ui::control_surface::{ControlSurfaceState, RuntimeState};
use crate::ui::desktop::host::{calculate_macos_panel_position, Rect};
use crate::ui::desktop::{DesktopPanelRuntime, PANEL_HEIGHT_PX, PANEL_WIDTH_PX};
use cocoa::appkit::{
    NSApp, NSApplication, NSApplicationActivationPolicyAccessory, NSButton, NSMenu, NSMenuItem,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use cocoa::base::{id, nil, selector};
use cocoa::foundation::{NSAutoreleasePool, NSString};
use core_foundation::base::kCFAllocatorDefault;
use core_foundation::date::CFAbsoluteTimeGetCurrent;
use core_foundation::runloop::{
    kCFRunLoopCommonModes, CFRunLoopAddTimer, CFRunLoopGetCurrent, CFRunLoopTimerContext,
    CFRunLoopTimerCreate, CFRunLoopTimerRef,
};
use crossbeam_channel::{Receiver, Sender};
use objc::declare::ClassDecl;
use objc::runtime::{BOOL, Class, NO, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::os::raw::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub enum MacUiCommand {
    SetListening(bool),
    UpdateControlSurface(ControlSurfaceState),
    UpdateHistoryState(bool),
    InjectDiff { backspaces: usize, suffix: String },
    PressEnter,
    OpenHistoryFolder(PathBuf),
    Shutdown,
    TogglePanel,
    RegisterHotkeys {
        hotkeys: Hotkeys,
        reply: Sender<Result<(), String>>,
    },
    WriteClipboard {
        text: String,
        reply: Sender<Result<(), String>>,
    },
}

pub struct MacPlatformHandle {
    cmd_tx: Sender<MacUiCommand>,
}

impl MacPlatformHandle {
    pub fn new(cmd_tx: Sender<MacUiCommand>) -> Self {
        Self { cmd_tx }
    }
}

impl PlatformHandle for MacPlatformHandle {
    fn set_listening(&self, listening: bool) {
        let _ = self.cmd_tx.send(MacUiCommand::SetListening(listening));
    }

    fn shutdown(&self) {
        let _ = self.cmd_tx.send(MacUiCommand::Shutdown);
    }

    fn update_models(&self, view: &PlatformView) {
        let _ = self
            .cmd_tx
            .send(MacUiCommand::UpdateControlSurface(view.clone()));
    }

    fn update_history_state(&self, enabled: bool) {
        let _ = self.cmd_tx.send(MacUiCommand::UpdateHistoryState(enabled));
    }

    fn open_history_folder(&self, history_dir: &Path) {
        let _ = self
            .cmd_tx
            .send(MacUiCommand::OpenHistoryFolder(history_dir.to_path_buf()));
    }

    fn apply_hotkeys(&self, hotkeys: &Hotkeys) -> Result<(), String> {
        let (reply_tx, reply_rx) = crossbeam_channel::bounded(1);
        self.cmd_tx
            .send(MacUiCommand::RegisterHotkeys {
                hotkeys: hotkeys.clone(),
                reply: reply_tx,
            })
            .map_err(|_| "macOS UI command channel closed".to_string())?;
        match reply_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(result) => result,
            Err(_) => Err("hotkey registration timed out".into()),
        }
    }

    fn write_clipboard(&self, text: &str) -> Result<(), String> {
        let (reply_tx, reply_rx) = crossbeam_channel::bounded(1);
        self.cmd_tx
            .send(MacUiCommand::WriteClipboard {
                text: text.to_string(),
                reply: reply_tx,
            })
            .map_err(|_| "macOS UI command channel closed".to_string())?;
        match reply_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(result) => result,
            Err(_) => Err("clipboard write timed out".into()),
        }
    }
}

fn write_clipboard(text: &str) -> Result<(), String> {
    unsafe {
        let pasteboard: id = msg_send![class!(NSPasteboard), generalPasteboard];
        if pasteboard == nil {
            return Err("NSPasteboard generalPasteboard is unavailable".into());
        }
        let _: () = msg_send![pasteboard, clearContents];
        let ns_text = NSString::alloc(nil).init_str(text);
        let ns_type = NSString::alloc(nil).init_str("public.utf8-plain-text");
        let written: BOOL = msg_send![pasteboard, setString:ns_text forType:ns_type];
        if written != NO {
            Ok(())
        } else {
            Err("NSPasteboard setString:forType: failed".into())
        }
    }
}

static mut MENU_ACTION_TX: Option<Sender<AppAction>> = None;

extern "C" fn on_toggle_listening(_this: &Object, _cmd: Sel, _sender: id) {
    unsafe {
        if let Some(ref tx) = MENU_ACTION_TX {
            let _ = tx.send(AppAction::ToggleListening);
        }
    }
}

extern "C" fn on_toggle_panel(_this: &Object, _cmd: Sel, sender: id) {
    unsafe {
        if !MAC_UI_PTR.is_null() {
            (*MAC_UI_PTR).toggle_desktop_panel(sender);
        }
    }
}

extern "C" fn on_open_history_folder(_this: &Object, _cmd: Sel, _sender: id) {
    unsafe {
        if let Some(ref tx) = MENU_ACTION_TX {
            let _ = tx.send(AppAction::OpenHistoryFolder);
        }
    }
}

extern "C" fn on_quit(_this: &Object, _cmd: Sel, _sender: id) {
    unsafe {
        if let Some(ref tx) = MENU_ACTION_TX {
            let _ = tx.send(AppAction::Quit);
        }
    }
}

extern "C" fn on_status_item_clicked(_this: &Object, _cmd: Sel, sender: id) {
    unsafe {
        if !MAC_UI_PTR.is_null() {
            (*MAC_UI_PTR).handle_status_item_click(sender);
        }
    }
}

extern "C" fn on_window_did_resign_key(_this: &Object, _cmd: Sel, notification: id) {
    unsafe {
        if !MAC_UI_PTR.is_null() {
            (*MAC_UI_PTR).handle_window_did_resign_key(notification);
        }
    }
}

fn register_menu_delegate_class() -> &'static Class {
    static ONCE: std::sync::Once = std::sync::Once::new();
    static mut CLASS: Option<&'static Class> = None;

    ONCE.call_once(|| {
        let superclass = class!(NSObject);
        let mut decl = ClassDecl::new("EcholetMenuDelegate", superclass).unwrap();

        unsafe {
            decl.add_method(
                sel!(onToggleListening:),
                on_toggle_listening as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(
                sel!(onTogglePanel:),
                on_toggle_panel as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(
                sel!(onOpenHistoryFolder:),
                on_open_history_folder as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(sel!(onQuit:), on_quit as extern "C" fn(&Object, Sel, id));
            decl.add_method(
                sel!(onStatusItemClicked:),
                on_status_item_clicked as extern "C" fn(&Object, Sel, id),
            );
            decl.add_method(
                sel!(onWindowDidResignKey:),
                on_window_did_resign_key as extern "C" fn(&Object, Sel, id),
            );
        }

        let registered = decl.register();
        unsafe {
            CLASS = Some(registered);
        }
    });

    unsafe { CLASS.unwrap() }
}

pub struct MacUi {
    action_tx: Sender<AppAction>,
    cmd_rx: Receiver<MacUiCommand>,
    status_item: id,
    delegate: id,
    listening: bool,
    model_loading: bool,
    history_enabled: bool,
    running: Arc<AtomicBool>,
    runtime: DesktopPanelRuntime,
    last_resigned_at: Option<std::time::Instant>,
}

static mut MAC_UI_PTR: *mut MacUi = std::ptr::null_mut();

extern "C" fn timer_callback(_timer: CFRunLoopTimerRef, _info: *mut c_void) {
    remember_frontmost_app();
    unsafe {
        if !MAC_UI_PTR.is_null() {
            (*MAC_UI_PTR).drain_commands();
        }
    }
    // Show can order the window front after we first clear the shadow, and AppKit
    // turns it back on. Keep it off so the rounded edge stays the white card.
    disable_native_panel_shadow();
}

/// Turns off the macOS window shadow on the panel. That shadow is a tight dark
/// ring around the opaque rounded card, which reads as a black border.
fn disable_native_panel_shadow() {
    unsafe {
        let app = NSApp();
        let windows: id = msg_send![app, windows];
        if windows == nil {
            return;
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let window: id = msg_send![windows, objectAtIndex: i];
            if window == nil {
                continue;
            }
            let frame: cocoa::foundation::NSRect = msg_send![window, frame];
            if frame.size.width < 200.0 {
                continue;
            }
            let _: () = msg_send![window, setHasShadow: false];
        }
    }
}

impl MacUi {
    pub fn new(
        action_tx: Sender<AppAction>,
        cmd_rx: Receiver<MacUiCommand>,
    ) -> Result<Self, String> {
        unsafe {
            MENU_ACTION_TX = Some(action_tx.clone());

            let pool = NSAutoreleasePool::new(nil);
            let app = NSApp();
            app.setActivationPolicy_(NSApplicationActivationPolicyAccessory);

            let status_bar = NSStatusBar::systemStatusBar(nil);
            let status_item = status_bar.statusItemWithLength_(NSVariableStatusItemLength);

            let delegate_class = register_menu_delegate_class();
            let delegate: id = msg_send![delegate_class, new];

            let button = status_item.button();
            if button != nil {
                let _: () = msg_send![button, setTarget:delegate];
                let _: () = msg_send![button, setAction:sel!(onStatusItemClicked:)];
                let _: () = msg_send![button, sendActionOn:(1 << 1) | (1 << 3)];
                // LeftMouseUp | RightMouseUp
            }

            // Register NSWindowDidResignKeyNotification observer on default NSNotificationCenter
            let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
            let notif_name = NSString::alloc(nil).init_str("NSWindowDidResignKeyNotification");
            let _: () = msg_send![
                center,
                addObserver:delegate
                selector:sel!(onWindowDidResignKey:)
                name:notif_name
                object:nil
            ];

            let (_, runtime) = DesktopPanelRuntime::new(action_tx.clone());

            let ui = Self {
                action_tx,
                cmd_rx,
                status_item,
                delegate,
                listening: false,
                model_loading: false,
                history_enabled: false,
                running: Arc::new(AtomicBool::new(true)),
                runtime,
                last_resigned_at: None,
            };

            let _ = NSAutoreleasePool::drain(pool);
            Ok(ui)
        }
    }

    pub fn handle_window_did_resign_key(&mut self, _notification: id) {
        // The panel stays visible after it loses key focus so it can float
        // over the app being dictated into. Close, Escape, or the menu-bar icon hide it.
    }

    pub fn drain_commands(&mut self) {
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            self.handle_command(cmd);
        }
        self.runtime.drain_commands();
    }

    pub fn handle_command(&mut self, cmd: MacUiCommand) {
        match cmd {
            MacUiCommand::SetListening(listening) => {
                self.listening = listening;
                self.update_status_bar();
            }
            MacUiCommand::UpdateControlSurface(state) => {
                self.history_enabled = state.history_enabled;
                self.listening = state.runtime_state.is_listening();
                self.model_loading = state.runtime_state == RuntimeState::Loading;
                self.update_status_bar();
                self.runtime.update_state(state);
            }
            MacUiCommand::UpdateHistoryState(enabled) => {
                self.history_enabled = enabled;
            }
            MacUiCommand::InjectDiff { backspaces, suffix } => {
                execute_diff(backspaces, &suffix);
            }
            MacUiCommand::PressEnter => execute_press_enter(),
            MacUiCommand::OpenHistoryFolder(path) => {
                let _ = Command::new("open").arg(&path).spawn();
            }
            MacUiCommand::Shutdown => {
                self.running.store(false, Ordering::SeqCst);
                self.runtime.hide_panel();
                let _ = slint::quit_event_loop();
                unsafe {
                    let app = NSApp();
                    let _: () = msg_send![app, terminate:nil];
                }
            }
            MacUiCommand::TogglePanel => {
                let button = unsafe { self.status_item.button() };
                self.toggle_desktop_panel(button);
            }
            MacUiCommand::RegisterHotkeys { hotkeys, reply } => {
                let _ = reply.send(hotkey::apply_hotkeys(&hotkeys, self.action_tx.clone()));
            }
            MacUiCommand::WriteClipboard { text, reply } => {
                let _ = reply.send(write_clipboard(&text));
            }
        }
    }

    fn update_status_bar(&self) {
        unsafe {
            let button = self.status_item.button();
            if button != nil {
                let title = if self.listening {
                    NSString::alloc(nil).init_str("●")
                } else {
                    NSString::alloc(nil).init_str("○")
                };
                button.setTitle_(title);
            }
        }
    }

    pub fn handle_status_item_click(&mut self, button: id) {
        unsafe {
            let event: id = msg_send![NSApp(), currentEvent];
            let event_type: usize = if event != nil {
                msg_send![event, type]
            } else {
                0
            };

            // Event type 3 is NSRightMouseUp
            if event_type == 3 {
                self.show_fallback_menu(button);
            } else {
                // If window just resigned key due to outside click on this button, do not immediately reopen
                if let Some(resigned_at) = self.last_resigned_at.take() {
                    if resigned_at.elapsed() < std::time::Duration::from_millis(250) {
                        return;
                    }
                }
                self.toggle_desktop_panel(button);
            }
        }
    }

    pub fn toggle_desktop_panel(&mut self, button: id) {
        if self.runtime.is_visible() {
            self.runtime.hide_panel();
            return;
        }

        unsafe {
            let pool = NSAutoreleasePool::new(nil);

            let (anchor, screen_bounds) = if button != nil {
                let window: id = msg_send![button, window];
                let frame: cocoa::foundation::NSRect = if window != nil {
                    msg_send![window, frame]
                } else {
                    cocoa::foundation::NSRect {
                        origin: cocoa::foundation::NSPoint { x: 100.0, y: 800.0 },
                        size: cocoa::foundation::NSSize {
                            width: 24.0,
                            height: 24.0,
                        },
                    }
                };

                let screen: id = if window != nil {
                    msg_send![window, screen]
                } else {
                    nil
                };

                let screen_frame: cocoa::foundation::NSRect = if screen != nil {
                    msg_send![screen, frame]
                } else {
                    cocoa::foundation::NSRect {
                        origin: cocoa::foundation::NSPoint { x: 0.0, y: 0.0 },
                        size: cocoa::foundation::NSSize {
                            width: 1440.0,
                            height: 900.0,
                        },
                    }
                };

                let anchor_rect = Rect::new(
                    frame.origin.x as i32,
                    (screen_frame.size.height - (frame.origin.y + frame.size.height)) as i32,
                    frame.size.width as u32,
                    frame.size.height as u32,
                );

                let screen_rect = Rect::new(
                    screen_frame.origin.x as i32,
                    0,
                    screen_frame.size.width as u32,
                    screen_frame.size.height as u32,
                );

                (anchor_rect, screen_rect)
            } else {
                (Rect::new(100, 24, 24, 24), Rect::new(0, 0, 1440, 900))
            };

            let pos = calculate_macos_panel_position(
                anchor,
                screen_bounds,
                PANEL_WIDTH_PX,
                PANEL_HEIGHT_PX,
            );

            self.runtime.set_position(pos);
            let _ = self.runtime.show_panel();
            // AppKit's own window shadow hugs the rounded card and reads as a black ring.
            // The soft shadow is the one drawn by the panel itself.
            disable_native_panel_shadow();

            let _ = NSAutoreleasePool::drain(pool);
        }
    }

    fn show_fallback_menu(&self, _button: id) {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let menu = NSMenu::new(nil).autorelease();
            let _: () = msg_send![menu, setAutoenablesItems:false];

            let key_equiv = NSString::alloc(nil).init_str("");

            // 1. Toggle Panel
            let toggle_panel_str = NSString::alloc(nil).init_str("Open Echolet");
            let item: id = msg_send![menu, addItemWithTitle:toggle_panel_str action:sel!(onTogglePanel:) keyEquivalent:key_equiv];
            let _: () = msg_send![item, setTarget:self.delegate];
            let _: () = msg_send![item, setEnabled:true];

            // 2. Start / Stop Listening
            let toggle_label = if self.listening {
                "Stop Listening"
            } else {
                "Start Listening"
            };
            let toggle_str = NSString::alloc(nil).init_str(toggle_label);
            let item: id = msg_send![menu, addItemWithTitle:toggle_str action:sel!(onToggleListening:) keyEquivalent:key_equiv];
            let _: () = msg_send![item, setTarget:self.delegate];
            let _: () = msg_send![item, setEnabled:!self.model_loading];

            let _: () = msg_send![menu, addItem:NSMenuItem::separatorItem(nil)];

            // 3. Open History Folder
            let open_str = NSString::alloc(nil).init_str("Open History Folder");
            let item: id = msg_send![menu, addItemWithTitle:open_str action:sel!(onOpenHistoryFolder:) keyEquivalent:key_equiv];
            let _: () = msg_send![item, setTarget:self.delegate];
            let _: () = msg_send![item, setEnabled:true];

            let _: () = msg_send![menu, addItem:NSMenuItem::separatorItem(nil)];

            // 4. Quit
            let quit_str = NSString::alloc(nil).init_str("Quit");
            let item: id = msg_send![menu, addItemWithTitle:quit_str action:sel!(onQuit:) keyEquivalent:key_equiv];
            let _: () = msg_send![item, setTarget:self.delegate];
            let _: () = msg_send![item, setEnabled:true];

            let _: () = msg_send![self.status_item, popUpStatusItemMenu:menu];

            let _ = NSAutoreleasePool::drain(pool);
        }
    }

    pub fn run(mut self) {
        unsafe {
            MAC_UI_PTR = &mut self as *mut MacUi;

            self.update_status_bar();
            warn_if_accessibility_missing();

            // Install CFRunLoopTimer for 15ms main thread command draining and focus loss check
            let mut context = CFRunLoopTimerContext {
                version: 0,
                info: std::ptr::null_mut(),
                retain: None,
                release: None,
                copyDescription: None,
            };

            let timer = CFRunLoopTimerCreate(
                kCFAllocatorDefault,
                CFAbsoluteTimeGetCurrent() + 0.015,
                0.015,
                0,
                0,
                timer_callback,
                &mut context,
            );

            let run_loop = CFRunLoopGetCurrent();
            CFRunLoopAddTimer(run_loop, timer, kCFRunLoopCommonModes);

            // Run Slint event loop on main thread (valid Slint owner).
            // This returns only after quit_event_loop(), which Shutdown sends.
            if let Err(e) = self.runtime.run() {
                eprintln!("[macOS UI] Slint event loop error: {}", e);
            }

            MAC_UI_PTR = std::ptr::null_mut();
        }
    }
}
