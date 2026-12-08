use crate::hotkey::{HotkeyAction, Hotkeys};
use crate::platform::keymap;
use std::env;
use std::process::Command;

const MEDIA_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_KEYBINDING_SCHEMA: &str =
    "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:";

struct BindingSpec {
    path: &'static str,
    name: &'static str,
    action: HotkeyAction,
    command_suffix: &'static str,
}

const BINDINGS: [BindingSpec; 3] = [
    BindingSpec {
        path: "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/echolet-toggle/",
        name: "Echolet Voice Input",
        action: HotkeyAction::ToggleListening,
        command_suffix: "toggle",
    },
    BindingSpec {
        path:
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/echolet-buffer-toggle/",
        name: "Echolet Background Buffer",
        action: HotkeyAction::ToggleBuffer,
        command_suffix: "buffer-toggle",
    },
    BindingSpec {
        path:
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/echolet-buffer-flush/",
        name: "Echolet Flush Buffer",
        action: HotkeyAction::FlushBuffer,
        command_suffix: "buffer-flush",
    },
];

/// Installs the three Echolet GNOME custom keybindings; other entries are preserved.
pub fn apply_hotkeys(hotkeys: &Hotkeys) -> Result<(), String> {
    let exe = env::current_exe()
        .map_err(|e| format!("failed to resolve current executable: {e}"))?
        .to_string_lossy()
        .into_owned();

    let mut paths = parse_binding_paths(&run_gsettings(&[
        "get",
        MEDIA_KEYS_SCHEMA,
        "custom-keybindings",
    ])?)?;
    paths.retain(|path| !BINDINGS.iter().any(|binding| binding.path == path));
    for binding in &BINDINGS {
        paths.push(binding.path.to_string());
    }
    set_gsettings(
        MEDIA_KEYS_SCHEMA,
        "custom-keybindings",
        &format_array(&paths),
    )?;

    for binding in &BINDINGS {
        let spec = hotkeys.get(binding.action);
        let accelerator = keymap::gnome_binding(&spec)
            .ok_or_else(|| format!("unsupported hotkey: {}", spec.canonical()))?;
        let schema = format!("{CUSTOM_KEYBINDING_SCHEMA}{}", binding.path);
        let command = format!("{exe} {}", binding.command_suffix);
        set_gsettings(&schema, "name", binding.name)?;
        set_gsettings(&schema, "command", &command)?;
        set_gsettings(&schema, "binding", &accelerator)?;
    }

    Ok(())
}

fn run_gsettings(args: &[&str]) -> Result<String, String> {
    let output = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| format!("failed to run gsettings {:?}: {e}", args))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "gsettings {:?} failed: {}",
            args,
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn set_gsettings(schema: &str, key: &str, value: &str) -> Result<(), String> {
    run_gsettings(&["set", schema, key, value]).map(|_| ())
}

fn parse_binding_paths(output: &str) -> Result<Vec<String>, String> {
    let trimmed = output.trim();
    let list = trimmed.strip_prefix("@as ").unwrap_or(trimmed).trim();
    let inner = list
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(|| format!("unexpected gsettings custom-keybindings output: {trimmed}"))?;
    let mut paths = Vec::new();
    for part in inner.split(',') {
        let raw = part.trim();
        if raw.is_empty() {
            continue;
        }
        if raw.len() < 2 || !raw.starts_with('\'') || !raw.ends_with('\'') {
            return Err(format!(
                "unexpected entry in gsettings custom-keybindings: {raw}"
            ));
        }
        paths.push(raw.trim_matches('\'').trim().to_string());
    }
    Ok(paths)
}

fn format_array(paths: &[String]) -> String {
    let quoted: Vec<String> = paths.iter().map(|path| format!("'{path}'")).collect();
    format!("[{}]", quoted.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_and_multiple_paths() {
        assert_eq!(
            parse_binding_paths("['/a/']").unwrap(),
            vec!["/a/".to_string()]
        );
        assert_eq!(
            parse_binding_paths("@as ['/a/', '/b/']").unwrap(),
            vec!["/a/".to_string(), "/b/".to_string()]
        );
        assert_eq!(
            parse_binding_paths("[' /a/ ', '/b/' ]").unwrap(),
            vec!["/a/".to_string(), "/b/".to_string()]
        );
    }

    #[test]
    fn parses_empty_arrays() {
        assert!(parse_binding_paths("@as []").unwrap().is_empty());
        assert!(parse_binding_paths("[]").unwrap().is_empty());
    }

    #[test]
    fn rejects_unexpected_output_instead_of_clearing_user_bindings() {
        assert!(parse_binding_paths("garbage").is_err());
        assert!(parse_binding_paths("").is_err());
        assert!(parse_binding_paths("[unquoted]").is_err());
    }
}
