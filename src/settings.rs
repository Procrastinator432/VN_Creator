use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct KeyShortcut {
    pub key: Option<egui::Key>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl KeyShortcut {
    pub fn new(key: egui::Key) -> Self {
        Self { key: Some(key), ctrl: false, shift: false, alt: false }
    }
    
    pub fn with_modifiers(key: egui::Key, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self { key: Some(key), ctrl, shift, alt }
    }
    
    pub fn is_pressed(&self, ui: &egui::Ui) -> bool {
        if let Some(k) = self.key {
            ui.ctx().input(|i| {
                i.key_pressed(k) &&
                (i.modifiers.ctrl || i.modifiers.command) == self.ctrl &&
                i.modifiers.shift == self.shift &&
                i.modifiers.alt == self.alt
            })
        } else {
            false
        }
    }
    
    pub fn display_name(&self) -> String {
        if let Some(k) = self.key {
            let mut parts = vec![];
            if self.ctrl { parts.push("Strg"); }
            if self.shift { parts.push("Shift"); }
            if self.alt { parts.push("Alt"); }
            
            let key_name = match k {
                egui::Key::Space => "Leertaste",
                egui::Key::ArrowRight => "Pfeil Rechts",
                egui::Key::ArrowLeft => "Pfeil Links",
                egui::Key::ArrowUp => "Pfeil Hoch",
                egui::Key::ArrowDown => "Pfeil Runter",
                egui::Key::Escape => "Esc",
                egui::Key::Enter => "Enter",
                egui::Key::Delete => "Entf",
                _ => {
                    let prefix = if parts.is_empty() { String::new() } else { parts.join(" + ") + " + " };
                    return format!("{}{:?}", prefix, k);
                }
            };
            
            parts.push(key_name);
            parts.join(" + ")
        } else {
            "Nicht belegt".to_string()
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Keybindings {
    pub global_menu: KeyShortcut,
    pub global_back: KeyShortcut,
    
    pub player_advance: KeyShortcut,
    pub player_skip: KeyShortcut,
    pub player_log: KeyShortcut,
    
    pub main_start: KeyShortcut,
    pub main_editor: KeyShortcut,
    pub main_settings: KeyShortcut,
    pub main_help: KeyShortcut,
    
    pub editor_add_bg: KeyShortcut,
    pub editor_add_char: KeyShortcut,
    pub editor_add_hide_char: KeyShortcut,
    pub editor_add_dialogue: KeyShortcut,
    pub editor_add_music: KeyShortcut,
    pub editor_add_sfx: KeyShortcut,
    pub editor_add_label: KeyShortcut,
    pub editor_add_jump: KeyShortcut,
    pub editor_add_choice: KeyShortcut,
    pub editor_save: KeyShortcut,
    
    pub editor_select_up: KeyShortcut,
    pub editor_select_down: KeyShortcut,
    pub editor_move_up: KeyShortcut,
    pub editor_move_down: KeyShortcut,
    pub editor_delete_action: KeyShortcut,
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            global_menu: KeyShortcut::new(egui::Key::Escape),
            global_back: KeyShortcut::new(egui::Key::Escape),
            
            player_advance: KeyShortcut::new(egui::Key::Space),
            player_skip: KeyShortcut::new(egui::Key::Space), // Jetzt standardmäßig Space
            player_log: KeyShortcut::new(egui::Key::L),
            
            main_start: KeyShortcut::default(),
            main_editor: KeyShortcut::default(),
            main_settings: KeyShortcut::default(),
            main_help: KeyShortcut::default(),
            
            editor_add_bg: KeyShortcut::default(),
            editor_add_char: KeyShortcut::default(),
            editor_add_hide_char: KeyShortcut::default(),
            editor_add_dialogue: KeyShortcut::default(),
            editor_add_music: KeyShortcut::default(),
            editor_add_sfx: KeyShortcut::default(),
            editor_add_label: KeyShortcut::default(),
            editor_add_jump: KeyShortcut::default(),
            editor_add_choice: KeyShortcut::default(),
            editor_save: KeyShortcut::with_modifiers(egui::Key::S, true, false, false), // Strg + S
            
            editor_select_up: KeyShortcut::new(egui::Key::ArrowUp),
            editor_select_down: KeyShortcut::new(egui::Key::ArrowDown),
            editor_move_up: KeyShortcut::with_modifiers(egui::Key::ArrowUp, true, false, false),
            editor_move_down: KeyShortcut::with_modifiers(egui::Key::ArrowDown, true, false, false),
            editor_delete_action: KeyShortcut::new(egui::Key::Delete),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub volume_master: f32,
    pub volume_bgm: f32,
    pub volume_sfx: f32,
    pub volume_voice: f32,
    pub text_speed_multiplier: f32,
    
    #[serde(default)]
    pub keybindings: Keybindings,
    
    #[serde(skip)]
    pub active_tab: usize,
    
    #[serde(skip)]
    pub waiting_for_key: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { 
            volume_master: 1.0, volume_bgm: 1.0, volume_sfx: 1.0, volume_voice: 1.0, text_speed_multiplier: 1.0,
            keybindings: Keybindings::default(),
            active_tab: 0,
            waiting_for_key: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(std::path::Path::new("settings.json"))
    }

    pub fn load_from(path: &std::path::Path) -> Self {
        if let Ok(data) = std::fs::read_to_string(path) {
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            Self::default()
        }
    }
    
    pub fn save(&self) {
        self.save_to(std::path::Path::new("settings.json"));
    }

    pub fn save_to(&self, path: &std::path::Path) {
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, data);
        }
    }
    
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.set_min_width(500.0);
        ui.heading("⚙ Einstellungen");
        ui.add_space(10.0);
        
        ui.horizontal(|ui| {
            if ui.selectable_label(self.active_tab == 0, "Audio & Text").clicked() { self.active_tab = 0; }
            if ui.selectable_label(self.active_tab == 1, "Tastenbelegung").clicked() { self.active_tab = 1; }
        });
        ui.separator();
        
        if self.active_tab == 0 {
            if ui.add(egui::Slider::new(&mut self.volume_master, 0.0..=1.0).text("Master Lautstärke")).changed() { changed = true; }
            if ui.add(egui::Slider::new(&mut self.volume_bgm, 0.0..=1.0).text("Musik Lautstärke")).changed() { changed = true; }
            if ui.add(egui::Slider::new(&mut self.volume_sfx, 0.0..=1.0).text("SFX Lautstärke")).changed() { changed = true; }
            if ui.add(egui::Slider::new(&mut self.volume_voice, 0.0..=1.0).text("Voice Lautstärke")).changed() { changed = true; }
            if ui.add(egui::Slider::new(&mut self.text_speed_multiplier, 0.1..=3.0).text("Textgeschw.")).changed() { changed = true; }
        } else if self.active_tab == 1 {
            egui::ScrollArea::vertical().max_height(350.0).show(ui, |ui| {
                if let Some(target) = &self.waiting_for_key {
                    ui.label(egui::RichText::new("Drücke eine beliebige Taste (auch mit Strg, Shift oder Alt möglich)...").color(egui::Color32::RED).strong());
                    ui.label(egui::RichText::new("(ESC zum Abbrechen)").weak());
                    
                    if let Some((key, mods)) = ui.ctx().input(|i| {
                        i.events.iter().find_map(|e| {
                            if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                                Some((*key, *modifiers))
                            } else {
                                None
                            }
                        })
                    }) {
                        if key == egui::Key::Escape && !mods.ctrl && !mods.shift && !mods.alt {
                            self.waiting_for_key = None;
                        } else {
                            let mut shortcut = KeyShortcut::new(key);
                            shortcut.ctrl = mods.ctrl || mods.mac_cmd || mods.command;
                            shortcut.shift = mods.shift;
                            shortcut.alt = mods.alt;
                            
                            let t = target.clone();
                            self.assign_key(&t, shortcut);
                            self.waiting_for_key = None;
                            changed = true;
                        }
                    }
                } else {
                    let binds = self.keybindings.clone();
                    
                    ui.heading("Globale Tasten");
                    self.draw_binding(ui, "Menü öffnen/schließen", "global_menu", binds.global_menu);
                    self.draw_binding(ui, "Hauptmenü / Zurück", "global_back", binds.global_back);
                    ui.separator();
                    
                    ui.heading("Spiel");
                    self.draw_binding(ui, "Text weiter", "player_advance", binds.player_advance);
                    self.draw_binding(ui, "Text überspringen", "player_skip", binds.player_skip);
                    self.draw_binding(ui, "Logbuch öffnen", "player_log", binds.player_log);
                    ui.separator();
                    
                    ui.heading("Hauptmenü");
                    self.draw_binding(ui, "Spiel starten", "main_start", binds.main_start);
                    self.draw_binding(ui, "Editor öffnen", "main_editor", binds.main_editor);
                    self.draw_binding(ui, "Einstellungen", "main_settings", binds.main_settings);
                    self.draw_binding(ui, "Hilfe", "main_help", binds.main_help);
                    ui.separator();
                    
                    ui.heading("Editor: Navigation");
                    self.draw_binding(ui, "Speichern", "editor_save", binds.editor_save);
                    self.draw_binding(ui, "Auswahl hoch", "editor_select_up", binds.editor_select_up);
                    self.draw_binding(ui, "Auswahl runter", "editor_select_down", binds.editor_select_down);
                    self.draw_binding(ui, "Aktion nach oben verschieben", "editor_move_up", binds.editor_move_up);
                    self.draw_binding(ui, "Aktion nach unten verschieben", "editor_move_down", binds.editor_move_down);
                    self.draw_binding(ui, "Aktion löschen", "editor_delete_action", binds.editor_delete_action);
                    ui.separator();
                    
                    ui.heading("Editor: Aktionen hinzufügen");
                    self.draw_binding(ui, "Hintergrund", "editor_add_bg", binds.editor_add_bg);
                    self.draw_binding(ui, "Charakter anzeigen", "editor_add_char", binds.editor_add_char);
                    self.draw_binding(ui, "Charakter ausblenden", "editor_add_hide_char", binds.editor_add_hide_char);
                    self.draw_binding(ui, "Dialog", "editor_add_dialogue", binds.editor_add_dialogue);
                    self.draw_binding(ui, "Musik", "editor_add_music", binds.editor_add_music);
                    self.draw_binding(ui, "SFX", "editor_add_sfx", binds.editor_add_sfx);
                    self.draw_binding(ui, "Label", "editor_add_label", binds.editor_add_label);
                    self.draw_binding(ui, "Jump", "editor_add_jump", binds.editor_add_jump);
                    self.draw_binding(ui, "Choice", "editor_add_choice", binds.editor_add_choice);
                }
            });
        }
        
        if changed { self.save(); }
        changed
    }

    fn draw_binding(&mut self, ui: &mut egui::Ui, label: &str, target_id: &str, current_shortcut: KeyShortcut) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if current_shortcut.key.is_some()
                    && ui.button("❌").clicked() {
                        self.assign_key(target_id, KeyShortcut::default());
                    }
                if ui.button(current_shortcut.display_name()).clicked() {
                    self.waiting_for_key = Some(target_id.to_string());
                }
            });
        });
    }

    fn assign_key_in_memory(&mut self, target_id: &str, shortcut: KeyShortcut) {
        match target_id {
            "global_menu" => self.keybindings.global_menu = shortcut,
            "global_back" => self.keybindings.global_back = shortcut,
            
            "player_advance" => self.keybindings.player_advance = shortcut,
            "player_skip" => self.keybindings.player_skip = shortcut,
            "player_log" => self.keybindings.player_log = shortcut,
            
            "main_start" => self.keybindings.main_start = shortcut,
            "main_editor" => self.keybindings.main_editor = shortcut,
            "main_settings" => self.keybindings.main_settings = shortcut,
            "main_help" => self.keybindings.main_help = shortcut,
            
            "editor_add_bg" => self.keybindings.editor_add_bg = shortcut,
            "editor_add_char" => self.keybindings.editor_add_char = shortcut,
            "editor_add_hide_char" => self.keybindings.editor_add_hide_char = shortcut,
            "editor_add_dialogue" => self.keybindings.editor_add_dialogue = shortcut,
            "editor_add_music" => self.keybindings.editor_add_music = shortcut,
            "editor_add_sfx" => self.keybindings.editor_add_sfx = shortcut,
            "editor_add_label" => self.keybindings.editor_add_label = shortcut,
            "editor_add_jump" => self.keybindings.editor_add_jump = shortcut,
            "editor_add_choice" => self.keybindings.editor_add_choice = shortcut,
            "editor_save" => self.keybindings.editor_save = shortcut,
            
            "editor_select_up" => self.keybindings.editor_select_up = shortcut,
            "editor_select_down" => self.keybindings.editor_select_down = shortcut,
            "editor_move_up" => self.keybindings.editor_move_up = shortcut,
            "editor_move_down" => self.keybindings.editor_move_down = shortcut,
            "editor_delete_action" => self.keybindings.editor_delete_action = shortcut,
            _ => {}
        }
    }

    fn assign_key(&mut self, target_id: &str, shortcut: KeyShortcut) {
        self.assign_key_in_memory(target_id, shortcut);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_default_and_serialization() {
        let settings = Settings::default();
        assert_eq!(settings.volume_master, 1.0);
        assert_eq!(settings.volume_bgm, 1.0);
        assert_eq!(settings.volume_sfx, 1.0);
        assert_eq!(settings.volume_voice, 1.0);

        let json = serde_json::to_string(&settings).expect("Serialization failed");
        let deserialized: Settings = serde_json::from_str(&json).expect("Deserialization failed");
        assert_eq!(deserialized.volume_master, 1.0);
        assert_eq!(deserialized.keybindings.global_menu.key, Some(egui::Key::Escape));
    }

    #[test]
    fn test_key_shortcut_display_name() {
        let sc = KeyShortcut::new(egui::Key::Space);
        assert_eq!(sc.display_name(), "Leertaste");

        let sc_ctrl = KeyShortcut::with_modifiers(egui::Key::S, true, false, false);
        assert!(sc_ctrl.display_name().contains("Strg"));
        assert!(sc_ctrl.display_name().contains("S"));

        let empty = KeyShortcut::default();
        assert_eq!(empty.display_name(), "Nicht belegt");
    }

    #[test]
    fn test_keybindings_partial_deserialization_uses_defaults() {
        let json = r#"{
            "volume_master": 0.5,
            "keybindings": {
                "player_log": { "key": "H", "ctrl": false, "shift": false, "alt": false }
            }
        }"#;
        let settings: Settings = serde_json::from_str(json).expect("Deserialization should succeed");
        assert_eq!(settings.volume_master, 0.5);
        assert_eq!(settings.volume_bgm, 1.0);
        assert_eq!(settings.keybindings.player_log.key, Some(egui::Key::H));
        assert_eq!(settings.keybindings.global_menu.key, Some(egui::Key::Escape));
        assert_eq!(settings.keybindings.editor_save.key, Some(egui::Key::S));
        assert!(settings.keybindings.editor_save.ctrl);
    }

    #[test]
    fn test_editor_save_default_requires_ctrl() {
        let binds = Keybindings::default();
        assert_eq!(binds.editor_save.key, Some(egui::Key::S));
        assert!(binds.editor_save.ctrl);
        assert!(!binds.editor_save.shift);
        assert!(!binds.editor_save.alt);
    }

    #[test]
    fn test_settings_save_to_and_load_from_roundtrip() {
        let unique = format!(
            "vn_creator_settings_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");

        // Missing file falls back to defaults
        let missing = Settings::load_from(&file);
        assert_eq!(missing.volume_master, 1.0);

        // Save and reload roundtrip
        let mut settings = Settings {
            volume_master: 0.42,
            volume_bgm: 0.25,
            text_speed_multiplier: 1.75,
            ..Settings::default()
        };
        settings.assign_key_in_memory("player_log", KeyShortcut::with_modifiers(egui::Key::H, true, false, false));
        settings.save_to(&file);

        let loaded = Settings::load_from(&file);
        assert!((loaded.volume_master - 0.42).abs() < 1e-6);
        assert!((loaded.volume_bgm - 0.25).abs() < 1e-6);
        assert!((loaded.text_speed_multiplier - 1.75).abs() < 1e-6);
        assert_eq!(loaded.keybindings.player_log.key, Some(egui::Key::H));
        assert!(loaded.keybindings.player_log.ctrl);

        // Corrupt JSON falls back to defaults
        std::fs::write(&file, "{ not valid json").unwrap();
        let corrupt = Settings::load_from(&file);
        assert_eq!(corrupt.volume_master, 1.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_assign_key_in_memory_updates_all_categories() {
        let mut s = Settings::default();
        let sc = |k| KeyShortcut::new(k);

        let targets = [
            "global_menu", "global_back",
            "player_advance", "player_skip", "player_log",
            "main_start", "main_editor", "main_settings", "main_help",
            "editor_add_bg", "editor_add_char", "editor_add_hide_char",
            "editor_add_dialogue", "editor_add_music", "editor_add_sfx",
            "editor_add_label", "editor_add_jump", "editor_add_choice",
            "editor_save", "editor_select_up", "editor_select_down",
            "editor_move_up", "editor_move_down", "editor_delete_action",
        ];

        for target in targets {
            s.assign_key_in_memory(target, sc(egui::Key::F1));
        }
        assert_eq!(s.keybindings.global_menu.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.global_back.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.player_advance.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.player_skip.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.player_log.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.main_start.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.main_editor.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.main_settings.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.main_help.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_bg.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_char.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_hide_char.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_dialogue.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_music.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_sfx.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_label.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_jump.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_add_choice.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_save.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_select_up.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_select_down.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_move_up.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_move_down.key, Some(egui::Key::F1));
        assert_eq!(s.keybindings.editor_delete_action.key, Some(egui::Key::F1));

        // Unknown target_id is a no-op
        s.assign_key_in_memory("does_not_exist", sc(egui::Key::F2));
        assert_eq!(s.keybindings.global_menu.key, Some(egui::Key::F1));
    }

    #[test]
    fn test_key_shortcut_display_name_special_keys() {
        assert_eq!(KeyShortcut::new(egui::Key::Escape).display_name(), "Esc");
        assert_eq!(KeyShortcut::new(egui::Key::Enter).display_name(), "Enter");
        assert_eq!(KeyShortcut::new(egui::Key::Delete).display_name(), "Entf");
        assert_eq!(KeyShortcut::new(egui::Key::ArrowRight).display_name(), "Pfeil Rechts");
        assert_eq!(KeyShortcut::new(egui::Key::ArrowLeft).display_name(), "Pfeil Links");
        assert_eq!(KeyShortcut::new(egui::Key::ArrowUp).display_name(), "Pfeil Hoch");
        assert_eq!(KeyShortcut::new(egui::Key::ArrowDown).display_name(), "Pfeil Runter");
        assert_eq!(
            KeyShortcut::with_modifiers(egui::Key::A, true, true, true).display_name(),
            "Strg + Shift + Alt + A"
        );
    }

    #[test]
    fn test_ui_settings_tabs_and_escape_cancels_key_capture() {
        use egui_kittest::kittest::Queryable;

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 600.0))
            .build_ui_state(
                |ui, s: &mut Settings| {
                    let changed = s.ui(ui);
                    assert!(!changed);
                },
                Settings::default(),
            );
        harness.step();

        harness.get_by_label("Tastenbelegung").click();
        harness.run_steps(2);
        assert_eq!(harness.state().active_tab, 1);

        harness
            .get_all_by_label("Leertaste")
            .next()
            .expect("Space shortcut button")
            .click();
        harness.run_steps(2);
        assert!(harness.state().waiting_for_key.is_some());
        assert!(harness.query_by_label("(ESC zum Abbrechen)").is_some());

        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().waiting_for_key.is_none());
    }
}
