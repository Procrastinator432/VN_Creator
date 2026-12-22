use super::{quick_validation_summary, read_chapter_at, write_chapter_at};
use crate::mcp::protocol::CallToolResult;
use crate::mcp::resolve_workspace_path;
use crate::mcp::validation::{analyze_story_graph, build_production_plan, validate_chapter_data_with_project, StoryEnding, StoryLabelEntry, StoryNode};
use crate::models::{Action, Chapter, ProjectManifest, Theme};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

#[derive(Serialize)]
struct ChapterSummaryItem {
    path: String,
    title: String,
    actions_count: usize,
    dialogue_count: usize,
    characters: Vec<String>,
    has_choices: bool,
    has_audio: bool,
}

pub(super) fn tool_list_chapters(args: &Value) -> CallToolResult {
    let dir_str = args.get("directory").and_then(|v| v.as_str()).unwrap_or(".");
    let target_dir = match resolve_workspace_path(dir_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };

    if !target_dir.exists() {
        return CallToolResult::error(format!("Verzeichnis nicht gefunden: '{}'", dir_str));
    }

    let display_root = std::env::current_dir().ok();
    let mut found_chapters = Vec::new();
    scan_for_chapters(&target_dir, display_root.as_deref(), &mut found_chapters);

    CallToolResult::json(&json!({
        "directory": dir_str,
        "count": found_chapters.len(),
        "chapters": found_chapters,
    }))
}

fn scan_for_chapters(dir: &Path, display_root: Option<&Path>, list: &mut Vec<ChapterSummaryItem>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with('.') || name == "target" || name == "assets" {
                continue;
            }
            scan_for_chapters(&path, display_root, list);
        } else if path.extension().and_then(|s| s.to_str()) == Some("json") {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name == "settings.json" || name == "project.json" {
                continue;
            }
            if let Ok(content) = fs::read_to_string(&path)
                && let Ok(chapter) = serde_json::from_str::<Chapter>(&content) {
                    let mut characters = Vec::new();
                    let mut dialogue_count = 0;
                    let mut has_choices = false;
                    let mut has_audio = false;

                    for act in &chapter.actions {
                        match act {
                            Action::Dialogue { speaker_name, audio_path, .. } => {
                                dialogue_count += 1;
                                if let Some(spk) = speaker_name
                                    && !spk.is_empty() && !characters.contains(spk) {
                                        characters.push(spk.clone());
                                    }
                                if audio_path.is_some() {
                                    has_audio = true;
                                }
                            }
                            Action::ShowCharacter { character_id, .. } => {
                                if !characters.contains(character_id) {
                                    characters.push(character_id.clone());
                                }
                            }
                            Action::Choice { .. } => has_choices = true,
                            Action::PlayMusic { .. } | Action::PlaySound { .. } => has_audio = true,
                            _ => {}
                        }
                    }

                    let shown_path = display_root
                        .and_then(|root| path.strip_prefix(root).ok())
                        .unwrap_or(&path);
                    list.push(ChapterSummaryItem {
                        path: shown_path.to_string_lossy().replace('\\', "/"),
                        title: chapter.title,
                        actions_count: chapter.actions.len(),
                        dialogue_count,
                        characters,
                        has_choices,
                        has_audio,
                    });
                }
        }
    }
}

pub(super) fn tool_read_chapter(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };

    let p = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if !p.exists() {
        return CallToolResult::error(format!("Kapiteldatei nicht gefunden: '{}'", path_str));
    }

    let content = match fs::read_to_string(&p) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Konnte Datei '{}' nicht lesen: {}", path_str, e)),
    };

    let chapter: Chapter = match serde_json::from_str(&content) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", path_str, e)),
    };

    let outline_only = args.get("outline_only").and_then(|v| v.as_bool()).unwrap_or(false);

    let mut outline = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        let desc = match action {
            Action::SetBackground { image_path, transition } => match transition {
                Some(t) => format!("[#{}] Hintergrund setzen: {} [{}]", idx, image_path, t.as_str()),
                None => format!("[#{}] Hintergrund setzen: {}", idx, image_path),
            },
            Action::ShowCharacter { character_id, image_path, expression, position } => {
                let pos_tag = position.map(|p| format!(" @{}", p.as_str())).unwrap_or_default();
                match expression.as_deref().filter(|e| !e.trim().is_empty()) {
                    Some(expr) if image_path.trim().is_empty() => {
                        format!("[#{}] Charakter anzeigen: {} [expression: {}]{}", idx, character_id, expr, pos_tag)
                    }
                    Some(expr) => {
                        format!("[#{}] Charakter anzeigen: {} [expression: {}]{} ({})", idx, character_id, expr, pos_tag, image_path)
                    }
                    None => format!("[#{}] Charakter anzeigen: {}{} ({})", idx, character_id, pos_tag, image_path),
                }
            }
            Action::HideCharacter { character_id } => format!("[#{}] Charakter verbergen: {}", idx, character_id),
            Action::Dialogue { speaker_name, text, .. } => {
                let speaker = speaker_name.as_deref().unwrap_or("Erzähler");
                let snippet: String = text.chars().take(60).collect();
                format!("[#{}] {}: \"{}\"", idx, speaker, snippet)
            }
            Action::PlayMusic { audio_path } => format!("[#{}] Musik abspielen: {}", idx, audio_path),
            Action::PlaySound { audio_path } => format!("[#{}] Sound abspielen: {}", idx, audio_path),
            Action::Label { name } => format!("[#{}] --- LABEL: {} ---", idx, name),
            Action::Jump { target_label } => format!("[#{}] Sprung zu Label: {}", idx, target_label),
            Action::Choice { question, options } => {
                let opts: Vec<String> = options.iter().map(|o| format!("'{}' -> {}", o.text, o.target_label)).collect();
                format!("[#{}] Auswahl: \"{}\" [{}]", idx, question, opts.join(", "))
            }
            Action::LoadChapter { chapter_path } => format!("[#{}] Folgekapitel laden: {}", idx, chapter_path),
            Action::SetVar { name, value } => format!("[#{}] Variable setzen: {} = {:?}", idx, name, value),
            Action::AddVar { name, delta } => format!("[#{}] Variable ändern: {} += {}", idx, name, delta),
            Action::JumpIf { condition, target_label } => {
                format!(
                    "[#{}] Bedingter Sprung: wenn {} {} {:?} -> {}",
                    idx,
                    condition.var,
                    condition.op.as_str(),
                    condition.value,
                    target_label
                )
            }
            Action::ScreenEffect { effect, duration_secs } => {
                format!("[#{}] Bildschirm-Effekt: {} ({:.2}s)", idx, effect.as_str(), duration_secs)
            }
        };
        outline.push(desc);
    }

    if outline_only {
        CallToolResult::json(&json!({
            "title": chapter.title,
            "actions_count": chapter.actions.len(),
            "outline": outline
        }))
    } else {
        CallToolResult::json(&json!({
            "path": path_str,
            "chapter": chapter,
            "outline": outline
        }))
    }
}

pub(super) fn tool_create_chapter(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let title = match args.get("title").and_then(|v| v.as_str()) {
        Some(t) => t.to_string(),
        None => return CallToolResult::error("Fehlender Parameter: 'title'"),
    };

    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };

    if target_path.exists() && !overwrite {
        return CallToolResult::error(format!(
            "Datei '{}' existiert bereits. Setze 'overwrite: true', um sie zu überschreiben.",
            path_str
        ));
    }

    let theme: Option<Theme> = match args.get("theme") {
        None | Some(Value::Null) => None,
        Some(v) => match serde_json::from_value(v.clone()) {
            Ok(t) => Some(t),
            Err(e) => return CallToolResult::error(format!("Ungültiges Theme-Format: {}", e)),
        },
    };

    let actions: Vec<Action> = match args.get("actions") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => match serde_json::from_value(v.clone()) {
            Ok(a) => a,
            Err(e) => return CallToolResult::error(format!("Ungültiges Actions-Format: {}", e)),
        },
    };

    let chapter = Chapter {
        title,
        theme,
        actions,
    };

    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }

    let json_text = match serde_json::to_string_pretty(&chapter) {
        Ok(t) => t,
        Err(e) => return CallToolResult::error(format!("Serialisierungsfehler: {}", e)),
    };

    match fs::write(&target_path, json_text) {
        Ok(_) => CallToolResult::json(&json!({
            "success": true,
            "path": path_str,
            "title": chapter.title,
            "actions_count": chapter.actions.len(),
            "message": format!("Kapitel '{}' erfolgreich erstellt.", path_str)
        })),
        Err(e) => CallToolResult::error(format!("Konnte Datei '{}' nicht speichern: {}", path_str, e)),
    }
}

pub(super) fn tool_save_chapter(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let chapter_val = match args.get("chapter") {
        Some(c) => c,
        None => return CallToolResult::error("Fehlender Parameter: 'chapter'"),
    };

    let chapter: Chapter = match serde_json::from_value(chapter_val.clone()) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Ungültiges Chapter-Format: {}", e)),
    };

    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(true);

    if target_path.exists() && !overwrite {
        return CallToolResult::error(format!("Datei '{}' existiert bereits und overwrite ist false.", path_str));
    }

    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }

    let json_text = match serde_json::to_string_pretty(&chapter) {
        Ok(t) => t,
        Err(e) => return CallToolResult::error(format!("Serialisierungsfehler: {}", e)),
    };

    match fs::write(&target_path, json_text) {
        Ok(_) => CallToolResult::json(&json!({
            "success": true,
            "path": path_str,
            "title": chapter.title,
            "actions_count": chapter.actions.len(),
            "message": format!("Kapitel '{}' erfolgreich gespeichert.", path_str)
        })),
        Err(e) => CallToolResult::error(format!("Fehler beim Schreiben von '{}': {}", path_str, e)),
    }
}

pub(super) fn tool_add_actions(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let actions_val = match args.get("actions") {
        Some(a) => a,
        None => return CallToolResult::error("Fehlender Parameter: 'actions'"),
    };

    let new_actions: Vec<Action> = match serde_json::from_value(actions_val.clone()) {
        Ok(a) => a,
        Err(e) => return CallToolResult::error(format!("Ungültiges Actions-Format: {}", e)),
    };

    let target_path = match resolve_workspace_path(path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if !target_path.exists() {
        return CallToolResult::error(format!("Kapiteldatei '{}' nicht gefunden.", path_str));
    }

    let content = match fs::read_to_string(&target_path) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Fehler beim Lesen: {}", e)),
    };

    let mut chapter: Chapter = match serde_json::from_str(&content) {
        Ok(c) => c,
        Err(e) => return CallToolResult::error(format!("Fehler beim Parsen: {}", e)),
    };

    let added_count = new_actions.len();
    if let Some(insert_at) = args.get("insert_at").and_then(|v| v.as_u64()).map(|u| u as usize) {
        let insert_idx = insert_at.min(chapter.actions.len());
        for (offset, act) in new_actions.into_iter().enumerate() {
            chapter.actions.insert(insert_idx + offset, act);
        }
    } else {
        chapter.actions.extend(new_actions);
    }

    let json_text = match serde_json::to_string_pretty(&chapter) {
        Ok(t) => t,
        Err(e) => return CallToolResult::error(format!("Serialisierungsfehler: {}", e)),
    };

    match fs::write(&target_path, json_text) {
        Ok(_) => CallToolResult::json(&json!({
            "success": true,
            "path": path_str,
            "added_actions_count": added_count,
            "total_actions": chapter.actions.len(),
            "message": format!("{} Aktion(en) zu '{}' hinzugefügt.", added_count, path_str)
        })),
        Err(e) => CallToolResult::error(format!("Fehler beim Speichern: {}", e)),
    }
}

pub(super) fn tool_validate_chapter(args: &Value) -> CallToolResult {
    let chapter = if let Some(path_str) = args.get("path").and_then(|v| v.as_str()) {
        let p = match resolve_workspace_path(path_str) {
            Ok(p) => p,
            Err(e) => return CallToolResult::error(e),
        };
        if !p.exists() {
            return CallToolResult::error(format!("Kapiteldatei nicht gefunden: '{}'", path_str));
        }
        let content = match fs::read_to_string(&p) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("Konnte Datei nicht lesen: {}", e)),
        };
        match serde_json::from_str::<Chapter>(&content) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("JSON Parse-Fehler in '{}': {}", path_str, e)),
        }
    } else if let Some(chapter_val) = args.get("chapter") {
        match serde_json::from_value::<Chapter>(chapter_val.clone()) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("Ungültiges Chapter-Objekt: {}", e)),
        }
    } else {
        return CallToolResult::error("Entweder 'path' oder 'chapter' muss für die Validierung angegeben werden.");
    };

    let project = ProjectManifest::load_default();
    let result = validate_chapter_data_with_project(&chapter, Some(Path::new(".")), project.as_ref());
    CallToolResult::json(&result)
}

pub(super) fn tool_update_action(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let index = match args.get("index").and_then(|v| v.as_u64()) {
        Some(i) => i as usize,
        None => return CallToolResult::error("Fehlender Parameter: 'index'"),
    };
    let action_val = match args.get("action") {
        Some(a) => a,
        None => return CallToolResult::error("Fehlender Parameter: 'action'"),
    };
    let new_action: Action = match serde_json::from_value(action_val.clone()) {
        Ok(a) => a,
        Err(e) => return CallToolResult::error(format!("Ungültiges Action-Format: {}", e)),
    };

    let (target_path, mut chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    if index >= chapter.actions.len() {
        return CallToolResult::error(format!(
            "Index {} außerhalb des Bereichs (Kapitel hat {} Aktionen).",
            index,
            chapter.actions.len()
        ));
    }

    chapter.actions[index] = new_action;
    if let Err(e) = write_chapter_at(&target_path, &chapter) {
        return e;
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "index": index,
        "total_actions": chapter.actions.len(),
        "validation": quick_validation_summary(&chapter)
    }))
}

pub(super) fn tool_delete_actions(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let start_index = match args.get("start_index").and_then(|v| v.as_u64()) {
        Some(i) => i as usize,
        None => return CallToolResult::error("Fehlender Parameter: 'start_index'"),
    };
    let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    if count == 0 {
        return CallToolResult::error("'count' muss mindestens 1 sein.");
    }

    let (target_path, mut chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    let end_index = match start_index.checked_add(count) {
        Some(e) if start_index < chapter.actions.len() && e <= chapter.actions.len() => e,
        _ => {
            return CallToolResult::error(format!(
                "Bereich {}..+{} liegt außerhalb des Kapitels ({} Aktionen).",
                start_index,
                count,
                chapter.actions.len()
            ));
        }
    };

    chapter.actions.drain(start_index..end_index);
    if let Err(e) = write_chapter_at(&target_path, &chapter) {
        return e;
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "deleted_count": count,
        "total_actions": chapter.actions.len(),
        "validation": quick_validation_summary(&chapter)
    }))
}

pub(super) fn tool_replace_actions(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let start_index = match args.get("start_index").and_then(|v| v.as_u64()) {
        Some(i) => i as usize,
        None => return CallToolResult::error("Fehlender Parameter: 'start_index'"),
    };
    let delete_count = match args.get("delete_count").and_then(|v| v.as_u64()) {
        Some(i) => i as usize,
        None => return CallToolResult::error("Fehlender Parameter: 'delete_count'"),
    };
    let actions_val = match args.get("actions") {
        Some(a) => a,
        None => return CallToolResult::error("Fehlender Parameter: 'actions'"),
    };
    let new_actions: Vec<Action> = match serde_json::from_value(actions_val.clone()) {
        Ok(a) => a,
        Err(e) => return CallToolResult::error(format!("Ungültiges Actions-Format: {}", e)),
    };

    let (target_path, mut chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    let end_index = match start_index.checked_add(delete_count) {
        Some(e) if start_index <= chapter.actions.len() && e <= chapter.actions.len() => e,
        _ => {
            return CallToolResult::error(format!(
                "Bereich {}..+{} liegt außerhalb des Kapitels ({} Aktionen).",
                start_index,
                delete_count,
                chapter.actions.len()
            ));
        }
    };

    let inserted_count = new_actions.len();
    chapter.actions.splice(start_index..end_index, new_actions);
    if let Err(e) = write_chapter_at(&target_path, &chapter) {
        return e;
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "deleted_count": delete_count,
        "inserted_count": inserted_count,
        "total_actions": chapter.actions.len(),
        "validation": quick_validation_summary(&chapter)
    }))
}

#[derive(Serialize)]
struct StoryGraph {
    title: String,
    total_actions: usize,
    labels: Vec<StoryLabelEntry>,
    nodes: Vec<StoryNode>,
    unreachable_action_indices: Vec<usize>,
    endings: Vec<StoryEnding>,
    validation_summary: Value,
}

pub(super) fn tool_get_story_graph(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let (_, chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    let analysis = analyze_story_graph(&chapter);
    let graph = StoryGraph {
        title: analysis.title,
        total_actions: analysis.total_actions,
        labels: analysis.labels,
        nodes: analysis.nodes,
        unreachable_action_indices: analysis.unreachable_action_indices,
        endings: analysis.endings,
        validation_summary: quick_validation_summary(&chapter),
    };
    CallToolResult::json(&graph)
}

pub(super) fn tool_get_production_plan(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) if !p.trim().is_empty() => p,
        _ => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let project_path_str = args
        .get("project_path")
        .and_then(|v| v.as_str())
        .unwrap_or("project.json");
    let only_missing_voices = args
        .get("only_missing_voices")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let (target_path, chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let project = match resolve_workspace_path(project_path_str) {
        Ok(proj_abs) if proj_abs.exists() => ProjectManifest::load_from(&proj_abs),
        Ok(_) => None,
        Err(e) => return CallToolResult::error(e),
    };

    let chapter_slug = target_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("chapter");
    let mut plan = build_production_plan(
        &chapter,
        chapter_slug,
        Some(Path::new(".")),
        project.as_ref(),
    );

    let ready_for_bind_voice_lines: Vec<Value> = plan
        .voice_lines
        .iter()
        .filter(|line| line.needs_voice)
        .map(|line| {
            json!({
                "action_index": line.action_index,
                "audio_path": line.suggested_filename
            })
        })
        .collect();

    if only_missing_voices {
        plan.voice_lines.retain(|line| line.needs_voice);
    }

    CallToolResult::json(&json!({
        "path": path_str,
        "chapter_title": plan.chapter_title,
        "total_dialogues": plan.total_dialogues,
        "voiced_dialogues": plan.voiced_dialogues,
        "missing_voice_count": plan.missing_voice_count,
        "voice_lines": plan.voice_lines,
        "missing_assets": plan.missing_assets,
        "ready_for_bind_voice_lines": ready_for_bind_voice_lines
    }))
}
