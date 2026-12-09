//! Panel hotkey recorder and background buffer tests.
//!
//! macOS creates Slint windows on the main thread only; panel-level cases are
//! skipped there and rely on the shared projection plus Linux/Windows runs.

use echolet::actions::AppAction;
use echolet::hotkey::HotkeyAction;
use echolet::ui::control_surface::{
    ControlSurfaceState, HotkeyErrorPresentation, HotkeyPresentation, RuntimeState,
};
use echolet::ui::desktop::adapter::{
    DesktopHotkeyRowViewModel, DesktopPanelViewModel, SlintControlSurfaceAdapter,
};
use echolet::ui::desktop::controller::DesktopPanelRuntime;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use std::cell::Cell;
use std::fs;
use std::path::Path;

thread_local! {
    static BACKEND_READY: Cell<bool> = const { Cell::new(false) };
}

// libtest reuses worker threads, so install one testing backend per thread. The
// event-loop variant can only run once per process, so per-test use the no-event-loop variant.
fn ensure_backend() {
    BACKEND_READY.with(|ready| {
        if !ready.get() {
            i_slint_backend_testing::init_no_event_loop();
            ready.set(true);
        }
    });
}

fn init_runtime() -> (DesktopPanelRuntime, crossbeam_channel::Receiver<AppAction>) {
    ensure_backend();
    let (tx, rx) = crossbeam_channel::unbounded();
    let (_handle, init) = DesktopPanelRuntime::init(tx);
    let runtime = DesktopPanelRuntime::from_init(init);
    (runtime, rx)
}

fn hotkey_rows() -> Vec<HotkeyPresentation> {
    vec![
        HotkeyPresentation {
            action: HotkeyAction::ToggleListening,
            label: "Real-time dictation".to_string(),
            spec: "F10".to_string(),
        },
        HotkeyPresentation {
            action: HotkeyAction::ToggleBuffer,
            label: "Background buffer".to_string(),
            spec: "Ctrl+Alt+X".to_string(),
        },
        HotkeyPresentation {
            action: HotkeyAction::FlushBuffer,
            label: "Flush to clipboard".to_string(),
            spec: "Ctrl+Alt+F".to_string(),
        },
    ]
}

#[test]
fn r6_panel_projects_three_hotkey_rows() {
    ensure_backend();

    let state = ControlSurfaceState {
        hotkeys: hotkey_rows(),
        hotkey_error: Some(HotkeyErrorPresentation {
            action: HotkeyAction::ToggleBuffer,
            message: "Hotkey already in use".to_string(),
        }),
        ..Default::default()
    };

    let vm = DesktopPanelViewModel::from_control_surface(&state);
    assert_eq!(vm.hotkeys.len(), 3);
    assert_eq!(vm.hotkeys[0].action, "toggle_listening");
    assert_eq!(vm.hotkeys[0].title, "Real-time dictation");
    assert_eq!(vm.hotkeys[0].spec, "F10");
    assert_eq!(vm.hotkeys[1].action, "toggle_buffer");
    assert_eq!(vm.hotkeys[1].spec, "Ctrl+Alt+X");
    assert_eq!(vm.hotkeys[2].action, "flush_buffer");
    assert_eq!(vm.hotkeys[2].spec, "Ctrl+Alt+F");
    assert_eq!(vm.hotkeys[0].error, "");
    assert_eq!(vm.hotkeys[1].error, "Hotkey already in use");
    assert_eq!(vm.hotkeys[2].error, "");
    assert_eq!(vm.toggle_keycap, "F10");

    let custom = ControlSurfaceState {
        hotkeys: vec![HotkeyPresentation {
            action: HotkeyAction::ToggleListening,
            label: "Real-time dictation".to_string(),
            spec: "Ctrl+Alt+D".to_string(),
        }],
        ..Default::default()
    };
    assert_eq!(
        DesktopPanelViewModel::from_control_surface(&custom).toggle_keycap,
        "Ctrl+Alt+D"
    );
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r6_panel_capture_emits_set_hotkey_action() {
    let (mut runtime, rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");

    panel.invoke_hotkey_capture("toggle_buffer".into(), "Ctrl+Alt+X".into());
    match rx.try_recv().expect("set hotkey action") {
        AppAction::SetHotkey { action, spec } => {
            assert_eq!(action, HotkeyAction::ToggleBuffer);
            assert_eq!(spec, "Ctrl+Alt+X");
        }
        other => panic!("expected SetHotkey, got {:?}", other),
    }

    panel.invoke_hotkey_capture("bogus".into(), "Ctrl+Alt+Q".into());
    assert!(
        rx.try_recv().is_err(),
        "unknown action ids must not emit an action"
    );

    panel.invoke_flush_buffer();
    assert!(matches!(
        rx.try_recv().expect("flush action"),
        AppAction::FlushBuffer
    ));

    panel.invoke_clear_buffer();
    assert!(matches!(
        rx.try_recv().expect("clear action"),
        AppAction::ClearBuffer
    ));
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r6_panel_escape_cancels_recording_without_closing() {
    let (mut runtime, rx) = init_runtime();
    runtime.ensure_panel().expect("panel initializes");
    runtime.show_panel().expect("panel shows");
    let panel = runtime.ensure_panel().expect("panel initializes");

    panel.set_recording_action("toggle_buffer".into());
    panel.set_awaiting_digit(true);
    panel.set_pending_mods("Ctrl+".into());
    panel.set_pending_digit_key("1".into());
    panel.set_pending_digit(1);

    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Escape.into(),
    });

    assert_eq!(panel.get_recording_action(), "");
    assert!(!panel.get_awaiting_digit());
    assert_eq!(panel.get_pending_mods(), "");
    assert_eq!(panel.get_pending_digit_key(), "");
    assert_eq!(panel.get_pending_digit(), -1);
    assert!(rx.try_recv().is_err(), "Escape must not emit an action");
    assert!(
        runtime.is_visible(),
        "Escape while recording must not close the panel"
    );
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r6_panel_capture_states_main_vs_numpad() {
    let (mut runtime, rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");
    panel.show().expect("panel shows");

    panel.set_recording_action("flush_buffer".into());
    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Digit1.into(),
    });

    assert!(panel.get_awaiting_digit());
    assert_eq!(panel.get_pending_digit_key(), "1");
    assert_eq!(panel.get_pending_digit(), 1);
    assert!(
        rx.try_recv().is_err(),
        "digit capture waits for the main/numpad choice"
    );

    panel.invoke_hotkey_capture("flush_buffer".into(), "Ctrl+Alt+Digit1".into());
    match rx.try_recv().expect("main row choice") {
        AppAction::SetHotkey { action, spec } => {
            assert_eq!(action, HotkeyAction::FlushBuffer);
            assert_eq!(spec, "Ctrl+Alt+Digit1");
        }
        other => panic!("expected SetHotkey, got {:?}", other),
    }

    panel.invoke_hotkey_capture("flush_buffer".into(), "Ctrl+Alt+Numpad1".into());
    match rx.try_recv().expect("numpad choice") {
        AppAction::SetHotkey { action, spec } => {
            assert_eq!(action, HotkeyAction::FlushBuffer);
            assert_eq!(spec, "Ctrl+Alt+Numpad1");
        }
        other => panic!("expected SetHotkey, got {:?}", other),
    }
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r6_panel_shows_hotkey_error_and_buffer_status() {
    let (mut runtime, _rx) = init_runtime();
    runtime.ensure_panel().expect("panel initializes");

    let mut state = SlintControlSurfaceAdapter::create_spike_fixture();
    state.runtime_state = RuntimeState::Listening;
    state.hotkeys = hotkey_rows();
    state.hotkeys[0].spec = "Ctrl+Alt+D".to_string();
    state.hotkey_error = Some(HotkeyErrorPresentation {
        action: HotkeyAction::FlushBuffer,
        message: "Hotkey already in use".to_string(),
    });
    state.buffer_char_count = 42;
    state.buffer_capturing = true;
    runtime.update_state(state);

    let panel = runtime.ensure_panel().expect("panel initializes");
    assert_eq!(panel.get_buffer_char_count(), 42);
    assert!(panel.get_buffer_capturing());
    assert_eq!(panel.get_toggle_keycap(), "Ctrl+Alt+D");
    assert!(panel.get_status_text().contains("(buffer)"));

    let rows = panel.get_hotkeys();
    assert_eq!(rows.row_count(), 3);
    let mut errors = Vec::new();
    for index in 0..rows.row_count() {
        let row = rows.row_data(index).expect("hotkey row");
        errors.push((row.action.to_string(), row.error.to_string()));
    }
    assert_eq!(errors[0].1, "");
    assert_eq!(errors[1].1, "");
    assert_eq!(errors[2].1, "Hotkey already in use");
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r1_panel_clear_buffer_emits_action() {
    let (mut runtime, rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");

    panel.invoke_clear_buffer();
    assert!(matches!(
        rx.try_recv().expect("clear action"),
        AppAction::ClearBuffer
    ));
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn panel_snapshot_when_requested() {
    let Ok(path) = std::env::var("ECHOLET_PANEL_SNAPSHOT") else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }

    // The snapshot-capable testing backend is process-global, so render on a dedicated
    // thread that owns it; the ordinary panel tests use the per-thread no-event-loop backend.
    std::thread::Builder::new()
        .name("panel-snapshot".to_string())
        .spawn(move || render_snapshot(&path))
        .expect("snapshot thread spawns")
        .join()
        .expect("snapshot thread succeeds");
}

fn render_snapshot(path: &str) {
    let backend = i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: true,
            renderer_name: Some("software".into()),
        },
    );
    slint::platform::set_platform(Box::new(backend)).expect("snapshot platform");

    let (tx, _rx) = crossbeam_channel::unbounded();
    let (_handle, init) = DesktopPanelRuntime::init(tx);
    let mut runtime = DesktopPanelRuntime::from_init(init);
    let panel = runtime.ensure_panel().expect("panel initializes");
    panel.show().expect("panel shows");

    let mut state = SlintControlSurfaceAdapter::create_spike_fixture();
    state.model_groups.truncate(1);
    state.model_groups[0].models.truncate(1);
    let mut vm = DesktopPanelViewModel::from_control_surface(&state);
    vm.status_text = "Status: Listening (buffer)".to_string();
    vm.is_listening = true;
    vm.hotkeys = vec![
        DesktopHotkeyRowViewModel {
            action: "toggle_listening".to_string(),
            title: "Real-time dictation".to_string(),
            spec: "F10".to_string(),
            error: String::new(),
        },
        DesktopHotkeyRowViewModel {
            action: "toggle_buffer".to_string(),
            title: "Background buffer".to_string(),
            spec: "Ctrl+Alt+X".to_string(),
            error: "Hotkey already in use".to_string(),
        },
        DesktopHotkeyRowViewModel {
            action: "flush_buffer".to_string(),
            title: "Flush to clipboard".to_string(),
            spec: "Ctrl+Alt+F".to_string(),
            error: String::new(),
        },
    ];
    vm.buffer_char_count = 42;
    vm.buffer_capturing = true;
    SlintControlSurfaceAdapter::apply_to_panel(panel, &vm);
    panel
        .window()
        .set_size(slint::LogicalSize::new(416.0, 640.0));
    slint::platform::update_timers_and_animations();

    let snapshot = panel.window().take_snapshot().expect("snapshot renders");
    let width = snapshot.width();
    let height = snapshot.height();

    let mut pam = Vec::with_capacity(64 + width as usize * height as usize * 4);
    pam.extend_from_slice(
        format!(
            "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
        )
        .as_bytes(),
    );
    for pixel in snapshot.as_slice() {
        pam.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
    }

    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent).expect("snapshot directory");
    }
    fs::write(path, pam).expect("snapshot written");
    println!("panel snapshot: {path} ({width}x{height})");
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r6_panel_key_events_drive_recording() {
    let (mut runtime, rx) = init_runtime();
    runtime.show_panel().expect("panel shows");
    let panel = runtime.ensure_panel().expect("panel initializes");

    panel.set_recording_action("toggle_buffer".into());
    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: "q".into(),
    });
    match rx.try_recv().expect("letter capture action") {
        AppAction::SetHotkey { action, spec } => {
            assert_eq!(action, HotkeyAction::ToggleBuffer);
            assert_eq!(spec, "Q");
        }
        other => panic!("expected SetHotkey, got {:?}", other),
    }

    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    panel.set_recording_action("flush_buffer".into());
    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Exclamation.into(),
    });
    assert!(
        panel.get_awaiting_digit(),
        "a shifted digit must enter the explicit top-row/numpad choice"
    );
    assert_eq!(panel.get_pending_digit_key(), "1");
    assert!(rx.try_recv().is_err(), "digit capture must wait for the choice");

    panel.invoke_hotkey_capture("flush_buffer".into(), "Shift+Digit1".into());
    match rx.try_recv().expect("digit choice action") {
        AppAction::SetHotkey { action, spec } => {
            assert_eq!(action, HotkeyAction::FlushBuffer);
            assert_eq!(spec, "Shift+Digit1");
        }
        other => panic!("expected SetHotkey, got {:?}", other),
    }
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r1_panel_numpad_operator_recording() {
    let (mut runtime, rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");
    panel.show().expect("panel shows");

    let cases = [
        (Key::Asterisk, "NumpadMultiply"),
        (Key::Slash, "NumpadDivide"),
        (Key::Plus, "NumpadAdd"),
        (Key::HyphenMinus, "NumpadSubtract"),
        (Key::Period, "NumpadDecimal"),
    ];
    for (key, expected) in cases {
        panel.set_recording_action("flush_buffer".into());
        panel.window().dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        match rx.try_recv().expect("numpad operator capture") {
            AppAction::SetHotkey { action, spec } => {
                assert_eq!(action, HotkeyAction::FlushBuffer);
                assert_eq!(spec, expected);
            }
            other => panic!("expected SetHotkey, got {:?}", other),
        }
        assert_eq!(panel.get_recording_action(), "");
        assert!(!panel.get_awaiting_digit());
    }
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r1_panel_shifted_asterisk_still_selects_digit() {
    let (mut runtime, rx) = init_runtime();
    let panel = runtime.ensure_panel().expect("panel initializes");
    panel.show().expect("panel shows");

    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    panel.set_recording_action("flush_buffer".into());
    panel.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Asterisk.into(),
    });

    assert!(panel.get_awaiting_digit());
    assert_eq!(panel.get_pending_digit_key(), "8");
    assert_eq!(panel.get_pending_digit(), 8);
    assert!(rx.try_recv().is_err(), "digit capture must wait for the choice");
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn r3_panel_flush_auto_enter_toggle_round_trips() {
    let (mut runtime, rx) = init_runtime();

    let mut state = SlintControlSurfaceAdapter::create_spike_fixture();
    state.flush_auto_enter = true;
    runtime.update_state(state);
    let panel = runtime.ensure_panel().expect("panel initializes");
    assert!(panel.get_flush_auto_enter());

    panel.invoke_flush_auto_enter_toggled(false);
    assert_eq!(
        rx.try_recv().expect("auto-enter toggle action"),
        AppAction::SetFlushAutoEnter(false)
    );
}

#[cfg_attr(target_os = "macos", ignore = "macOS requires the main thread for a Slint window")]
#[test]
fn panel_flush_auto_enter_snapshot_when_requested() {
    let Ok(path) = std::env::var("ECHOLET_FLUSH_AUTO_ENTER_SNAPSHOT") else {
        return;
    };
    if path.trim().is_empty() {
        return;
    }

    std::thread::Builder::new()
        .name("panel-flush-auto-enter-snapshot".to_string())
        .spawn(move || render_flush_auto_enter_snapshot(&path))
        .expect("snapshot thread spawns")
        .join()
        .expect("snapshot thread succeeds");
}

fn render_flush_auto_enter_snapshot(path: &str) {
    let backend = i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            mock_time: true,
            threading: true,
            renderer_name: Some("software".into()),
        },
    );
    slint::platform::set_platform(Box::new(backend)).expect("snapshot platform");

    let (tx, _rx) = crossbeam_channel::unbounded::<AppAction>();
    let (_handle, init) = DesktopPanelRuntime::init(tx);
    let mut runtime = DesktopPanelRuntime::from_init(init);
    let panel = runtime.ensure_panel().expect("panel initializes");
    panel.show().expect("panel shows");

    let mut state = SlintControlSurfaceAdapter::create_spike_fixture();
    state.model_groups.truncate(1);
    state.model_groups[0].models.truncate(1);
    state.flush_auto_enter = true;
    state.buffer_char_count = 42;
    state.buffer_capturing = false;
    let vm = DesktopPanelViewModel::from_control_surface(&state);
    SlintControlSurfaceAdapter::apply_to_panel(panel, &vm);
    panel
        .window()
        .set_size(slint::LogicalSize::new(416.0, 780.0));
    slint::platform::update_timers_and_animations();

    let snapshot = panel.window().take_snapshot().expect("snapshot renders");
    let width = snapshot.width();
    let height = snapshot.height();

    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for pixel in snapshot.as_slice() {
        rgba.extend_from_slice(&[pixel.r, pixel.g, pixel.b, pixel.a]);
    }

    let path = Path::new(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("snapshot directory");
    }
    {
        let file = fs::File::create(path).expect("snapshot file");
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&rgba).expect("png data");
    }

    println!("panel snapshot: {} ({width}x{height})", path.display());
}
