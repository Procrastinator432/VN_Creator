use crate::editor::VnEditor;
use crate::mcp::tools::{export_bundle, BundleExportOptions, BundleExportReport};
use crate::models::{AspectRatio, Chapter, CharacterProfile, ProjectManifest, Theme};
use eframe::egui;
use std::path::PathBuf;

pub struct ProjectEditor {
    pub manifest: ProjectManifest,
    last_saved_manifest: ProjectManifest,
    pub project_path: PathBuf,
    active_tab: usize,
    selected_character: Option<usize>,
    new_chapter_input: String,
    new_expr_key: String,
    new_expr_path: String,
    export_output_dir: String,
    export_entry_chapter: String,
    export_include_project: bool,
    export_include_executable: bool,
    export_report: Option<BundleExportReport>,
    export_error: Option<String>,
    status_message: Option<String>,
    error_message: Option<String>,
    pub pending_play_chapter: Option<String>,
    pub pending_edit_chapter: Option<String>,
    pub pending_project_sync: Option<ProjectManifest>,
}

impl ProjectEditor {
    pub fn new(existing: Option<ProjectManifest>) -> Self {
        let manifest = existing.unwrap_or_else(|| ProjectManifest {
            title: "Neues Projekt".to_string(),
            ..ProjectManifest::default()
        });
        Self::with_manifest_and_path(manifest, PathBuf::from("project.json"))
    }

    pub fn with_manifest_and_path(manifest: ProjectManifest, path: PathBuf) -> Self {
        let selected_character = if manifest.characters.is_empty() {
            None
        } else {
            Some(0)
        };
        Self {
            last_saved_manifest: manifest.clone(),
            manifest,
            project_path: path,
            active_tab: 0,
            selected_character,
            new_chapter_input: String::new(),
            new_expr_key: String::new(),
            new_expr_path: String::new(),
            export_output_dir: "exports/release_bundle".to_string(),
            export_entry_chapter: String::new(),
            export_include_project: true,
            export_include_executable: false,
            export_report: None,
            export_error: None,
            status_message: None,
            error_message: None,
            pending_play_chapter: None,
            pending_edit_chapter: None,
            pending_project_sync: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.manifest != self.last_saved_manifest
    }

    pub fn save(&mut self) -> Result<(), String> {
        if let Some(theme) = &mut self.manifest.default_theme {
            VnEditor::process_optional_asset_path(
                &mut theme.character_frame_image,
                "assets/pictures/frames",
            );
        }
        for ch in &mut self.manifest.characters {
            VnEditor::process_optional_asset_path(
                &mut ch.default_sprite,
                "assets/pictures/characters",
            );
            for sprite in ch.expressions.values_mut() {
                VnEditor::process_asset_path(sprite, "assets/pictures/characters");
            }
        }

        let json = serde_json::to_string_pretty(&self.manifest)
            .map_err(|e| format!("Fehler bei der Serialisierung: {}", e))?;
        if let Some(parent) = self.project_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&self.project_path, json).map_err(|e| {
            format!(
                "Konnte '{}' nicht speichern: {}",
                self.project_path.display(),
                e
            )
        })?;
        self.last_saved_manifest = self.manifest.clone();
        self.pending_project_sync = Some(self.manifest.clone());
        self.status_message = Some(format!("Gespeichert: {}", self.project_path.display()));
        Ok(())
    }

    pub fn scan_workspace_chapters(&mut self) -> usize {
        let mut found = Vec::new();
        if let Ok(entries) = std::fs::read_dir(".") {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let file_name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(n) => n,
                    None => continue,
                };
                if file_name == "settings.json" || file_name == "project.json" {
                    continue;
                }
                if let Ok(content) = std::fs::read_to_string(&path)
                    && serde_json::from_str::<Chapter>(&content).is_ok()
                {
                    found.push(file_name.to_string());
                }
            }
        }
        found.sort();

        let mut added = 0;
        for name in found {
            if !self.manifest.chapters.contains(&name) {
                self.manifest.chapters.push(name);
                added += 1;
            }
        }
        if self.manifest.start_chapter.is_none()
            && let Some(first) = self.manifest.chapters.first()
        {
            self.manifest.start_chapter = Some(first.clone());
        }
        added
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("project_top_panel").show_inside(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                if ui.button("💾 Speichern").clicked()
                    && let Err(err) = self.save()
                {
                    self.error_message = Some(err);
                }
                if ui.button("📂 Projekt laden").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .pick_file()
                {
                    match std::fs::read_to_string(&path) {
                        Ok(content) => match serde_json::from_str::<ProjectManifest>(&content) {
                            Ok(loaded) => {
                                self.project_path = path;
                                self.last_saved_manifest = loaded.clone();
                                self.manifest = loaded.clone();
                                self.selected_character = if self.manifest.characters.is_empty() {
                                    None
                                } else {
                                    Some(0)
                                };
                                self.pending_project_sync = Some(loaded);
                                self.status_message = Some(format!(
                                    "Geladen: {}",
                                    self.project_path.display()
                                ));
                            }
                            Err(e) => {
                                self.error_message = Some(format!(
                                    "Fehler beim Parsen von '{}':\n\n{}",
                                    path.display(),
                                    e
                                ));
                            }
                        },
                        Err(e) => {
                            self.error_message = Some(format!(
                                "Konnte Datei '{}' nicht öffnen:\n\n{}",
                                path.display(),
                                e
                            ));
                        }
                    }
                }
                if ui.button("✨ Neues Projekt").clicked() {
                    let fresh = ProjectManifest {
                        title: "Neues Projekt".to_string(),
                        ..ProjectManifest::default()
                    };
                    self.manifest = fresh;
                    self.project_path = PathBuf::from("project.json");
                    self.selected_character = None;
                    self.export_report = None;
                    self.export_error = None;
                    self.status_message = Some("Neues Projekt erstellt (noch nicht gespeichert).".to_string());
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.is_dirty() {
                        ui.label(
                            egui::RichText::new("● Ungespeichert")
                                .color(egui::Color32::YELLOW),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("✅ Gespeichert")
                                .color(egui::Color32::LIGHT_GREEN),
                        );
                    }
                    if let Some(msg) = &self.status_message {
                        ui.separator();
                        ui.label(egui::RichText::new(msg).weak().small());
                    }
                });
            });
        });

        if let Some(err) = self.error_message.clone() {
            let mut close = false;
            egui::Window::new("❌ Projekt-Fehler")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(egui::RichText::new(err).color(egui::Color32::LIGHT_RED));
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        if ui.button("OK").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                self.error_message = None;
            }
        }

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.heading("🗂 Projekt-Studio");
            ui.label(
                egui::RichText::new(format!("Manifest: {}", self.project_path.display()))
                    .weak()
                    .small(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.active_tab == 0, "📋 Projekt & Kapitel")
                    .clicked()
                {
                    self.active_tab = 0;
                }
                if ui
                    .selectable_label(self.active_tab == 1, "🧑 Charaktere")
                    .clicked()
                {
                    self.active_tab = 1;
                }
                if ui
                    .selectable_label(self.active_tab == 2, "📦 Bundle-Export")
                    .clicked()
                {
                    self.active_tab = 2;
                }
            });
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                0 => self.render_project_tab(ui),
                1 => self.render_characters_tab(ui),
                _ => self.render_export_tab(ui),
            });
        });
    }

    fn render_project_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Projekttitel:");
            ui.text_edit_singleline(&mut self.manifest.title);
        });

        ui.add_space(6.0);
        ui.label("Beschreibung:");
        let mut desc = self.manifest.description.clone().unwrap_or_default();
        if ui
            .add(
                egui::TextEdit::multiline(&mut desc)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            self.manifest.description = if desc.trim().is_empty() {
                None
            } else {
                Some(desc)
            };
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Startkapitel:");
            let mut start_txt = self.manifest.start_chapter.clone().unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut start_txt)
                        .hint_text("z.B. test_chapter.json"),
                )
                .changed()
            {
                self.manifest.start_chapter = if start_txt.trim().is_empty() {
                    None
                } else {
                    Some(start_txt)
                };
            }
            if !self.manifest.chapters.is_empty() {
                let selected_label = self
                    .manifest
                    .start_chapter
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Wählen...");
                egui::ComboBox::from_id_salt("project_start_chapter_pick")
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        for ch in &self.manifest.chapters {
                            if ui
                                .selectable_label(
                                    self.manifest.start_chapter.as_deref() == Some(ch.as_str()),
                                    ch,
                                )
                                .clicked()
                            {
                                self.manifest.start_chapter = Some(ch.clone());
                            }
                        }
                    });
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.heading("Kapitel-Liste");

        ui.horizontal(|ui| {
            if ui.button("🔍 Kapitel im Ordner scannen").clicked() {
                let added = self.scan_workspace_chapters();
                self.status_message = Some(format!("{} Kapitel neu hinzugefügt.", added));
            }
        });

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_chapter_input)
                    .hint_text("kapitel_1.json"),
            );
            if ui.button("➕ Kapitel hinzufügen").clicked() {
                let trimmed = self.new_chapter_input.trim().to_string();
                if !trimmed.is_empty() && !self.manifest.chapters.contains(&trimmed) {
                    self.manifest.chapters.push(trimmed.clone());
                    if self.manifest.start_chapter.is_none() {
                        self.manifest.start_chapter = Some(trimmed);
                    }
                    self.new_chapter_input.clear();
                }
            }
        });

        ui.add_space(6.0);
        let mut to_remove: Option<usize> = None;
        let mut to_swap: Option<(usize, usize)> = None;
        let len = self.manifest.chapters.len();

        if len == 0 {
            ui.label(
                egui::RichText::new("Noch keine Kapitel eingetragen.")
                    .italics()
                    .color(egui::Color32::GRAY),
            );
        } else {
            for (idx, ch) in self.manifest.chapters.iter().enumerate() {
                ui.push_id(("proj_ch", idx), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("{}. {}", idx + 1, ch));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("🗑").on_hover_text("Kapitel entfernen").clicked() {
                                to_remove = Some(idx);
                            }
                            if idx + 1 < len && ui.button("⬇").clicked() {
                                to_swap = Some((idx, idx + 1));
                            }
                            if idx > 0 && ui.button("⬆").clicked() {
                                to_swap = Some((idx, idx - 1));
                            }
                            if ui.button("✏").on_hover_text("Im Editor öffnen").clicked() {
                                self.pending_edit_chapter = Some(ch.clone());
                            }
                            if ui.button("▶").on_hover_text("Im Player starten").clicked() {
                                self.pending_play_chapter = Some(ch.clone());
                            }
                        });
                    });
                });
            }
        }

        if let Some((a, b)) = to_swap {
            self.manifest.chapters.swap(a, b);
        }
        if let Some(idx) = to_remove {
            let removed = self.manifest.chapters.remove(idx);
            if self.manifest.start_chapter.as_deref() == Some(removed.as_str()) {
                self.manifest.start_chapter = self.manifest.chapters.first().cloned();
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.collapsing("🎨 Standard-Theme (Fallback für Kapitel)", |ui| {
            let mut delete_theme = false;
            if self.manifest.default_theme.is_none() {
                if ui.button("✨ Standard-Theme erstellen").clicked() {
                    self.manifest.default_theme = Some(Theme::default());
                }
            } else {
                if let Some(theme) = &mut self.manifest.default_theme {
                    VnEditor::color_edit(ui, "Textbox Farbe:", &mut theme.textbox_color);
                    VnEditor::color_edit(ui, "Rahmen Farbe:", &mut theme.frame_color);
                    ui.separator();
                    let mut show_char = theme.show_character_frames.unwrap_or(false);
                    if ui
                        .checkbox(&mut show_char, "Charakter-Rahmen anzeigen (Farbe)")
                        .changed()
                    {
                        theme.show_character_frames = Some(show_char);
                    }
                    let mut show_box = theme.show_textbox_frame.unwrap_or(false);
                    if ui
                        .checkbox(&mut show_box, "Textbox-Rahmen anzeigen")
                        .changed()
                    {
                        theme.show_textbox_frame = Some(show_box);
                    }
                    ui.separator();
                    VnEditor::optional_path_edit_with_browser(
                        ui,
                        "Charakter-Rahmen (Bild):",
                        &mut theme.character_frame_image,
                        "assets/pictures/frames",
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Format / Seitenverhältnis:");
                        let current_aspect = theme.aspect_ratio.unwrap_or(AspectRatio::Auto);
                        egui::ComboBox::from_id_salt("project_theme_aspect_ratio")
                            .selected_text(current_aspect.as_str())
                            .show_ui(ui, |ui| {
                                for aspect in [
                                    AspectRatio::Auto,
                                    AspectRatio::Landscape,
                                    AspectRatio::Portrait,
                                ] {
                                    if ui
                                        .selectable_label(current_aspect == aspect, aspect.as_str())
                                        .clicked()
                                    {
                                        theme.aspect_ratio = Some(aspect);
                                    }
                                }
                            });
                        if theme.aspect_ratio.is_some() && ui.button("🗑 Reset").clicked() {
                            theme.aspect_ratio = None;
                        }
                    });
                    ui.separator();
                    if ui.button("🗑 Standard-Theme löschen").clicked() {
                        delete_theme = true;
                    }
                }
                if delete_theme {
                    self.manifest.default_theme = None;
                }
            }
        });
    }

    fn render_characters_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("➕ Charakter hinzufügen").clicked() {
                let mut n = self.manifest.characters.len() + 1;
                let mut candidate = format!("char_{}", n);
                while self
                    .manifest
                    .characters
                    .iter()
                    .any(|c| c.id.eq_ignore_ascii_case(&candidate))
                {
                    n += 1;
                    candidate = format!("char_{}", n);
                }
                self.manifest.characters.push(CharacterProfile {
                    id: candidate,
                    display_name: "Neuer Charakter".to_string(),
                    ..CharacterProfile::default()
                });
                self.selected_character = Some(self.manifest.characters.len() - 1);
            }

            for (idx, ch) in self.manifest.characters.iter().enumerate() {
                let label = format!("{} ({})", ch.display_name, ch.id);
                if ui
                    .selectable_label(self.selected_character == Some(idx), label)
                    .clicked()
                {
                    self.selected_character = Some(idx);
                }
            }
        });

        ui.separator();

        let Some(sel) = self.selected_character else {
            ui.label(
                egui::RichText::new("Noch keine Charaktere angelegt.")
                    .italics()
                    .color(egui::Color32::GRAY),
            );
            return;
        };
        if sel >= self.manifest.characters.len() {
            self.selected_character = self.manifest.characters.len().checked_sub(1);
            return;
        }

        let mut remove_char = false;
        let ch = &mut self.manifest.characters[sel];

        ui.horizontal(|ui| {
            ui.label("ID:");
            ui.text_edit_singleline(&mut ch.id);
            ui.label("Anzeigename:");
            ui.text_edit_singleline(&mut ch.display_name);
        });
        VnEditor::color_edit(ui, "Namensfarbe:", &mut ch.name_color);

        ui.horizontal(|ui| {
            ui.label("Voice-Profil (TTS / KI):");
            let mut voice_txt = ch.voice_profile.clone().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut voice_txt).hint_text("z.B. Lilynn"))
                .changed()
            {
                ch.voice_profile = if voice_txt.trim().is_empty() {
                    None
                } else {
                    Some(voice_txt)
                };
            }
        });

        VnEditor::optional_path_edit_with_browser(
            ui,
            "Standard-Sprite:",
            &mut ch.default_sprite,
            "assets/pictures/characters",
        );

        ui.add_space(10.0);
        ui.label(egui::RichText::new("Ausdrücke (expressions)").strong());

        let expr_keys: Vec<String> = ch.expressions.keys().cloned().collect();
        let mut expr_to_remove: Option<String> = None;
        for key in expr_keys {
            ui.push_id(("expr", sel, &key), |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&key).strong());
                    if let Some(sprite_path) = ch.expressions.get_mut(&key) {
                        ui.text_edit_singleline(sprite_path);
                        if ui.button("📂 Wahl").clicked()
                            && let Some(picked) =
                                VnEditor::pick_asset_path("assets/pictures/characters")
                        {
                            *sprite_path = picked;
                        }
                    }
                    if ui.button("🗑").on_hover_text("Ausdruck entfernen").clicked() {
                        expr_to_remove = Some(key.clone());
                    }
                });
            });
        }
        if let Some(k) = expr_to_remove {
            ch.expressions.remove(&k);
        }

        ui.horizontal(|ui| {
            ui.label("Key:");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_expr_key)
                    .desired_width(110.0)
                    .hint_text("happy"),
            );
            ui.label("Sprite-Pfad:");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_expr_path)
                    .hint_text("assets/pictures/characters/alice_happy.png"),
            );
            if ui.button("📂").on_hover_text("Sprite auswählen").clicked()
                && let Some(picked) = VnEditor::pick_asset_path("assets/pictures/characters")
            {
                self.new_expr_path = picked;
            }
            if ui.button("➕ Ausdruck hinzufügen").clicked() {
                let key = self.new_expr_key.trim().to_string();
                let path = self.new_expr_path.trim().to_string();
                if !key.is_empty() {
                    ch.expressions.insert(key, path);
                    self.new_expr_key.clear();
                    self.new_expr_path.clear();
                }
            }
        });

        ui.add_space(12.0);
        if ui
            .button(egui::RichText::new("🗑 Charakter entfernen").color(egui::Color32::LIGHT_RED))
            .clicked()
        {
            remove_char = true;
        }

        if remove_char {
            self.manifest.characters.remove(sel);
            self.selected_character = if self.manifest.characters.is_empty() {
                None
            } else {
                Some(sel.min(self.manifest.characters.len() - 1))
            };
        }
    }

    fn render_export_tab(&mut self, ui: &mut egui::Ui) {
        ui.label("Exportiert das Startkapitel, erreichbare Folgekapitel, optional project.json, alle referenzierten Assets und optional die Executable in einen Ordner im Workspace.");
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label("Zielordner (im Workspace):");
            ui.text_edit_singleline(&mut self.export_output_dir);
        });
        ui.horizontal(|ui| {
            ui.label("Startkapitel (optional, Standard aus Projekt):");
            ui.add(
                egui::TextEdit::singleline(&mut self.export_entry_chapter).hint_text(
                    self.manifest
                        .start_chapter
                        .as_deref()
                        .unwrap_or("test_chapter.json"),
                ),
            );
        });
        ui.checkbox(&mut self.export_include_project, "project.json mitkopieren");
        ui.checkbox(
            &mut self.export_include_executable,
            "Programm-Executable mitkopieren",
        );

        ui.add_space(10.0);
        if ui.button("📦 Bundle jetzt exportieren").clicked() {
            let entry_chapter = if self.export_entry_chapter.trim().is_empty() {
                self.manifest.start_chapter.clone()
            } else {
                Some(self.export_entry_chapter.trim().to_string())
            };
            let opts = BundleExportOptions {
                output_dir: self.export_output_dir.trim().to_string(),
                entry_chapter,
                project_path: self.project_path.to_string_lossy().to_string(),
                include_project: self.export_include_project,
                include_executable: self.export_include_executable,
            };
            match export_bundle(&opts) {
                Ok(report) => {
                    self.export_report = Some(report);
                    self.export_error = None;
                }
                Err(err) => {
                    self.export_report = None;
                    self.export_error = Some(err);
                }
            }
        }

        if let Some(err) = &self.export_error {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(format!("❌ Export fehlgeschlagen: {}", err)).color(egui::Color32::LIGHT_RED));
        }

        if let Some(report) = &self.export_report {
            ui.add_space(8.0);
            egui::Frame::default()
                .fill(egui::Color32::from_rgb(24, 38, 28))
                .stroke(egui::Stroke::new(1.0, egui::Color32::LIGHT_GREEN))
                .corner_radius(6.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "✅ Export abgeschlossen nach '{}' ({} Bytes)",
                            report.output_dir, report.total_bytes
                        ))
                        .color(egui::Color32::LIGHT_GREEN)
                        .strong(),
                    );
                    ui.label(format!(
                        "Kapitel ({}): {}",
                        report.chapters_copied.len(),
                        report.chapters_copied.join(", ")
                    ));
                    ui.label(format!("Assets kopiert: {}", report.assets_copied.len()));
                    if report.executable_copied {
                        ui.label("Executable mitkopiert: Ja");
                    }
                    if !report.missing_assets.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "⚠ Fehlende Assets ({}): {}",
                                report.missing_assets.len(),
                                report.missing_assets.join(", ")
                            ))
                            .color(egui::Color32::YELLOW),
                        );
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_editor_dirty_and_save_to_temp_path() {
        let dir = std::env::temp_dir().join(format!(
            "vn_creator_proj_editor_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("project.json");

        let manifest = ProjectManifest {
            title: "Demo".to_string(),
            ..ProjectManifest::default()
        };
        let mut editor = ProjectEditor::with_manifest_and_path(manifest, path.clone());
        assert!(!editor.is_dirty());

        editor.manifest.title = "Demo Geändert".to_string();
        editor.manifest.characters.push(CharacterProfile {
            id: "alice".to_string(),
            display_name: "Alice".to_string(),
            ..CharacterProfile::default()
        });
        assert!(editor.is_dirty());

        editor.save().expect("save succeeds");
        assert!(!editor.is_dirty());
        assert!(editor.pending_project_sync.is_some());

        let loaded = ProjectManifest::load_from(&path).expect("saved manifest loads");
        assert_eq!(loaded.title, "Demo Geändert");
        assert_eq!(loaded.characters.len(), 1);
        assert_eq!(loaded.characters[0].id, "alice");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_ui_project_editor_tabs_character_expressions_and_chapter_actions() {
        use egui_kittest::kittest::Queryable;

        let path = std::env::temp_dir().join("vn_creator_unused_ui_project.json");
        let manifest = ProjectManifest {
            title: "Studio UI".to_string(),
            ..ProjectManifest::default()
        };
        let editor = ProjectEditor::with_manifest_and_path(manifest, path);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .build_ui_state(
                |ui, ed: &mut ProjectEditor| {
                    ed.ui(ui);
                },
                editor,
            );
        harness.step();

        // Tab 1: Characters & expressions
        harness.get_by_label("🧑 Charaktere").click();
        harness.run_steps(2);
        harness.get_by_label("➕ Charakter hinzufügen").click();
        harness.run_steps(2);
        assert_eq!(harness.state().manifest.characters.len(), 1);
        assert!(harness.state().is_dirty());

        harness.state_mut().new_expr_key = "happy".to_string();
        harness.state_mut().new_expr_path = "assets/pictures/characters/happy.png".to_string();
        harness.run_steps(2);
        harness.get_by_label("➕ Ausdruck hinzufügen").click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().manifest.characters[0]
                .expressions
                .get("happy")
                .map(String::as_str),
            Some("assets/pictures/characters/happy.png")
        );

        // Tab 0: Chapters & pending edit action
        harness.get_by_label("📋 Projekt & Kapitel").click();
        harness.run_steps(2);
        harness.state_mut().new_chapter_input = "kapitel_1.json".to_string();
        harness.run_steps(2);
        harness.get_by_label("➕ Kapitel hinzufügen").click();
        harness.run_steps(2);
        assert_eq!(harness.state().manifest.chapters, vec!["kapitel_1.json"]);

        harness.get_by_label("✏").click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().pending_edit_chapter.as_deref(),
            Some("kapitel_1.json")
        );

        // Tab 2: Bundle export renders without touching disk
        harness.get_by_label("📦 Bundle-Export").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("📦 Bundle jetzt exportieren").is_some());
    }
}
