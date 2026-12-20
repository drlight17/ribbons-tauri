use serde_json::{json, Map, Value};
use std::fs;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::config;
use crate::logging::write_log;
use crate::state::AppState;

const PROFILES_KEY: &str = "profiles";
const ACTIVE_KEY: &str = "activeProfile";

const APPEARANCE_KEYS: &[&str] = &[
    "engine",
    "backgroundMode",
    "theme",
    "mode",
    "opacity",
    "glow",
    "blur",
    "shaftBrightness",
    "edgeSoftness",
    "minLength",
    "maxLength",
    "minWidth",
    "maxWidth",
    "minCurl",
    "maxCurl",
    "minTwist",
    "maxTwist",
    "curlAmplitude",
    "smoothPaths",
    "endless",
    "freezeBeforeFade",
    "ribbonCount",
    "horizontalSpeed",
    "colorCycleSpeed",
    "singleColor",
    "customColorsEnabled",
    "customColors",
    "colorSaturation",
    "colorBrightness",
    "colorAlpha",
    "verticalPosition",
    "parallaxAmount",
    "strokeSize",
    "ribbonBlur",
    "animateSections",
    "delay",
    "phase",
    "show_datetime",
    "datetime_front",
    "randomize_datetime_pos",
    "datetime_pos",
];

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Profile name is empty".to_string());
    }
    if name.chars().count() > 60 {
        return Err("Profile name is too long".to_string());
    }
    Ok(name.to_string())
}

fn allowed_value(value: &Value) -> bool {
    match value {
        Value::Bool(_) | Value::Number(_) | Value::String(_) => true,
        Value::Array(items) => items.iter().all(|item| item.is_string()),
        _ => false,
    }
}

fn sanitize_options(options: &Value) -> Option<Map<String, Value>> {
    let object = options.as_object()?;
    let mut clean = Map::new();
    for key in APPEARANCE_KEYS {
        if let Some(value) = object.get(*key) {
            if !allowed_value(value) {
                continue;
            }
            clean.insert((*key).to_string(), value.clone());
        }
    }
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn stored_profiles(value: Option<&Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}

fn defer_background_restart(app: &AppHandle, previous: &str, current: &str) {
    if !crate::commands::needs_appearance_restart(previous, current) {
        return;
    }
    let state = app.state::<AppState>();
    state.runtime.lock().unwrap().pending_appearance_restart = true;
    write_log(
        app,
        "Profile changes the window transparency mode. Restart is deferred until settings are saved.",
    );
}

fn export_label(profiles: &Map<String, Value>, all: bool) -> String {
    if all {
        return "all".to_string();
    }
    let mut labels: Vec<String> = profiles
        .keys()
        .map(|name| {
            let mut label: String = name
                .trim()
                .chars()
                .map(|ch| {
                    if ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '_' | '.') {
                        ch
                    } else {
                        '-'
                    }
                })
                .collect();
            while label.contains("--") {
                label = label.replace("--", "-");
            }
            label
                .trim_matches(|ch: char| ch == '-' || ch == '.' || ch == ' ')
                .to_string()
        })
        .filter(|label| !label.is_empty())
        .collect();
    let total = labels.len();
    if labels.len() > 3 {
        labels.truncate(3);
        labels.push(format!("+{}", total - 3));
    }
    let mut label = labels.join("-");
    if label.is_empty() {
        label = "profiles".to_string();
    }
    label.chars().take(120).collect()
}

#[tauri::command]
pub fn profiles_save(app: AppHandle, name: String, options: Value) -> Result<Value, String> {
    let name = validate_name(&name)?;
    let options = sanitize_options(&options)
        .ok_or_else(|| "Profile has no appearance settings".to_string())?;

    let (profiles, previous_background, current_background) = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().unwrap();
        let previous = store.get_str("backgroundMode").unwrap_or_default();
        let mut profiles = stored_profiles(store.get(PROFILES_KEY));
        profiles.insert(name.clone(), Value::Object(options.clone()));
        store.set(PROFILES_KEY, Value::Object(profiles.clone()));
        store.set_map(&options);
        store.set_str(ACTIVE_KEY, &name);
        store.save().map_err(|err| err.to_string())?;
        let current = store.get_str("backgroundMode").unwrap_or_default();
        (profiles, previous, current)
    };

    write_log(&app, format!("Profile \"{name}\" saved"));
    defer_background_restart(&app, &previous_background, &current_background);
    crate::windows::apply_settings(&app);
    Ok(Value::Object(profiles))
}

#[tauri::command]
pub fn profiles_apply(app: AppHandle, name: String) -> Result<Value, String> {
    let name = validate_name(&name)?;
    let options = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        let profiles = stored_profiles(store.get(PROFILES_KEY));
        match profiles.get(&name) {
            Some(Value::Object(options)) => options.clone(),
            _ => return Err(format!("Profile \"{name}\" not found")),
        }
    };

    let (previous_background, current_background) = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().unwrap();
        let previous = store.get_str("backgroundMode").unwrap_or_default();
        store.set_map(&options);
        store.set_str(ACTIVE_KEY, &name);
        store.save().map_err(|err| err.to_string())?;
        let current = store.get_str("backgroundMode").unwrap_or_default();
        (previous, current)
    };

    write_log(&app, format!("Profile \"{name}\" applied"));
    defer_background_restart(&app, &previous_background, &current_background);
    crate::windows::apply_settings(&app);
    Ok(Value::Object(options))
}

#[tauri::command]
pub fn profiles_delete(app: AppHandle, name: String) -> Result<Value, String> {
    let name = validate_name(&name)?;
    let profiles = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().unwrap();
        let mut profiles = stored_profiles(store.get(PROFILES_KEY));
        if profiles.remove(&name).is_none() {
            return Err(format!("Profile \"{name}\" not found"));
        }
        store.set(PROFILES_KEY, Value::Object(profiles.clone()));
        if store.get_str(ACTIVE_KEY).as_deref() == Some(name.as_str()) {
            store.delete(ACTIVE_KEY);
        }
        store.save().map_err(|err| err.to_string())?;
        profiles
    };

    write_log(&app, format!("Profile \"{name}\" deleted"));
    Ok(Value::Object(profiles))
}

#[tauri::command]
pub fn profiles_set_active(app: AppHandle, name: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().unwrap();
    match name {
        Some(name) => {
            let name = validate_name(&name)?;
            let profiles = stored_profiles(store.get(PROFILES_KEY));
            if !profiles.contains_key(&name) {
                return Err(format!("Profile \"{name}\" not found"));
            }
            store.set_str(ACTIVE_KEY, &name);
        }
        None => {
            store.delete(ACTIVE_KEY);
        }
    }
    store.save().map_err(|err| err.to_string())?;
    drop(store);
    write_log(&app, "Active profile changed".to_string());
    Ok(())
}

#[tauri::command]
pub async fn profiles_export(
    app: AppHandle,
    names: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let (profiles, active) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().unwrap();
        (
            stored_profiles(store.get(PROFILES_KEY)),
            store.get_str(ACTIVE_KEY),
        )
    };

    let export_all = names.is_none();
    let selected = match names {
        Some(names) => {
            let mut selected = Map::new();
            for name in names {
                let Ok(name) = validate_name(&name) else {
                    continue;
                };
                if let Some(options) = profiles.get(&name) {
                    selected.insert(name, options.clone());
                }
            }
            selected
        }
        None => profiles.clone(),
    };

    if selected.is_empty() {
        return Err("No profiles to export".to_string());
    }

    let label = export_label(&selected, export_all);
    let timestamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let file_name = format!("ribbons-profiles-{label}-{timestamp}.json");

    let active = active.filter(|name| selected.contains_key(name));
    let payload = json!({
        "application": config::APP_NAME,
        "format": "ribbons-profiles",
        "formatVersion": 1,
        "activeProfile": active,
        "profiles": Value::Object(selected),
    });

    let Some(file) = app
        .dialog()
        .file()
        .set_title("Export Ribbons profiles")
        .set_file_name(file_name)
        .add_filter("JSON", &["json"])
        .blocking_save_file()
    else {
        return Ok(None);
    };

    let mut path = file.into_path().map_err(|err| err.to_string())?;
    if path.extension().is_none() {
        path.set_extension("json");
    }
    let raw = serde_json::to_string_pretty(&payload).map_err(|err| err.to_string())?;
    fs::write(&path, raw).map_err(|err| format!("Failed to write {}: {err}", path.display()))?;
    write_log(&app, format!("Profiles exported to {}", path.display()));
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn profiles_import(app: AppHandle) -> Result<Option<Value>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Import Ribbons profiles")
        .add_filter("JSON", &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };

    let path = file.into_path().map_err(|err| err.to_string())?;
    let raw = fs::read_to_string(&path)
        .map_err(|err| format!("Failed to read {}: {err}", path.display()))?;
    let value: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("Invalid profile file: {err}"))?;

    let candidate = match value.get(PROFILES_KEY) {
        Some(profiles) => profiles.clone(),
        None => value,
    };
    let Some(object) = candidate.as_object() else {
        return Err("No profiles found in file".to_string());
    };

    let mut imported = Map::new();
    for (name, options) in object {
        let Ok(name) = validate_name(name) else {
            continue;
        };
        let Some(options) = sanitize_options(options) else {
            continue;
        };
        imported.insert(name, Value::Object(options));
    }

    if imported.is_empty() {
        return Err("No valid profiles found in file".to_string());
    }

    let count = imported.len();
    let profiles = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().unwrap();
        let mut profiles = stored_profiles(store.get(PROFILES_KEY));
        for (name, options) in &imported {
            profiles.insert(name.clone(), options.clone());
        }
        store.set(PROFILES_KEY, Value::Object(profiles.clone()));
        store.save().map_err(|err| err.to_string())?;
        profiles
    };

    write_log(
        &app,
        format!("Imported {count} profiles from {}", path.display()),
    );
    Ok(Some(json!({
        "profiles": Value::Object(profiles),
        "imported": count,
    })))
}
