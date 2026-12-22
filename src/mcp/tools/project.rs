use crate::mcp::protocol::CallToolResult;
use crate::mcp::resolve_workspace_path;
use crate::models::{CharacterProfile, ProjectManifest};
use crate::settings::Settings;
use serde_json::{json, Value};
use std::fs;
use std::process::Command;

pub(super) fn tool_launch_player(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };

    let p = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if !p.exists() {
        return CallToolResult::error(format!("Kapiteldatei '{}' existiert nicht.", path_str));
    }

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return CallToolResult::error(format!("Konnte Pfad zur aktuellen Executable nicht ermitteln: {}", e)),
    };

    let mut cmd = Command::new(&exe);
    cmd.arg("--player").arg(&p);

    match cmd.spawn() {
        Ok(child) => CallToolResult::json(&json!({
            "status": "launched",
            "mode": "player",
            "chapter_path": path_str,
            "pid": child.id(),
            "message": format!("VN_Creator Player wurde für '{}' gestartet (PID: {}).", path_str, child.id())
        })),
        Err(e) => CallToolResult::error(format!("Fehler beim Starten der App: {}", e)),
    }
}

pub(super) fn tool_launch_editor(args: &Value) -> CallToolResult {
    let path_opt = args.get("path").and_then(|v| v.as_str());
    let resolved_opt = if let Some(path_str) = path_opt {
        let p = match resolve_workspace_path(path_str) {
            Ok(p) => p,
            Err(e) => return CallToolResult::error(e),
        };
        if !p.exists() {
            return CallToolResult::error(format!("Kapiteldatei '{}' existiert nicht.", path_str));
        }
        Some(p)
    } else {
        None
    };

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return CallToolResult::error(format!("Konnte Pfad zur aktuellen Executable nicht ermitteln: {}", e)),
    };

    let mut cmd = Command::new(&exe);
    cmd.arg("--editor");
    if let Some(p) = &resolved_opt {
        cmd.arg(p);
    }

    match cmd.spawn() {
        Ok(child) => CallToolResult::json(&json!({
            "status": "launched",
            "mode": "editor",
            "chapter_path": path_opt,
            "pid": child.id(),
            "message": format!("VN_Creator Editor wurde erfolgreich gestartet (PID: {}).", child.id())
        })),
        Err(e) => CallToolResult::error(format!("Fehler beim Starten des Editors: {}", e)),
    }
}

pub(super) fn tool_get_settings(_args: &Value) -> CallToolResult {
    let settings = Settings::load();
    CallToolResult::json(&settings)
}

pub(super) fn tool_get_project(args: &Value) -> CallToolResult {
    let path_str = args.get("path").and_then(|v| v.as_str()).unwrap_or("project.json");
    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };

    if !target_path.exists() {
        return CallToolResult::json(&json!({
            "exists": false,
            "path": path_str,
            "project": Value::Null
        }));
    }

    let content = match fs::read_to_string(&target_path) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Konnte '{}' nicht lesen: {}", path_str, e)),
    };
    let project: ProjectManifest = match serde_json::from_str(&content) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", path_str, e)),
    };

    CallToolResult::json(&json!({
        "exists": true,
        "path": path_str,
        "project": project
    }))
}

pub(super) fn tool_save_project(args: &Value) -> CallToolResult {
    let path_str = args.get("path").and_then(|v| v.as_str()).unwrap_or("project.json");
    let project_val = match args.get("project") {
        Some(v) => v,
        None => return CallToolResult::error("Fehlender Parameter: 'project'"),
    };
    let project: ProjectManifest = match serde_json::from_value(project_val.clone()) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(format!("Ungültiges ProjectManifest-Format: {}", e)),
    };

    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }

    let json_text = match serde_json::to_string_pretty(&project) {
        Ok(t) => t,
        Err(e) => return CallToolResult::error(format!("Serialisierungsfehler: {}", e)),
    };
    if let Err(e) = fs::write(&target_path, json_text) {
        return CallToolResult::error(format!("Fehler beim Schreiben von '{}': {}", path_str, e));
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "title": project.title,
        "characters_count": project.characters.len(),
        "chapters_count": project.chapters.len()
    }))
}

pub(super) fn tool_upsert_character(args: &Value) -> CallToolResult {
    let path_str = args
        .get("project_path")
        .and_then(|v| v.as_str())
        .unwrap_or("project.json");
    let char_val = match args.get("character") {
        Some(v) => v,
        None => return CallToolResult::error("Fehlender Parameter: 'character'"),
    };
    let character: CharacterProfile = match serde_json::from_value(char_val.clone()) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Ungültiges CharacterProfile-Format: {}", e)),
    };
    if character.id.trim().is_empty() || character.display_name.trim().is_empty() {
        return CallToolResult::error("'character.id' und 'character.display_name' dürfen nicht leer sein.");
    }

    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };

    let mut project = if target_path.exists() {
        let content = match fs::read_to_string(&target_path) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("Konnte '{}' nicht lesen: {}", path_str, e)),
        };
        match serde_json::from_str::<ProjectManifest>(&content) {
            Ok(p) => p,
            Err(e) => return CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", path_str, e)),
        }
    } else {
        ProjectManifest {
            title: "Neues Visual Novel Projekt".to_string(),
            ..ProjectManifest::default()
        }
    };

    let char_id = character.id.clone();
    let action = if let Some(existing) = project
        .characters
        .iter_mut()
        .find(|c| c.id.eq_ignore_ascii_case(&char_id))
    {
        *existing = character;
        "updated"
    } else {
        project.characters.push(character);
        "created"
    };

    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }
    let json_text = match serde_json::to_string_pretty(&project) {
        Ok(t) => t,
        Err(e) => return CallToolResult::error(format!("Serialisierungsfehler: {}", e)),
    };
    if let Err(e) = fs::write(&target_path, json_text) {
        return CallToolResult::error(format!("Fehler beim Schreiben von '{}': {}", path_str, e));
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "action": action,
        "character_id": char_id,
        "characters_count": project.characters.len()
    }))
}

