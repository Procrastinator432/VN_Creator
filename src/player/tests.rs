use eframe::egui;
use crate::models::{Action, AspectRatio, CharacterPosition, CharacterProfile, Chapter, ChoiceOption, ProjectManifest, SaveState, ScreenEffectKind, Theme, TransitionEffect, VarValue};
use crate::settings::Settings;
use super::*;

    #[test]
    fn test_typewriter_duration_math() {
        let chapter = Chapter {
            title: "Duration".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: None,
                text: "äöüß".to_string(), // 4 chars, 8 UTF-8 bytes
                audio_path: None,
            }],
        };
        let settings = Settings {
            text_speed_multiplier: 2.0,
            ..Settings::default()
        };
        let player = VnPlayer::new_with_settings(chapter, &settings);
        let expected = (4.0_f32 * 0.035_f32) / 2.0_f32;
        assert!((player.text_target_duration - expected).abs() < 1e-6);
    }

    #[test]
    fn test_infinite_jump_loop_does_not_hang() {
        let chapter = Chapter {
            title: "Loop".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "start".to_string() },
                Action::Jump { target_label: "start".to_string() },
            ],
        };
        let player = VnPlayer::new_with_settings(chapter, &Settings::default());
        assert!(player.is_finished);
        assert!(player.error_message.as_deref().is_some_and(|m| m.contains("Endlosschleife")));
    }

    #[test]
    fn test_utf8_typewriter_visible_char_count() {
        let chapter = Chapter {
            title: "UTF8".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: None,
                text: "Übermäßig groß 😊".to_string(), // 16 chars, >16 bytes
                audio_path: None,
            }],
        };
        let mut player = VnPlayer::new_with_settings(chapter, &Settings::default());
        let total_chars = player.current_text.chars().count();
        assert!(player.current_text.len() > total_chars);

        player.text_target_duration = 1.0;
        player.text_elapsed_time = 0.5;
        assert_eq!(player.compute_visible_char_count(), total_chars / 2);

        player.text_elapsed_time = 1.0;
        assert_eq!(player.compute_visible_char_count(), total_chars);
    }

    #[test]
    fn test_save_and_restore_preserves_choice_and_does_not_replay_start() {
        let chapter = Chapter {
            title: "ChoiceSave".to_string(),
            theme: None,
            actions: vec![
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Intro".to_string(),
                    audio_path: None,
                },
                Action::Choice {
                    question: "Wohin?".to_string(),
                    options: vec![
                        ChoiceOption { text: "Links".to_string(), target_label: "end".to_string(), condition: None },
                    ],
                },
                Action::Label { name: "end".to_string() },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Ende".to_string(),
                    audio_path: None,
                },
            ],
        };
        let settings = Settings::default();
        let mut player = VnPlayer::new_with_settings(chapter, &settings);
        player.next_action(&settings);
        assert!(player.waiting_for_choice.is_some());
        let history_len = player.history.len();

        let save = player.export_save();
        let json = serde_json::to_string(&save).unwrap();
        let loaded_save: SaveState = serde_json::from_str(&json).unwrap();
        let restored = VnPlayer::from_save(loaded_save, &settings);

        assert_eq!(restored.current_index, 1);
        assert_eq!(restored.history.len(), history_len);
        assert_eq!(restored.waiting_for_choice.as_ref().map(|(q, _)| q.as_str()), Some("Wohin?"));
        assert_eq!(restored.current_text, "Wohin?");
    }

    #[test]
    fn test_preloader_skips_empty_paths() {
        let chapter = Chapter {
            title: "EmptyAssets".to_string(),
            theme: Some(Theme {
                textbox_color: None,
                frame_color: None,
                show_character_frames: None,
                show_textbox_frame: None,
                character_frame_image: Some("   ".to_string()),
                aspect_ratio: None,
            }),
            actions: vec![
                Action::SetBackground { image_path: "".to_string(), transition: None },
                Action::ShowCharacter { character_id: "a".to_string(), image_path: "  ".to_string(), expression: None, position: None },
                Action::Dialogue { speaker_name: None, text: "Hi".to_string(), audio_path: None },
            ],
        };
        let player = VnPlayer::new_with_settings(chapter, &Settings::default());
        assert!(player.preload_uris.is_empty());
        assert!(!player.is_loading);
    }

    #[test]
    fn test_action_serialization_hide_char() {
        let action = Action::HideCharacter { character_id: "test_char".to_string() };
        let serialized = serde_json::to_string(&action).unwrap();
        assert!(serialized.contains("HideCharacter"));
        
        let deserialized: Action = serde_json::from_str(&serialized).unwrap();
        match deserialized {
            Action::HideCharacter { character_id } => assert_eq!(character_id, "test_char"),
            _ => panic!("Wrong action type"),
        }
    }

    #[test]
    fn test_jump_resolution() {
        let chapter = Chapter {
            title: "Test".to_string(),
            theme: None,
            actions: vec![
                Action::Jump { target_label: "target_1".to_string() },
                Action::Dialogue { speaker_name: None, text: "Skip this".to_string(), audio_path: None },
                Action::Label { name: "target_1".to_string() },
                Action::Dialogue { speaker_name: None, text: "Reach this".to_string(), audio_path: None },
            ]
        };
        let player = VnPlayer::new(chapter);
        assert_eq!(player.current_text, "Reach this");
    }

    #[test]
    fn test_theme_aspect_ratio_serialization() {
        let theme = Theme {
            textbox_color: None,
            frame_color: None,
            show_character_frames: None,
            show_textbox_frame: None,
            character_frame_image: None,
            aspect_ratio: Some(AspectRatio::Portrait),
        };
        let json = serde_json::to_string(&theme).unwrap();
        assert!(json.contains("\"aspect_ratio\":\"Portrait\""));

        let deserialized: Theme = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.aspect_ratio, Some(AspectRatio::Portrait));
    }

    #[test]
    fn test_theme_backwards_compatibility_without_aspect() {
        let json = r#"{"textbox_color":null,"frame_color":null,"show_character_frames":null,"show_textbox_frame":null}"#;
        let deserialized: Theme = serde_json::from_str(json).unwrap();
        assert_eq!(deserialized.aspect_ratio, None);
        assert_eq!(deserialized.character_frame_image, None);
    }

    #[test]
    fn test_player_chapter_aspect_helper() {
        let chapter = Chapter {
            title: "Vertical VN".to_string(),
            theme: Some(Theme {
                textbox_color: None,
                frame_color: None,
                show_character_frames: None,
                show_textbox_frame: None,
                character_frame_image: None,
                aspect_ratio: Some(AspectRatio::Portrait),
            }),
            actions: vec![],
        };
        let player = VnPlayer::new(chapter);
        assert_eq!(player.chapter_aspect(), Some(AspectRatio::Portrait));
    }

    #[test]
    fn test_character_show_update_and_hide_sequence() {
        let chapter = Chapter {
            title: "Chars".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter { character_id: "alice".to_string(), image_path: "a1.png".to_string(), expression: None, position: None },
                Action::ShowCharacter { character_id: "bob".to_string(), image_path: "b1.png".to_string(), expression: None, position: None },
                Action::ShowCharacter { character_id: "alice".to_string(), image_path: "a2.png".to_string(), expression: None, position: None },
                Action::Dialogue { speaker_name: Some("Alice".to_string()), text: "Hi".to_string(), audio_path: None },
                Action::HideCharacter { character_id: "alice".to_string() },
                Action::Dialogue { speaker_name: Some("Bob".to_string()), text: "Bye".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let mut player = VnPlayer::new_with_settings(chapter, &settings);

        assert_eq!(player.active_characters.len(), 2);
        let alice = player.active_characters.iter().find(|c| c.id == "alice").unwrap();
        assert_eq!(alice.image_path, "a2.png");

        player.next_action(&settings);
        assert_eq!(player.active_characters.len(), 1);
        assert_eq!(player.active_characters[0].id, "bob");
    }

    #[test]
    fn test_set_background_and_missing_image_aspect_fallback() {
        let chapter = Chapter {
            title: "BG".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground { image_path: "does_not_exist_bg.png".to_string(), transition: None },
                Action::Dialogue { speaker_name: None, text: "Szene".to_string(), audio_path: None },
            ],
        };
        let player = VnPlayer::new_with_settings(chapter, &Settings::default());
        assert_eq!(player.current_background.as_deref(), Some("does_not_exist_bg.png"));
        assert!((player.current_bg_aspect - (16.0 / 9.0)).abs() < 1e-6);
    }

    #[test]
    fn test_choice_option_jumps_to_target_and_falls_through_on_missing() {
        let settings = Settings::default();
        let chapter = Chapter {
            title: "Choices".to_string(),
            theme: None,
            actions: vec![
                Action::Choice {
                    question: "Wohin?".to_string(),
                    options: vec![
                        ChoiceOption { text: "A".to_string(), target_label: "lbl_a".to_string(), condition: None },
                        ChoiceOption { text: "Fehlend".to_string(), target_label: "missing".to_string(), condition: None },
                    ],
                },
                Action::Dialogue { speaker_name: None, text: "Fallback".to_string(), audio_path: None },
                Action::Label { name: "lbl_a".to_string() },
                Action::Dialogue { speaker_name: None, text: "Route A".to_string(), audio_path: None },
            ],
        };

        let mut player_valid = VnPlayer::new_with_settings(chapter.clone(), &settings);
        assert!(player_valid.waiting_for_choice.is_some());
        player_valid.choose_option("lbl_a", &settings);
        assert!(player_valid.waiting_for_choice.is_none());
        assert_eq!(player_valid.current_text, "Route A");

        let mut player_missing = VnPlayer::new_with_settings(chapter, &settings);
        player_missing.choose_option("missing", &settings);
        assert!(player_missing.waiting_for_choice.is_none());
        assert_eq!(player_missing.current_text, "Fallback");
    }

    #[test]
    fn test_jump_to_missing_label_advances_safely() {
        let chapter = Chapter {
            title: "MissingJump".to_string(),
            theme: None,
            actions: vec![
                Action::Jump { target_label: "nowhere".to_string() },
                Action::Dialogue { speaker_name: None, text: "Danach".to_string(), audio_path: None },
            ],
        };
        let player = VnPlayer::new_with_settings(chapter, &Settings::default());
        assert!(!player.is_finished);
        assert_eq!(player.current_text, "Danach");
    }

    #[test]
    fn test_zero_text_speed_multiplier_is_clamped_and_finite() {
        let chapter = Chapter {
            title: "ZeroSpeed".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: None,
                text: "Hallo Welt".to_string(),
                audio_path: None,
            }],
        };
        let settings = Settings {
            text_speed_multiplier: 0.0,
            ..Settings::default()
        };
        let player = VnPlayer::new_with_settings(chapter, &settings);
        assert!(player.text_target_duration.is_finite());
        assert!(player.text_target_duration > 0.0);
    }

    #[test]
    fn test_from_save_backwards_compat_without_waiting_for_choice() {
        let legacy_json = r#"{
            "chapter": { "title": "Alt", "theme": null, "actions": [] },
            "current_index": 0,
            "current_background": null,
            "current_bg_aspect": 1.7777778,
            "active_characters": [],
            "current_speaker": "Alice",
            "current_text": "Alter Spielstand",
            "history": [],
            "current_bgm": null
        }"#;
        let save: SaveState = serde_json::from_str(legacy_json).expect("legacy save parses");
        assert!(save.waiting_for_choice.is_none());

        let restored = VnPlayer::from_save(save, &Settings::default());
        assert!(restored.waiting_for_choice.is_none());
        assert_eq!(restored.current_text, "Alter Spielstand");
        assert_eq!(restored.current_speaker.as_deref(), Some("Alice"));
    }

    #[test]
    fn test_layout_override_and_audio_pause_resume_safe() {
        let chapter = Chapter {
            title: "AudioLayout".to_string(),
            theme: None,
            actions: vec![
                Action::PlayMusic { audio_path: "".to_string() },
                Action::Dialogue { speaker_name: None, text: "Test".to_string(), audio_path: None },
            ],
        };
        let mut player = VnPlayer::new_with_settings(chapter, &Settings::default());
        assert!(player.current_bgm.is_none());
        player.set_layout_override(AspectRatio::Portrait);
        assert_eq!(player.layout_override, Some(AspectRatio::Portrait));
        player.pause_audio();
        player.resume_audio();
    }

    #[test]
    fn test_project_expression_resolution_and_default_theme() {
        let mut expressions = BTreeMap::new();
        expressions.insert("smile".to_string(), "assets/pictures/characters/alice_smile.png".to_string());

        let project = ProjectManifest {
            title: "Projekt".to_string(),
            description: None,
            start_chapter: None,
            default_theme: Some(Theme {
                aspect_ratio: Some(AspectRatio::Portrait),
                ..Theme::default()
            }),
            characters: vec![CharacterProfile {
                id: "alice".to_string(),
                display_name: "Alice".to_string(),
                name_color: Some([255, 100, 100, 255]),
                default_sprite: Some("assets/pictures/characters/alice_default.png".to_string()),
                expressions,
                voice_profile: None,
            }],
            chapters: vec![],
        };

        let chapter = Chapter {
            title: "Expr".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "".to_string(),
                    expression: Some("smile".to_string()),
                    position: None,
                },
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Hallo!".to_string(),
                    audio_path: None,
                },
            ],
        };

        let player = VnPlayer::new_with_project(chapter, &Settings::default(), Some(project));
        assert_eq!(player.chapter_aspect(), Some(AspectRatio::Portrait));
        assert_eq!(player.active_characters.len(), 1);
        assert_eq!(player.active_characters[0].image_path, "assets/pictures/characters/alice_smile.png");
        assert!(player.preload_uris.contains(&"file://assets/pictures/characters/alice_smile.png".to_string()));
    }

    #[test]
    fn test_load_chapter_transitions_and_guards_loops() {
        let unique = format!(
            "vn_creator_ch_chain_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();

        let ch2_path = dir.join("ch2.json");
        let ch2 = Chapter {
            title: "Kapitel 2".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: Some("Bob".to_string()),
                text: "Willkommen in Kapitel 2".to_string(),
                audio_path: None,
            }],
        };
        std::fs::write(&ch2_path, serde_json::to_string(&ch2).unwrap()).unwrap();

        let ch1 = Chapter {
            title: "Kapitel 1".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "a.png".to_string(),
                    expression: None,
                    position: None,
                },
                Action::LoadChapter {
                    chapter_path: ch2_path.to_string_lossy().to_string(),
                },
            ],
        };
        let player = VnPlayer::new_with_project(ch1, &Settings::default(), None);
        assert_eq!(player.chapter.title, "Kapitel 2");
        assert_eq!(player.current_text, "Willkommen in Kapitel 2");
        assert!(player.active_characters.is_empty());
        assert!(player.error_message.is_none());

        // Self-referencing chapter loop hits hop limit cleanly
        let loop_path = dir.join("loop.json");
        let loop_ch = Chapter {
            title: "Loop".to_string(),
            theme: None,
            actions: vec![Action::LoadChapter {
                chapter_path: loop_path.to_string_lossy().to_string(),
            }],
        };
        std::fs::write(&loop_path, serde_json::to_string(&loop_ch).unwrap()).unwrap();
        let looped = VnPlayer::new_with_project(loop_ch, &Settings::default(), None);
        assert!(looped.is_finished);
        assert!(looped.error_message.as_deref().is_some_and(|m| m.contains("Wechsellimit")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_variables_add_and_jump_if_loop_and_branching() {
        use crate::models::{CompareOp, Condition};

        let chapter = Chapter {
            title: "Vars".to_string(),
            theme: None,
            actions: vec![
                Action::SetVar { name: "count".to_string(), value: VarValue::Int(0) },
                Action::Label { name: "inc".to_string() },
                Action::AddVar { name: "count".to_string(), delta: 1 },
                Action::JumpIf {
                    condition: Condition {
                        var: "count".to_string(),
                        op: CompareOp::Lt,
                        value: VarValue::Int(3),
                    },
                    target_label: "inc".to_string(),
                },
                Action::Dialogue { speaker_name: None, text: "Fertig".to_string(), audio_path: None },
            ],
        };
        let player = VnPlayer::new_with_project(chapter, &Settings::default(), None);
        assert_eq!(player.current_text, "Fertig");
        assert_eq!(player.variables.get("count"), Some(&VarValue::Int(3)));
        assert!(player.error_message.is_none());
    }

    #[test]
    fn test_conditional_choice_filtering_and_empty_skip() {
        use crate::models::{CompareOp, Condition};

        let chapter = Chapter {
            title: "CondChoice".to_string(),
            theme: None,
            actions: vec![
                Action::SetVar { name: "has_key".to_string(), value: VarValue::Bool(false) },
                Action::Choice {
                    question: "Tür".to_string(),
                    options: vec![
                        ChoiceOption {
                            text: "Mit Schlüssel öffnen".to_string(),
                            target_label: "open".to_string(),
                            condition: Some(Condition {
                                var: "has_key".to_string(),
                                op: CompareOp::Eq,
                                value: VarValue::Bool(true),
                            }),
                        },
                        ChoiceOption {
                            text: "Zurück".to_string(),
                            target_label: "back".to_string(),
                            condition: None,
                        },
                    ],
                },
                Action::Label { name: "back".to_string() },
                Action::Choice {
                    question: "Unsichtbar".to_string(),
                    options: vec![ChoiceOption {
                        text: "Nur mit Flag".to_string(),
                        target_label: "open".to_string(),
                        condition: Some(Condition {
                            var: "has_key".to_string(),
                            op: CompareOp::Eq,
                            value: VarValue::Bool(true),
                        }),
                    }],
                },
                Action::Dialogue { speaker_name: None, text: "Weiter nach Skip".to_string(), audio_path: None },
                Action::Label { name: "open".to_string() },
                Action::Dialogue { speaker_name: None, text: "Offen".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let mut player = VnPlayer::new_with_project(chapter, &settings, None);
        let opts = &player.waiting_for_choice.as_ref().unwrap().1;
        assert_eq!(opts.len(), 1);
        assert_eq!(opts[0].text, "Zurück");

        player.choose_option("back", &settings);
        assert!(player.waiting_for_choice.is_none());
        assert_eq!(player.current_text, "Weiter nach Skip");
    }

    #[test]
    fn test_variables_persist_across_save_and_load_chapter() {
        let unique = format!(
            "vn_creator_var_ch_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();
        let ch2_path = dir.join("ch2.json");
        let ch2 = Chapter {
            title: "Ch2".to_string(),
            theme: None,
            actions: vec![
                Action::AddVar { name: "points".to_string(), delta: 5 },
                Action::Dialogue { speaker_name: None, text: "Ch2".to_string(), audio_path: None },
            ],
        };
        std::fs::write(&ch2_path, serde_json::to_string(&ch2).unwrap()).unwrap();

        let ch1 = Chapter {
            title: "Ch1".to_string(),
            theme: None,
            actions: vec![
                Action::SetVar { name: "points".to_string(), value: VarValue::Int(2) },
                Action::LoadChapter { chapter_path: ch2_path.to_string_lossy().to_string() },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(ch1, &settings, None);
        assert_eq!(player.variables.get("points"), Some(&VarValue::Int(7)));

        let save_json = serde_json::to_string(&player.export_save()).unwrap();
        let restored = VnPlayer::from_save(serde_json::from_str(&save_json).unwrap(), &settings);
        assert_eq!(restored.variables.get("points"), Some(&VarValue::Int(7)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_new_at_index_reconstructs_stage_and_variables() {
        let chapter = Chapter {
            title: "PlayFrom".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground { image_path: "bg.png".to_string(), transition: None },
                Action::ShowCharacter { character_id: "alice".to_string(), image_path: "a.png".to_string(), expression: None, position: None },
                Action::SetVar { name: "trust".to_string(), value: VarValue::Int(4) },
                Action::Dialogue { speaker_name: None, text: "Übersprungen".to_string(), audio_path: None },
                Action::Dialogue { speaker_name: Some("Alice".to_string()), text: "Ab hier".to_string(), audio_path: None },
            ],
        };
        let player = VnPlayer::new_at_index(chapter, 4, &Settings::default(), None);
        assert_eq!(player.current_background.as_deref(), Some("bg.png"));
        assert_eq!(player.active_characters.len(), 1);
        assert_eq!(player.variables.get("trust"), Some(&VarValue::Int(4)));
        assert_eq!(player.current_text, "Ab hier");
    }

    #[test]
    fn test_background_transitions_and_screen_effect_state() {
        let chapter = Chapter {
            title: "Trans".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground { image_path: "bg1.png".to_string(), transition: Some(TransitionEffect::Instant) },
                Action::Dialogue { speaker_name: None, text: "Eins".to_string(), audio_path: None },
                Action::SetBackground { image_path: "bg2.png".to_string(), transition: Some(TransitionEffect::FadeToBlack) },
                Action::ScreenEffect { effect: ScreenEffectKind::FlashRed, duration_secs: 0.6 },
                Action::Dialogue { speaker_name: None, text: "Zwei".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let mut player = VnPlayer::new_with_project(chapter, &settings, None);
        assert_eq!(player.bg_fade, 1.0);
        assert_eq!(player.bg_transition, TransitionEffect::Instant);

        player.next_action(&settings);
        assert_eq!(player.previous_background.as_deref(), Some("bg1.png"));
        assert_eq!(player.current_background.as_deref(), Some("bg2.png"));
        assert_eq!(player.bg_transition, TransitionEffect::FadeToBlack);
        assert_eq!(player.bg_fade, 0.0);
        assert_eq!(player.active_effect, Some((ScreenEffectKind::FlashRed, 0.0, 0.6)));
    }

    #[test]
    fn test_per_character_fades_and_three_active_characters() {
        let chapter = Chapter {
            title: "MultiChar".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter { character_id: "a".to_string(), image_path: "a.png".to_string(), expression: None, position: Some(CharacterPosition::Left) },
                Action::ShowCharacter { character_id: "b".to_string(), image_path: "b.png".to_string(), expression: None, position: Some(CharacterPosition::Center) },
                Action::Dialogue { speaker_name: None, text: "Zwei".to_string(), audio_path: None },
                Action::ShowCharacter { character_id: "c".to_string(), image_path: "c.png".to_string(), expression: None, position: Some(CharacterPosition::Right) },
                Action::Dialogue { speaker_name: Some("c".to_string()), text: "Drei".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let mut player = VnPlayer::new_with_project(chapter, &settings, None);
        player.char_fades.insert("a".to_string(), 1.0);
        player.char_fades.insert("b".to_string(), 1.0);

        player.next_action(&settings);
        assert_eq!(player.active_characters.len(), 3);
        assert_eq!(player.char_fade_for("a"), 1.0);
        assert_eq!(player.char_fade_for("b"), 1.0);
        assert_eq!(player.char_fade_for("c"), 0.0);
    }

    #[test]
    fn test_save_to_path_and_load_from_path_slot_roundtrip() {
        let unique = format!(
            "vn_creator_slot_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        let slot = dir.join("slot_1.json");

        let chapter = Chapter {
            title: "SlotKapitel".to_string(),
            theme: None,
            actions: vec![
                Action::SetVar { name: "ok".to_string(), value: VarValue::Bool(true) },
                Action::Dialogue { speaker_name: Some("Alice".to_string()), text: "Gespeichert".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        player.save_to_path(&slot).unwrap();

        let label = VnPlayer::read_save_slot_label(&slot).unwrap();
        assert!(label.contains("SlotKapitel"));

        let loaded = VnPlayer::load_from_path(&slot, &settings).unwrap();
        assert_eq!(loaded.current_text, "Gespeichert");
        assert_eq!(loaded.variables.get("ok"), Some(&VarValue::Bool(true)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn make_harness(
        size: egui::Vec2,
        player: VnPlayer,
        settings: Settings,
    ) -> egui_kittest::Harness<'static, (VnPlayer, Settings)> {
        egui_kittest::Harness::builder()
            .with_size(size)
            .with_step_dt(1.0 / 60.0)
            .build_ui_state(
                |ui, (p, s): &mut (VnPlayer, Settings)| {
                    p.ui(ui, s);
                },
                (player, settings),
            )
    }

    #[test]
    fn test_ui_player_dialogue_skip_and_advance_by_button_and_click() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "UI Flow".to_string(),
            theme: None,
            actions: vec![
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Erster Dialogsatz".to_string(),
                    audio_path: None,
                },
                Action::Dialogue {
                    speaker_name: Some("Bob".to_string()),
                    text: "Zweiter Dialogsatz".to_string(),
                    audio_path: None,
                },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(1200.0, 800.0), player, settings);
        harness.step();

        assert!(harness.query_by_label("⏭ Überspringen").is_some());
        harness.get_by_label("⏭ Überspringen").click();
        harness.run_steps(2);

        assert!(harness.query_by_label("Weiter ➡").is_some());
        harness.get_by_label("Weiter ➡").click();
        harness.run_steps(2);
        assert_eq!(harness.state().0.current_text, "Zweiter Dialogsatz");

        harness.get_by_label("⏭ Überspringen").click();
        harness.run_steps(2);
        harness.get_by_label("Zweiter Dialogsatz").click();
        harness.run_steps(2);

        assert!(harness.state().0.is_finished);
        assert!(harness.query_by_label("Kapitel beendet.").is_some());
    }

    #[test]
    fn test_ui_player_portrait_9_16_layout_and_multi_character() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "Portrait".to_string(),
            theme: Some(Theme {
                aspect_ratio: Some(AspectRatio::Portrait),
                ..Theme::default()
            }),
            actions: vec![
                Action::ShowCharacter {
                    character_id: "a".to_string(),
                    image_path: "".to_string(),
                    expression: None,
                    position: Some(CharacterPosition::Left),
                },
                Action::ShowCharacter {
                    character_id: "b".to_string(),
                    image_path: "".to_string(),
                    expression: None,
                    position: Some(CharacterPosition::Center),
                },
                Action::ShowCharacter {
                    character_id: "c".to_string(),
                    image_path: "".to_string(),
                    expression: None,
                    position: Some(CharacterPosition::Right),
                },
                Action::ScreenEffect {
                    effect: ScreenEffectKind::FlashWhite,
                    duration_secs: 0.2,
                },
                Action::Dialogue {
                    speaker_name: Some("b".to_string()),
                    text: "Drei Charaktere".to_string(),
                    audio_path: None,
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Zweite Szene".to_string(),
                    audio_path: None,
                },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(450.0, 800.0), player, settings);
        harness.run_steps(3);

        // First Space skips typewriter, second Space advances
        harness.key_press(egui::Key::Space);
        harness.run_steps(2);
        assert!(harness.query_by_label("Drei Charaktere").is_some());

        harness.key_press(egui::Key::Space);
        harness.run_steps(2);
        assert_eq!(harness.state().0.current_text, "Zweite Szene");
    }

    #[test]
    fn test_ui_player_escape_opens_and_closes_pause_menu() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "PauseTest".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: None,
                text: "Laufendes Spiel".to_string(),
                audio_path: None,
            }],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(1200.0, 800.0), player, settings);
        harness.step();
        assert!(!harness.state().0.is_in_menu);

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().0.is_in_menu);
        assert!(harness.query_by_label("▶ Weiterlesen").is_some());

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(!harness.state().0.is_in_menu);
    }

    #[test]
    fn test_ui_player_choice_filtering_and_button_click() {
        use crate::models::{CompareOp, Condition};
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "ChoiceUI".to_string(),
            theme: None,
            actions: vec![
                Action::Choice {
                    question: "Entscheide dich!".to_string(),
                    options: vec![
                        ChoiceOption {
                            text: "Option A".to_string(),
                            target_label: "a".to_string(),
                            condition: None,
                        },
                        ChoiceOption {
                            text: "Option B".to_string(),
                            target_label: "b".to_string(),
                            condition: None,
                        },
                        ChoiceOption {
                            text: "Versteckt".to_string(),
                            target_label: "a".to_string(),
                            condition: Some(Condition {
                                var: "secret".to_string(),
                                op: CompareOp::Eq,
                                value: VarValue::Bool(true),
                            }),
                        },
                    ],
                },
                Action::Label { name: "a".to_string() },
                Action::Dialogue { speaker_name: None, text: "Ziel A".to_string(), audio_path: None },
                Action::Label { name: "b".to_string() },
                Action::Dialogue { speaker_name: None, text: "Ziel B".to_string(), audio_path: None },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(1200.0, 800.0), player, settings);
        harness.run_steps(2);

        assert!(harness.query_by_label("Versteckt").is_none());
        assert!(harness.query_by_label("Option A").is_some());
        assert!(harness.query_by_label("Option B").is_some());

        harness.get_by_label("Option A").click();
        harness.run_steps(2);
        assert!(harness.state().0.waiting_for_choice.is_none());
        assert_eq!(harness.state().0.current_text, "Ziel A");
    }

    #[test]
    fn test_ui_player_logbook_and_auto_skip_toggles() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "LogAndModes".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: Some("Alice".to_string()),
                text: "Text im Log".to_string(),
                audio_path: None,
            }],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(1200.0, 800.0), player, settings);
        harness.run_steps(2);

        harness.get_by_label("📜 Log").click();
        harness.run_steps(4);
        assert!(harness.state().0.show_history);
        assert!(harness.query_by_label("Logbuch").is_some());

        harness.get_by_label("❌ Schließen").click();
        harness.run_steps(2);
        assert!(!harness.state().0.show_history);

        harness.get_by_label("🔄 Auto").click();
        harness.run_steps(2);
        assert!(harness.state().0.auto_mode);
        assert!(!harness.state().0.skip_mode);

        harness.get_by_label("⏩ Skip").click();
        harness.run_steps(2);
        assert!(harness.state().0.skip_mode);
        assert!(!harness.state().0.auto_mode);
    }

    #[test]
    fn test_ui_player_preloader_missing_asset_does_not_softlock() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "MissingAsset".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground {
                    image_path: "assets/definitely_missing_test_bg.png".to_string(),
                    transition: None,
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Weiter trotz fehlendem Bild".to_string(),
                    audio_path: None,
                },
            ],
        };
        let settings = Settings::default();
        let player = VnPlayer::new_with_project(chapter, &settings, None);
        let mut harness = make_harness(egui::vec2(1200.0, 800.0), player, settings);
        egui_extras::install_image_loaders(&harness.ctx);

        for _ in 0..30 {
            harness.step();
            if !harness.state().0.is_loading {
                break;
            }
        }
        harness.run_steps(2);

        assert!(!harness.state().0.is_loading);
        assert!(harness.state().0.error_message.is_some());
        assert!(harness.query_by_label("OK").is_some());

        harness.get_by_label("OK").click();
        harness.run_steps(2);
        assert!(harness.state().0.error_message.is_none());
    }
