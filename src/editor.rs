use eframe::egui;
use crate::models::{Chapter, Action, Theme, ChoiceOption, AspectRatio};
use crate::settings::Settings;
use std::path::PathBuf;
use std::collections::HashMap;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

pub struct VnEditor {
    pub chapter: Chapter,
    last_saved_chapter: Chapter,
    pub collapsed_states: Vec<bool>,
    pub selected_action: Option<usize>,
    pub error_message: Option<String>,
    _audio_stream: Option<MixerDeviceSink>,
    audio_player: Option<Player>,
    audio_durations: HashMap<String, String>,
}

struct AudioEditorCtx<'a> {
    stream: Option<&'a MixerDeviceSink>,
    player: &'a mut Option<Player>,
    durations: &'a mut HashMap<String, String>,
    volume: f32,
}

impl VnEditor {
    pub fn new() -> Self {
        let stream_handle = DeviceSinkBuilder::open_default_sink().ok();
        let player = stream_handle.as_ref().map(|s| Player::connect_new(s.mixer()));
        let empty_chapter = Chapter {
            title: String::new(),
            theme: None,
            actions: vec![],
        };
        Self {
            chapter: empty_chapter.clone(),
            last_saved_chapter: empty_chapter,
            collapsed_states: vec![],
            selected_action: None,
            error_message: None,
            _audio_stream: stream_handle,
            audio_player: player,
            audio_durations: HashMap::new(),
        }
    }

    pub fn with_chapter(chapter: Chapter) -> Self {
        let mut editor = Self::new();
        editor.collapsed_states = vec![false; chapter.actions.len()];
        editor.last_saved_chapter = chapter.clone();
        editor.chapter = chapter;
        editor
    }

    pub fn is_dirty(&self) -> bool {
        self.chapter != self.last_saved_chapter
    }

    fn color_edit(ui: &mut egui::Ui, label: &str, color_opt: &mut Option<[u8; 4]>) {
        ui.horizontal(|ui| {
            ui.label(label);
            let array = color_opt.unwrap_or([200, 200, 200, 255]);
            let mut egui_color = egui::Color32::from_rgba_unmultiplied(array[0], array[1], array[2], array[3]);
            if ui.color_edit_button_srgba(&mut egui_color).changed() {
                *color_opt = Some([egui_color.r(), egui_color.g(), egui_color.b(), egui_color.a()]);
            }
            if color_opt.is_some() && ui.button("🗑 Reset").clicked() {
                *color_opt = None;
            }
        });
    }

    fn optional_text_edit(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) {
        ui.horizontal(|ui| {
            ui.label(label);
            let mut current_text = value.clone().unwrap_or_default();
            if ui.text_edit_singleline(&mut current_text).changed() {
                *value = if current_text.trim().is_empty() { None } else { Some(current_text) };
            }
        });
    }

    fn pick_asset_path(default_folder: &str) -> Option<String> {
        let start_dir = PathBuf::from(default_folder);
        let mut dialog = rfd::FileDialog::new();

        if start_dir.exists() {
            dialog = dialog.set_directory(&start_dir);
        }

        if default_folder.contains("pictures") {
            dialog = dialog.add_filter("Bilder", &["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tiff", "tga"]);
        } else if default_folder.contains("audio") {
            dialog = dialog.add_filter("Audio", &["mp3", "wav", "ogg"]);
        }

        if let Some(picked_path) = dialog.pick_file() {
            if let Ok(cwd) = std::env::current_dir()
                && let Ok(rel) = picked_path.strip_prefix(&cwd)
            {
                return Some(rel.to_string_lossy().replace('\\', "/"));
            }
            if let Some(pos) = picked_path.components().position(|c| c.as_os_str() == "assets") {
                let rel: PathBuf = picked_path.components().skip(pos).collect();
                return Some(rel.to_string_lossy().replace('\\', "/"));
            }
            return Some(picked_path.to_string_lossy().replace('\\', "/"));
        }
        None
    }

    fn path_edit_with_browser(ui: &mut egui::Ui, label: &str, path_string: &mut String, default_folder: &str) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.text_edit_singleline(path_string);
            if ui.button("📂 Wahl").clicked()
                && let Some(new_path) = Self::pick_asset_path(default_folder) {
                    *path_string = new_path;
                }
        });

        if default_folder.contains("pictures") && !path_string.trim().is_empty() {
            ui.add_space(5.0);
            let screen_height = ui.ctx().content_rect().height();
            let dynamic_height = (screen_height * 0.15).clamp(60.0, 250.0);

            ui.horizontal(|ui| {
                ui.set_min_height(dynamic_height);
                ui.add(egui::Image::new(format!("file://{}", path_string))
                    .max_height(dynamic_height)
                    .corner_radius(4.0)
                );
            });
        }
    }

    fn optional_path_edit_with_browser(ui: &mut egui::Ui, label: &str, value: &mut Option<String>, default_folder: &str) {
        let mut current_text = value.clone().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(label);
            ui.text_edit_singleline(&mut current_text);
            if ui.button("📂 Wahl").clicked()
                && let Some(new_path) = Self::pick_asset_path(default_folder) {
                    current_text = new_path;
                }
            if value.is_some() && ui.button("🗑 Reset").clicked() {
                current_text.clear();
            }
        });
        *value = if current_text.trim().is_empty() { None } else { Some(current_text.clone()) };

        if default_folder.contains("pictures") && !current_text.trim().is_empty() {
            ui.add_space(5.0);
            let screen_height = ui.ctx().content_rect().height();
            let dynamic_height = (screen_height * 0.12).clamp(50.0, 180.0);

            ui.horizontal(|ui| {
                ui.set_min_height(dynamic_height);
                ui.add(egui::Image::new(format!("file://{}", current_text))
                    .max_height(dynamic_height)
                    .corner_radius(4.0)
                );
            });
        }
    }

    fn audio_path_edit_with_browser(
        ui: &mut egui::Ui,
        label: &str,
        path_string: &mut String,
        default_folder: &str,
        ctx: &mut AudioEditorCtx,
    ) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.text_edit_singleline(path_string);
            if ui.button("📂 Wahl").clicked()
                && let Some(new_path) = Self::pick_asset_path(default_folder) {
                    *path_string = new_path;
                }

            if !path_string.trim().is_empty() {
                if ui.button("▶").clicked()
                    && let (Some(stream), Some(player)) = (ctx.stream, &mut ctx.player)
                    && let Ok(file) = std::fs::File::open(&*path_string)
                {
                    let new_player = Player::connect_new(stream.mixer());
                    new_player.set_volume(ctx.volume);
                    if let Ok(src) = Decoder::try_from(file) {
                        new_player.append(src);
                    }
                    *player = new_player;
                }
                if ui.button("⏹").clicked()
                    && let Some(player) = &ctx.player
                {
                    player.stop();
                }

                if !ctx.durations.contains_key(path_string)
                    && let Ok(file) = std::fs::File::open(&*path_string)
                    && let Ok(src) = Decoder::try_from(file)
                {
                    let dur_str = if let Some(d) = src.total_duration() {
                        format!("{:02}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
                    } else {
                        "??:??".to_string()
                    };
                    ctx.durations.insert(path_string.clone(), dur_str);
                }

                if let Some(d_str) = ctx.durations.get(path_string) {
                    ui.label(egui::RichText::new(format!("⏱ {}", d_str)).weak());
                } else {
                    ui.label(egui::RichText::new("⚠ Datei?").color(egui::Color32::YELLOW));
                }
            }
        });
    }

    fn optional_audio_path_edit_with_browser(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut Option<String>,
        default_folder: &str,
        ctx: &mut AudioEditorCtx,
    ) {
        let mut current_text = value.clone().unwrap_or_default();
        Self::audio_path_edit_with_browser(ui, label, &mut current_text, default_folder, ctx);
        *value = if current_text.trim().is_empty() { None } else { Some(current_text) };
    }

    fn process_asset_path(original_path: &mut String, target_folder: &str) {
        if original_path.trim().is_empty() { return; }
        let path = std::path::Path::new(original_path.as_str());
        if original_path.starts_with("assets/") || original_path.starts_with("assets\\") { return; }
        if path.exists() {
            let _ = std::fs::create_dir_all(target_folder);
            if let Some(file_name) = path.file_name() {
                let mut target = PathBuf::from(target_folder).join(file_name);
                let src_canon = std::fs::canonicalize(path).ok();
                if target.exists() {
                    if let (Some(src), Ok(dst)) = (src_canon.as_ref(), std::fs::canonicalize(&target))
                        && src == &dst
                    {
                        *original_path = target.to_string_lossy().replace('\\', "/");
                        return;
                    }
                    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
                    let ext = path.extension().and_then(|s| s.to_str());
                    let mut counter = 1usize;
                    loop {
                        let candidate_name = match ext {
                            Some(e) => format!("{}_{}.{}", stem, counter, e),
                            None => format!("{}_{}", stem, counter),
                        };
                        let candidate = PathBuf::from(target_folder).join(candidate_name);
                        if !candidate.exists() {
                            target = candidate;
                            break;
                        }
                        if let (Some(src), Ok(dst)) = (src_canon.as_ref(), std::fs::canonicalize(&candidate))
                            && src == &dst
                        {
                            *original_path = candidate.to_string_lossy().replace('\\', "/");
                            return;
                        }
                        counter += 1;
                    }
                }
                if std::fs::copy(path, &target).is_ok() {
                    *original_path = target.to_string_lossy().replace('\\', "/");
                }
            }
        }
    }

    fn process_optional_asset_path(original_path: &mut Option<String>, target_folder: &str) {
        if let Some(path_str) = original_path {
            let mut temp = path_str.clone();
            Self::process_asset_path(&mut temp, target_folder);
            *original_path = Some(temp);
        }
    }
}

impl VnEditor {
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &Settings) {
        let mut trigger_save = false;
        let mut trigger_add_bg = false;
        let mut trigger_add_char = false;
        let mut trigger_add_hide_char = false;
        let mut trigger_add_dialogue = false;
        let mut trigger_add_music = false;
        let mut trigger_add_sfx = false;
        let mut trigger_add_label = false;
        let mut trigger_add_jump = false;
        let mut trigger_add_choice = false;
        let mut trigger_select_up = false;
        let mut trigger_select_down = false;
        let mut trigger_move_up = false;
        let mut trigger_move_down = false;
        let mut trigger_delete = false;
        
        let binds = &settings.keybindings;
        let typing = ui.ctx().egui_wants_keyboard_input();
        if binds.editor_save.is_pressed(ui) && (!typing || binds.editor_save.ctrl || binds.editor_save.alt) {
            trigger_save = true;
        }
        if !typing {
            if binds.editor_add_bg.is_pressed(ui) { trigger_add_bg = true; }
            if binds.editor_add_char.is_pressed(ui) { trigger_add_char = true; }
            if binds.editor_add_hide_char.is_pressed(ui) { trigger_add_hide_char = true; }
            if binds.editor_add_dialogue.is_pressed(ui) { trigger_add_dialogue = true; }
            if binds.editor_add_music.is_pressed(ui) { trigger_add_music = true; }
            if binds.editor_add_sfx.is_pressed(ui) { trigger_add_sfx = true; }
            if binds.editor_add_label.is_pressed(ui) { trigger_add_label = true; }
            if binds.editor_add_jump.is_pressed(ui) { trigger_add_jump = true; }
            if binds.editor_add_choice.is_pressed(ui) { trigger_add_choice = true; }
            if binds.editor_select_up.is_pressed(ui) { trigger_select_up = true; }
            if binds.editor_select_down.is_pressed(ui) { trigger_select_down = true; }
            if binds.editor_move_up.is_pressed(ui) { trigger_move_up = true; }
            if binds.editor_move_down.is_pressed(ui) { trigger_move_down = true; }
            if binds.editor_delete_action.is_pressed(ui) { trigger_delete = true; }
        }

        let VnEditor { chapter, last_saved_chapter, collapsed_states, selected_action, error_message, _audio_stream, audio_player, audio_durations } = self;

        if let Some(err) = error_message {
            let mut close = false;
            egui::Window::new("❌ Fehler")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(egui::RichText::new(&*err).color(egui::Color32::LIGHT_RED));
                    ui.add_space(15.0);
                    ui.vertical_centered(|ui| {
                        if ui.button("OK").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                *error_message = None;
            }
        }

        if trigger_select_up {
            if let Some(sel) = selected_action {
                if *sel > 0 { *sel -= 1; }
            } else if !chapter.actions.is_empty() {
                *selected_action = Some(chapter.actions.len() - 1);
            }
        }
        if trigger_select_down {
            if let Some(sel) = selected_action {
                if *sel < chapter.actions.len() - 1 { *sel += 1; }
            } else if !chapter.actions.is_empty() {
                *selected_action = Some(0);
            }
        }

        let mut action_to_delete = None;
        let mut action_to_swap = None;

        if trigger_move_up
            && let Some(sel) = selected_action
                && *sel > 0 { action_to_swap = Some((*sel, *sel - 1)); }
        if trigger_move_down
            && let Some(sel) = selected_action
                && *sel < chapter.actions.len() - 1 { action_to_swap = Some((*sel, *sel + 1)); }
        if trigger_delete
            && let Some(sel) = selected_action {
                action_to_delete = Some(*sel);
                *selected_action = None;
            }

        egui::Panel::top("top_panel").show_inside(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                if ui.button("💾 Speichern").clicked() || trigger_save {
                    let safe_title: String = chapter.title.trim().replace(" ", "_").chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c)).collect();
                    let name = if safe_title.is_empty() { "neues_kapitel.json".to_string() } else { format!("{}.json", safe_title) };
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name(&name).save_file() {
                        for action in &mut chapter.actions {
                            match action {
                                Action::SetBackground { image_path } => Self::process_asset_path(image_path, "assets/pictures/backgrounds"),
                                Action::ShowCharacter { image_path, .. } => Self::process_asset_path(image_path, "assets/pictures/characters"),
                                Action::HideCharacter { .. } => {},
                                Action::Label { .. } => {},
                                Action::Jump { .. } => {},
                                Action::Choice { .. } => {},
                                Action::LoadChapter { .. } => {},
                                Action::Dialogue { audio_path, .. } => Self::process_optional_asset_path(audio_path, "assets/audio/voices"),
                                Action::PlayMusic { audio_path } => Self::process_asset_path(audio_path, "assets/audio/music"),
                                Action::PlaySound { audio_path } => Self::process_asset_path(audio_path, "assets/audio/sfx"),
                            }
                        }
                        if let Some(theme) = &mut chapter.theme {
                            Self::process_optional_asset_path(&mut theme.character_frame_image, "assets/pictures/frames");
                        }
                        match serde_json::to_string_pretty(&chapter) {
                            Ok(json_str) => {
                                if let Err(e) = std::fs::write(&path, json_str) {
                                    *error_message = Some(format!("Fehler beim Speichern der Datei:\n\n{}", e));
                                } else {
                                    *last_saved_chapter = chapter.clone();
                                }
                            }
                            Err(e) => {
                                *error_message = Some(format!("Fehler bei der Serialisierung:\n\n{}", e));
                            }
                        }
                    }
                }
                if ui.button("📂 Laden").clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                        match std::fs::read_to_string(&path) {
                            Ok(s) => match serde_json::from_str::<Chapter>(&s) {
                                Ok(loaded) => {
                                    *chapter = loaded.clone();
                                    *last_saved_chapter = loaded;
                                    *collapsed_states = vec![false; chapter.actions.len()];
                                    *selected_action = None;
                                    audio_durations.clear();
                                }
                                Err(e) => {
                                    *error_message = Some(format!("Fehler beim Parsen der Datei '{}':\n\n{}", path.display(), e));
                                }
                            },
                            Err(e) => {
                                *error_message = Some(format!("Konnte Datei '{}' nicht öffnen:\n\n{}", path.display(), e));
                            }
                        }
                    }
            });
        });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.heading("Visual Novel Editor");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Kapitel Titel:");
                ui.add(egui::TextEdit::singleline(&mut chapter.title).hint_text("Neues Kapitel"));
            });

            ui.add_space(10.0);

            ui.collapsing("🎨 Kapitel-Design (Theme)", |ui| {
                let mut delete_theme = false;
                if chapter.theme.is_none() {
                    if ui.button("✨ Eigenes Theme erstellen").clicked() {
                        chapter.theme = Some(Theme {
                            textbox_color: None,
                            frame_color: None,
                            show_character_frames: None,
                            show_textbox_frame: None,
                            character_frame_image: None,
                            aspect_ratio: None,
                        });
                    }
                } else {
                    if let Some(theme) = &mut chapter.theme {
                        ui.vertical(|ui| {
                            Self::color_edit(ui, "Textbox Farbe:", &mut theme.textbox_color);
                            Self::color_edit(ui, "Rahmen Farbe:", &mut theme.frame_color);
                            ui.separator();
                            let mut show_char = theme.show_character_frames.unwrap_or(false);
                            if ui.checkbox(&mut show_char, "Charakter-Rahmen anzeigen (Farbe)").changed() { theme.show_character_frames = Some(show_char); }
                            let mut show_box = theme.show_textbox_frame.unwrap_or(false);
                            if ui.checkbox(&mut show_box, "Textbox-Rahmen anzeigen").changed() { theme.show_textbox_frame = Some(show_box); }
                            ui.separator();
                            Self::optional_path_edit_with_browser(ui, "Charakter-Rahmen (Bild):", &mut theme.character_frame_image, "assets/pictures/frames");
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Format / Seitenverhältnis:");
                                let current_aspect = theme.aspect_ratio.unwrap_or(AspectRatio::Auto);
                                egui::ComboBox::from_id_salt("theme_aspect_ratio_select")
                                    .selected_text(current_aspect.as_str())
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(current_aspect == AspectRatio::Auto, AspectRatio::Auto.as_str()).clicked() {
                                            theme.aspect_ratio = Some(AspectRatio::Auto);
                                        }
                                        if ui.selectable_label(current_aspect == AspectRatio::Landscape, AspectRatio::Landscape.as_str()).clicked() {
                                            theme.aspect_ratio = Some(AspectRatio::Landscape);
                                        }
                                        if ui.selectable_label(current_aspect == AspectRatio::Portrait, AspectRatio::Portrait.as_str()).clicked() {
                                            theme.aspect_ratio = Some(AspectRatio::Portrait);
                                        }
                                    });
                                if theme.aspect_ratio.is_some() && ui.button("🗑 Reset").clicked() {
                                    theme.aspect_ratio = None;
                                }
                            });
                            if theme.aspect_ratio == Some(AspectRatio::Portrait) {
                                ui.horizontal(|ui| {
                                    ui.label("📱 Format ist auf Hochformat (9:16) eingestellt.");
                                    if ui.button("Fenster anpassen (9:16)").clicked() {
                                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(450.0, 800.0)));
                                    }
                                });
                            }
                            ui.separator();
                            if ui.button("🗑 Theme löschen (Standard nutzen)").clicked() { delete_theme = true; }
                        });
                    }
                    if delete_theme { chapter.theme = None; }
                }
            });

            ui.add_space(20.0);

            ui.horizontal(|ui| {
                ui.heading("Aktionen");
                if ui.button("🔽 Alle auf").clicked() {
                    collapsed_states.fill(false);
                }
                if ui.button("🔼 Alle zu").clicked() {
                    collapsed_states.fill(true);
                }
                
                let mut added_action = None;
                if ui.button("➕ BG").clicked() || trigger_add_bg { added_action = Some(Action::SetBackground { image_path: String::new() }); }
                if ui.button("➕ Char").clicked() || trigger_add_char { added_action = Some(Action::ShowCharacter { character_id: String::new(), image_path: String::new(), expression: None }); }
                if ui.button("➖ Hide Char").clicked() || trigger_add_hide_char { added_action = Some(Action::HideCharacter { character_id: String::new() }); }
                if ui.button("➕ Dialog").clicked() || trigger_add_dialogue { added_action = Some(Action::Dialogue { speaker_name: None, text: String::new(), audio_path: None }); }
                if ui.button("➕ Musik").clicked() || trigger_add_music { added_action = Some(Action::PlayMusic { audio_path: String::new() }); }
                if ui.button("🔊 SFX").clicked() || trigger_add_sfx { added_action = Some(Action::PlaySound { audio_path: String::new() }); }
                if ui.button("🏷 Label").clicked() || trigger_add_label { added_action = Some(Action::Label { name: String::new() }); }
                if ui.button("↪ Jump").clicked() || trigger_add_jump { added_action = Some(Action::Jump { target_label: String::new() }); }
                if ui.button("❓ Choice").clicked() || trigger_add_choice { added_action = Some(Action::Choice { question: String::new(), options: vec![] }); }
                if ui.button("📖 Kapitel").clicked() { added_action = Some(Action::LoadChapter { chapter_path: String::new() }); }
                
                if let Some(act) = added_action {
                    if let Some(sel) = selected_action {
                        chapter.actions.insert(*sel + 1, act);
                        collapsed_states.insert(*sel + 1, false);
                        *sel += 1;
                    } else {
                        chapter.actions.push(act);
                        collapsed_states.push(false);
                        *selected_action = Some(chapter.actions.len() - 1);
                    }
                }
            });

            if collapsed_states.len() != chapter.actions.len() { collapsed_states.resize(chapter.actions.len(), false); }

            let existing_labels: Vec<String> = chapter.actions.iter().filter_map(|a| {
                if let Action::Label { name } = a {
                    let t = name.trim();
                    if !t.is_empty() { Some(t.to_string()) } else { None }
                } else {
                    None
                }
            }).collect();

            let mut audio_ctx = AudioEditorCtx {
                stream: _audio_stream.as_ref(),
                player: audio_player,
                durations: audio_durations,
                volume: settings.volume_master,
            };

            egui::ScrollArea::vertical().show(ui, |ui| {
                #[allow(clippy::needless_range_loop)]
                for index in 0..chapter.actions.len() {
                    ui.push_id(index, |ui| {
                        let is_collapsed = collapsed_states[index];
                        let is_selected = Some(index) == *selected_action;
                        
                        let frame_stroke = if is_selected {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 200, 255))
                        } else {
                            egui::Stroke::new(1.0, egui::Color32::from_gray(80))
                        };

                        let inner_response = egui::Frame::default()
                            .stroke(frame_stroke)
                            .corner_radius(6.0)
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("☰");
                                    if ui.button(if is_collapsed { "+" } else { "-" }).clicked() { collapsed_states[index] = !is_collapsed; }
                                    match &chapter.actions[index] {
                                        Action::SetBackground { .. } => ui.label("🌄 Hintergrund"),
                                        Action::ShowCharacter { .. } => ui.label("👤 Charakter"),
                                        Action::HideCharacter { .. } => ui.label("👻 Charakter verbergen"),
                                        Action::Dialogue { .. } => ui.label("💬 Dialog"),
                                        Action::PlayMusic { .. } => ui.label("🎵 Musik"),
                                        Action::PlaySound { .. } => ui.label("🔊 Soundeffekt"),
                                        Action::Label { .. } => ui.label("🏷 Label"),
                                        Action::Jump { .. } => ui.label("↪ Jump"),
                                        Action::Choice { .. } => ui.label("❓ Entscheidung"),
                                        Action::LoadChapter { .. } => ui.label("📖 Folgekapitel"),
                                    };
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("❌").clicked() { action_to_delete = Some(index); }
                                        if index < chapter.actions.len() - 1 && ui.button("⬇").clicked() { action_to_swap = Some((index, index+1)); }
                                        if index > 0 && ui.button("⬆").clicked() { action_to_swap = Some((index, index-1)); }
                                    });
                                });
                                if !is_collapsed {
                                    ui.separator();
                                    match &mut chapter.actions[index] {
                                        Action::SetBackground { image_path } => Self::path_edit_with_browser(ui, "Pfad:", image_path, "assets/pictures/backgrounds"),
                                        Action::ShowCharacter { character_id, image_path, expression } => {
                                            ui.horizontal(|ui| { ui.label("ID:"); ui.text_edit_singleline(character_id); });
                                            Self::optional_text_edit(ui, "Ausdruck:", expression);
                                            Self::path_edit_with_browser(ui, "Pfad:", image_path, "assets/pictures/characters");
                                        }
                                        Action::HideCharacter { character_id } => {
                                            ui.horizontal(|ui| { ui.label("ID:"); ui.text_edit_singleline(character_id); });
                                        }
                                        Action::Label { name } => {
                                            ui.horizontal(|ui| { ui.label("Name:"); ui.text_edit_singleline(name); });
                                        }
                                        Action::Jump { target_label } => {
                                            ui.horizontal(|ui| {
                                                ui.label("Zu Label springen:");
                                                ui.text_edit_singleline(target_label);
                                                if !existing_labels.is_empty() {
                                                    let current = if target_label.trim().is_empty() { "Label wählen..." } else { target_label.as_str() };
                                                    egui::ComboBox::from_id_salt(format!("jump_combo_{}", index))
                                                        .selected_text(current)
                                                        .show_ui(ui, |ui| {
                                                            for lbl in &existing_labels {
                                                                ui.selectable_value(target_label, lbl.clone(), lbl);
                                                            }
                                                        });
                                                }
                                            });
                                        }
                                        Action::Choice { question, options } => {
                                            ui.horizontal(|ui| { ui.label("Frage:"); ui.text_edit_singleline(question); });
                                            ui.separator();
                                            let mut to_remove = None;
                                            for (idx, opt) in options.iter_mut().enumerate() {
                                                ui.horizontal(|ui| {
                                                    ui.label("Antwort:"); ui.text_edit_singleline(&mut opt.text);
                                                    ui.label("➡ Label:"); ui.text_edit_singleline(&mut opt.target_label);
                                                    if !existing_labels.is_empty() {
                                                        let current = if opt.target_label.trim().is_empty() { "Wählen..." } else { opt.target_label.as_str() };
                                                        egui::ComboBox::from_id_salt(format!("choice_combo_{}_{}", index, idx))
                                                            .selected_text(current)
                                                            .show_ui(ui, |ui| {
                                                                for lbl in &existing_labels {
                                                                    ui.selectable_value(&mut opt.target_label, lbl.clone(), lbl);
                                                                }
                                                            });
                                                    }
                                                    if ui.button("❌").clicked() { to_remove = Some(idx); }
                                                });
                                            }
                                            if let Some(idx) = to_remove { options.remove(idx); }
                                            if ui.button("➕ Antwort hinzufügen").clicked() {
                                                options.push(ChoiceOption { text: String::new(), target_label: String::new() });
                                            }
                                        }
                                        Action::Dialogue { speaker_name, text, audio_path } => {
                                            Self::optional_text_edit(ui, "Sprecher:", speaker_name);
                                            let screen_height = ui.ctx().content_rect().height();
                                            let dialog_height = (screen_height * 0.10).max(60.0);
                                            ui.add_sized(egui::vec2(ui.available_width(), dialog_height), egui::TextEdit::multiline(text));
                                            Self::optional_audio_path_edit_with_browser(ui, "Voice:", audio_path, "assets/audio/voices", &mut audio_ctx);
                                        }
                                        Action::PlayMusic { audio_path } => {
                                            Self::audio_path_edit_with_browser(ui, "Musik-Pfad:", audio_path, "assets/audio/music", &mut audio_ctx);
                                        }
                                        Action::PlaySound { audio_path } => {
                                            Self::audio_path_edit_with_browser(ui, "SFX-Pfad:", audio_path, "assets/audio/sfx", &mut audio_ctx);
                                        }
                                        Action::LoadChapter { chapter_path } => {
                                            ui.horizontal(|ui| {
                                                ui.label("Kapitel-JSON:");
                                                ui.text_edit_singleline(chapter_path);
                                                if ui.button("📂 Wahl").clicked()
                                                    && let Some(picked) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file()
                                                {
                                                    let rel = std::env::current_dir()
                                                        .ok()
                                                        .and_then(|cwd| picked.strip_prefix(&cwd).ok().map(PathBuf::from))
                                                        .unwrap_or(picked);
                                                    *chapter_path = rel.to_string_lossy().replace('\\', "/");
                                                }
                                            });
                                        }
                                    }
                                }
                            });
                        
                        if ui.interact(inner_response.response.rect, ui.id().with("select_click"), egui::Sense::click()).clicked() {
                            *selected_action = Some(index);
                        }
                        
                        ui.add_space(5.0);
                    });
                }
            });

            if let Some((i, j)) = action_to_swap { 
                chapter.actions.swap(i, j); 
                collapsed_states.swap(i, j); 
                if Some(i) == *selected_action { *selected_action = Some(j); }
                else if Some(j) == *selected_action { *selected_action = Some(i); }
            }
            if let Some(idx) = action_to_delete { 
                chapter.actions.remove(idx); 
                collapsed_states.remove(idx); 
                if Some(idx) == *selected_action { *selected_action = None; }
                else if let Some(sel) = selected_action
                    && *sel > idx { *sel -= 1; }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_editor_with_chapter() {
        let chapter = Chapter {
            title: "Test".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground { image_path: "assets/pictures/bg.png".to_string() },
                Action::Dialogue { speaker_name: None, text: "Hi".to_string(), audio_path: None },
            ],
        };
        let editor = VnEditor::with_chapter(chapter);
        assert_eq!(editor.collapsed_states.len(), 2);
        assert!(!editor.collapsed_states[0]);
        assert_eq!(editor.chapter.actions.len(), 2);
    }

    #[test]
    fn test_process_asset_path_already_in_assets() {
        let mut path = "assets/pictures/backgrounds/school.png".to_string();
        VnEditor::process_asset_path(&mut path, "assets/pictures/backgrounds");
        assert_eq!(path, "assets/pictures/backgrounds/school.png");
    }

    #[test]
    fn test_process_asset_path_empty() {
        let mut path = String::new();
        VnEditor::process_asset_path(&mut path, "assets/pictures/backgrounds");
        assert!(path.is_empty());
    }

    #[test]
    fn test_editor_dirty_tracking() {
        let mut editor = VnEditor::new();
        assert!(!editor.is_dirty());
        editor.chapter.title = "Geändert".to_string();
        assert!(editor.is_dirty());

        let saved_editor = VnEditor::with_chapter(editor.chapter.clone());
        assert!(!saved_editor.is_dirty());
    }

    #[test]
    fn test_process_asset_path_avoids_overwrite() {
        let unique = format!(
            "vn_creator_asset_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let base_dir = std::env::temp_dir().join(unique);
        let src_dir = base_dir.join("src");
        let dst_dir = base_dir.join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let existing = dst_dir.join("pic.png");
        std::fs::write(&existing, b"existing-content").unwrap();

        let incoming = src_dir.join("pic.png");
        std::fs::write(&incoming, b"new-content").unwrap();

        let mut path_str = incoming.to_string_lossy().to_string();
        VnEditor::process_asset_path(&mut path_str, dst_dir.to_str().unwrap());

        assert!(path_str.ends_with("pic_1.png"), "Expected suffix collision avoidance, got: {}", path_str);
        assert_eq!(std::fs::read(&existing).unwrap(), b"existing-content");
        assert_eq!(std::fs::read(&path_str).unwrap(), b"new-content");

        let _ = std::fs::remove_dir_all(&base_dir);
    }
}
