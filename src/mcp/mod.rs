pub mod protocol;
pub mod tools;
pub mod validation;

use protocol::{
    JsonRpcRequest, JsonRpcResponse, PromptArgument, PromptDefinition, ResourceContent,
    ResourceDefinition,
};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Component, Path, PathBuf};

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str()
            && let Some(stripped) = s.strip_prefix(r"\\?\")
            && !stripped.starts_with(r"UNC\")
        {
            return PathBuf::from(stripped);
        }
    }
    path
}

fn normalize_lexical(path: &Path) -> Result<PathBuf, String> {
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(format!(
                        "Ungültiger Pfad (überschreitet Verzeichnisgrenze): '{}'",
                        path.display()
                    ));
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Ok(normalized)
}

pub fn resolve_workspace_path(raw_path: &str) -> Result<PathBuf, String> {
    if raw_path.trim().is_empty() {
        return Err("Pfad darf nicht leer sein.".to_string());
    }

    let cwd = std::env::current_dir()
        .map_err(|e| format!("Konnte Arbeitsverzeichnis nicht ermitteln: {}", e))?;
    let root = fs::canonicalize(&cwd)
        .map_err(|e| format!("Konnte Arbeitsverzeichnis nicht auflösen: {}", e))?;

    let raw = Path::new(raw_path);
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        cwd.join(raw)
    };
    let normalized = normalize_lexical(&joined)?;

    let mut ancestor = normalized.as_path();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !ancestor.exists() {
        if let Some(name) = ancestor.file_name() {
            tail.push(name.to_os_string());
        } else {
            return Err(format!(
                "Zugriff verweigert: Pfad '{}' liegt außerhalb des Projektverzeichnisses.",
                raw_path
            ));
        }
        ancestor = match ancestor.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => {
                return Err(format!(
                    "Zugriff verweigert: Pfad '{}' liegt außerhalb des Projektverzeichnisses.",
                    raw_path
                ));
            }
        };
    }

    let mut resolved = fs::canonicalize(ancestor)
        .map_err(|e| format!("Pfad '{}' konnte nicht aufgelöst werden: {}", raw_path, e))?;
    if !resolved.starts_with(&root) {
        return Err(format!(
            "Zugriff verweigert: Pfad '{}' liegt außerhalb des Projektverzeichnisses.",
            raw_path
        ));
    }

    for part in tail.into_iter().rev() {
        resolved.push(part);
    }

    if !resolved.starts_with(&root) {
        return Err(format!(
            "Zugriff verweigert: Pfad '{}' liegt außerhalb des Projektverzeichnisses.",
            raw_path
        ));
    }

    Ok(strip_verbatim_prefix(resolved))
}

pub fn run_mcp_server() -> io::Result<()> {
    eprintln!("[MCP] VN_Creator MCP-Server gestartet (stdio). Warten auf Anfragen...");
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[MCP] Fehler beim Lesen von stdin: {}", e);
                break;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[MCP] Fehlerhaftes JSON-RPC: {}", e);
                let err_resp = JsonRpcResponse::error(
                    None,
                    -32700,
                    format!("JSON-RPC Parse Error: {}", e),
                    None,
                );
                let out = serde_json::to_string(&err_resp)?;
                writeln!(stdout, "{}", out)?;
                stdout.flush()?;
                continue;
            }
        };

        // If request has no id, it is a notification -> do not respond!
        let is_notification = req.id.is_none();

        if let Some(resp) = handle_request(&req)
            && !is_notification {
                let out = serde_json::to_string(&resp)?;
                writeln!(stdout, "{}", out)?;
                stdout.flush()?;
            }
    }

    eprintln!("[MCP] VN_Creator MCP-Server beendet.");
    Ok(())
}

fn handle_request(req: &JsonRpcRequest) -> Option<JsonRpcResponse> {
    let method = req.method.as_str();
    let id = req.id.clone();
    let params = req.params.clone().unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let result = json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {},
                    "resources": {},
                    "prompts": {}
                },
                "serverInfo": {
                    "name": "vn-creator",
                    "version": env!("CARGO_PKG_VERSION")
                }
            });
            Some(JsonRpcResponse::success(id, result))
        }

        "notifications/initialized" | "initialized" => {
            eprintln!("[MCP] Client hat Initialisierung bestätigt.");
            None
        }

        "ping" => Some(JsonRpcResponse::success(id, json!({}))),

        "tools/list" => {
            let tool_defs = tools::get_tool_definitions();
            Some(JsonRpcResponse::success(id, json!({ "tools": tool_defs })))
        }

        "tools/call" => {
            let name = match params.get("name").and_then(|v| v.as_str()) {
                Some(n) => n,
                None => {
                    return Some(JsonRpcResponse::error(
                        id,
                        -32602,
                        "Ungültige Parameter: 'name' erforderlich",
                        None,
                    ))
                }
            };

            let args = params.get("arguments").cloned().unwrap_or(Value::Null);
            let result = tools::handle_tool_call(name, &args);
            Some(JsonRpcResponse::success(
                id,
                serde_json::to_value(result).unwrap_or(Value::Null),
            ))
        }

        "resources/list" => {
            let resources = list_chapter_resources();
            Some(JsonRpcResponse::success(id, json!({ "resources": resources })))
        }

        "resources/read" => {
            let uri = match params.get("uri").and_then(|v| v.as_str()) {
                Some(u) => u,
                None => {
                    return Some(JsonRpcResponse::error(
                        id,
                        -32602,
                        "Ungültige Parameter: 'uri' erforderlich",
                        None,
                    ))
                }
            };

            match read_chapter_resource(uri) {
                Ok(content) => Some(JsonRpcResponse::success(id, json!({ "contents": [content] }))),
                Err(err_msg) => Some(JsonRpcResponse::error(id, -32000, err_msg, None)),
            }
        }

        "prompts/list" => {
            let prompts = get_prompt_definitions();
            Some(JsonRpcResponse::success(id, json!({ "prompts": prompts })))
        }

        "prompts/get" => {
            let name = match params.get("name").and_then(|v| v.as_str()) {
                Some(n) => n,
                None => {
                    return Some(JsonRpcResponse::error(
                        id,
                        -32602,
                        "Ungültige Parameter: 'name' erforderlich",
                        None,
                    ))
                }
            };

            match get_prompt_messages(name, &params.get("arguments").cloned().unwrap_or(Value::Null)) {
                Some(resp) => Some(JsonRpcResponse::success(id, resp)),
                None => Some(JsonRpcResponse::error(
                    id,
                    -32601,
                    format!("Unbekannter Prompt: '{}'", name),
                    None,
                )),
            }
        }

        unknown => {
            eprintln!("[MCP] Unbekannte Methode: {}", unknown);
            Some(JsonRpcResponse::error(
                id,
                -32601,
                format!("Methode nicht gefunden: '{}'", unknown),
                None,
            ))
        }
    }
}

fn list_chapter_resources() -> Vec<ResourceDefinition> {
    let mut resources = Vec::new();
    let current_dir = Path::new(".");
    let project_path = current_dir.join("project.json");
    if project_path.exists() {
        resources.push(ResourceDefinition {
            uri: "vn://project/project.json".to_string(),
            name: "project.json".to_string(),
            description: Some("Visual Novel Projekt-Manifest (Charaktere, Ausdrücke, Kapitel)".to_string()),
            mime_type: Some("application/json".to_string()),
        });
    }
    scan_chapter_resources(current_dir, current_dir, &mut resources);
    resources.sort_by(|a, b| a.uri.cmp(&b.uri));
    resources
}

fn scan_chapter_resources(base: &Path, dir: &Path, resources: &mut Vec<ResourceDefinition>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.starts_with('.') || name == "target" || name == "assets" {
                    continue;
                }
                scan_chapter_resources(base, &path, resources);
            } else if path.extension().and_then(|s| s.to_str()) == Some("json") {
                let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if file_name == "settings.json" || file_name == "project.json" {
                    continue;
                }
                let rel = path
                    .strip_prefix(base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                resources.push(ResourceDefinition {
                    uri: format!("vn://chapter/{}", rel),
                    name: rel.clone(),
                    description: Some(format!("Visual Novel Kapitel '{}'", rel)),
                    mime_type: Some("application/json".to_string()),
                });
            }
        }
    }
}

fn read_chapter_resource(uri: &str) -> Result<ResourceContent, String> {
    let file_name = if let Some(rest) = uri.strip_prefix("vn://chapter/") {
        rest
    } else if let Some(rest) = uri.strip_prefix("vn://project/") {
        rest
    } else {
        return Err(format!(
            "Ungültiges URI-Schema. Erwartet 'vn://chapter/<pfad>' oder 'vn://project/<pfad>', erhalten: '{}'",
            uri
        ));
    };

    let path = resolve_workspace_path(file_name)?;
    if !path.exists() {
        return Err(format!("Ressourcendatei '{}' nicht gefunden.", file_name));
    }

    match fs::read_to_string(&path) {
        Ok(text) => Ok(ResourceContent {
            uri: uri.to_string(),
            mime_type: Some("application/json".to_string()),
            text,
        }),
        Err(e) => Err(format!("Fehler beim Lesen von '{}': {}", file_name, e)),
    }
}

fn get_prompt_definitions() -> Vec<PromptDefinition> {
    vec![
        PromptDefinition {
            name: "create_vn_scene".to_string(),
            description: Some("Leitfaden zum Erstellen einer kohärenten Visual Novel Szene mit passenden Dialogen, Hintergründen und Charakter-Sprites.".to_string()),
            arguments: Some(vec![
                PromptArgument {
                    name: "scene_idea".to_string(),
                    description: Some("Worum geht es in der Szene? (z.B. Geheimnisvolles Treffen nach der Schule)".to_string()),
                    required: true,
                },
                PromptArgument {
                    name: "characters".to_string(),
                    description: Some("Welche Charaktere kommen vor?".to_string()),
                    required: false,
                },
            ]),
        },
        PromptDefinition {
            name: "review_and_fix_chapter".to_string(),
            description: Some("Analysiert ein Kapitel mit validate_chapter, behebt nicht existierende Labels oder fehlende Jumps und optimiert das Story-Pacing.".to_string()),
            arguments: Some(vec![
                PromptArgument {
                    name: "chapter_path".to_string(),
                    description: Some("Pfad zur Kapiteldatei (z.B. 'test_chapter.json')".to_string()),
                    required: true,
                },
            ]),
        },
        PromptDefinition {
            name: "produce_voiced_chapter".to_string(),
            description: Some("End-to-End-Produktionsleitfaden für ein vertontes Kapitel inkl. Projekt-Manifest, Charakter-Ausdrücken, Story-Graph-Prüfung, Asset-Import und Voice-Binding.".to_string()),
            arguments: Some(vec![
                PromptArgument {
                    name: "title".to_string(),
                    description: Some("Titel des Kapitels".to_string()),
                    required: true,
                },
                PromptArgument {
                    name: "chapter_path".to_string(),
                    description: Some("Zieldateipfad (z.B. 'kapitel_1.json')".to_string()),
                    required: true,
                },
                PromptArgument {
                    name: "premise".to_string(),
                    description: Some("Kurze Beschreibung der Handlung".to_string()),
                    required: false,
                },
            ]),
        },
    ]
}

fn get_prompt_messages(name: &str, args: &Value) -> Option<Value> {
    match name {
        "create_vn_scene" => {
            let idea = args.get("scene_idea").and_then(|v| v.as_str()).unwrap_or("Eine neue Szene");
            let chars = args.get("characters").and_then(|v| v.as_str()).unwrap_or("Protagonist und ein Begleiter");
            Some(json!({
                "description": "Erstelle eine Visual Novel Szene",
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Erstelle eine Visual Novel Szene für VN_Creator mit folgender Idee:\n\nIdee: {}\nCharaktere: {}\n\nBeachte:\n1. Rufe 'get_project' und 'list_assets' auf, um registrierte Charaktere/Ausdrücke und Medien zu kennen.\n2. Lege fehlende Charaktere (inkl. 'expressions') bei Bedarf mit 'upsert_character' an.\n3. Strukturiere die Szene mit SetBackground, ShowCharacter (gerne mit 'expression'), Dialogue, Choice und ggf. LoadChapter.\n4. Prüfe Verzweigungen mit 'get_story_graph' und validiere mit 'validate_chapter'.\n5. Verknüpfe erzeugte Sprachaufnahmen gesammelt per 'bind_voice_lines'.",
                                idea, chars
                            )
                        }
                    }
                ]
            }))
        }
        "review_and_fix_chapter" => {
            let path = args.get("chapter_path").and_then(|v| v.as_str()).unwrap_or("test_chapter.json");
            Some(json!({
                "description": "Kapitel analysieren und Fehler beheben",
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Bitte überprüfe das Kapitel '{}':\n1. Rufe 'validate_chapter' und 'get_story_graph' für '{}' auf.\n2. Analysiere Fehler bei Sprüngen/Choices, unbenutzten Labels oder unerreichbaren Aktionen.\n3. Korrigiere gezielt mit 'update_action', 'replace_actions' oder 'delete_actions' (statt das ganze Kapitel neu zu schreiben).",
                                path, path
                            )
                        }
                    }
                ]
            }))
        }
        "produce_voiced_chapter" => {
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Neues Kapitel");
            let path = args.get("chapter_path").and_then(|v| v.as_str()).unwrap_or("kapitel_1.json");
            let premise = args.get("premise").and_then(|v| v.as_str()).unwrap_or("Eine atmosphärische Geschichte.");
            Some(json!({
                "description": "Vollständiges vertontes Kapitel produzieren",
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Produziere ein vollständig vertontes Kapitel '{}' (Datei: '{}').\nPrämisse: {}\n\nWorkflow:\n1. 'get_project' prüfen und Charaktere inkl. 'expressions' & 'voice_profile' via 'upsert_character' pflegen.\n2. Bestehende Medien mit 'list_assets' abrufen; neue Dateien über 'import_asset' sauber nach assets/ kopieren.\n3. Kapitel per 'create_chapter' anlegen und Szenen schrittweise mit 'add_actions' / 'update_action' ausbauen.\n4. Verzweigungen mit 'get_story_graph' und Fehler/Assets mit 'validate_chapter' prüfen.\n5. Mit 'get_production_plan' (only_missing_voices: true) alle offenen Voicelines inkl. 'voice_profile' & 'ready_for_bind_voice_lines' abrufen, Audios erzeugen (z.B. ComfyUI TTS) und gesammelt via 'bind_voice_lines' verknüpfen.\n6. Ergebnis mit 'launch_player' testen.",
                                title, path, premise
                            )
                        }
                    }
                ]
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_initialize() {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "initialize".to_string(),
            params: Some(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {}
            })),
        };

        let resp = handle_request(&req).expect("Expected response");
        assert_eq!(resp.jsonrpc, "2.0");
        assert_eq!(resp.id, Some(json!(1)));
        assert!(resp.error.is_none());

        let res = resp.result.expect("Expected result");
        assert_eq!(res["serverInfo"]["name"], "vn-creator");
        assert!(res["capabilities"]["tools"].is_object());
    }

    #[test]
    fn test_mcp_tools_list() {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/list".to_string(),
            params: None,
        };

        let resp = handle_request(&req).expect("Expected response");
        let res = resp.result.expect("Expected result");
        let tools = res["tools"].as_array().expect("Tools must be an array");
        assert_eq!(tools.len(), 21);

        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        for expected in [
            "list_chapters",
            "read_chapter",
            "create_chapter",
            "save_chapter",
            "add_actions",
            "validate_chapter",
            "list_assets",
            "launch_player",
            "launch_editor",
            "get_settings",
            "update_action",
            "delete_actions",
            "replace_actions",
            "get_story_graph",
            "get_project",
            "save_project",
            "upsert_character",
            "import_asset",
            "bind_voice_lines",
            "export_bundle",
            "get_production_plan",
        ] {
            assert!(names.contains(&expected), "missing tool {}", expected);
        }
    }

    #[test]
    fn test_mcp_validate_existing_chapter() {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "validate_chapter",
                "arguments": {
                    "path": "test_chapter.json"
                }
            })),
        };

        let resp = handle_request(&req).expect("Expected response");
        let res = resp.result.expect("Expected result");
        assert_eq!(res["isError"], false);
        let text = res["content"][0]["text"].as_str().expect("text content");
        let val: Value = serde_json::from_str(text).expect("Valid json text");
        assert_eq!(val["valid"], true);
        assert_eq!(val["errors_count"], 0);
    }

    #[test]
    fn test_mcp_read_chapter() {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "read_chapter",
                "arguments": {
                    "path": "test_chapter.json",
                    "outline_only": true
                }
            })),
        };

        let resp = handle_request(&req).expect("Expected response");
        let res = resp.result.expect("Expected result");
        assert_eq!(res["isError"], false);
        let text = res["content"][0]["text"].as_str().expect("text content");
        let val: Value = serde_json::from_str(text).expect("Valid json text");
        assert_eq!(val["title"], "Kapitel 1: Das Treffen");
        assert!(val["outline"].as_array().is_some());
    }

    #[test]
    fn test_mcp_prompts_list() {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(5)),
            method: "prompts/list".to_string(),
            params: None,
        };

        let resp = handle_request(&req).expect("Expected response");
        let res = resp.result.expect("Expected result");
        let prompts = res["prompts"].as_array().expect("Prompts must be an array");
        assert_eq!(prompts.len(), 3);
    }

    #[test]
    fn test_resolve_workspace_path_blocks_escape() {
        assert!(resolve_workspace_path("test_chapter.json").is_ok());
        assert!(resolve_workspace_path("../outside_file.json").is_err());
        assert!(resolve_workspace_path("../../secret.json").is_err());

        let outside_abs = std::env::temp_dir().join("outside_vn_creator.json");
        assert!(resolve_workspace_path(outside_abs.to_str().unwrap()).is_err());
    }

    #[test]
    fn test_path_traversal_rejected_in_resource() {
        let res = read_chapter_resource("vn://chapter/../Cargo.toml");
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("außerhalb des Projektverzeichnisses"));

        let proj_res = read_chapter_resource("vn://project/../Cargo.toml");
        assert!(proj_res.is_err());
        assert!(proj_res.unwrap_err().contains("außerhalb des Projektverzeichnisses"));
    }

    #[test]
    fn test_mcp_ping_and_notifications() {
        let ping_req = JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(10)),
            method: "ping".to_string(),
            params: None,
        };
        let ping_resp = handle_request(&ping_req).expect("ping response");
        assert!(ping_resp.error.is_none());
        assert_eq!(ping_resp.result, Some(json!({})));

        for method in ["notifications/initialized", "initialized"] {
            let notif = JsonRpcRequest {
                jsonrpc: "2.0".to_string(),
                id: None,
                method: method.to_string(),
                params: None,
            };
            assert!(handle_request(&notif).is_none());
        }
    }

    #[test]
    fn test_mcp_unknown_method_and_missing_params() {
        let unknown = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "no/such/method".to_string(),
            params: None,
        })
        .expect("error response");
        assert_eq!(unknown.error.unwrap().code, -32601);

        for method in ["tools/call", "resources/read", "prompts/get"] {
            let resp = handle_request(&JsonRpcRequest {
                jsonrpc: "2.0".to_string(),
                id: Some(json!(2)),
                method: method.to_string(),
                params: Some(json!({})),
            })
            .expect("error response");
            assert_eq!(resp.error.unwrap().code, -32602, "method={}", method);
        }
    }

    #[test]
    fn test_mcp_resources_list_and_read_valid_and_invalid() {
        let list_resp = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "resources/list".to_string(),
            params: None,
        })
        .expect("resources/list response");
        let list_res = list_resp.result.expect("result");
        let resources = list_res["resources"].as_array().expect("resources array");
        assert!(resources.iter().any(|r| r["uri"] == "vn://chapter/test_chapter.json"));
        assert!(!resources.iter().any(|r| r["name"] == "settings.json"));

        let ok_read = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "resources/read".to_string(),
            params: Some(json!({ "uri": "vn://chapter/test_chapter.json" })),
        })
        .expect("read response");
        assert!(ok_read.error.is_none());
        let text = ok_read.result.unwrap()["contents"][0]["text"].as_str().unwrap().to_string();
        assert!(text.contains("Kapitel 1: Das Treffen"));

        for bad_uri in ["file://test_chapter.json", "vn://chapter/does_not_exist_999.json"] {
            let bad = handle_request(&JsonRpcRequest {
                jsonrpc: "2.0".to_string(),
                id: Some(json!(5)),
                method: "resources/read".to_string(),
                params: Some(json!({ "uri": bad_uri })),
            })
            .expect("error response");
            assert_eq!(bad.error.unwrap().code, -32000, "uri={}", bad_uri);
        }
    }

    #[test]
    fn test_mcp_prompts_get_valid_and_unknown() {
        let scene_resp = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(6)),
            method: "prompts/get".to_string(),
            params: Some(json!({
                "name": "create_vn_scene",
                "arguments": { "scene_idea": "Geheimnis im Regen", "characters": "Alice" }
            })),
        })
        .expect("prompt response");
        let scene_text = scene_resp.result.unwrap()["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(scene_text.contains("Geheimnis im Regen"));
        assert!(scene_text.contains("Alice"));

        let review_resp = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(7)),
            method: "prompts/get".to_string(),
            params: Some(json!({
                "name": "review_and_fix_chapter",
                "arguments": { "chapter_path": "story.json" }
            })),
        })
        .expect("prompt response");
        let review_text = review_resp.result.unwrap()["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(review_text.contains("story.json"));

        let unknown = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(8)),
            method: "prompts/get".to_string(),
            params: Some(json!({ "name": "nonexistent_prompt" })),
        })
        .expect("error response");
        assert_eq!(unknown.error.unwrap().code, -32601);

        let prod_resp = handle_request(&JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(9)),
            method: "prompts/get".to_string(),
            params: Some(json!({
                "name": "produce_voiced_chapter",
                "arguments": { "title": "Prolog", "chapter_path": "prolog.json" }
            })),
        })
        .expect("produce prompt response");
        let prod_text = prod_resp.result.unwrap()["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(prod_text.contains("Prolog"));
        assert!(prod_text.contains("prolog.json"));
        assert!(prod_text.contains("bind_voice_lines"));
    }
}
