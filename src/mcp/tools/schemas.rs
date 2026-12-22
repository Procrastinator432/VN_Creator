use crate::mcp::protocol::ToolDefinition;
use serde_json::{json, Value};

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
        ToolDefinition {
            name: "get_production_plan".to_string(),
            description: "Erstellt einen KI-Produktionsplan für ein Kapitel: alle Dialogzeilen mit zugeordnetem voice_profile aus project.json, empfohlenen Voice-Dateipfaden (direkt nutzbar für TTS / ComfyUI & bind_voice_lines) sowie fehlende Medien-Assets.".to_string(),
            input_schema: json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Pfad zur Kapitel-JSON-Datei." },
                    "project_path": { "type": "string", "description": "Optionaler Pfad zum Projekt-Manifest (Standard: 'project.json')." },
                    "only_missing_voices": { "type": "boolean", "description": "Wenn true, enthält voice_lines nur unvertonte Dialogzeilen (Standard: false)." }
                }
            }),
        },
    ]
}
