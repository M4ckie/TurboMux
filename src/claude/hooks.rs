use std::path::PathBuf;

use serde_json::{json, Value};

const HOOK_EVENTS: &[&str] = &[
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "UserPromptSubmit",
    "PermissionRequest",
    "Notification",
    "Stop",
    "SubagentStop",
    "SessionStart",
    "SessionEnd",
];

/// Marker string embedded in hook commands so we can identify our entries.
const MARKER: &str = "turbomux --hook-send";

fn settings_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".claude").join("settings.json"))
}

/// Register turbomux hooks in `~/.claude/settings.json`.
/// The `hook_cmd` should be the full path like `/path/to/turbomux --hook-send`.
pub fn install_hooks(hook_cmd: &str) -> Result<(), Box<dyn std::error::Error>> {
    let path = settings_path().ok_or("cannot determine HOME")?;

    let mut settings: Value = if path.exists() {
        let content = std::fs::read_to_string(&path)?;
        serde_json::from_str(&content)?
    } else {
        json!({})
    };

    let obj = settings.as_object_mut().ok_or("settings is not an object")?;

    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("hooks is not an object")?;

    let hook_entry = json!([{
        "hooks": [{
            "type": "command",
            "command": hook_cmd,
            "timeout": 5,
            "async": true
        }]
    }]);

    for event in HOOK_EVENTS {
        let event_hooks = hooks
            .entry(*event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("hooks.{} is not an array", event))?;

        // Remove any existing turbomux entries to avoid duplicates
        event_hooks.retain(|entry| {
            !entry_contains_marker(entry)
        });

        // Add our entry
        if let Some(arr) = hook_entry.as_array() {
            for item in arr {
                event_hooks.push(item.clone());
            }
        }
    }

    // Write back with pretty formatting to preserve readability
    let content = serde_json::to_string_pretty(&settings)?;
    // Ensure .claude directory exists
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, content)?;

    Ok(())
}

/// Remove all turbomux hook entries from `~/.claude/settings.json`.
pub fn remove_hooks() -> Result<(), Box<dyn std::error::Error>> {
    let path = settings_path().ok_or("cannot determine HOME")?;

    if !path.exists() {
        return Ok(());
    }

    let content = std::fs::read_to_string(&path)?;
    let mut settings: Value = serde_json::from_str(&content)?;

    let obj = settings.as_object_mut().ok_or("settings is not an object")?;

    if let Some(hooks) = obj.get_mut("hooks").and_then(|v| v.as_object_mut()) {
        for event in HOOK_EVENTS {
            if let Some(event_hooks) = hooks.get_mut(*event).and_then(|v| v.as_array_mut()) {
                event_hooks.retain(|entry| !entry_contains_marker(entry));
            }
        }

        // Clean up empty event arrays
        let empty_events: Vec<String> = hooks
            .iter()
            .filter(|(_, v)| v.as_array().map_or(false, |a| a.is_empty()))
            .map(|(k, _)| k.clone())
            .collect();
        for key in empty_events {
            hooks.remove(&key);
        }

        // Remove hooks key entirely if empty
        if hooks.is_empty() {
            obj.remove("hooks");
        }
    }

    let content = serde_json::to_string_pretty(&settings)?;
    std::fs::write(&path, content)?;

    Ok(())
}

/// Check if a hook entry array item contains our marker command.
fn entry_contains_marker(entry: &Value) -> bool {
    if let Some(inner_hooks) = entry.get("hooks").and_then(|v| v.as_array()) {
        for hook in inner_hooks {
            if let Some(cmd) = hook.get("command").and_then(|v| v.as_str()) {
                if cmd.contains(MARKER) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    /// Override HOME for test isolation.
    fn with_test_home<F: FnOnce(PathBuf)>(f: F) {
        let dir = TempDir::new().expect("tempdir");
        let claude_dir = dir.path().join(".claude");
        std::fs::create_dir_all(&claude_dir).expect("mkdir");
        // We can't safely set HOME in parallel tests, so test the core
        // functions by operating on files directly.
        f(claude_dir.join("settings.json"));
    }

    fn install_to(path: &std::path::Path, hook_cmd: &str) -> Result<(), Box<dyn std::error::Error>> {
        let mut settings: Value = if path.exists() {
            let content = std::fs::read_to_string(path)?;
            serde_json::from_str(&content)?
        } else {
            json!({})
        };

        let obj = settings.as_object_mut().ok_or("not object")?;
        let hooks = obj.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or("not object")?;

        let hook_entry = json!([{"hooks": [{"type": "command", "command": hook_cmd, "timeout": 5, "async": true}]}]);

        for event in HOOK_EVENTS {
            let event_hooks = hooks.entry(*event).or_insert_with(|| json!([])).as_array_mut().ok_or("not array")?;
            event_hooks.retain(|e| !entry_contains_marker(e));
            if let Some(arr) = hook_entry.as_array() {
                for item in arr { event_hooks.push(item.clone()); }
            }
        }

        std::fs::write(path, serde_json::to_string_pretty(&settings)?)?;
        Ok(())
    }

    fn remove_from(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        if !path.exists() { return Ok(()); }
        let content = std::fs::read_to_string(path)?;
        let mut settings: Value = serde_json::from_str(&content)?;
        let obj = settings.as_object_mut().ok_or("not object")?;

        if let Some(hooks) = obj.get_mut("hooks").and_then(|v| v.as_object_mut()) {
            for event in HOOK_EVENTS {
                if let Some(event_hooks) = hooks.get_mut(*event).and_then(|v| v.as_array_mut()) {
                    event_hooks.retain(|e| !entry_contains_marker(e));
                }
            }
            let empty: Vec<String> = hooks.iter().filter(|(_, v)| v.as_array().map_or(false, |a| a.is_empty())).map(|(k, _)| k.clone()).collect();
            for key in empty { hooks.remove(&key); }
            if hooks.is_empty() { obj.remove("hooks"); }
        }

        std::fs::write(path, serde_json::to_string_pretty(&settings)?)?;
        Ok(())
    }

    #[test]
    fn install_creates_hooks_in_empty_settings() {
        with_test_home(|path| {
            std::fs::write(&path, "{}").unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let hooks = settings.get("hooks").expect("hooks key");

            for event in HOOK_EVENTS {
                let arr = hooks.get(*event).and_then(|v| v.as_array()).unwrap_or_else(|| panic!("missing {}", event));
                assert_eq!(arr.len(), 1, "expected 1 entry for {}", event);
                let cmd = arr[0]["hooks"][0]["command"].as_str().unwrap();
                assert!(cmd.contains("turbomux --hook-send"));
                assert_eq!(arr[0]["hooks"][0]["timeout"], 5);
                assert_eq!(arr[0]["hooks"][0]["async"], true);
            }
        });
    }

    #[test]
    fn install_preserves_existing_settings() {
        with_test_home(|path| {
            let existing = json!({
                "permissions": {"allow": ["Bash(git *)"]},
                "effortLevel": "high"
            });
            std::fs::write(&path, serde_json::to_string_pretty(&existing).unwrap()).unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(settings["permissions"]["allow"][0], "Bash(git *)");
            assert_eq!(settings["effortLevel"], "high");
            assert!(settings.get("hooks").is_some());
        });
    }

    #[test]
    fn install_deduplicates_on_repeat() {
        with_test_home(|path| {
            std::fs::write(&path, "{}").unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            for event in HOOK_EVENTS {
                let arr = settings["hooks"][event].as_array().unwrap();
                assert_eq!(arr.len(), 1, "duplicate entries for {}", event);
            }
        });
    }

    #[test]
    fn install_preserves_other_hooks() {
        with_test_home(|path| {
            let existing = json!({
                "hooks": {
                    "PreToolUse": [
                        {"hooks": [{"type": "command", "command": "other-tool --check"}]}
                    ]
                }
            });
            std::fs::write(&path, serde_json::to_string_pretty(&existing).unwrap()).unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let arr = settings["hooks"]["PreToolUse"].as_array().unwrap();
            assert_eq!(arr.len(), 2, "should have both other-tool and turbomux");
        });
    }

    #[test]
    fn remove_cleans_up_turbomux_hooks() {
        with_test_home(|path| {
            std::fs::write(&path, "{}").unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();
            remove_from(&path).unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(settings.get("hooks").is_none(), "hooks key should be removed when empty");
        });
    }

    #[test]
    fn remove_preserves_other_hooks() {
        with_test_home(|path| {
            let existing = json!({
                "hooks": {
                    "PreToolUse": [
                        {"hooks": [{"type": "command", "command": "other-tool --check"}]}
                    ]
                }
            });
            std::fs::write(&path, serde_json::to_string_pretty(&existing).unwrap()).unwrap();
            install_to(&path, "/usr/bin/turbomux --hook-send").unwrap();
            remove_from(&path).unwrap();

            let settings: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let arr = settings["hooks"]["PreToolUse"].as_array().unwrap();
            assert_eq!(arr.len(), 1);
            assert_eq!(arr[0]["hooks"][0]["command"].as_str().unwrap(), "other-tool --check");
        });
    }

    #[test]
    fn remove_on_missing_file_is_ok() {
        with_test_home(|path| {
            assert!(!path.exists());
            remove_from(&path).unwrap(); // should not error
        });
    }
}
