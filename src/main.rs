mod models;
mod settings;
mod player;
mod editor;
mod project_editor;
pub mod mcp;

use player::VnPlayer;
use editor::VnEditor;
use project_editor::ProjectEditor;
use settings::Settings;
use models::{Chapter, ProjectManifest};
use eframe::egui;

// --- HILFE SYSTEM ---
struct HelpChapter {
    title: &'static str,
    content: &'static str,
}

struct HelpState {
    search_query: String,
    selected_chapter: usize,
    chapters: Vec<HelpChapter>,
}

impl HelpState {
    fn new() -> Self {
        Self {
            search_query: String::new(),
            selected_chapter: 0,
            chapters: vec![
                HelpChapter {
                    title: "1. Grundlagen (Spielen, Auto/Skip & Save-Slots)",
                    content: "Willkommen im Visual Novel Studio!\n\nUm ein Spiel zu starten, klicke im Hauptmenü auf 'Projekt starten' (falls eine project.json vorhanden ist) oder auf 'Spiel laden & starten' und wähle eine Kapitel-JSON (z.B. 'test_chapter.json').\n\nWährend des Lesens:\n- Klick auf den Dialogtext oder Leertaste/Enter überspringt die Tipp-Animation oder blättert weiter.\n- '🔄 Auto' liest Dialoge automatisch weiter; '⏩ Skip' springt schnell bis zur nächsten Entscheidung.\n- Über '📜 Log' kannst du vergangene Dialoge nachlesen.\n- F5 (Quick-Save) und F9 (Quick-Load) bzw. 3 Save-Slots im Pausenmenü (Escape) sichern deinen Fortschritt inkl. Story-Variablen."
                },
                HelpChapter {
                    title: "2. Editor: Kapitel, Undo/Redo & Live-Check",
                    content: "Mit 'Neuen Editor öffnen' erstellst oder bearbeitest du einzelne Kapitel.\n- Aktions-Karten (Dialog, Hintergrund, Charakter, Musik, Effekt, Variablen, Choice, Folgekapitel) lassen sich einklappen, verschieben (⬆/⬇), duplizieren (📋) oder löschen (❌).\n- Undo/Redo über die Buttons oben oder Strg+Z / Strg+Y (bis zu 50 Schritte).\n- Oben rechts zeigt der Live-Validator Fehler und Warnungen an; das Panel springt per Klick direkt zur betroffenen Aktion.\n- Über '🗺 Story-Graph' siehst du Labels, Verzweigungen, Enden und unerreichbare Aktionen live.\n- '▶ Kapitel testen' oder '▶' an einer Karte startet die Vorschau mit '⬅ Zurück zum Editor' ohne Datenverlust."
                },
                HelpChapter {
                    title: "3. Projekt-Studio & Charakter-Ausdrücke",
                    content: "Im '🗂 Projekt-Studio' verwaltest du das zentrale Projekt-Manifest ('project.json'):\n- Tab 'Projekt & Kapitel': Projekttitel, Beschreibung, Startkapitel, Kapitel-Liste (inkl. Ordner-Scan, Sortierung und Direktstart in Player/Editor) sowie Standard-Theme.\n- Tab 'Charaktere': Charakter-Registry mit ID, Anzeigename, Namensfarbe, Voice-Profil (TTS/KI), Standard-Sprite und benannten Ausdrücken (z.B. 'happy', 'angry').\n- Im Kapitel-Editor kannst du bei 'ShowCharacter' direkt aus diesen Charakteren und Ausdrucks-Vorlagen wählen.\n- Tab 'Bundle-Export': Packt Startkapitel, erreichbare Folgekapitel, optional project.json, referenzierte Assets und optional die Executable in einen Export-Ordner."
                },
                HelpChapter {
                    title: "4. Medien, Übergänge & Effekte",
                    content: "Das Studio kopiert gewählte Dateien beim Speichern automatisch in passende Unterordner von 'assets/':\n- Bilder: pictures/backgrounds, pictures/characters, pictures/frames (PNG, JPG, WebP, GIF, BMP, ICO, TIFF, TGA).\n- Audio: audio/music (Schleife), audio/sfx (einmalig), audio/voices (MP3, WAV, OGG).\n\nDarstellung & Effekte:\n- Hintergründe unterstützen Übergänge: Crossfade, Sofort und Über Schwarz.\n- Charaktere können auf Links, Mitte oder Rechts platziert werden (Multi-Charakter-Bühne) und blenden individuell ein.\n- '✨ Bildschirm-Effekt' bietet Shake, Weißer Blitz und Roter Blitz mit konfigurierbarer Dauer.\n- Über das Seitenverhältnis (16:9 Landscape, 9:16 Portrait, Auto) passt sich der Player auch für Mobile/Webtoon-Layouts an."
                },
                HelpChapter {
                    title: "5. Entscheidungen, Variablen & Branching",
                    content: "Für nicht-lineare Geschichten kombinierst du Labels, Sprünge, Entscheidungen und Variablen:\n- Label: Setzt eine Sprungmarke (z.B. 'ende_gut').\n- Jump: Springt direkt zu einem Label.\n- Choice: Zeigt Antwort-Buttons mit Ziel-Label und optionaler Bedingung.\n- SetVar / AddVar: Setzt oder verändert Variablen (Bool, Int, Text).\n- JumpIf: Springt nur bei erfüllter Bedingung (==, !=, >, >=, <, <=); sonst läuft das Kapitel darunter weiter.\n- LoadChapter: Wechselt nahtlos ins nächste Kapitel — alle Story-Variablen bleiben dabei und in Savegames erhalten."
                },
                HelpChapter {
                    title: "6. KI-Workflow & MCP-Server",
                    content: "VN Creator besitzt einen integrierten Model Context Protocol (MCP) Server über stdio:\n  VN_Creator --mcp\n\nDamit können KI-Assistenten (z.B. Claude Desktop, Cursor, Antigravity) über 20 spezialisierte Tools Kapitel lesen, erstellen, gezielt bearbeiten (update_action, delete_actions, replace_actions), validieren, Story-Graphen prüfen, project.json/Charaktere pflegen, Assets importieren, Voicelines gesammelt binden (bind_voice_lines), Bundles exportieren und den Player/Editor starten.\n\nZusätzlich stehen Resources (vn://chapter/..., vn://project/project.json) und 3 Prompts (create_vn_scene, review_and_fix_chapter, produce_voiced_chapter) bereit."
                },
                HelpChapter {
                    title: "7. Tastenkürzel & CLI-Startoptionen",
                    content: "Standard-Tastenkürzel (in den Einstellungen anpassbar):\n- Lesen/Weiter: Leertaste / Enter | Pause-Menü: Escape\n- Quick-Save / Quick-Load: F5 / F9\n- Editor Speichern: Strg+S | Undo / Redo: Strg+Z / Strg+Y\n- Editor Auswahl/Sortierung: Pfeiltasten / Strg+Pfeiltasten | Löschen: Entf\n(Beim Tippen in Textfeldern werden Einzel-Tasten-Shortcuts automatisch blockiert.)\n\nCLI-Startoptionen:\n- VN_Creator --player <pfad.json> (oder direkt <pfad.json>)\n- VN_Creator --editor [pfad.json]\n- VN_Creator --portrait / -v (startet im 9:16 Hochformat)\n- VN_Creator --mcp (startet den MCP-Server über stdio)\n- VN_Creator --help / -h"
                },
            ],
        }
    }
}

// --- ZUSTANDS-MASCHINE ---
enum AppState {
    MainMenu,
    Playing(Box<VnPlayer>),
    Editing(Box<VnEditor>),
    ProjectStudio(Box<ProjectEditor>),
    SettingsMenu,
    HelpMenu(HelpState),
}

struct VisualNovelApp {
    state: AppState,
    settings: Settings,
    project: Option<ProjectManifest>,
    return_to_editor: Option<Box<VnEditor>>,
    show_exit_warning: bool,
    skip_exit_warning: bool,
    error_message: Option<String>,
}

impl VisualNovelApp {
    fn new(initial_state: AppState) -> Self {
        Self {
            state: initial_state,
            settings: Settings::load(),
            project: ProjectManifest::load_default(),
            return_to_editor: None,
            show_exit_warning: false,
            skip_exit_warning: false,
            error_message: None,
        }
    }
}

// HIER ist unsere echte Haupt-App!
impl VisualNovelApp {
    fn load_chapter_file(&mut self, path: &str) -> Option<Chapter> {
        match std::fs::read_to_string(path) {
            Ok(json_string) => match serde_json::from_str::<Chapter>(&json_string) {
                Ok(chapter) => Some(chapter),
                Err(err) => {
                    self.error_message = Some(format!(
                        "Fehler beim Parsen der Datei '{}':\n\n{}",
                        path, err
                    ));
                    None
                }
            },
            Err(err) => {
                self.error_message = Some(format!(
                    "Konnte Datei '{}' nicht öffnen:\n\n{}",
                    path, err
                ));
                None
            }
        }
    }

    fn render_ui(&mut self, ui: &mut egui::Ui) {

        let mut go_back = false;
        let mut go_back_to_editor = false;

        // --- GLOBALE NAVIGATION ---
        // Ein "Zurück"-Knopf, der IMMER ganz oben angezeigt wird, außer wir sind im Hauptmenü
        if !matches!(self.state, AppState::MainMenu) {

            // FIX 2: Panels verlangen jetzt .show_inside(ui, ...) statt .show(ctx, ...)
            egui::Panel::top("global_nav").show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if matches!(self.state, AppState::Playing(_)) && self.return_to_editor.is_some()
                        && ui.button("⬅ Zurück zum Editor").clicked()
                    {
                        go_back_to_editor = true;
                    }

                    if ui.button("⬅ Zurück zum Hauptmenü").clicked() {

                        // Wenn wir im Editor oder Projekt-Studio sind mit ungespeicherten Änderungen UND die Warnung nicht blockiert ist: Popup zeigen!
                        let is_dirty = matches!(&self.state, AppState::Editing(ed) if ed.is_dirty())
                            || matches!(&self.state, AppState::ProjectStudio(pe) if pe.is_dirty());
                        if is_dirty && !self.skip_exit_warning {
                            self.show_exit_warning = true;
                        } else {
                            // Wenn wir im Spiel sind, nichts geändert wurde oder die Warnung übersprungen wird: Direkt zurück!
                            go_back = true;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let is_vert = ui.ctx().content_rect().height() > ui.ctx().content_rect().width();
                        let toggle_txt = if is_vert { "🖥 16:9 Querformat" } else { "📱 9:16 Hochformat" };
                        if ui.button(toggle_txt).clicked() {
                            let next_aspect = if is_vert { models::AspectRatio::Landscape } else { models::AspectRatio::Portrait };
                            let sz = if is_vert { egui::vec2(1200.0, 800.0) } else { egui::vec2(450.0, 800.0) };
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(sz));
                            if let AppState::Playing(player) = &mut self.state {
                                player.set_layout_override(next_aspect);
                            }
                        }
                    });
                });
            });
        }

        // --- DAS WARN-POPUP ---
        if self.show_exit_warning {
            // Ein freischwebendes Fenster, das in der Mitte verankert wird
            // Fenster schweben "über" allem, daher heften wir sie an den Context: ui.ctx()
            egui::Window::new("⚠ Ungespeicherte Änderungen")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label("Bist du sicher, dass du zum Hauptmenü zurückkehren möchtest?");
                    ui.label(egui::RichText::new("Nicht gespeicherte Änderungen gehen dabei verloren!").color(egui::Color32::RED));

                    ui.add_space(15.0);

                    // Die Checkbox, um das Fenster für diese Sitzung abzustellen
                    ui.checkbox(&mut self.skip_exit_warning, "In dieser Sitzung nicht mehr fragen");

                    ui.add_space(15.0);

                    ui.horizontal(|ui| {
                        if ui.button("❌ Abbrechen").clicked() {
                            self.show_exit_warning = false; // Schließt das Popup
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("✅ Ja, verlassen").clicked() {
                                self.show_exit_warning = false;
                                go_back = true; // Löst den Wechsel zum Hauptmenü aus
                            }
                        });
                    });
                });
        }

        // --- DER ZUSTANDS-WECHSEL ---
        if go_back_to_editor
            && let Some(editor) = self.return_to_editor.take()
        {
            self.state = AppState::Editing(editor);
        } else if go_back {
            self.state = AppState::MainMenu;
            self.return_to_editor = None;
            self.show_exit_warning = false; // Zur Sicherheit das Popup schließen
        }

        // --- DAS FEHLER-POPUP ---
        if let Some(err) = &self.error_message {
            let mut close = false;
            egui::Window::new("❌ Fehler beim Laden")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(egui::RichText::new(err).color(egui::Color32::LIGHT_RED));
                    ui.add_space(15.0);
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

        // --- HAUPTBEREICH ANZEIGEN ---
        // FIX 3: Auch hier 'show_inside(ui, ...)'!
        let mut play_from_editor_idx: Option<usize> = None;
        let mut pending_project_sync: Option<ProjectManifest> = None;
        let mut pending_project_play: Option<String> = None;
        let mut pending_project_edit: Option<String> = None;
        egui::CentralPanel::default().show_inside(ui, |ui| {

            match &mut self.state {

                // 1. DAS HAUPTMENÜ
                AppState::MainMenu => {
                    let mut start_pressed = false;
                    let mut editor_pressed = false;
                    let mut settings_pressed = false;
                    let mut help_pressed = false;
                    
                    if self.settings.keybindings.main_start.is_pressed(ui) { start_pressed = true; }
                    if self.settings.keybindings.main_editor.is_pressed(ui) { editor_pressed = true; }
                    if self.settings.keybindings.main_settings.is_pressed(ui) { settings_pressed = true; }
                    if self.settings.keybindings.main_help.is_pressed(ui) { help_pressed = true; }

                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            ui.heading(egui::RichText::new("📖 Visual Novel Studio").size(48.0).color(egui::Color32::from_rgb(120, 190, 255)));
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new("Erschaffe und erlebe interaktive Geschichten").size(24.0).italics().color(egui::Color32::GRAY));
                            ui.add_space(28.0);

                            if let Some(proj) = &self.project
                                && let Some(start_ch) = proj.start_chapter.as_deref().filter(|s| !s.trim().is_empty())
                            {
                                let label = format!("📚 Projekt starten: {}", proj.title);
                                if ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new(label).size(20.0))).clicked() {
                                    match std::fs::read_to_string(start_ch) {
                                        Ok(json_string) => match serde_json::from_str::<Chapter>(&json_string) {
                                            Ok(chapter) => {
                                                self.state = AppState::Playing(Box::new(VnPlayer::new_with_project(
                                                    chapter,
                                                    &self.settings,
                                                    self.project.clone(),
                                                )));
                                            }
                                            Err(err) => {
                                                self.error_message = Some(format!("Fehler beim Parsen der Datei '{}':\n\n{}", start_ch, err));
                                            }
                                        },
                                        Err(err) => {
                                            self.error_message = Some(format!("Konnte Datei '{}' nicht öffnen:\n\n{}", start_ch, err));
                                        }
                                    }
                                }
                                ui.add_space(14.0);
                            }

                            if (ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new("▶ Spiel laden & starten").size(20.0))).clicked() || start_pressed)
                                && let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                                    match std::fs::read_to_string(&path) {
                                        Ok(json_string) => match serde_json::from_str::<Chapter>(&json_string) {
                                            Ok(chapter) => {
                                                self.state = AppState::Playing(Box::new(VnPlayer::new_with_project(
                                                    chapter,
                                                    &self.settings,
                                                    self.project.clone(),
                                                )));
                                            }
                                            Err(err) => {
                                                self.error_message = Some(format!("Fehler beim Parsen der Datei '{}':\n\n{}", path.display(), err));
                                            }
                                        },
                                        Err(err) => {
                                            self.error_message = Some(format!("Konnte Datei '{}' nicht öffnen:\n\n{}", path.display(), err));
                                        }
                                    }
                                }

                            ui.add_space(14.0);

                            if ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new("✏ Neuen Editor öffnen").size(20.0))).clicked() || editor_pressed {
                                self.state = AppState::Editing(Box::new(VnEditor::new()));
                            }

                            ui.add_space(14.0);

                            if ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new("🗂 Projekt-Studio").size(20.0))).clicked() {
                                self.state = AppState::ProjectStudio(Box::new(ProjectEditor::new(self.project.clone())));
                            }

                            ui.add_space(14.0);

                            if ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new("⚙ Einstellungen").size(20.0))).clicked() || settings_pressed {
                                self.state = AppState::SettingsMenu;
                            }

                            ui.add_space(14.0);

                            if ui.add_sized([300.0, 52.0], egui::Button::new(egui::RichText::new("❓ Hilfe & Anleitung").size(20.0))).clicked() || help_pressed {
                                self.state = AppState::HelpMenu(HelpState::new());
                            }

                        });
                    });
                }

                // 2. DAS SPIEL (VnPlayer)
                AppState::Playing(player) => {
                    player.ui(ui, &mut self.settings);
                }

                // 3. DER EDITOR (VnEditor)
                AppState::Editing(editor) => {
                    editor.ui(ui, &self.settings, self.project.as_ref());
                    play_from_editor_idx = editor.pending_play_from.take();
                }

                // 4. PROJEKT-STUDIO (ProjectEditor)
                AppState::ProjectStudio(pe) => {
                    pe.ui(ui);
                    pending_project_sync = pe.pending_project_sync.take();
                    pending_project_play = pe.pending_play_chapter.take();
                    pending_project_edit = pe.pending_edit_chapter.take();
                }

                AppState::SettingsMenu => {
                    let mut return_to_main = false;
                    
                    if self.settings.keybindings.global_back.is_pressed(ui) && self.settings.waiting_for_key.is_none() {
                        return_to_main = true;
                    }
                    
                    egui::Window::new("Einstellungen")
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .collapsible(false)
                        .resizable(false)
                        .show(ui.ctx(), |ui| {
                            ui.vertical_centered(|ui| {
                                self.settings.ui(ui);
                                ui.add_space(20.0);
                                if ui.button(egui::RichText::new("🔙 Zurück zum Hauptmenü").size(18.0)).clicked() {
                                    return_to_main = true;
                                }
                            });
                        });
                    if return_to_main {
                        self.state = AppState::MainMenu;
                    }
                }

                // 5. HILFE MENU
                AppState::HelpMenu(help) => {
                    let mut return_to_main = false;
                    
                    if self.settings.keybindings.global_back.is_pressed(ui) { return_to_main = true; }
                    
                    ui.horizontal(|ui| {
                        ui.heading("❓ Hilfe & Anleitung");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("🔙 Zurück zum Hauptmenü").clicked() {
                                return_to_main = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    
                    ui.horizontal(|ui| {
                        ui.label("🔍 Suche:");
                        ui.text_edit_singleline(&mut help.search_query);
                    });
                    
                    ui.separator();

                    let query = help.search_query.to_lowercase();
                    
                    // Finde passende Kapitel
                    let filtered_chapters: Vec<(usize, &HelpChapter)> = help.chapters
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.title.to_lowercase().contains(&query) || c.content.to_lowercase().contains(&query))
                        .collect();

                    egui::Panel::left("help_chapters").resizable(false).exact_size(250.0).show_inside(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if filtered_chapters.is_empty() {
                                ui.label(egui::RichText::new("Keine Ergebnisse.").italics().color(egui::Color32::GRAY));
                            }
                            for (original_idx, chapter) in filtered_chapters {
                                let is_selected = help.selected_chapter == original_idx;
                                if ui.selectable_label(is_selected, chapter.title).clicked() {
                                    help.selected_chapter = original_idx;
                                }
                            }
                        });
                    });

                    egui::CentralPanel::default().show_inside(ui, |ui| {
                        if help.selected_chapter < help.chapters.len() {
                            let active_chapter = &help.chapters[help.selected_chapter];
                            ui.heading(active_chapter.title);
                            ui.add_space(15.0);
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                ui.label(egui::RichText::new(active_chapter.content).size(16.0));
                            });
                        }
                    });
                    
                    if return_to_main {
                        self.state = AppState::MainMenu;
                    }
                }
            }
        });

        if let Some(proj) = pending_project_sync {
            self.project = Some(proj);
        }
        if let Some(ch_path) = pending_project_play
            && let Some(chapter) = self.load_chapter_file(&ch_path)
        {
            self.state = AppState::Playing(Box::new(VnPlayer::new_with_project(
                chapter,
                &self.settings,
                self.project.clone(),
            )));
        } else if let Some(ch_path) = pending_project_edit
            && let Some(chapter) = self.load_chapter_file(&ch_path)
        {
            self.state = AppState::Editing(Box::new(VnEditor::with_chapter_and_path(
                chapter,
                std::path::PathBuf::from(ch_path),
            )));
        }

        if let Some(start_idx) = play_from_editor_idx
            && let AppState::Editing(editor) = std::mem::replace(&mut self.state, AppState::MainMenu)
        {
            let chapter = editor.chapter.clone();
            self.return_to_editor = Some(editor);
            self.state = AppState::Playing(Box::new(VnPlayer::new_at_index(
                chapter,
                start_idx,
                &self.settings,
                self.project.clone(),
            )));
        }
    }
}

impl eframe::App for VisualNovelApp {
    // FIX 1: eframe 0.34 verlangt 'fn ui' anstelle von 'fn update'
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }
}

fn setup_custom_theme(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    
    style.spacing.item_spacing = egui::vec2(16.0, 16.0);
    style.spacing.button_padding = egui::vec2(20.0, 12.0);
    style.spacing.window_margin = egui::Margin::same(24);
    
    // Erhöhe alle Schriftgrößen um 15%
    for (_text_style, font_id) in style.text_styles.iter_mut() {
        font_id.size *= 1.15;
    }
    
    let mut visuals = egui::Visuals::dark();
    
    // Edle Dunkel-Palette
    visuals.window_fill = egui::Color32::from_rgb(30, 32, 40);
    visuals.panel_fill = egui::Color32::from_rgb(22, 24, 30);
    
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(45, 48, 60);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(65, 130, 230);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(50, 100, 190);
    
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(60, 65, 80));
    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    
    visuals.selection.bg_fill = egui::Color32::from_rgb(65, 130, 230);

    ctx.set_global_style(style);
    ctx.set_visuals(visuals);
}

fn print_cli_help() {
    println!("VN Creator - Visual Novel Studio & Player (v{})", env!("CARGO_PKG_VERSION"));
    println!("\nVerwendung:");
    println!("  VN_Creator                   Startet die GUI im Hauptmenü");
    println!("  VN_Creator --mcp             Startet den Model Context Protocol (MCP) Server über stdio");
    println!("  VN_Creator --player <pfad>   Startet den Player direkt mit der angegebenen Kapitel-JSON");
    println!("  VN_Creator <pfad.json>       Startet den Player direkt mit der angegebenen Datei");
    println!("  VN_Creator --editor [pfad]   Startet den Editor direkt (optional mit geladenem Kapitel)");
    println!("  VN_Creator --portrait, -v    Startet im Hochformat / Portrait (9:16 Mobile-Layout)");
    println!("  VN_Creator --help, -h        Zeigt diese Hilfe an");
}

fn parse_cli_state(args: &[String]) -> AppState {
    if args.len() <= 1 {
        return AppState::MainMenu;
    }

    let mut i = 1;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--player" && i + 1 < args.len() {
            let path = &args[i + 1];
            match std::fs::read_to_string(path) {
                Ok(content) => match serde_json::from_str::<Chapter>(&content) {
                    Ok(chapter) => return AppState::Playing(Box::new(VnPlayer::new(chapter))),
                    Err(e) => eprintln!("Fehler beim Parsen von '{}': {}", path, e),
                },
                Err(e) => eprintln!("Fehler beim Öffnen von '{}': {}", path, e),
            }
            i += 2;
            continue;
        } else if arg == "--editor" {
            if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                let path = &args[i + 1];
                match std::fs::read_to_string(path) {
                    Ok(content) => match serde_json::from_str::<Chapter>(&content) {
                        Ok(chapter) => {
                            return AppState::Editing(Box::new(VnEditor::with_chapter_and_path(
                                chapter,
                                std::path::PathBuf::from(path),
                            )));
                        }
                        Err(e) => eprintln!("Fehler beim Parsen von '{}': {}", path, e),
                    },
                    Err(e) => eprintln!("Fehler beim Öffnen von '{}': {}", path, e),
                }
                i += 2;
                continue;
            } else {
                return AppState::Editing(Box::new(VnEditor::new()));
            }
        } else if arg.ends_with(".json") && !arg.starts_with("--") {
            match std::fs::read_to_string(arg) {
                Ok(content) => match serde_json::from_str::<Chapter>(&content) {
                    Ok(chapter) => return AppState::Playing(Box::new(VnPlayer::new(chapter))),
                    Err(e) => eprintln!("Fehler beim Parsen von '{}': {}", arg, e),
                },
                Err(e) => eprintln!("Fehler beim Öffnen von '{}': {}", arg, e),
            }
        }
        i += 1;
    }

    AppState::MainMenu
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--mcp") {
        mcp::run_mcp_server()?;
        return Ok(());
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_cli_help();
        return Ok(());
    }

    let initial_state = parse_cli_state(&args);

    let mut is_portrait = args.iter().any(|a| a == "--portrait" || a == "--vertical" || a == "-v");
    if !is_portrait {
        match &initial_state {
            AppState::Playing(player) => {
                if player.chapter_aspect() == Some(models::AspectRatio::Portrait) {
                    is_portrait = true;
                }
            }
            AppState::Editing(editor) => {
                if editor.chapter.theme.as_ref().and_then(|t| t.aspect_ratio) == Some(models::AspectRatio::Portrait) {
                    is_portrait = true;
                }
            }
            _ => {}
        }
    }

    let initial_size = if is_portrait {
        [450.0, 800.0]
    } else {
        [1200.0, 800.0]
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(initial_size)
            .with_title("Visual Novel Studio"),
        ..Default::default()
    };

    eframe::run_native(
        "Visual Novel Studio",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            setup_custom_theme(&cc.egui_ctx);
            Ok(Box::new(VisualNovelApp::new(initial_state)))
        }),
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_parse_cli_state_default_main_menu() {
        assert!(matches!(parse_cli_state(&[]), AppState::MainMenu));
        assert!(matches!(parse_cli_state(&args(&["VN_Creator"])), AppState::MainMenu));
    }

    #[test]
    fn test_parse_cli_state_player_flag_and_positional_json() {
        assert!(matches!(
            parse_cli_state(&args(&["VN_Creator", "--player", "test_chapter.json"])),
            AppState::Playing(_)
        ));
        assert!(matches!(
            parse_cli_state(&args(&["VN_Creator", "test_chapter.json"])),
            AppState::Playing(_)
        ));
    }

    #[test]
    fn test_parse_cli_state_editor_empty_and_with_chapter() {
        match parse_cli_state(&args(&["VN_Creator", "--editor"])) {
            AppState::Editing(ed) => {
                assert!(ed.chapter.title.is_empty());
                assert!(!ed.is_dirty());
            }
            _ => panic!("Expected empty AppState::Editing"),
        }

        match parse_cli_state(&args(&["VN_Creator", "--editor", "--portrait"])) {
            AppState::Editing(ed) => {
                assert!(ed.chapter.title.is_empty());
            }
            _ => panic!("Expected empty AppState::Editing when followed by flag"),
        }

        match parse_cli_state(&args(&["VN_Creator", "--editor", "test_chapter.json"])) {
            AppState::Editing(ed) => {
                assert_eq!(ed.chapter.title, "Kapitel 1: Das Treffen");
                assert!(!ed.is_dirty());
            }
            _ => panic!("Expected loaded AppState::Editing"),
        }
    }

    #[test]
    fn test_parse_cli_state_invalid_file_falls_back_to_main_menu() {
        assert!(matches!(
            parse_cli_state(&args(&["VN_Creator", "--player", "nonexistent_12345.json"])),
            AppState::MainMenu
        ));
        assert!(matches!(
            parse_cli_state(&args(&["VN_Creator", "--editor", "nonexistent_12345.json"])),
            AppState::MainMenu
        ));
    }

    #[test]
    fn test_help_state_has_chapters() {
        let help = HelpState::new();
        assert_eq!(help.chapters.len(), 7);
        for ch in &help.chapters {
            assert!(!ch.title.is_empty());
            assert!(!ch.content.is_empty());
        }
    }

    #[test]
    fn test_ui_main_app_full_navigation_dirty_warning_and_editor_play_roundtrip() {
        use egui_kittest::kittest::Queryable;

        let mut app = VisualNovelApp::new(AppState::MainMenu);
        app.project = None;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .build_ui_state(
                |ui, a: &mut VisualNovelApp| {
                    a.render_ui(ui);
                },
                app,
            );
        harness.step();

        // MainMenu -> Help -> MainMenu
        harness.get_by_label("❓ Hilfe & Anleitung").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::HelpMenu(_)));
        assert!(harness.query_all_by_label_contains("Grundlagen").next().is_some());
        harness.get_by_label("🔙 Zurück zum Hauptmenü").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::MainMenu));

        // MainMenu -> Settings -> key capture cancel with Esc stays in Settings -> Esc returns
        harness.get_by_label("⚙ Einstellungen").click();
        harness.run_steps(4);
        assert!(matches!(harness.state().state, AppState::SettingsMenu));
        harness.get_by_label("Tastenbelegung").click();
        harness.run_steps(2);
        harness.get_all_by_label("Leertaste").next().unwrap().click();
        harness.run_steps(2);
        assert!(harness.state().settings.waiting_for_key.is_some());

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().settings.waiting_for_key.is_none());
        assert!(matches!(harness.state().state, AppState::SettingsMenu));

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::MainMenu));

        // MainMenu -> clean Editor -> immediate return without warning
        harness.get_by_label("✏ Neuen Editor öffnen").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::Editing(_)));
        harness.get_by_label("⬅ Zurück zum Hauptmenü").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::MainMenu));
        assert!(!harness.state().show_exit_warning);

        // Re-enter Editor -> dirty -> warning popup -> cancel -> play from editor -> return to editor
        harness.get_by_label("✏ Neuen Editor öffnen").click();
        harness.run_steps(2);
        harness.get_by_label("➕ Dialog").click();
        harness.run_steps(2);

        harness.get_by_label("⬅ Zurück zum Hauptmenü").click();
        harness.run_steps(4);
        assert!(harness.state().show_exit_warning);
        assert!(harness.query_by_label("⚠ Ungespeicherte Änderungen").is_some());
        harness.get_by_label("❌ Abbrechen").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::Editing(_)));

        harness.get_by_label("▶ Kapitel testen").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::Playing(_)));
        assert!(harness.query_by_label("⬅ Zurück zum Editor").is_some());

        harness.get_by_label("⬅ Zurück zum Editor").click();
        harness.run_steps(2);
        match &harness.state().state {
            AppState::Editing(ed) => assert_eq!(ed.chapter.actions.len(), 1),
            _ => panic!("Expected return to AppState::Editing with unsaved dialog preserved"),
        }
    }

    #[test]
    fn test_ui_main_app_project_studio_navigation_and_dirty_warning() {
        use egui_kittest::kittest::Queryable;

        let mut app = VisualNovelApp::new(AppState::MainMenu);
        app.project = None;
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .build_ui_state(
                |ui, a: &mut VisualNovelApp| {
                    a.render_ui(ui);
                },
                app,
            );
        harness.step();

        harness.get_by_label("🗂 Projekt-Studio").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::ProjectStudio(_)));

        harness.get_by_label("🧑 Charaktere").click();
        harness.run_steps(2);
        harness.get_by_label("➕ Charakter hinzufügen").click();
        harness.run_steps(2);

        harness.get_by_label("⬅ Zurück zum Hauptmenü").click();
        harness.run_steps(4);
        assert!(harness.state().show_exit_warning);

        harness.get_by_label("✅ Ja, verlassen").click();
        harness.run_steps(2);
        assert!(matches!(harness.state().state, AppState::MainMenu));
    }
}