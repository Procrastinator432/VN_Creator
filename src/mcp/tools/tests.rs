use super::*;
use super::assets::*;
use super::chapters::*;
use super::export::*;
use super::project::*;
use crate::models::Action;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;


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

    #[test]
    fn test_get_production_plan_matches_profiles_and_filters_missing() {
        let dir = TempWorkspaceDir::new("mcp_prod_plan");
        let proj_path = dir.join_rel("project.json");
        let ch_path = dir.join_rel("intro.json");

        assert!(!tool_save_project(&json!({
            "path": proj_path,
            "project": {
                "title": "ProdTest",
                "characters": [
                    {
                        "id": "alice",
                        "display_name": "Alice",
                        "voice_profile": "lilynn"
                    }
                ],
                "chapters": [ch_path]
            }
        }))
        .is_error);

        assert!(!tool_create_chapter(&json!({
            "path": ch_path,
            "title": "Intro",
            "actions": [
                { "Dialogue": { "speaker_name": "Alice", "text": "Schon vertont", "audio_path": "assets/test/audio/voice/alice_hello.ogg" } },
                { "Dialogue": { "speaker_name": "Alice", "text": "Noch offen", "audio_path": null } }
            ]
        }))
        .is_error);

        let full = tool_get_production_plan(&json!({
            "path": ch_path,
            "project_path": proj_path,
            "only_missing_voices": false
        }));
        assert!(!full.is_error, "err: {}", full.content[0].text);
        let full_val: Value = serde_json::from_str(&full.content[0].text).unwrap();
        assert_eq!(full_val["total_dialogues"], 2);
        assert_eq!(full_val["voiced_dialogues"], 1);
        assert_eq!(full_val["missing_voice_count"], 1);
        assert_eq!(full_val["voice_lines"].as_array().unwrap().len(), 2);
        assert_eq!(full_val["voice_lines"][1]["voice_profile"], "lilynn");
        assert_eq!(full_val["ready_for_bind_voice_lines"].as_array().unwrap().len(), 1);
        assert_eq!(full_val["ready_for_bind_voice_lines"][0]["action_index"], 1);

        let filtered = tool_get_production_plan(&json!({
            "path": ch_path,
            "project_path": proj_path,
            "only_missing_voices": true
        }));
        assert!(!filtered.is_error);
        let filtered_val: Value = serde_json::from_str(&filtered.content[0].text).unwrap();
        assert_eq!(filtered_val["voice_lines"].as_array().unwrap().len(), 1);
        assert_eq!(filtered_val["voice_lines"][0]["text"], "Noch offen");
    }
