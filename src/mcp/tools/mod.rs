mod assets;
mod chapters;
mod export;
mod project;
mod schemas;
#[cfg(test)]
mod tests;

use crate::mcp::protocol::CallToolResult;
use crate::mcp::resolve_workspace_path;
use crate::mcp::validation::validate_chapter_data_with_project;
use crate::models::{Chapter, ProjectManifest};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub use export::{export_bundle, BundleExportOptions, BundleExportReport};
pub use schemas::get_tool_definitions;

pub fn handle_tool_call(name: &str, arguments: &Value) -> CallToolResult {
    match name {
        "list_chapters" => chapters::tool_list_chapters(arguments),
        "read_chapter" => chapters::tool_read_chapter(arguments),
        "create_chapter" => chapters::tool_create_chapter(arguments),
        "save_chapter" => chapters::tool_save_chapter(arguments),
        "add_actions" => chapters::tool_add_actions(arguments),
        "validate_chapter" => chapters::tool_validate_chapter(arguments),
        "list_assets" => assets::tool_list_assets(arguments),
        "launch_player" => project::tool_launch_player(arguments),
        "launch_editor" => project::tool_launch_editor(arguments),
        "get_settings" => project::tool_get_settings(arguments),
        "update_action" => chapters::tool_update_action(arguments),
        "delete_actions" => chapters::tool_delete_actions(arguments),
        "replace_actions" => chapters::tool_replace_actions(arguments),
        "get_story_graph" => chapters::tool_get_story_graph(arguments),
        "get_project" => project::tool_get_project(arguments),
        "save_project" => project::tool_save_project(arguments),
        "upsert_character" => project::tool_upsert_character(arguments),
        "import_asset" => assets::tool_import_asset(arguments),
        "bind_voice_lines" => assets::tool_bind_voice_lines(arguments),
        "export_bundle" => export::tool_export_bundle(arguments),
        "get_production_plan" => chapters::tool_get_production_plan(arguments),
        unknown => CallToolResult::error(format!("Unbekanntes Tool: '{}'", unknown)),
    }
}

pub(super) fn read_chapter_at(path_str: &str) -> Result<(PathBuf, Chapter), CallToolResult> {
    let target_path = resolve_workspace_path(path_str).map_err(CallToolResult::error)?;
    if !target_path.exists() {
        return Err(CallToolResult::error(format!(
            "Kapiteldatei '{}' nicht gefunden.",
            path_str
        )));
    }
    let content = fs::read_to_string(&target_path)
        .map_err(|e| CallToolResult::error(format!("Fehler beim Lesen von '{}': {}", path_str, e)))?;
    let chapter: Chapter = serde_json::from_str(&content)
        .map_err(|e| CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", path_str, e)))?;
    Ok((target_path, chapter))
}

pub(super) fn write_chapter_at(target_path: &Path, chapter: &Chapter) -> Result<(), CallToolResult> {
    let json_str = serde_json::to_string_pretty(chapter)
        .map_err(|e| CallToolResult::error(format!("Serialisierungsfehler: {}", e)))?;
    fs::write(target_path, json_str).map_err(|e| {
        CallToolResult::error(format!(
            "Fehler beim Schreiben von '{}': {}",
            target_path.display(),
            e
        ))
    })
}

pub(super) fn quick_validation_summary(chapter: &Chapter) -> Value {
    let project = ProjectManifest::load_default();
    let res = validate_chapter_data_with_project(chapter, Some(Path::new(".")), project.as_ref());
    json!({
        "valid": res.valid,
        "errors_count": res.errors_count,
        "warnings_count": res.warnings_count
    })
}
