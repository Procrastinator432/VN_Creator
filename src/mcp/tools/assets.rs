use super::{quick_validation_summary, read_chapter_at, write_chapter_at};
use crate::mcp::protocol::CallToolResult;
use crate::mcp::resolve_workspace_path;
use crate::models::Action;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tiff", "tga"];
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac"];
#[derive(Serialize)]
pub(super) struct AssetInventory {
    pub(super) backgrounds: Vec<String>,
    pub(super) characters: Vec<String>,
    pub(super) frames: Vec<String>,
    pub(super) music: Vec<String>,
    pub(super) voices: Vec<String>,
    pub(super) sfx: Vec<String>,
    pub(super) other: Vec<String>,
    pub(super) total_count: usize,
}

pub(super) fn tool_list_assets(args: &Value) -> CallToolResult {
    let base_dir_str = args.get("base_dir").and_then(|v| v.as_str()).unwrap_or(".");
    let category = args.get("category").and_then(|v| v.as_str()).unwrap_or("all");

    let base_dir = match resolve_workspace_path(base_dir_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    let assets_dir = base_dir.join("assets");
    if !assets_dir.exists() {
        return CallToolResult::json(&json!({
            "status": "warning",
            "message": "Ordner 'assets' existiert noch nicht im Arbeitsverzeichnis.",
            "assets": []
        }));
    }

    let mut inventory = AssetInventory {
        backgrounds: Vec::new(),
        characters: Vec::new(),
        frames: Vec::new(),
        music: Vec::new(),
        voices: Vec::new(),
        sfx: Vec::new(),
        other: Vec::new(),
        total_count: 0,
    };

    scan_asset_files(&assets_dir, Some(&base_dir), &mut inventory);

    match category {
        "backgrounds" => CallToolResult::json(&json!({ "backgrounds": inventory.backgrounds })),
        "characters" => CallToolResult::json(&json!({ "characters": inventory.characters })),
        "frames" => CallToolResult::json(&json!({ "frames": inventory.frames })),
        "music" => CallToolResult::json(&json!({ "music": inventory.music })),
        "voices" => CallToolResult::json(&json!({ "voices": inventory.voices })),
        "sfx" => CallToolResult::json(&json!({ "sfx": inventory.sfx })),
        _ => CallToolResult::json(&inventory),
    }
}

pub(super) fn scan_asset_files(current: &Path, display_root: Option<&Path>, inv: &mut AssetInventory) {
    let entries = match fs::read_dir(current) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_asset_files(&path, display_root, inv);
        } else if path.is_file() {
            let shown_path = display_root
                .and_then(|root| path.strip_prefix(root).ok())
                .unwrap_or(&path);
            let rel = shown_path.to_string_lossy().replace('\\', "/");
            let dir_lower = shown_path
                .parent()
                .map(|p| format!("/{}/", p.to_string_lossy().replace('\\', "/").to_lowercase()))
                .unwrap_or_default();
            inv.total_count += 1;

            if dir_lower.contains("/frame") || dir_lower.contains("/rahmen") {
                inv.frames.push(rel);
            } else if dir_lower.contains("/background") || dir_lower.contains("/hintergrund") {
                inv.backgrounds.push(rel);
            } else if dir_lower.contains("/character") || dir_lower.contains("/charakter") || dir_lower.contains("/sprites") {
                inv.characters.push(rel);
            } else if dir_lower.contains("/music") || dir_lower.contains("/musik") || dir_lower.contains("/bgm") {
                inv.music.push(rel);
            } else if dir_lower.contains("/voice") || dir_lower.contains("/stimme") {
                inv.voices.push(rel);
            } else if dir_lower.contains("/sfx") || dir_lower.contains("/sounds") {
                inv.sfx.push(rel);
            } else {
                inv.other.push(rel);
            }
        }
    }
}

pub(super) fn tool_import_asset(args: &Value) -> CallToolResult {
    let source_str = match args.get("source_path").and_then(|v| v.as_str()) {
        Some(s) => s,
        None => return CallToolResult::error("Fehlender Parameter: 'source_path'"),
    };
    let category = match args.get("category").and_then(|v| v.as_str()) {
        Some(c) => c,
        None => return CallToolResult::error("Fehlender Parameter: 'category'"),
    };
    let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);

    let (target_folder_rel, allowed_exts) = match category {
        "backgrounds" => ("assets/pictures/backgrounds", IMAGE_EXTENSIONS),
        "characters" => ("assets/pictures/characters", IMAGE_EXTENSIONS),
        "frames" => ("assets/pictures/frames", IMAGE_EXTENSIONS),
        "music" => ("assets/audio/music", AUDIO_EXTENSIONS),
        "voices" => ("assets/audio/voices", AUDIO_EXTENSIONS),
        "sfx" => ("assets/audio/sfx", AUDIO_EXTENSIONS),
        other => {
            return CallToolResult::error(format!("Unbekannte Asset-Kategorie: '{}'", other));
        }
    };

    let source_path = match resolve_workspace_path(source_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if !source_path.exists() || !source_path.is_file() {
        return CallToolResult::error(format!("Quelldatei '{}' existiert nicht oder ist keine Datei.", source_str));
    }

    let src_ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if !allowed_exts.contains(&src_ext.as_str()) {
        return CallToolResult::error(format!(
            "Dateiendung '.{}' ist für Kategorie '{}' nicht erlaubt (erlaubt: {}).",
            src_ext,
            category,
            allowed_exts.join(", ")
        ));
    }

    let chosen_name = match args.get("target_name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        Some(custom) => {
            let trimmed = custom.trim();
            if trimmed.contains('/')
                || trimmed.contains('\\')
                || trimmed.contains("..")
                || trimmed.contains(':')
                || trimmed == "."
            {
                return CallToolResult::error(format!(
                    "Ungültiger Zieldateiname '{}': Pfadtrenner sind nicht erlaubt.",
                    custom
                ));
            }
            if let Some(ext) = Path::new(trimmed).extension().and_then(|e| e.to_str())
                && !allowed_exts.contains(&ext.to_lowercase().as_str())
            {
                return CallToolResult::error(format!(
                    "Dateiendung '.{}' in target_name ist für Kategorie '{}' nicht erlaubt.",
                    ext, category
                ));
            }
            trimmed.to_string()
        }
        None => match source_path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => return CallToolResult::error("Konnte Dateinamen der Quelldatei nicht ermitteln."),
        },
    };

    let target_dir = match resolve_workspace_path(target_folder_rel) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if let Err(e) = fs::create_dir_all(&target_dir) {
        return CallToolResult::error(format!("Konnte Zielordner nicht erstellen: {}", e));
    }

    let mut target_path = target_dir.join(&chosen_name);
    let mut final_name = chosen_name.clone();
    let mut overwritten = false;
    let src_canon = fs::canonicalize(&source_path).ok();

    if target_path.exists() {
        let same_file = src_canon.as_ref().is_some_and(|sc| {
            fs::canonicalize(&target_path).ok().as_ref() == Some(sc)
        });
        if same_file {
            overwritten = false;
        } else if overwrite {
            overwritten = true;
        } else {
            let stem = Path::new(&chosen_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("asset");
            let ext = Path::new(&chosen_name).extension().and_then(|e| e.to_str());
            let mut counter = 1usize;
            loop {
                let candidate_name = match ext {
                    Some(e) => format!("{}_{}.{}", stem, counter, e),
                    None => format!("{}_{}", stem, counter),
                };
                let candidate = target_dir.join(&candidate_name);
                if !candidate.exists() {
                    final_name = candidate_name;
                    target_path = candidate;
                    break;
                }
                counter += 1;
            }
        }
    }

    let same_file_final = src_canon.as_ref().is_some_and(|sc| {
        fs::canonicalize(&target_path).ok().as_ref() == Some(sc)
    });
    if !same_file_final
        && let Err(e) = fs::copy(&source_path, &target_path)
    {
        return CallToolResult::error(format!("Fehler beim Kopieren des Assets: {}", e));
    }

    let asset_path = format!("{}/{}", target_folder_rel, final_name);
    CallToolResult::json(&json!({
        "success": true,
        "category": category,
        "source_path": source_str,
        "asset_path": asset_path,
        "overwritten": overwritten
    }))
}

pub(super) fn tool_bind_voice_lines(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let bindings = match args.get("bindings").and_then(|v| v.as_array()) {
        Some(b) => b,
        None => return CallToolResult::error("Fehlender Parameter: 'bindings' (Array erforderlich)"),
    };

    let (target_path, mut chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    // Validate all entries before mutating the chapter
    let mut parsed_bindings: Vec<(usize, Option<String>)> = Vec::with_capacity(bindings.len());
    for entry in bindings {
        let idx = match entry.get("action_index").and_then(|v| v.as_u64()) {
            Some(i) => i as usize,
            None => return CallToolResult::error("Jedes Binding benötigt eine gültige 'action_index' Ganzzahl."),
        };
        if idx >= chapter.actions.len() {
            return CallToolResult::error(format!(
                "Binding action_index {} liegt außerhalb des Kapitels ({} Aktionen).",
                idx,
                chapter.actions.len()
            ));
        }
        if !matches!(chapter.actions[idx], Action::Dialogue { .. }) {
            return CallToolResult::error(format!(
                "Aktion #{} ist keine Dialogue-Aktion und kann keine Voice-Line erhalten.",
                idx
            ));
        }
        let audio_opt = entry
            .get("audio_path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.replace('\\', "/"));
        parsed_bindings.push((idx, audio_opt));
    }

    let mut missing_files = Vec::new();
    let updated_count = parsed_bindings.len();
    for (idx, audio_opt) in parsed_bindings {
        if let Some(ref audio) = audio_opt {
            let exists = resolve_workspace_path(audio).map(|p| p.exists()).unwrap_or(false);
            if !exists {
                missing_files.push(audio.clone());
            }
        }
        if let Action::Dialogue { audio_path, .. } = &mut chapter.actions[idx] {
            *audio_path = audio_opt;
        }
    }

    if let Err(e) = write_chapter_at(&target_path, &chapter) {
        return e;
    }

    CallToolResult::json(&json!({
        "success": true,
        "path": path_str,
        "updated_count": updated_count,
        "missing_files": missing_files,
        "validation": quick_validation_summary(&chapter)
    }))
}

