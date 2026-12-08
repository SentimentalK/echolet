use crate::actions::AppAction;
use crate::hotkey::{HotkeyAction, HotkeySpec, Hotkeys};
use crate::platform::keymap;
use crossbeam_channel::Sender;
use std::os::raw::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

type EventTargetRef = *mut c_void;
type EventHotKeyRef = *mut c_void;
type EventHandlerRef = *mut c_void;
type EventHandlerCallRef = *mut c_void;
type EventRef = *mut c_void;
type OSStatus = i32;

const K_EVENT_CLASS_KEYBOARD: u32 = 0x6b657962; // 'keyb'
const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
const K_EVENT_PARAM_DIRECT_OBJECT: u32 = 0x2d2d2d2d; // '----'
const TYPE_EVENT_HOT_KEY_ID: u32 = 0x686b6964; // 'hkid'
const SIGNATURE: u32 = 0x4543484F; // 'ECHO'
const HOTKEY_COUNT: usize = 3;

extern "C" {
    fn GetApplicationEventTarget() -> EventTargetRef;
    fn RegisterEventHotKey(
        in_hot_key_code: u32,
        in_hot_key_modifiers: u32,
        in_hot_key_id: EventHotKeyID,
        in_target: EventTargetRef,
        in_options: u32,
        out_ref: *mut EventHotKeyRef,
    ) -> OSStatus;
    fn UnregisterEventHotKey(in_hot_key_ref: EventHotKeyRef) -> OSStatus;
    fn InstallEventHandler(
        in_target: EventTargetRef,
        in_handler: extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus,
        in_num_types: u32,
        in_list: *const EventTypeSpec,
        in_user_data: *mut c_void,
        out_ref: *mut EventHandlerRef,
    ) -> OSStatus;
    fn GetEventParameter(
        in_event: EventRef,
        in_name: u32,
        in_desired_type: u32,
        out_actual_type: *mut u32,
        in_buffer_size: u32,
        out_actual_size: *mut u32,
        out_data: *mut c_void,
    ) -> OSStatus;
}

static mut GLOBAL_ACTION_TX: Option<Sender<AppAction>> = None;
static mut HANDLER_REF: EventHandlerRef = std::ptr::null_mut();
static mut HOTKEY_REFS: [EventHotKeyRef; HOTKEY_COUNT] = [std::ptr::null_mut(); HOTKEY_COUNT];

extern "C" fn hotkey_handler_callback(
    _call_ref: EventHandlerCallRef,
    event_ref: EventRef,
    _user_data: *mut c_void,
) -> OSStatus {
    unsafe {
        let mut hotkey_id = EventHotKeyID {
            signature: 0,
            id: 0,
        };
        let mut actual_type: u32 = 0;
        let mut actual_size: u32 = 0;
        let status = GetEventParameter(
            event_ref,
            K_EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            &mut actual_type,
            std::mem::size_of::<EventHotKeyID>() as u32,
            &mut actual_size,
            &mut hotkey_id as *mut EventHotKeyID as *mut c_void,
        );
        if status != 0 {
            return status;
        }
        let action = match hotkey_id.id {
            1 => AppAction::ToggleListening,
            2 => AppAction::ToggleBuffer,
            3 => AppAction::FlushBuffer,
            _ => return 0,
        };
        if let Some(ref tx) = GLOBAL_ACTION_TX {
            let _ = tx.send(action);
        }
    }
    0 // noErr
}

/// Installs the Carbon handler once and registers the three hotkeys, replacing any previous set.
pub fn apply_hotkeys(hotkeys: &Hotkeys, action_tx: Sender<AppAction>) -> Result<(), String> {
    unsafe {
        GLOBAL_ACTION_TX = Some(action_tx);
        if HANDLER_REF.is_null() {
            install_handler()?;
        }
    }

    unregister_all();

    for (index, action) in HotkeyAction::ALL.iter().enumerate() {
        let spec = hotkeys.get(*action);
        if let Err(e) = register_one(index as u32 + 1, &spec) {
            unregister_all();
            return Err(e);
        }
    }
    Ok(())
}

unsafe fn install_handler() -> Result<(), String> {
    let target = GetApplicationEventTarget();
    if target.is_null() {
        return Err("Failed to get application event target".into());
    }

    let event_spec = EventTypeSpec {
        event_class: K_EVENT_CLASS_KEYBOARD,
        event_kind: K_EVENT_HOT_KEY_PRESSED,
    };

    let mut handler_ref: EventHandlerRef = std::ptr::null_mut();
    let status = InstallEventHandler(
        target,
        hotkey_handler_callback,
        1,
        &event_spec,
        std::ptr::null_mut(),
        &mut handler_ref,
    );
    if status != 0 {
        return Err(format!("Failed to install Carbon event handler: {status}"));
    }

    HANDLER_REF = handler_ref;
    Ok(())
}

fn register_one(id: u32, spec: &HotkeySpec) -> Result<(), String> {
    let keycode = keymap::macos_keycode(spec)
        .ok_or_else(|| format!("unsupported hotkey: {}", spec.canonical()))?;
    let modifiers = keymap::macos_modifiers(spec);
    let hotkey_id = EventHotKeyID {
        signature: SIGNATURE,
        id,
    };

    let mut hotkey_ref: EventHotKeyRef = std::ptr::null_mut();
    let status = unsafe {
        RegisterEventHotKey(
            keycode,
            modifiers,
            hotkey_id,
            GetApplicationEventTarget(),
            0,
            &mut hotkey_ref,
        )
    };
    if status != 0 {
        return Err(format!("RegisterEventHotKey failed: {status}"));
    }

    unsafe {
        HOTKEY_REFS[(id - 1) as usize] = hotkey_ref;
    }
    Ok(())
}

fn unregister_all() {
    unsafe {
        for index in 0..HOTKEY_COUNT {
            let hotkey_ref = HOTKEY_REFS[index];
            if !hotkey_ref.is_null() {
                UnregisterEventHotKey(hotkey_ref);
                HOTKEY_REFS[index] = std::ptr::null_mut();
            }
        }
    }
}
