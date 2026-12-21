use crate::mcp::protocol::{CallToolResult, ToolDefinition};
use crate::mcp::resolve_workspace_path;
use crate::mcp::validation::validate_chapter_data_with_project;
use crate::models::{Action, Chapter, CharacterProfile, ProjectManifest, Theme};
use crate::settings::Settings;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tiff", "tga"];
const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac"];

fn character_profile_json_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id", "display_name"],
        "properties": {
            "id": { "type": "string", "description": "Eindeutige Charakter-ID (z.B. 'alice')." },
            "display_name": { "type": "string", "description": "Anzeigename im Dialog (z.B. 'Alice')." },
            "name_color": {
                "type": "array",
                "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                "minItems": 4,
                "maxItems": 4,
                "description": "Optionale RGBA-Farbe für den Sprechernamen [r, g, b, a]."
            },
            "default_sprite": { "type": ["string", "null"], "description": "Standard-Sprite-Pfad (Fallback)." },
            "expressions": {
                "type": "object",
                "additionalProperties": { "type": "string" },
                "description": "Zuordnung Ausdruck -> Sprite-Pfad (z.B. { 'happy': 'assets/pictures/characters/alice_happy.png' })."
            },
            "voice_profile": { "type": ["string", "null"], "description": "Optionaler TTS-/Stimmen-Profilname (z.B. für ComfyUI/Higgs Audio)." }
        }
    })
}

fn project_manifest_json_schema() -> Value {
    json!({
        "type": "object",
        "required": ["title"],
        "properties": {
            "title": { "type": "string" },
            "description": { "type": ["string", "null"] },
            "start_chapter": { "type": ["string", "null"], "description": "Relativer Pfad zum Startkapitel (z.B. 'test_chapter.json')." },
            "default_theme": theme_json_schema(),
            "characters": {
                "type": "array",
                "items": character_profile_json_schema()
            },
            "chapters": {
                "type": "array",
                "items": { "type": "string" },
                "description": "Geordnete Liste der Kapitel-Dateipfade im Projekt."
            }
        }
    })
}

fn theme_json_schema() -> Value {
    json!({
        "type": "object",
        "description": "Optionales Farb- und Rahmentheme.",
        "properties": {
            "textbox_color": {
                "type": "array",
                "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                "minItems": 4,
                "maxItems": 4,
                "description": "[r, g, b, a]"
            },
            "frame_color": {
                "type": "array",
                "items": { "type": "integer", "minimum": 0, "maximum": 255 },
                "minItems": 4,
                "maxItems": 4,
                "description": "[r, g, b, a]"
            },
            "show_character_frames": { "type": "boolean" },
            "show_textbox_frame": { "type": "boolean" },
            "character_frame_image": {
                "type": "string",
                "description": "Optionaler Bildpfad für Rahmen der Charaktere (z.B. 'assets/pictures/frames/frame.png')"
            },
            "aspect_ratio": {
                "type": "string",
                "enum": ["Landscape", "Portrait", "Auto"],
                "description": "Seitenverhältnis des Kapitels: 'Landscape' (16:9), 'Portrait' (9:16 Mobile-Layout) oder 'Auto'"
            }
        }
    })
}

fn var_value_json_schema() -> Value {
    json!({
        "oneOf": [
            { "type": "boolean" },
            { "type": "integer" },
            { "type": "string" }
        ]
    })
}

fn condition_json_schema() -> Value {
    json!({
        "type": "object",
        "required": ["var", "value"],
        "properties": {
            "var": { "type": "string" },
            "op": { "type": "string", "enum": ["Eq", "Ne", "Gt", "Gte", "Lt", "Lte"] },
            "value": var_value_json_schema()
        }
    })
}

fn action_json_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "required": ["SetBackground"],
                "additionalProperties": false,
                "properties": {
                    "SetBackground": {
                        "type": "object",
                        "required": ["image_path"],
                        "properties": {
                            "image_path": { "type": "string" },
                            "transition": {
                                "type": ["string", "null"],
                                "enum": ["Fade", "Instant", "FadeToBlack", null],
                                "description": "Optionaler Szenenübergang."
                            }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["ShowCharacter"],
                "additionalProperties": false,
                "properties": {
                    "ShowCharacter": {
                        "type": "object",
                        "required": ["character_id"],
                        "properties": {
                            "character_id": { "type": "string" },
                            "image_path": { "type": "string", "description": "Optional, wenn 'expression' oder 'default_sprite' im Projekt-Manifest definiert ist." },
                            "expression": { "type": ["string", "null"], "description": "Ausdrucks-Key aus project.json (z.B. 'happy', 'angry')." },
                            "position": {
                                "type": ["string", "null"],
                                "enum": ["Left", "Center", "Right", null],
                                "description": "Optionale Bühnenposition."
                            }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["HideCharacter"],
                "additionalProperties": false,
                "properties": {
                    "HideCharacter": {
                        "type": "object",
                        "required": ["character_id"],
                        "properties": {
                            "character_id": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["Dialogue"],
                "additionalProperties": false,
                "properties": {
                    "Dialogue": {
                        "type": "object",
                        "required": ["text"],
                        "properties": {
                            "speaker_name": { "type": ["string", "null"] },
                            "text": { "type": "string" },
                            "audio_path": { "type": ["string", "null"] }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["PlayMusic"],
                "additionalProperties": false,
                "properties": {
                    "PlayMusic": {
                        "type": "object",
                        "required": ["audio_path"],
                        "properties": {
                            "audio_path": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["PlaySound"],
                "additionalProperties": false,
                "properties": {
                    "PlaySound": {
                        "type": "object",
                        "required": ["audio_path"],
                        "properties": {
                            "audio_path": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["Label"],
                "additionalProperties": false,
                "properties": {
                    "Label": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                            "name": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["Jump"],
                "additionalProperties": false,
                "properties": {
                    "Jump": {
                        "type": "object",
                        "required": ["target_label"],
                        "properties": {
                            "target_label": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["Choice"],
                "additionalProperties": false,
                "properties": {
                    "Choice": {
                        "type": "object",
                        "required": ["question", "options"],
                        "properties": {
                            "question": { "type": "string" },
                            "options": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "required": ["text", "target_label"],
                                    "properties": {
                                        "text": { "type": "string" },
                                        "target_label": { "type": "string" },
                                        "condition": {
                                            "oneOf": [
                                                condition_json_schema(),
                                                { "type": "null" }
                                            ]
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["LoadChapter"],
                "additionalProperties": false,
                "properties": {
                    "LoadChapter": {
                        "type": "object",
                        "required": ["chapter_path"],
                        "properties": {
                            "chapter_path": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["SetVar"],
                "additionalProperties": false,
                "properties": {
                    "SetVar": {
                        "type": "object",
                        "required": ["name", "value"],
                        "properties": {
                            "name": { "type": "string" },
                            "value": var_value_json_schema()
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["AddVar"],
                "additionalProperties": false,
                "properties": {
                    "AddVar": {
                        "type": "object",
                        "required": ["name", "delta"],
                        "properties": {
                            "name": { "type": "string" },
                            "delta": { "type": "integer" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["JumpIf"],
                "additionalProperties": false,
                "properties": {
                    "JumpIf": {
                        "type": "object",
                        "required": ["condition", "target_label"],
                        "properties": {
                            "condition": condition_json_schema(),
                            "target_label": { "type": "string" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "required": ["ScreenEffect"],
                "additionalProperties": false,
                "properties": {
                    "ScreenEffect": {
                        "type": "object",
                        "required": ["effect"],
                        "properties": {
                            "effect": { "type": "string", "enum": ["Shake", "FlashWhite", "FlashRed"] },
                            "duration_secs": { "type": "number", "minimum": 0.05, "maximum": 10.0 }
                        }
                    }
                }
            }
        ]
    })
}

pub fn get_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition {
            name: "list_chapters".to_string(),
            description: "Durchsucht das Arbeitsverzeichnis nach Visual Novel Kapiteln (.json) und gibt Metadaten (Titel, Aktionen-Anzahl, Charaktere, Verzweigungen) zurück.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "directory": {
                        "type": "string",
                        "description": "Optionales Verzeichnis, in dem nach Kapiteln gesucht wird. Standard ist das aktuelle Projektverzeichnis."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "read_chapter".to_string(),
            description: "Liest ein Visual Novel Kapitel ein und gibt die vollständige JSON-Struktur sowie eine strukturierte Übersicht (Szenen, Charaktere, Dialoge, Entscheidungen) zurück.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Relativer oder absoluter Pfad zur Kapitel-JSON-Datei (z.B. 'test_chapter.json')."
                    },
                    "outline_only": {
                        "type": "boolean",
                        "description": "Wenn true, wird nur eine komprimierte Szenen-Übersicht statt der vollständigen JSON-Aktionen ausgegeben."
                    }
                },
                "required": ["path"]
            }),
        },
        ToolDefinition {
            name: "create_chapter".to_string(),
            description: "Erstellt ein neues Visual Novel Kapitel und speichert es als formatierte JSON-Datei.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Zieldateipfad für das neue Kapitel (z.B. 'kapitel_2.json')."
                    },
                    "title": {
                        "type": "string",
                        "description": "Titel des Kapitels."
                    },
                    "theme": theme_json_schema(),
                    "actions": {
                        "type": "array",
                        "description": "Optionale initiale Liste von Aktionen (Dialogue, SetBackground, ShowCharacter, Choice, etc.).",
                        "items": action_json_schema()
                    },
                    "overwrite": {
                        "type": "boolean",
                        "description": "Falls true, wird eine existierende Datei überschrieben. Standard: false."
                    }
                },
                "required": ["path", "title"]
            }),
        },
        ToolDefinition {
            name: "save_chapter".to_string(),
            description: "Speichert oder überschreibt ein komplettes Visual Novel Kapitel als formatierte JSON-Datei.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Dateipfad zur Kapitel-JSON-Datei."
                    },
                    "chapter": {
                        "type": "object",
                        "description": "Das vollständige Chapter-Objekt mit title, theme und actions.",
                        "required": ["title", "actions"],
                        "properties": {
                            "title": { "type": "string" },
                            "theme": theme_json_schema(),
                            "actions": {
                                "type": "array",
                                "items": action_json_schema()
                            }
                        }
                    },
                    "overwrite": {
                        "type": "boolean",
                        "description": "Ob eine existierende Datei überschrieben werden darf. Standard: true."
                    }
                },
                "required": ["path", "chapter"]
            }),
        },
        ToolDefinition {
            name: "add_actions".to_string(),
            description: "Fügt einem existierenden Kapitel eine oder mehrere Aktionen (z.B. Dialoge, Choices, Labels, Musik) hinzu (am Ende angehängt oder an bestimmter Position eingefügt).".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Pfad zur Kapitel-JSON-Datei."
                    },
                    "actions": {
                        "type": "array",
                        "description": "Liste der hinzuzufügenden Aktionen (SetBackground, ShowCharacter, HideCharacter, Dialogue, PlayMusic, PlaySound, Label, Jump, Choice).",
                        "items": action_json_schema()
                    },
                    "insert_at": {
                        "type": "integer",
                        "description": "Optionaler 0-basierter Index. Wenn weggelassen, werden die Aktionen ans Ende angehängt."
                    }
                },
                "required": ["path", "actions"]
            }),
        },
        ToolDefinition {
            name: "validate_chapter".to_string(),
            description: "Validiert ein Kapitel auf logische Fehler (nicht existierende Sprungziele in Jump/Choice, doppelte oder unbenutzte Labels, fehlende Mediendateien, leere Texte) und liefert Statistiken.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Optionaler Pfad zur Kapitel-JSON-Datei, die von der Festplatte gelesen werden soll."
                    },
                    "chapter": {
                        "type": "object",
                        "description": "Optionales inline Chapter-Objekt zur direkten Prüfung ohne Festplattenzugriff."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "list_assets".to_string(),
            description: "Listet alle verfügbaren Medien-Assets im Projektordner 'assets/' auf (Hintergründe, Charakter-Sprites, Musik, SFX, Stimmen).".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "category": {
                        "type": "string",
                        "enum": ["all", "backgrounds", "characters", "frames", "music", "voices", "sfx"],
                        "description": "Filter für Asset-Kategorien. Standard ist 'all'."
                    },
                    "base_dir": {
                        "type": "string",
                        "description": "Basisverzeichnis. Standard: Projekt-Arbeitsverzeichnis."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "launch_player".to_string(),
            description: "Startet die VN_Creator Anwendung im Player-Modus mit dem angegebenen Kapitel in einem separaten Fenster, damit der Nutzer die Geschichte direkt testen kann.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Pfad zur Kapitel-JSON-Datei, die abgespielt werden soll."
                    }
                },
                "required": ["path"]
            }),
        },
        ToolDefinition {
            name: "launch_editor".to_string(),
            description: "Startet die VN_Creator Anwendung im Editor-Modus (optional mit bereits geladenem Kapitel) in einem separaten Fenster.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Optionaler Pfad zur Kapitel-JSON-Datei, die im Editor geöffnet werden soll."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "get_settings".to_string(),
            description: "Gibt die aktuellen Einstellungen der App (Lautstärke, Tastenkürzel) zurück.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinition {
            name: "update_action".to_string(),
            description: "Aktualisiert eine einzelne Aktion in einem Kapitel an einem 0-basierten Index, ohne das gesamte Kapitel neu zu schreiben.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path", "index", "action"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." },
                    "index": { "type": "integer", "minimum": 0, "description": "0-basierter Index der zu ersetzenden Aktion." },
                    "action": action_json_schema()
                }
            }),
        },
        ToolDefinition {
            name: "delete_actions".to_string(),
            description: "Löscht eine oder mehrere aufeinanderfolgende Aktionen ab 'start_index' aus einem Kapitel.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path", "start_index"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." },
                    "start_index": { "type": "integer", "minimum": 0, "description": "0-basierter Startindex." },
                    "count": { "type": "integer", "minimum": 1, "description": "Anzahl der zu löschenden Aktionen (Standard: 1)." }
                }
            }),
        },
        ToolDefinition {
            name: "replace_actions".to_string(),
            description: "Ersetzt atomar einen Bereich von Aktionen (ab 'start_index', 'delete_count' Einträge) durch eine neue Aktionsliste.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path", "start_index", "delete_count", "actions"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." },
                    "start_index": { "type": "integer", "minimum": 0 },
                    "delete_count": { "type": "integer", "minimum": 0 },
                    "actions": {
                        "type": "array",
                        "items": action_json_schema()
                    }
                }
            }),
        },
        ToolDefinition {
            name: "get_story_graph".to_string(),
            description: "Analysiert die Verzweigungsstruktur eines Kapitels (Labels, Choices, Jumps, Folgekapitel, unerreichbare Aktionen und Enden).".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." }
                }
            }),
        },
        ToolDefinition {
            name: "get_project".to_string(),
            description: "Liest das Projekt-Manifest (Standard: 'project.json') mit Charakter-Registry, Ausdrücken, Standard-Theme und Kapitel-Liste.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optionaler Pfad zum Manifest (Standard: 'project.json')." }
                }
            }),
        },
        ToolDefinition {
            name: "save_project".to_string(),
            description: "Speichert oder aktualisiert das Projekt-Manifest (Standard: 'project.json').".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["project"],
                "properties": {
                    "path": { "type": "string", "description": "Optionaler Pfad zum Manifest (Standard: 'project.json')." },
                    "project": project_manifest_json_schema()
                }
            }),
        },
        ToolDefinition {
            name: "upsert_character".to_string(),
            description: "Legt ein Charakterprofil (inkl. Ausdrücken, Name-Farbe und Voice-Profil) im Projekt-Manifest an oder aktualisiert es nach 'id'.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["character"],
                "properties": {
                    "project_path": { "type": "string", "description": "Optionaler Pfad zum Manifest (Standard: 'project.json')." },
                    "character": character_profile_json_schema()
                }
            }),
        },
        ToolDefinition {
            name: "import_asset".to_string(),
            description: "Kopiert eine Bild- oder Audiodatei innerhalb des Projekt-Workspaces in den passenden 'assets/'-Unterordner und gibt den relativen Pfad zurück.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["source_path", "category"],
                "properties": {
                    "source_path": { "type": "string", "description": "Quellpfad der Datei innerhalb des Projekt-Workspaces." },
                    "category": { "type": "string", "enum": ["backgrounds", "characters", "frames", "music", "voices", "sfx"] },
                    "target_name": { "type": "string", "description": "Optionaler Zieldateiname ohne Pfadtrenner." },
                    "overwrite": { "type": "boolean", "description": "Überschreibt bestehende Datei bei Namenskonflikt (Standard: false, sonst Suffix _1, _2, ...)." }
                }
            }),
        },
        ToolDefinition {
            name: "bind_voice_lines".to_string(),
            description: "Ordnet mehreren Dialogue-Aktionen eines Kapitels gesammelt Voice-Audio-Dateien zu (oder entfernt sie mit null/leerem String).".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path", "bindings"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." },
                    "bindings": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["action_index"],
                            "properties": {
                                "action_index": { "type": "integer", "minimum": 0 },
                                "audio_path": { "type": ["string", "null"] }
                            }
                        }
                    }
                }
            }),
        },
        ToolDefinition {
            name: "export_bundle".to_string(),
            description: "Exportiert ein spielbares Standalone-Bundle (Startkapitel + erreichbare Folgekapitel, optional project.json, alle referenzierten Assets und optional VN_Creator.exe) in einen Zielordner im Workspace.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["output_dir"],
                "properties": {
                    "output_dir": { "type": "string", "description": "Zielordner innerhalb des Workspaces (z.B. 'exports/demo')." },
                    "entry_chapter": { "type": "string", "description": "Optionales Startkapitel (Fallback: start_chapter aus project.json)." },
                    "project_path": { "type": "string", "description": "Optionaler Pfad zum Projekt-Manifest (Standard: 'project.json')." },
                    "include_project": { "type": "boolean", "description": "Kopiert project.json mit (Standard: true)." },
                    "include_executable": { "type": "boolean", "description": "Kopiert die aktuelle VN_Creator-Executable mit (Standard: false)." }
                }
            }),
        },
    ]
}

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

pub fn handle_tool_call(name: &str, arguments: &Value) -> CallToolResult {
    match name {
        "list_chapters" => tool_list_chapters(arguments),
        "read_chapter" => tool_read_chapter(arguments),
        "create_chapter" => tool_create_chapter(arguments),
        "save_chapter" => tool_save_chapter(arguments),
        "add_actions" => tool_add_actions(arguments),
        "validate_chapter" => tool_validate_chapter(arguments),
        "list_assets" => tool_list_assets(arguments),
        "launch_player" => tool_launch_player(arguments),
        "launch_editor" => tool_launch_editor(arguments),
        "get_settings" => tool_get_settings(arguments),
        "update_action" => tool_update_action(arguments),
        "delete_actions" => tool_delete_actions(arguments),
        "replace_actions" => tool_replace_actions(arguments),
        "get_story_graph" => tool_get_story_graph(arguments),
        "get_project" => tool_get_project(arguments),
        "save_project" => tool_save_project(arguments),
        "upsert_character" => tool_upsert_character(arguments),
        "import_asset" => tool_import_asset(arguments),
        "bind_voice_lines" => tool_bind_voice_lines(arguments),
        "export_bundle" => tool_export_bundle(arguments),
        unknown => CallToolResult::error(format!("Unbekanntes Tool: '{}'", unknown)),
    }
}

fn read_chapter_at(path_str: &str) -> Result<(PathBuf, Chapter), CallToolResult> {
    let target_path = resolve_workspace_path(path_str).map_err(CallToolResult::error)?;
    if !target_path.exists() {
        return Err(CallToolResult::error(format!("Kapiteldatei '{}' nicht gefunden.", path_str)));
    }
    let content = fs::read_to_string(&target_path)
        .map_err(|e| CallToolResult::error(format!("Fehler beim Lesen von '{}': {}", path_str, e)))?;
    let chapter: Chapter = serde_json::from_str(&content)
        .map_err(|e| CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", path_str, e)))?;
    Ok((target_path, chapter))
}

fn write_chapter_at(target_path: &Path, chapter: &Chapter) -> Result<(), CallToolResult> {
    if let Some(parent) = target_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }
    let json_text = serde_json::to_string_pretty(chapter)
        .map_err(|e| CallToolResult::error(format!("Serialisierungsfehler: {}", e)))?;
    fs::write(target_path, json_text)
        .map_err(|e| CallToolResult::error(format!("Fehler beim Speichern von '{}': {}", target_path.display(), e)))
}

fn quick_validation_summary(chapter: &Chapter) -> Value {
    let project = ProjectManifest::load_default();
    let res = validate_chapter_data_with_project(chapter, Some(Path::new(".")), project.as_ref());
    json!({
        "valid": res.valid,
        "errors_count": res.errors_count,
        "warnings_count": res.warnings_count
    })
}

fn tool_list_chapters(args: &Value) -> CallToolResult {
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

fn tool_read_chapter(args: &Value) -> CallToolResult {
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

fn tool_create_chapter(args: &Value) -> CallToolResult {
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

fn tool_save_chapter(args: &Value) -> CallToolResult {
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

fn tool_add_actions(args: &Value) -> CallToolResult {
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

fn tool_validate_chapter(args: &Value) -> CallToolResult {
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

#[derive(Serialize)]
struct AssetInventory {
    backgrounds: Vec<String>,
    characters: Vec<String>,
    frames: Vec<String>,
    music: Vec<String>,
    voices: Vec<String>,
    sfx: Vec<String>,
    other: Vec<String>,
    total_count: usize,
}

fn tool_list_assets(args: &Value) -> CallToolResult {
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

fn scan_asset_files(current: &Path, display_root: Option<&Path>, inv: &mut AssetInventory) {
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

fn tool_launch_player(args: &Value) -> CallToolResult {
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

fn tool_launch_editor(args: &Value) -> CallToolResult {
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

fn tool_get_settings(_args: &Value) -> CallToolResult {
    let settings = Settings::load();
    CallToolResult::json(&settings)
}

fn tool_update_action(args: &Value) -> CallToolResult {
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

fn tool_delete_actions(args: &Value) -> CallToolResult {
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

fn tool_replace_actions(args: &Value) -> CallToolResult {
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
struct StoryLabelEntry {
    name: String,
    action_index: usize,
}

#[derive(Serialize)]
struct StoryEdge {
    label: Option<String>,
    target_index: Option<usize>,
    condition_text: Option<String>,
}

#[derive(Serialize)]
struct StoryNode {
    kind: String,
    action_index: usize,
    summary: String,
    outgoing_targets: Vec<StoryEdge>,
}

#[derive(Serialize)]
struct StoryEnding {
    action_index: usize,
    kind: String,
    description: String,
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

fn tool_get_story_graph(args: &Value) -> CallToolResult {
    let path_str = match args.get("path").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return CallToolResult::error("Fehlender Parameter: 'path'"),
    };
    let (_, chapter) = match read_chapter_at(path_str) {
        Ok(v) => v,
        Err(e) => return e,
    };

    let mut label_map: HashMap<String, usize> = HashMap::new();
    let mut labels = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        if let Action::Label { name } = action {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !label_map.contains_key(trimmed) {
                label_map.insert(trimmed.to_string(), idx);
                labels.push(StoryLabelEntry {
                    name: trimmed.to_string(),
                    action_index: idx,
                });
            }
        }
    }

    let mut nodes = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        match action {
            Action::Label { name } => nodes.push(StoryNode {
                kind: "label".to_string(),
                action_index: idx,
                summary: format!("Label '{}'", name),
                outgoing_targets: if idx + 1 < chapter.actions.len() {
                    vec![StoryEdge {
                        label: None,
                        target_index: Some(idx + 1),
                        condition_text: None,
                    }]
                } else {
                    vec![]
                },
            }),
            Action::Jump { target_label } => nodes.push(StoryNode {
                kind: "jump".to_string(),
                action_index: idx,
                summary: format!("Jump -> '{}'", target_label),
                outgoing_targets: vec![StoryEdge {
                    label: Some(target_label.clone()),
                    target_index: label_map.get(target_label.trim()).copied(),
                    condition_text: None,
                }],
            }),
            Action::Choice { question, options } => nodes.push(StoryNode {
                kind: "choice".to_string(),
                action_index: idx,
                summary: format!("Choice: \"{}\"", question),
                outgoing_targets: options
                    .iter()
                    .map(|opt| StoryEdge {
                        label: Some(opt.target_label.clone()),
                        target_index: label_map.get(opt.target_label.trim()).copied(),
                        condition_text: Some(opt.text.clone()),
                    })
                    .collect(),
            }),
            Action::LoadChapter { chapter_path } => nodes.push(StoryNode {
                kind: "load_chapter".to_string(),
                action_index: idx,
                summary: format!("LoadChapter '{}'", chapter_path),
                outgoing_targets: vec![],
            }),
            Action::JumpIf { condition, target_label } => {
                let mut outgoing = vec![StoryEdge {
                    label: Some(target_label.clone()),
                    target_index: label_map.get(target_label.trim()).copied(),
                    condition_text: Some(format!(
                        "{} {} {:?}",
                        condition.var,
                        condition.op.as_str(),
                        condition.value
                    )),
                }];
                if idx + 1 < chapter.actions.len() {
                    outgoing.push(StoryEdge {
                        label: None,
                        target_index: Some(idx + 1),
                        condition_text: Some("else".to_string()),
                    });
                }
                nodes.push(StoryNode {
                    kind: "jump_if".to_string(),
                    action_index: idx,
                    summary: format!(
                        "JumpIf {} {} {:?} -> '{}'",
                        condition.var,
                        condition.op.as_str(),
                        condition.value,
                        target_label
                    ),
                    outgoing_targets: outgoing,
                });
            }
            _ => {}
        }
    }

    // Exact reachability BFS from action index 0
    let mut reachable = HashSet::new();
    let mut queue = VecDeque::new();
    if !chapter.actions.is_empty() {
        queue.push_back(0usize);
    }
    while let Some(idx) = queue.pop_front() {
        if idx >= chapter.actions.len() || !reachable.insert(idx) {
            continue;
        }
        match &chapter.actions[idx] {
            Action::Jump { target_label } => {
                if let Some(&target_idx) = label_map.get(target_label.trim()) {
                    queue.push_back(target_idx);
                }
            }
            Action::JumpIf { target_label, .. } => {
                if let Some(&target_idx) = label_map.get(target_label.trim()) {
                    queue.push_back(target_idx);
                }
                if idx + 1 < chapter.actions.len() {
                    queue.push_back(idx + 1);
                }
            }
            Action::Choice { options, .. } => {
                for opt in options {
                    if let Some(&target_idx) = label_map.get(opt.target_label.trim()) {
                        queue.push_back(target_idx);
                    }
                }
            }
            Action::LoadChapter { .. } => {}
            _ => {
                if idx + 1 < chapter.actions.len() {
                    queue.push_back(idx + 1);
                }
            }
        }
    }

    let unreachable_action_indices: Vec<usize> = (0..chapter.actions.len())
        .filter(|i| !reachable.contains(i))
        .collect();

    let mut endings = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        if !reachable.contains(&idx) {
            continue;
        }
        match action {
            Action::LoadChapter { chapter_path } => endings.push(StoryEnding {
                action_index: idx,
                kind: "load_chapter".to_string(),
                description: format!("Übergang zu Folgekapitel '{}'", chapter_path),
            }),
            Action::Choice { options, .. } if options.is_empty() => endings.push(StoryEnding {
                action_index: idx,
                kind: "dead_end_choice".to_string(),
                description: "Choice ohne auswählbare Optionen".to_string(),
            }),
            Action::Jump { .. } | Action::Choice { .. } => {}
            _ if idx + 1 == chapter.actions.len() => endings.push(StoryEnding {
                action_index: idx,
                kind: "chapter_end".to_string(),
                description: "Ende des Kapitels".to_string(),
            }),
            _ => {}
        }
    }

    let graph = StoryGraph {
        title: chapter.title.clone(),
        total_actions: chapter.actions.len(),
        labels,
        nodes,
        unreachable_action_indices,
        endings,
        validation_summary: quick_validation_summary(&chapter),
    };
    CallToolResult::json(&graph)
}

fn tool_get_project(args: &Value) -> CallToolResult {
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

fn tool_save_project(args: &Value) -> CallToolResult {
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

fn tool_upsert_character(args: &Value) -> CallToolResult {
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

fn tool_import_asset(args: &Value) -> CallToolResult {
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

fn tool_bind_voice_lines(args: &Value) -> CallToolResult {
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

fn tool_export_bundle(args: &Value) -> CallToolResult {
    let output_dir_str = match args.get("output_dir").and_then(|v| v.as_str()) {
        Some(p) if !p.trim().is_empty() => p,
        _ => return CallToolResult::error("Fehlender Parameter: 'output_dir'"),
    };
    let project_path_str = args
        .get("project_path")
        .and_then(|v| v.as_str())
        .unwrap_or("project.json");
    let include_project = args.get("include_project").and_then(|v| v.as_bool()).unwrap_or(true);
    let include_executable = args.get("include_executable").and_then(|v| v.as_bool()).unwrap_or(false);

    let root_clean = match resolve_workspace_path(".") {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    let output_dir = match resolve_workspace_path(output_dir_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if output_dir == root_clean {
        return CallToolResult::error("Export direkt in das Projekt-Root-Verzeichnis ist nicht erlaubt.");
    }

    let project_abs = match resolve_workspace_path(project_path_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    let project = if project_abs.exists() {
        ProjectManifest::load_from(&project_abs)
    } else {
        None
    };

    let entry_str = match args
        .get("entry_chapter")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| project.as_ref().and_then(|p| p.start_chapter.clone()))
    {
        Some(e) => e,
        None => {
            return CallToolResult::error(
                "Kein 'entry_chapter' angegeben und kein 'start_chapter' in project.json gefunden.",
            );
        }
    };

    let entry_abs = match resolve_workspace_path(&entry_str) {
        Ok(p) => p,
        Err(e) => return CallToolResult::error(e),
    };
    if !entry_abs.exists() {
        return CallToolResult::error(format!("Startkapitel '{}' nicht gefunden.", entry_str));
    }

    if let Err(e) = fs::create_dir_all(&output_dir) {
        return CallToolResult::error(format!("Konnte Export-Ordner '{}' nicht anlegen: {}", output_dir_str, e));
    }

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
        let content = match fs::read_to_string(&ch_abs) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("Konnte Kapitel '{}' nicht lesen: {}", ch_abs.display(), e)),
        };
        let chapter: Chapter = match serde_json::from_str(&content) {
            Ok(c) => c,
            Err(e) => return CallToolResult::error(format!("Fehler beim Parsen von '{}': {}", ch_abs.display(), e)),
        };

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
                        Err(e) => return CallToolResult::error(e),
                    }
                }
                _ => {}
            }
        }

        match copy_rel_file(&ch_abs, &root_clean, &output_dir) {
            Ok((rel, bytes)) => {
                chapters_copied.push(rel);
                total_bytes += bytes;
            }
            Err(e) => return CallToolResult::error(e),
        }
    }

    if include_project && project_abs.exists() {
        match copy_rel_file(&project_abs, &root_clean, &output_dir) {
            Ok((_, bytes)) => total_bytes += bytes,
            Err(e) => return CallToolResult::error(e),
        }
    }

    let mut sorted_assets: Vec<String> = referenced_assets.into_iter().collect();
    sorted_assets.sort();
    let mut assets_copied = Vec::new();
    let mut missing_assets = Vec::new();
    for asset in sorted_assets {
        match resolve_workspace_path(&asset) {
            Ok(asset_abs) if asset_abs.exists() && asset_abs.is_file() => {
                match copy_rel_file(&asset_abs, &root_clean, &output_dir) {
                    Ok((rel, bytes)) => {
                        assets_copied.push(rel);
                        total_bytes += bytes;
                    }
                    Err(e) => return CallToolResult::error(e),
                }
            }
            _ => missing_assets.push(asset),
        }
    }

    let mut executable_copied = false;
    if include_executable
        && let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_name) = exe_path.file_name()
    {
        let dst = output_dir.join(exe_name);
        if let Ok(bytes) = fs::copy(&exe_path, &dst) {
            executable_copied = true;
            total_bytes += bytes;
        }
    }

    CallToolResult::json(&json!({
        "success": true,
        "output_dir": output_dir_str,
        "entry_chapter": entry_str,
        "chapters_copied": chapters_copied,
        "assets_copied": assets_copied,
        "missing_assets": missing_assets,
        "executable_copied": executable_copied,
        "total_bytes": total_bytes
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_chapter_rejects_invalid_actions() {
        let args = json!({
            "path": "tmp_should_not_be_created.json",
            "title": "Ungültig",
            "actions": [{ "NotARealAction": {} }]
        });
        let res = tool_create_chapter(&args);
        assert!(res.is_error);
        assert!(res.content[0].text.contains("Ungültiges Actions-Format"));
        assert!(!Path::new("tmp_should_not_be_created.json").exists());
    }

    #[test]
    fn test_create_chapter_rejects_invalid_theme() {
        let args = json!({
            "path": "tmp_should_not_be_created_theme.json",
            "title": "Ungültig",
            "theme": { "aspect_ratio": "Hexagon" }
        });
        let res = tool_create_chapter(&args);
        assert!(res.is_error);
        assert!(res.content[0].text.contains("Ungültiges Theme-Format"));
        assert!(!Path::new("tmp_should_not_be_created_theme.json").exists());
    }

    #[test]
    fn test_tool_definitions_include_action_schemas() {
        let defs = get_tool_definitions();
        for tool_name in ["create_chapter", "add_actions", "replace_actions"] {
            let tool = defs.iter().find(|t| t.name == tool_name).expect("tool exists");
            let one_of = tool.input_schema["properties"]["actions"]["items"]["oneOf"]
                .as_array()
                .expect("actions items must define oneOf");
            assert_eq!(one_of.len(), 14, "tool={}", tool_name);
        }

        let update_tool = defs.iter().find(|t| t.name == "update_action").expect("update_action exists");
        let update_one_of = update_tool.input_schema["properties"]["action"]["oneOf"]
            .as_array()
            .expect("update_action must define oneOf");
        assert_eq!(update_one_of.len(), 14);

        let save_tool = defs.iter().find(|t| t.name == "save_chapter").expect("save_chapter exists");
        let save_one_of = save_tool.input_schema["properties"]["chapter"]["properties"]["actions"]["items"]["oneOf"]
            .as_array()
            .expect("save_chapter actions items must define oneOf");
        assert_eq!(save_one_of.len(), 14);
    }

    #[test]
    fn test_scan_asset_classification_uses_directory_not_filename() {
        let unique = format!(
            "vn_creator_scan_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let root = std::env::temp_dir().join(unique);
        let bg_dir = root.join("assets").join("pictures").join("backgrounds");
        let frame_dir = root.join("assets").join("pictures").join("frames");
        fs::create_dir_all(&bg_dir).unwrap();
        fs::create_dir_all(&frame_dir).unwrap();
        fs::write(bg_dir.join("frame_house.png"), b"bg").unwrap();
        fs::write(frame_dir.join("gold_border.png"), b"frame").unwrap();

        let mut inv = AssetInventory {
            backgrounds: Vec::new(),
            characters: Vec::new(),
            frames: Vec::new(),
            music: Vec::new(),
            voices: Vec::new(),
            sfx: Vec::new(),
            other: Vec::new(),
            total_count: 0,
        };
        scan_asset_files(&root.join("assets"), Some(&root), &mut inv);

        assert_eq!(inv.backgrounds, vec!["assets/pictures/backgrounds/frame_house.png"]);
        assert_eq!(inv.frames, vec!["assets/pictures/frames/gold_border.png"]);

        let _ = fs::remove_dir_all(&root);
    }

    struct TempWorkspaceDir {
        path: std::path::PathBuf,
        rel_path: String,
    }

    impl TempWorkspaceDir {
        fn new(prefix: &str) -> Self {
            let unique = format!(
                "{}_{}_{}",
                prefix,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let rel_path = format!("target/{}", unique);
            let path = std::path::PathBuf::from(&rel_path);
            fs::create_dir_all(&path).unwrap();
            Self { path, rel_path }
        }

        fn join_rel(&self, name: &str) -> String {
            format!("{}/{}", self.rel_path, name)
        }
    }

    impl Drop for TempWorkspaceDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn test_create_and_save_chapter_success_and_overwrite_guard() {
        let dir = TempWorkspaceDir::new("mcp_create_save");
        let ch_path = dir.join_rel("chap.json");

        let created = tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Neu",
            "theme": { "aspect_ratio": "Portrait" },
            "actions": [{ "Dialogue": { "speaker_name": "Alice", "text": "Hi", "audio_path": null } }]
        }));
        assert!(!created.is_error);

        let no_overwrite = tool_create_chapter(&json!({
            "path": ch_path,
            "title": "NoOverwrite"
        }));
        assert!(no_overwrite.is_error);

        let overwritten = tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Überschrieben",
            "overwrite": true
        }));
        assert!(!overwritten.is_error);

        let save_blocked = tool_save_chapter(&json!({
            "path": ch_path,
            "overwrite": false,
            "chapter": { "title": "Blocked", "actions": [] }
        }));
        assert!(save_blocked.is_error);

        let save_invalid = tool_save_chapter(&json!({
            "path": ch_path,
            "chapter": { "title": 123, "actions": [] }
        }));
        assert!(save_invalid.is_error);

        let save_ok = tool_save_chapter(&json!({
            "path": ch_path,
            "overwrite": true,
            "chapter": {
                "title": "Gespeichert",
                "actions": [{ "Label": { "name": "start" } }]
            }
        }));
        assert!(!save_ok.is_error);
        let parsed: Chapter = serde_json::from_str(&fs::read_to_string(&ch_path).unwrap()).unwrap();
        assert_eq!(parsed.title, "Gespeichert");
        assert_eq!(parsed.actions.len(), 1);
    }

    #[test]
    fn test_add_actions_append_and_insert_at() {
        let dir = TempWorkspaceDir::new("mcp_add_actions");
        let ch_path = dir.join_rel("story.json");

        assert!(tool_add_actions(&json!({
            "path": dir.join_rel("missing.json"),
            "actions": []
        }))
        .is_error);

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "ActionsTest",
            "actions": [{ "Dialogue": { "speaker_name": null, "text": "Mitte", "audio_path": null } }]
        }))
        .is_error);

        assert!(!tool_add_actions(&json!({
            "path": ch_path,
            "insert_at": 0,
            "actions": [{ "Label": { "name": "anfang" } }]
        }))
        .is_error);

        assert!(!tool_add_actions(&json!({
            "path": ch_path,
            "insert_at": 999,
            "actions": [{ "Label": { "name": "clamped_ende" } }]
        }))
        .is_error);

        assert!(!tool_add_actions(&json!({
            "path": ch_path,
            "actions": [{ "Label": { "name": "echtes_ende" } }]
        }))
        .is_error);

        let parsed: Chapter = serde_json::from_str(&fs::read_to_string(&ch_path).unwrap()).unwrap();
        assert_eq!(parsed.actions.len(), 4);
        assert!(matches!(&parsed.actions[0], Action::Label { name } if name == "anfang"));
        assert!(matches!(&parsed.actions[1], Action::Dialogue { text, .. } if text == "Mitte"));
        assert!(matches!(&parsed.actions[2], Action::Label { name } if name == "clamped_ende"));
        assert!(matches!(&parsed.actions[3], Action::Label { name } if name == "echtes_ende"));
    }

    #[test]
    fn test_list_chapters_and_read_chapter_full() {
        let dir = TempWorkspaceDir::new("mcp_list_read");
        let ch_path = dir.join_rel("k1.json");

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Kapitel Mit Choice",
            "actions": [
                { "PlayMusic": { "audio_path": "m.ogg" } },
                { "ShowCharacter": { "character_id": "bob", "image_path": "bob.png" } },
                { "Dialogue": { "speaker_name": "Alice", "text": "Hallo!", "audio_path": "a.ogg" } },
                { "Choice": { "question": "Wahl?", "options": [{ "text": "Ja", "target_label": "end" }] } },
                { "Label": { "name": "end" } }
            ]
        }))
        .is_error);

        let list_res = tool_list_chapters(&json!({ "directory": dir.rel_path }));
        assert!(!list_res.is_error);
        let list_val: Value = serde_json::from_str(&list_res.content[0].text).unwrap();
        assert_eq!(list_val["count"], 1);
        let item = &list_val["chapters"][0];
        assert_eq!(item["title"], "Kapitel Mit Choice");
        assert_eq!(item["dialogue_count"], 1);
        assert_eq!(item["has_choices"], true);
        assert_eq!(item["has_audio"], true);

        let read_res = tool_read_chapter(&json!({ "path": ch_path, "outline_only": false }));
        assert!(!read_res.is_error);
        let read_val: Value = serde_json::from_str(&read_res.content[0].text).unwrap();
        assert_eq!(read_val["chapter"]["title"], "Kapitel Mit Choice");
        assert_eq!(read_val["outline"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn test_list_assets_all_categories_and_missing_dir() {
        let empty_dir = TempWorkspaceDir::new("mcp_assets_missing");
        let missing_res = tool_list_assets(&json!({ "base_dir": empty_dir.rel_path }));
        assert!(!missing_res.is_error);
        let missing_val: Value = serde_json::from_str(&missing_res.content[0].text).unwrap();
        assert_eq!(missing_val["status"], "warning");

        let dir = TempWorkspaceDir::new("mcp_assets_full");
        let entries = [
            "assets/pictures/backgrounds/bg.png",
            "assets/pictures/characters/char.png",
            "assets/pictures/frames/border.png",
            "assets/audio/music/bgm.ogg",
            "assets/audio/voices/line.ogg",
            "assets/audio/sfx/click.wav",
            "assets/misc/note.txt",
        ];
        for rel in entries {
            let full = dir.path.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, b"x").unwrap();
        }

        let all_val: Value = serde_json::from_str(
            &tool_list_assets(&json!({ "base_dir": dir.rel_path, "category": "all" })).content[0].text,
        )
        .unwrap();
        assert_eq!(all_val["total_count"], 7);
        assert_eq!(all_val["other"].as_array().unwrap().len(), 1);

        for cat in ["backgrounds", "characters", "frames", "music", "voices", "sfx"] {
            let res = tool_list_assets(&json!({ "base_dir": dir.rel_path, "category": cat }));
            assert!(!res.is_error);
            let val: Value = serde_json::from_str(&res.content[0].text).unwrap();
            assert_eq!(val[cat].as_array().unwrap().len(), 1, "category={}", cat);
        }
    }

    #[test]
    fn test_validate_chapter_inline_and_missing_args() {
        let missing = tool_validate_chapter(&json!({}));
        assert!(missing.is_error);

        let inline = tool_validate_chapter(&json!({
            "chapter": {
                "title": "Inline",
                "actions": [{ "Dialogue": { "speaker_name": "Alice", "text": "Test", "audio_path": null } }]
            }
        }));
        assert!(!inline.is_error);
        let val: Value = serde_json::from_str(&inline.content[0].text).unwrap();
        assert_eq!(val["valid"], true);
        assert_eq!(val["stats"]["dialogue_count"], 1);
    }

    #[test]
    fn test_get_settings_and_unknown_tool() {
        let res = handle_tool_call("get_settings", &json!({}));
        assert!(!res.is_error);
        let val: Value = serde_json::from_str(&res.content[0].text).unwrap();
        assert!(val.get("volume_master").is_some());

        let unknown = handle_tool_call("not_a_tool", &json!({}));
        assert!(unknown.is_error);
        assert!(unknown.content[0].text.contains("Unbekanntes Tool"));
    }

    #[test]
    fn test_tools_reject_path_traversal() {
        assert!(tool_read_chapter(&json!({ "path": "../outside.json" })).is_error);
        assert!(tool_save_chapter(&json!({
            "path": "../outside.json",
            "chapter": { "title": "X", "actions": [] }
        }))
        .is_error);
        assert!(tool_add_actions(&json!({ "path": "../outside.json", "actions": [] })).is_error);
        assert!(tool_list_chapters(&json!({ "directory": ".." })).is_error);
        assert!(tool_list_assets(&json!({ "base_dir": ".." })).is_error);
        assert!(tool_launch_player(&json!({ "path": "../outside.json" })).is_error);
        assert!(tool_launch_editor(&json!({ "path": "../outside.json" })).is_error);
    }

    #[test]
    fn test_update_delete_and_replace_actions() {
        let dir = TempWorkspaceDir::new("mcp_granular_edits");
        let ch_path = dir.join_rel("edit.json");

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Granular",
            "actions": [
                { "Dialogue": { "speaker_name": null, "text": "Eins", "audio_path": null } },
                { "Dialogue": { "speaker_name": null, "text": "Zwei", "audio_path": null } },
                { "Dialogue": { "speaker_name": null, "text": "Drei", "audio_path": null } }
            ]
        }))
        .is_error);

        let upd = tool_update_action(&json!({
            "path": ch_path,
            "index": 1,
            "action": { "Dialogue": { "speaker_name": "Alice", "text": "Zwei-Neu", "audio_path": null } }
        }));
        assert!(!upd.is_error);
        assert!(tool_update_action(&json!({
            "path": ch_path,
            "index": 99,
            "action": { "Label": { "name": "x" } }
        }))
        .is_error);

        let rep = tool_replace_actions(&json!({
            "path": ch_path,
            "start_index": 2,
            "delete_count": 1,
            "actions": [
                { "Label": { "name": "ende" } },
                { "LoadChapter": { "chapter_path": "ch2.json" } }
            ]
        }));
        assert!(!rep.is_error);
        assert_eq!(serde_json::from_str::<Value>(&rep.content[0].text).unwrap()["total_actions"], 4);

        let del = tool_delete_actions(&json!({
            "path": ch_path,
            "start_index": 0,
            "count": 1
        }));
        assert!(!del.is_error);
        assert!(tool_delete_actions(&json!({
            "path": ch_path,
            "start_index": 0,
            "count": 0
        }))
        .is_error);

        let (_, ch) = read_chapter_at(&ch_path).unwrap();
        assert_eq!(ch.actions.len(), 3);
        assert!(matches!(&ch.actions[0], Action::Dialogue { text, .. } if text == "Zwei-Neu"));
        assert!(matches!(&ch.actions[2], Action::LoadChapter { chapter_path } if chapter_path == "ch2.json"));
    }

    #[test]
    fn test_get_story_graph_reachability_and_endings() {
        let dir = TempWorkspaceDir::new("mcp_story_graph");
        let ch_path = dir.join_rel("graph.json");

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Graph",
            "actions": [
                { "Choice": { "question": "Wohin?", "options": [
                    { "text": "Weiter", "target_label": "next" }
                ] } },
                { "Dialogue": { "speaker_name": null, "text": "Unerreichbar", "audio_path": null } },
                { "Label": { "name": "next" } },
                { "LoadChapter": { "chapter_path": "kap2.json" } }
            ]
        }))
        .is_error);

        let res = tool_get_story_graph(&json!({ "path": ch_path }));
        assert!(!res.is_error);
        let val: Value = serde_json::from_str(&res.content[0].text).unwrap();
        assert_eq!(val["title"], "Graph");
        assert_eq!(val["unreachable_action_indices"], json!([1]));
        assert_eq!(val["endings"][0]["kind"], "load_chapter");
        assert_eq!(val["labels"][0]["name"], "next");
    }

    #[test]
    fn test_project_get_save_and_upsert_character() {
        let dir = TempWorkspaceDir::new("mcp_project");
        let proj_path = dir.join_rel("project.json");

        let missing: Value = serde_json::from_str(
            &tool_get_project(&json!({ "path": proj_path })).content[0].text,
        )
        .unwrap();
        assert_eq!(missing["exists"], false);

        let upsert_new = tool_upsert_character(&json!({
            "project_path": proj_path,
            "character": {
                "id": "alice",
                "display_name": "Alice",
                "expressions": { "happy": "assets/pictures/characters/a_happy.png" }
            }
        }));
        assert!(!upsert_new.is_error);
        assert_eq!(serde_json::from_str::<Value>(&upsert_new.content[0].text).unwrap()["action"], "created");

        let upsert_upd = tool_upsert_character(&json!({
            "project_path": proj_path,
            "character": {
                "id": "ALICE",
                "display_name": "Alice Stern",
                "voice_profile": "lilynn"
            }
        }));
        assert!(!upsert_upd.is_error);
        assert_eq!(serde_json::from_str::<Value>(&upsert_upd.content[0].text).unwrap()["action"], "updated");

        let saved = tool_save_project(&json!({
            "path": proj_path,
            "project": {
                "title": "Mein Spiel",
                "start_chapter": "ch1.json",
                "characters": [],
                "chapters": ["ch1.json"]
            }
        }));
        assert!(!saved.is_error);

        let loaded: Value = serde_json::from_str(
            &tool_get_project(&json!({ "path": proj_path })).content[0].text,
        )
        .unwrap();
        assert_eq!(loaded["exists"], true);
        assert_eq!(loaded["project"]["title"], "Mein Spiel");
    }

    #[test]
    fn test_import_asset_copies_valid_and_rejects_bad_ext_or_traversal() {
        let dir = TempWorkspaceDir::new("mcp_import_asset");
        let src_ok = dir.join_rel("voice_sample.wav");
        let src_bad = dir.join_rel("script.exe");
        fs::write(&src_ok, b"RIFF").unwrap();
        fs::write(&src_bad, b"MZ").unwrap();

        assert!(tool_import_asset(&json!({
            "source_path": "../Cargo.toml",
            "category": "voices"
        }))
        .is_error);

        assert!(tool_import_asset(&json!({
            "source_path": src_bad,
            "category": "voices"
        }))
        .is_error);

        assert!(tool_import_asset(&json!({
            "source_path": src_ok,
            "category": "voices",
            "target_name": "../escape.wav"
        }))
        .is_error);

        let target_name = format!(
            "vn_test_import_{}_{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let ok = tool_import_asset(&json!({
            "source_path": src_ok,
            "category": "voices",
            "target_name": target_name
        }));
        assert!(!ok.is_error, "err: {}", ok.content[0].text);
        let val: Value = serde_json::from_str(&ok.content[0].text).unwrap();
        let asset_rel = val["asset_path"].as_str().unwrap();
        assert!(asset_rel.starts_with("assets/audio/voices/"));
        assert!(Path::new(asset_rel).exists());

        // Cleanup copied test file from assets/audio/voices/
        let _ = fs::remove_file(asset_rel);
        let _ = fs::remove_dir("assets/audio/voices");
        let _ = fs::remove_dir("assets/audio");
    }

    #[test]
    fn test_bind_voice_lines_batch_and_validates_dialogue_indices() {
        let dir = TempWorkspaceDir::new("mcp_bind_voice");
        let ch_path = dir.join_rel("voiced.json");

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Voiced",
            "actions": [
                { "Label": { "name": "start" } },
                { "Dialogue": { "speaker_name": "Alice", "text": "Hallo!", "audio_path": null } },
                { "Dialogue": { "speaker_name": "Bob", "text": "Hi!", "audio_path": "old.ogg" } }
            ]
        }))
        .is_error);

        // Rejects non-dialogue index without mutating file
        let bad = tool_bind_voice_lines(&json!({
            "path": ch_path,
            "bindings": [
                { "action_index": 0, "audio_path": "bad.ogg" }
            ]
        }));
        assert!(bad.is_error);

        let ok = tool_bind_voice_lines(&json!({
            "path": ch_path,
            "bindings": [
                { "action_index": 1, "audio_path": "assets/test/audio/voice/alice_hello.ogg" },
                { "action_index": 2, "audio_path": null }
            ]
        }));
        assert!(!ok.is_error);
        let val: Value = serde_json::from_str(&ok.content[0].text).unwrap();
        assert_eq!(val["updated_count"], 2);
        assert!(val["missing_files"].as_array().unwrap().is_empty());

        let (_, ch) = read_chapter_at(&ch_path).unwrap();
        assert!(matches!(&ch.actions[1], Action::Dialogue { audio_path: Some(p), .. } if p == "assets/test/audio/voice/alice_hello.ogg"));
        assert!(matches!(&ch.actions[2], Action::Dialogue { audio_path: None, .. }));
    }

    #[test]
    fn test_story_graph_jump_if_reaches_both_branches() {
        let dir = TempWorkspaceDir::new("mcp_graph_jump_if");
        let ch_path = dir.join_rel("branch.json");

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "CondGraph",
            "actions": [
                { "JumpIf": { "condition": { "var": "good", "op": "Eq", "value": true }, "target_label": "good_end" } },
                { "Dialogue": { "speaker_name": null, "text": "Fallback", "audio_path": null } },
                { "Jump": { "target_label": "done" } },
                { "Label": { "name": "good_end" } },
                { "Dialogue": { "speaker_name": null, "text": "Gut!", "audio_path": null } },
                { "Label": { "name": "done" } }
            ]
        }))
        .is_error);

        let res = tool_get_story_graph(&json!({ "path": ch_path }));
        assert!(!res.is_error);
        let val: Value = serde_json::from_str(&res.content[0].text).unwrap();
        assert!(val["unreachable_action_indices"].as_array().unwrap().is_empty());
        let jump_if_node = val["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["kind"] == "jump_if")
            .expect("jump_if node expected");
        assert_eq!(jump_if_node["outgoing_targets"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn test_export_bundle_collects_chained_chapters_and_assets() {
        let dir = TempWorkspaceDir::new("mcp_export_bundle");
        let src_dir = dir.join_rel("src");
        let out_dir = dir.join_rel("out");
        fs::create_dir_all(&src_dir).unwrap();

        let ch1_path = format!("{}/ch1.json", src_dir);
        let ch2_path = format!("{}/ch2.json", src_dir);
        let proj_path = format!("{}/project.json", src_dir);

        assert!(!tool_save_project(&json!({
            "path": proj_path,
            "project": {
                "title": "BundleTest",
                "start_chapter": ch1_path,
                "characters": [],
                "chapters": [ch1_path, ch2_path]
            }
        }))
        .is_error);

        assert!(!tool_create_chapter(&json!({
            "path": ch1_path,
            "title": "Ch1",
            "actions": [
                { "SetBackground": { "image_path": "assets/test/backgrounds/school_gate.png", "transition": "FadeToBlack" } },
                { "LoadChapter": { "chapter_path": ch2_path } }
            ]
        }))
        .is_error);

        assert!(!tool_create_chapter(&json!({
            "path": ch2_path,
            "title": "Ch2",
            "actions": [
                { "Dialogue": { "speaker_name": "Alice", "text": "Hallo!", "audio_path": "assets/test/audio/voice/alice_hello.ogg" } },
                { "SetBackground": { "image_path": "assets/missing_bundle_bg.png" } }
            ]
        }))
        .is_error);

        // Reject root export
        assert!(tool_export_bundle(&json!({ "output_dir": ".", "entry_chapter": ch1_path })).is_error);

        let res = tool_export_bundle(&json!({
            "output_dir": out_dir,
            "project_path": proj_path,
            "include_project": true,
            "include_executable": false
        }));
        assert!(!res.is_error, "err: {}", res.content[0].text);
        let val: Value = serde_json::from_str(&res.content[0].text).unwrap();
        assert_eq!(val["chapters_copied"].as_array().unwrap().len(), 2);
        assert_eq!(val["assets_copied"].as_array().unwrap().len(), 2);
        assert_eq!(val["missing_assets"], json!(["assets/missing_bundle_bg.png"]));
        assert!(Path::new(&format!("{}/{}", out_dir, ch1_path)).exists());
        assert!(Path::new(&format!("{}/{}", out_dir, ch2_path)).exists());
        assert!(Path::new(&format!("{}/{}", out_dir, proj_path)).exists());
        assert!(Path::new(&format!("{}/assets/test/backgrounds/school_gate.png", out_dir)).exists());
    }
}
