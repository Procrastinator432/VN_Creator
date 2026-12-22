use crate::mcp::protocol::CallToolResult;
use crate::mcp::resolve_workspace_path;
use crate::models::{Action, Chapter, ProjectManifest};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

fn copy_rel_file(src: &Path, root: &Path, output_dir: &Path) -> Result<(String, u64), String> {
    let rel = src
        .strip_prefix(root)
        .map_err(|_| format!("Pfad '{}' liegt außerhalb des Projekt-Roots.", src.display()))?;
    let dst = output_dir.join(rel);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Konnte Zielordner '{}' nicht erstellen: {}", parent.display(), e))?;
    }
    let bytes = fs::copy(src, &dst)
        .map_err(|e| format!("Konnte '{}' nicht nach '{}' kopieren: {}", src.display(), dst.display(), e))?;
    Ok((rel.to_string_lossy().replace('\\', "/"), bytes))
}

#[derive(Debug, Clone)]
pub struct BundleExportOptions {
    pub output_dir: String,
    pub entry_chapter: Option<String>,
    pub project_path: String,
    pub include_project: bool,
    pub include_executable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BundleExportReport {
    pub output_dir: String,
    pub entry_chapter: String,
    pub chapters_copied: Vec<String>,
    pub assets_copied: Vec<String>,
    pub missing_assets: Vec<String>,
    pub executable_copied: bool,
    pub total_bytes: u64,
}

pub fn export_bundle(opts: &BundleExportOptions) -> Result<BundleExportReport, String> {
    if opts.output_dir.trim().is_empty() {
        return Err("Fehlender Parameter: 'output_dir'".to_string());
    }

    let root_clean = resolve_workspace_path(".")?;
    let output_dir = resolve_workspace_path(&opts.output_dir)?;
    if output_dir == root_clean {
        return Err("Export direkt in das Projekt-Root-Verzeichnis ist nicht erlaubt.".to_string());
    }

    let project_abs = resolve_workspace_path(&opts.project_path)?;
    let project = if project_abs.exists() {
        ProjectManifest::load_from(&project_abs)
    } else {
        None
    };

    let entry_str = opts
        .entry_chapter
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| project.as_ref().and_then(|p| p.start_chapter.clone()))
        .ok_or_else(|| {
            "Kein 'entry_chapter' angegeben und kein 'start_chapter' in project.json gefunden."
                .to_string()
        })?;

    let entry_abs = resolve_workspace_path(&entry_str)?;
    if !entry_abs.exists() {
        return Err(format!("Startkapitel '{}' nicht gefunden.", entry_str));
    }

    fs::create_dir_all(&output_dir)
        .map_err(|e| format!("Konnte Export-Ordner '{}' nicht anlegen: {}", opts.output_dir, e))?;

    let mut total_bytes: u64 = 0;
    let mut chapters_copied: Vec<String> = Vec::new();
    let mut referenced_assets: HashSet<String> = HashSet::new();
    let mut visited_chapters: HashSet<PathBuf> = HashSet::new();
    let mut queue: VecDeque<PathBuf> = VecDeque::new();
    queue.push_back(entry_abs.clone());

    if let Some(proj) = &project {
        if let Some(theme) = &proj.default_theme
            && let Some(frame) = theme.character_frame_image.as_deref().filter(|s| !s.trim().is_empty())
        {
            referenced_assets.insert(frame.to_string());
        }
        for ch in &proj.characters {
            if let Some(ds) = ch.default_sprite.as_deref().filter(|s| !s.trim().is_empty()) {
                referenced_assets.insert(ds.to_string());
            }
            for sprite in ch.expressions.values() {
                if !sprite.trim().is_empty() {
                    referenced_assets.insert(sprite.clone());
                }
            }
        }
    }

    while let Some(ch_abs) = queue.pop_front() {
        if !visited_chapters.insert(ch_abs.clone()) {
            continue;
        }
        let content = fs::read_to_string(&ch_abs)
            .map_err(|e| format!("Konnte Kapitel '{}' nicht lesen: {}", ch_abs.display(), e))?;
        let chapter: Chapter = serde_json::from_str(&content)
            .map_err(|e| format!("Fehler beim Parsen von '{}': {}", ch_abs.display(), e))?;

        if let Some(theme) = &chapter.theme
            && let Some(frame) = theme.character_frame_image.as_deref().filter(|s| !s.trim().is_empty())
        {
            referenced_assets.insert(frame.to_string());
        }

        for act in &chapter.actions {
            match act {
                Action::SetBackground { image_path, .. } if !image_path.trim().is_empty() => {
                    referenced_assets.insert(image_path.clone());
                }
                Action::ShowCharacter { character_id, image_path, expression, .. } => {
                    let resolved = project
                        .as_ref()
                        .map(|p| p.resolve_character_sprite(character_id, image_path, expression.as_deref()))
                        .unwrap_or_else(|| image_path.clone());
                    if !resolved.trim().is_empty() {
                        referenced_assets.insert(resolved);
                    }
                }
                Action::Dialogue { audio_path: Some(audio), .. } if !audio.trim().is_empty() => {
                    referenced_assets.insert(audio.clone());
                }
                Action::PlayMusic { audio_path } | Action::PlaySound { audio_path }
                    if !audio_path.trim().is_empty() =>
                {
                    referenced_assets.insert(audio_path.clone());
                }
                Action::LoadChapter { chapter_path } if !chapter_path.trim().is_empty() => {
                    match resolve_workspace_path(chapter_path) {
                        Ok(next_abs) if next_abs.exists() => queue.push_back(next_abs),
                        Ok(_) => {}
                        Err(e) => return Err(e),
                    }
                }
                _ => {}
            }
        }

        let (rel, bytes) = copy_rel_file(&ch_abs, &root_clean, &output_dir)?;
        chapters_copied.push(rel);
        total_bytes += bytes;
    }

    if opts.include_project && project_abs.exists() {
        let (_, bytes) = copy_rel_file(&project_abs, &root_clean, &output_dir)?;
        total_bytes += bytes;
    }

    let mut sorted_assets: Vec<String> = referenced_assets.into_iter().collect();
    sorted_assets.sort();
    let mut assets_copied = Vec::new();
    let mut missing_assets = Vec::new();
    for asset in sorted_assets {
        match resolve_workspace_path(&asset) {
            Ok(asset_abs) if asset_abs.exists() && asset_abs.is_file() => {
                let (rel, bytes) = copy_rel_file(&asset_abs, &root_clean, &output_dir)?;
                assets_copied.push(rel);
                total_bytes += bytes;
            }
            _ => missing_assets.push(asset),
        }
    }

    let mut executable_copied = false;
    if opts.include_executable
        && let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_name) = exe_path.file_name()
    {
        let dst = output_dir.join(exe_name);
        if let Ok(bytes) = fs::copy(&exe_path, &dst) {
            executable_copied = true;
            total_bytes += bytes;
        }
    }

    Ok(BundleExportReport {
        output_dir: opts.output_dir.clone(),
        entry_chapter: entry_str,
        chapters_copied,
        assets_copied,
        missing_assets,
        executable_copied,
        total_bytes,
    })
}

pub(super) fn tool_export_bundle(args: &Value) -> CallToolResult {
    let output_dir = match args.get("output_dir").and_then(|v| v.as_str()) {
        Some(p) if !p.trim().is_empty() => p.to_string(),
        _ => return CallToolResult::error("Fehlender Parameter: 'output_dir'"),
    };
    let opts = BundleExportOptions {
        output_dir,
        entry_chapter: args
            .get("entry_chapter")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string),
        project_path: args
            .get("project_path")
            .and_then(|v| v.as_str())
            .unwrap_or("project.json")
            .to_string(),
        include_project: args.get("include_project").and_then(|v| v.as_bool()).unwrap_or(true),
        include_executable: args.get("include_executable").and_then(|v| v.as_bool()).unwrap_or(false),
    };

    match export_bundle(&opts) {
        Ok(report) => CallToolResult::json(&json!({
            "success": true,
            "output_dir": report.output_dir,
            "entry_chapter": report.entry_chapter,
            "chapters_copied": report.chapters_copied,
            "assets_copied": report.assets_copied,
            "missing_assets": report.missing_assets,
            "executable_copied": report.executable_copied,
            "total_bytes": report.total_bytes
        })),
        Err(e) => CallToolResult::error(e),
    }
}

