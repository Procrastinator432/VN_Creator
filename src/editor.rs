use eframe::egui;
use crate::mcp::validation::{
    analyze_story_graph, validate_chapter_data_with_project, StoryGraphAnalysis, ValidationResult,
};
use crate::models::{Chapter, Action, Theme, ChoiceOption, AspectRatio, CompareOp, Condition, ProjectManifest, VarValue, CharacterPosition, ScreenEffectKind, TransitionEffect};
use crate::settings::Settings;
use std::path::PathBuf;
use std::collections::HashMap;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

const MAX_UNDO_STEPS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorActionFilter {
    #[default]
    All,
    Dialogue,
    Media,
    Flow,
    Variables,
    IssuesOnly,
}

impl EditorActionFilter {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::All => "Alle",
            Self::Dialogue => "💬 Dialoge",
            Self::Media => "🎨 Medien",
            Self::Flow => "🔀 Fluss",
            Self::Variables => "🚩 Variablen",
            Self::IssuesOnly => "⚠ Probleme",
        }
    }
}

pub struct VnEditor {
    pub chapter: Chapter,
    last_saved_chapter: Chapter,
    snapshot_chapter: Chapter,
    pub current_file_path: Option<PathBuf>,
    status_message: Option<String>,
    pub search_query: String,
    pub filter_kind: EditorActionFilter,
    pending_chapter_switch: Option<String>,
    undo_stack: Vec<Chapter>,
    redo_stack: Vec<Chapter>,
    cached_validation_chapter: Option<Chapter>,
    cached_validation: Option<ValidationResult>,
    cached_graph: Option<StoryGraphAnalysis>,
    show_validation_panel: bool,
    show_story_graph: bool,
    pub pending_play_from: Option<usize>,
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
            last_saved_chapter: empty_chapter.clone(),
            snapshot_chapter: empty_chapter,
            current_file_path: None,
            status_message: None,
            search_query: String::new(),
            filter_kind: EditorActionFilter::All,
            pending_chapter_switch: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            cached_validation_chapter: None,
            cached_validation: None,
            cached_graph: None,
            show_validation_panel: false,
            show_story_graph: false,
            pending_play_from: None,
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
        editor.snapshot_chapter = chapter.clone();
        editor.chapter = chapter;
        editor
    }

    pub fn with_chapter_and_path(chapter: Chapter, path: PathBuf) -> Self {
        let mut editor = Self::with_chapter(chapter);
        editor.current_file_path = Some(path);
        editor
    }

    pub fn save_to_path(&mut self, path: &std::path::Path) -> Result<(), String> {
        for action in &mut self.chapter.actions {
            match action {
                Action::SetBackground { image_path, .. } => {
                    Self::process_asset_path(image_path, "assets/pictures/backgrounds");
                }
                Action::ShowCharacter { image_path, .. } => {
                    Self::process_asset_path(image_path, "assets/pictures/characters");
                }
                Action::Dialogue { audio_path, .. } => {
                    Self::process_optional_asset_path(audio_path, "assets/audio/voices");
                }
                Action::PlayMusic { audio_path } => {
                    Self::process_asset_path(audio_path, "assets/audio/music");
                }
                Action::PlaySound { audio_path } => {
                    Self::process_asset_path(audio_path, "assets/audio/sfx");
                }
                _ => {}
            }
        }
        if let Some(theme) = &mut self.chapter.theme {
            Self::process_optional_asset_path(
                &mut theme.character_frame_image,
                "assets/pictures/frames",
            );
        }
        let json_str = serde_json::to_string_pretty(&self.chapter)
            .map_err(|e| format!("Fehler bei der Serialisierung:\n\n{}", e))?;
        std::fs::write(path, json_str)
            .map_err(|e| format!("Fehler beim Speichern der Datei:\n\n{}", e))?;
        self.last_saved_chapter = self.chapter.clone();
        self.current_file_path = Some(path.to_path_buf());
        self.status_message = Some(format!("Gespeichert: {}", path.display()));
        Ok(())
    }

    pub fn load_from_path(&mut self, path: &std::path::Path) -> Result<(), String> {
        let s = std::fs::read_to_string(path)
            .map_err(|e| format!("Konnte Datei '{}' nicht öffnen:\n\n{}", path.display(), e))?;
        let loaded: Chapter = serde_json::from_str(&s)
            .map_err(|e| format!("Fehler beim Parsen der Datei '{}':\n\n{}", path.display(), e))?;
        self.chapter = loaded.clone();
        self.last_saved_chapter = loaded.clone();
        self.snapshot_chapter = loaded;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.cached_validation_chapter = None;
        self.cached_graph = None;
        self.collapsed_states = vec![false; self.chapter.actions.len()];
        self.selected_action = None;
        self.audio_durations.clear();
        self.current_file_path = Some(path.to_path_buf());
        self.status_message = Some(format!("Geladen: {}", path.display()));
        Ok(())
    }

    fn action_matches_filter(
        action: &Action,
        filter: EditorActionFilter,
        query_lower: &str,
        has_issue: bool,
    ) -> bool {
        let category_ok = match filter {
            EditorActionFilter::All => true,
            EditorActionFilter::Dialogue => matches!(action, Action::Dialogue { .. }),
            EditorActionFilter::Media => matches!(
                action,
                Action::SetBackground { .. }
                    | Action::ShowCharacter { .. }
                    | Action::HideCharacter { .. }
                    | Action::PlayMusic { .. }
                    | Action::PlaySound { .. }
                    | Action::ScreenEffect { .. }
            ),
            EditorActionFilter::Flow => matches!(
                action,
                Action::Label { .. }
                    | Action::Jump { .. }
                    | Action::Choice { .. }
                    | Action::LoadChapter { .. }
                    | Action::JumpIf { .. }
            ),
            EditorActionFilter::Variables => matches!(
                action,
                Action::SetVar { .. } | Action::AddVar { .. } | Action::JumpIf { .. }
            ),
            EditorActionFilter::IssuesOnly => has_issue,
        };
        if !category_ok {
            return false;
        }
        if query_lower.is_empty() {
            return true;
        }
        let contains = |s: &str| s.to_lowercase().contains(query_lower);
        match action {
            Action::SetBackground { image_path, .. } => contains(image_path),
            Action::ShowCharacter {
                character_id,
                image_path,
                expression,
                ..
            } => {
                contains(character_id)
                    || contains(image_path)
                    || expression.as_deref().is_some_and(contains)
            }
            Action::HideCharacter { character_id } => contains(character_id),
            Action::Dialogue {
                speaker_name,
                text,
                audio_path,
            } => {
                contains(text)
                    || speaker_name.as_deref().is_some_and(contains)
                    || audio_path.as_deref().is_some_and(contains)
            }
            Action::PlayMusic { audio_path } | Action::PlaySound { audio_path } => {
                contains(audio_path)
            }
            Action::Label { name } => contains(name),
            Action::Jump { target_label } => contains(target_label),
            Action::Choice { question, options } => {
                contains(question)
                    || options
                        .iter()
                        .any(|o| contains(&o.text) || contains(&o.target_label))
            }
            Action::LoadChapter { chapter_path } => contains(chapter_path),
            Action::SetVar { name, .. } | Action::AddVar { name, .. } => contains(name),
            Action::JumpIf {
                condition,
                target_label,
            } => contains(&condition.var) || contains(target_label),
            Action::ScreenEffect { effect, .. } => contains(effect.as_str()),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.chapter != self.last_saved_chapter
    }

    pub fn push_undo_snapshot(&mut self, previous: Chapter) {
        if previous == self.chapter {
            return;
        }
        self.undo_stack.push(previous);
        if self.undo_stack.len() > MAX_UNDO_STEPS {
            let excess = self.undo_stack.len() - MAX_UNDO_STEPS;
            self.undo_stack.drain(0..excess);
        }
        self.redo_stack.clear();
        self.snapshot_chapter = self.chapter.clone();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let current = std::mem::replace(&mut self.chapter, prev);
            self.redo_stack.push(current);
            self.snapshot_chapter = self.chapter.clone();
            self.collapsed_states.resize(self.chapter.actions.len(), false);
            if let Some(sel) = self.selected_action
                && sel >= self.chapter.actions.len()
            {
                self.selected_action = self.chapter.actions.len().checked_sub(1);
            }
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let current = std::mem::replace(&mut self.chapter, next);
            self.undo_stack.push(current);
            self.snapshot_chapter = self.chapter.clone();
            self.collapsed_states.resize(self.chapter.actions.len(), false);
            if let Some(sel) = self.selected_action
                && sel >= self.chapter.actions.len()
            {
                self.selected_action = self.chapter.actions.len().checked_sub(1);
            }
            true
        } else {
            false
        }
    }

    fn refresh_validation_cache(&mut self, project: Option<&ProjectManifest>) {
        if self.cached_validation_chapter.as_ref() != Some(&self.chapter) {
            let result = validate_chapter_data_with_project(
                &self.chapter,
                Some(std::path::Path::new(".")),
                project,
            );
            let graph = analyze_story_graph(&self.chapter);
            self.cached_validation_chapter = Some(self.chapter.clone());
            self.cached_validation = Some(result);
            self.cached_graph = Some(graph);
        }
    }

    fn edit_var_value(ui: &mut egui::Ui, id_salt: impl std::hash::Hash, value: &mut VarValue) {
        let current_kind = match value {
            VarValue::Bool(_) => "Bool",
            VarValue::Int(_) => "Int",
            VarValue::Text(_) => "Text",
        };
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(current_kind)
            .width(65.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(matches!(value, VarValue::Bool(_)), "Bool").clicked()
                    && !matches!(value, VarValue::Bool(_))
                {
                    *value = VarValue::Bool(false);
                }
                if ui.selectable_label(matches!(value, VarValue::Int(_)), "Int").clicked()
                    && !matches!(value, VarValue::Int(_))
                {
                    *value = VarValue::Int(0);
                }
                if ui.selectable_label(matches!(value, VarValue::Text(_)), "Text").clicked()
                    && !matches!(value, VarValue::Text(_))
                {
                    *value = VarValue::Text(String::new());
                }
            });

        match value {
            VarValue::Bool(b) => {
                ui.checkbox(b, "");
            }
            VarValue::Int(n) => {
                ui.add(egui::DragValue::new(n));
            }
            VarValue::Text(s) => {
                ui.add(egui::TextEdit::singleline(s).desired_width(120.0));
            }
        }
    }

    fn edit_condition(ui: &mut egui::Ui, id_salt: impl std::hash::Hash + Copy, cond: &mut Condition) {
        ui.label("Wenn:");
        ui.add(egui::TextEdit::singleline(&mut cond.var).desired_width(90.0).hint_text("var"));
        egui::ComboBox::from_id_salt((id_salt, "op"))
            .selected_text(cond.op.as_str())
            .width(48.0)
            .show_ui(ui, |ui| {
                for op in [
                    CompareOp::Eq,
                    CompareOp::Ne,
                    CompareOp::Gt,
                    CompareOp::Gte,
                    CompareOp::Lt,
                    CompareOp::Lte,
                ] {
                    ui.selectable_value(&mut cond.op, op, op.as_str());
                }
            });
        Self::edit_var_value(ui, (id_salt, "val"), &mut cond.value);
    }

    pub(crate) fn color_edit(ui: &mut egui::Ui, label: &str, color_opt: &mut Option<[u8; 4]>) {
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

    pub(crate) fn pick_asset_path(default_folder: &str) -> Option<String> {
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

    pub(crate) fn optional_path_edit_with_browser(ui: &mut egui::Ui, label: &str, value: &mut Option<String>, default_folder: &str) {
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

    pub(crate) fn process_asset_path(original_path: &mut String, target_folder: &str) {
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

    pub(crate) fn process_optional_asset_path(original_path: &mut Option<String>, target_folder: &str) {
        if let Some(path_str) = original_path {
            let mut temp = path_str.clone();
            Self::process_asset_path(&mut temp, target_folder);
            *original_path = Some(temp);
        }
    }
}

impl VnEditor {
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &Settings, project: Option<&ProjectManifest>) {
        self.refresh_validation_cache(project);

        let mut trigger_save = false;
        let mut trigger_undo = false;
        let mut trigger_redo = false;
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
            let (u, r) = ui.ctx().input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.command;
                let z = i.key_pressed(egui::Key::Z);
                let y = i.key_pressed(egui::Key::Y);
                (cmd && z && !i.modifiers.shift, (cmd && y) || (cmd && z && i.modifiers.shift))
            });
            trigger_undo = u;
            trigger_redo = r;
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

        let can_undo = !self.undo_stack.is_empty();
        let can_redo = !self.redo_stack.is_empty();
        let is_dirty_now = self.is_dirty();
        let mut did_load = false;
        let mut structural_edit = false;
        let mut action_to_duplicate: Option<usize> = None;
        let mut pending_save_path: Option<PathBuf> = None;
        let mut pending_load_path: Option<PathBuf> = None;

        let VnEditor {
            chapter,
            last_saved_chapter: _,
            snapshot_chapter: _,
            current_file_path,
            status_message,
            search_query,
            filter_kind,
            pending_chapter_switch,
            undo_stack: _,
            redo_stack: _,
            cached_validation_chapter: _,
            cached_validation,
            cached_graph,
            show_validation_panel,
            show_story_graph,
            pending_play_from,
            collapsed_states,
            selected_action,
            error_message,
            _audio_stream,
            audio_player,
            audio_durations,
        } = self;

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

        if let Some(switch_target) = pending_chapter_switch.clone() {
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new("⚠ Kapitel wechseln")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(format!(
                        "Ungespeicherte Änderungen verwerfen und '{}' öffnen?",
                        switch_target
                    ));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button("❌ Abbrechen").clicked() {
                            cancel = true;
                        }
                        if ui.button("✅ Verwerfen & wechseln").clicked() {
                            confirm = true;
                        }
                    });
                });
            if cancel {
                *pending_chapter_switch = None;
            } else if confirm {
                pending_load_path = Some(PathBuf::from(switch_target));
                *pending_chapter_switch = None;
            }
        }

        egui::Panel::top("top_panel").show_inside(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                let default_file_name = || {
                    let safe_title: String = chapter
                        .title
                        .trim()
                        .replace(' ', "_")
                        .chars()
                        .filter(|c| !r#"<>:"/\|?*"#.contains(*c))
                        .collect();
                    if safe_title.is_empty() {
                        "neues_kapitel.json".to_string()
                    } else {
                        format!("{}.json", safe_title)
                    }
                };

                if ui.button("💾 Speichern").clicked() || trigger_save {
                    if let Some(path) = current_file_path.clone() {
                        pending_save_path = Some(path);
                    } else {
                        let name = default_file_name();
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .set_file_name(&name)
                            .save_file()
                        {
                            pending_save_path = Some(path);
                        }
                    }
                }
                if ui.button("💾 Speichern unter...").clicked() {
                    let name = current_file_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(str::to_string)
                        .unwrap_or_else(default_file_name);
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .set_file_name(&name)
                        .save_file()
                    {
                        pending_save_path = Some(path);
                    }
                }
                if ui.button("📂 Laden").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .pick_file()
                {
                    pending_load_path = Some(path);
                }
                if let Some(proj) = project
                    && !proj.chapters.is_empty()
                {
                    egui::ComboBox::from_id_salt("editor_switch_chapter")
                        .selected_text("📚 Kapitel...")
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for ch in &proj.chapters {
                                let is_current = current_file_path
                                    .as_ref()
                                    .is_some_and(|p| p.to_string_lossy().replace('\\', "/") == *ch);
                                if ui.selectable_label(is_current, ch).clicked() {
                                    if is_dirty_now {
                                        *pending_chapter_switch = Some(ch.clone());
                                    } else {
                                        pending_load_path = Some(PathBuf::from(ch));
                                    }
                                }
                            }
                        });
                }

                ui.separator();
                if ui.add_enabled(can_undo, egui::Button::new("↩ Undo")).clicked() {
                    trigger_undo = true;
                }
                if ui.add_enabled(can_redo, egui::Button::new("↪ Redo")).clicked() {
                    trigger_redo = true;
                }
                ui.separator();
                if ui.button("▶ Kapitel testen").clicked() {
                    *pending_play_from = Some(0);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (errs, warns) = cached_validation
                        .as_ref()
                        .map(|v| (v.errors_count, v.warnings_count))
                        .unwrap_or((0, 0));
                    let val_label = if errs == 0 && warns == 0 {
                        egui::RichText::new("✅ Gültig").color(egui::Color32::LIGHT_GREEN)
                    } else if errs > 0 {
                        egui::RichText::new(format!("❌ {} · ⚠ {}", errs, warns)).color(egui::Color32::LIGHT_RED)
                    } else {
                        egui::RichText::new(format!("⚠ {}", warns)).color(egui::Color32::YELLOW)
                    };
                    if ui.selectable_label(*show_validation_panel, val_label).clicked() {
                        *show_validation_panel = !*show_validation_panel;
                    }
                    let unreachable_count = cached_graph
                        .as_ref()
                        .map(|g| g.unreachable_action_indices.len())
                        .unwrap_or(0);
                    let graph_label = if unreachable_count == 0 {
                        egui::RichText::new("🗺 Story-Graph")
                    } else {
                        egui::RichText::new(format!("🗺 Story-Graph (⚠ {})", unreachable_count))
                            .color(egui::Color32::YELLOW)
                    };
                    if ui.selectable_label(*show_story_graph, graph_label).clicked() {
                        *show_story_graph = !*show_story_graph;
                    }
                });
            });
        });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Visual Novel Editor");
                if let Some(path) = current_file_path.as_ref() {
                    let marker = if is_dirty_now { " ●" } else { "" };
                    ui.label(
                        egui::RichText::new(format!("({}{})", path.display(), marker))
                            .weak()
                            .small(),
                    );
                } else if is_dirty_now {
                    ui.label(egui::RichText::new("● Ungespeichert").color(egui::Color32::YELLOW).small());
                }
                if let Some(msg) = status_message.as_ref() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(msg).weak().small());
                    });
                }
            });
            ui.separator();

            if *show_validation_panel
                && let Some(val) = cached_validation.as_ref()
            {
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(28, 30, 38))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(90)))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(format!(
                            "Validierung: {} Fehler, {} Warnungen, {} Dialoge, {} Wörter",
                            val.errors_count, val.warnings_count, val.stats.dialogue_count, val.stats.total_words
                        )).strong());
                        if val.issues.is_empty() {
                            ui.label(egui::RichText::new("Keine Probleme gefunden.").color(egui::Color32::LIGHT_GREEN));
                        } else {
                            egui::ScrollArea::vertical().id_salt("val_issues_scroll").max_height(140.0).show(ui, |ui| {
                                for issue in &val.issues {
                                    let (icon, color) = match issue.severity.as_str() {
                                        "error" => ("❌", egui::Color32::LIGHT_RED),
                                        "warning" => ("⚠", egui::Color32::YELLOW),
                                        _ => ("ℹ", egui::Color32::LIGHT_BLUE),
                                    };
                                    let text = egui::RichText::new(format!("{} {}", icon, issue.message)).color(color);
                                    if let Some(idx) = issue.action_index {
                                        if ui.selectable_label(false, text).clicked() && idx < chapter.actions.len() {
                                            *selected_action = Some(idx);
                                            if idx < collapsed_states.len() {
                                                collapsed_states[idx] = false;
                                            }
                                            *filter_kind = EditorActionFilter::All;
                                            search_query.clear();
                                        }
                                    } else {
                                        ui.label(text);
                                    }
                                }
                            });
                        }
                    });
                ui.add_space(8.0);
            }

            if *show_story_graph
                && let Some(graph) = cached_graph.as_ref()
            {
                egui::Frame::default()
                    .fill(egui::Color32::from_rgb(24, 28, 38))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(70, 110, 150)))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        let reach_text = if graph.unreachable_action_indices.is_empty() {
                            "Alles erreichbar".to_string()
                        } else {
                            format!("{} unerreichbar", graph.unreachable_action_indices.len())
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Story-Graph: {} Labels · {} Knoten · {} Enden · {}",
                                graph.labels.len(),
                                graph.nodes.len(),
                                graph.endings.len(),
                                reach_text
                            ))
                            .strong(),
                        );

                        let mut jump_to_action: Option<usize> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("story_graph_scroll")
                            .max_height(200.0)
                            .show(ui, |ui| {
                                if graph.nodes.is_empty() {
                                    ui.label(
                                        egui::RichText::new(
                                            "Keine Labels, Sprünge oder Entscheidungen vorhanden (linearer Ablauf).",
                                        )
                                        .italics()
                                        .color(egui::Color32::GRAY),
                                    );
                                } else {
                                    for node in &graph.nodes {
                                        let kind_icon = match node.kind.as_str() {
                                            "label" => "🏷",
                                            "jump" => "↪",
                                            "jump_if" => "🔀",
                                            "choice" => "❓",
                                            "load_chapter" => "📖",
                                            _ => "•",
                                        };
                                        let label = format!("#{} {} {}", node.action_index, kind_icon, node.summary);
                                        if ui
                                            .selectable_label(*selected_action == Some(node.action_index), label)
                                            .clicked()
                                        {
                                            jump_to_action = Some(node.action_index);
                                        }
                                        for edge in &node.outgoing_targets {
                                            let edge_text = match (edge.target_index, &edge.label, &edge.condition_text) {
                                                (Some(t), Some(l), Some(c)) => format!("    ──▶ #{} ({} | {})", t, l, c),
                                                (Some(t), Some(l), None) => format!("    ──▶ #{} ({})", t, l),
                                                (Some(t), None, Some(c)) => format!("    ──▶ #{} ({})", t, c),
                                                (Some(t), None, None) => format!("    ──▶ #{}", t),
                                                (None, Some(l), _) => format!("    ❌ Fehlendes Ziel '{}'", l),
                                                (None, None, _) => "    ❌ Fehlendes Ziel".to_string(),
                                            };
                                            let color = if edge.target_index.is_some() {
                                                egui::Color32::LIGHT_GRAY
                                            } else {
                                                egui::Color32::LIGHT_RED
                                            };
                                            ui.label(egui::RichText::new(edge_text).color(color).small());
                                        }
                                    }
                                }

                                if !graph.unreachable_action_indices.is_empty() {
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new("⚠ Unerreichbare Aktionen:")
                                                .color(egui::Color32::YELLOW)
                                                .strong(),
                                        );
                                        for &idx in &graph.unreachable_action_indices {
                                            if ui.button(format!("#{}", idx)).clicked() {
                                                jump_to_action = Some(idx);
                                            }
                                        }
                                    });
                                }

                                if !graph.endings.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new("🏁 Enden:").strong());
                                    for end in &graph.endings {
                                        let end_label = format!("#{} — {}", end.action_index, end.description);
                                        if ui
                                            .selectable_label(*selected_action == Some(end.action_index), end_label)
                                            .clicked()
                                        {
                                            jump_to_action = Some(end.action_index);
                                        }
                                    }
                                }
                            });

                        if let Some(idx) = jump_to_action
                            && idx < chapter.actions.len()
                        {
                            *selected_action = Some(idx);
                            if idx < collapsed_states.len() {
                                collapsed_states[idx] = false;
                            }
                            *filter_kind = EditorActionFilter::All;
                            search_query.clear();
                        }
                    });
                ui.add_space(8.0);
            }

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

            ui.horizontal_wrapped(|ui| {
                ui.heading("Aktionen");
                if ui.button("🔽 Alle auf").clicked() {
                    collapsed_states.fill(false);
                }
                if ui.button("🔼 Alle zu").clicked() {
                    collapsed_states.fill(true);
                }
                
                let mut added_action = None;
                if ui.button("➕ BG").clicked() || trigger_add_bg { added_action = Some(Action::SetBackground { image_path: String::new(), transition: None }); }
                if ui.button("➕ Char").clicked() || trigger_add_char { added_action = Some(Action::ShowCharacter { character_id: String::new(), image_path: String::new(), expression: None, position: None }); }
                if ui.button("➖ Hide Char").clicked() || trigger_add_hide_char { added_action = Some(Action::HideCharacter { character_id: String::new() }); }
                if ui.button("➕ Dialog").clicked() || trigger_add_dialogue { added_action = Some(Action::Dialogue { speaker_name: None, text: String::new(), audio_path: None }); }
                if ui.button("➕ Musik").clicked() || trigger_add_music { added_action = Some(Action::PlayMusic { audio_path: String::new() }); }
                if ui.button("🔊 SFX").clicked() || trigger_add_sfx { added_action = Some(Action::PlaySound { audio_path: String::new() }); }
                if ui.button("🏷 Label").clicked() || trigger_add_label { added_action = Some(Action::Label { name: String::new() }); }
                if ui.button("↪ Jump").clicked() || trigger_add_jump { added_action = Some(Action::Jump { target_label: String::new() }); }
                if ui.button("❓ Choice").clicked() || trigger_add_choice { added_action = Some(Action::Choice { question: String::new(), options: vec![] }); }
                if ui.button("📖 Kapitel").clicked() { added_action = Some(Action::LoadChapter { chapter_path: String::new() }); }
                if ui.button("🚩 SetVar").clicked() { added_action = Some(Action::SetVar { name: String::new(), value: VarValue::Bool(true) }); }
                if ui.button("➕ AddVar").clicked() { added_action = Some(Action::AddVar { name: String::new(), delta: 1 }); }
                if ui.button("🔀 JumpIf").clicked() {
                    added_action = Some(Action::JumpIf {
                        condition: Condition { var: String::new(), op: CompareOp::Eq, value: VarValue::Bool(true) },
                        target_label: String::new(),
                    });
                }
                if ui.button("✨ Effekt").clicked() {
                    added_action = Some(Action::ScreenEffect {
                        effect: ScreenEffectKind::Shake,
                        duration_secs: 0.4,
                    });
                }
                
                if let Some(act) = added_action {
                    structural_edit = true;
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

            let query_lower = search_query.trim().to_lowercase();
            let filter_active = *filter_kind != EditorActionFilter::All || !query_lower.is_empty();
            let visible_flags: Vec<bool> = chapter
                .actions
                .iter()
                .enumerate()
                .map(|(i, act)| {
                    let has_issue = cached_validation
                        .as_ref()
                        .is_some_and(|v| v.issues.iter().any(|iss| iss.action_index == Some(i)));
                    Self::action_matches_filter(act, *filter_kind, &query_lower, has_issue)
                })
                .collect();
            let visible_count = visible_flags.iter().filter(|&&v| v).count();

            ui.horizontal_wrapped(|ui| {
                ui.label("🔍 Filter:");
                ui.add(
                    egui::TextEdit::singleline(&mut *search_query)
                        .desired_width(180.0)
                        .hint_text("Text, Sprecher, Label..."),
                );
                egui::ComboBox::from_id_salt("editor_action_filter")
                    .selected_text(filter_kind.as_str())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for kind in [
                            EditorActionFilter::All,
                            EditorActionFilter::Dialogue,
                            EditorActionFilter::Media,
                            EditorActionFilter::Flow,
                            EditorActionFilter::Variables,
                            EditorActionFilter::IssuesOnly,
                        ] {
                            ui.selectable_value(filter_kind, kind, kind.as_str());
                        }
                    });
                if filter_active {
                    ui.label(
                        egui::RichText::new(format!("{} / {} Aktionen", visible_count, chapter.actions.len()))
                            .weak(),
                    );
                    if ui.button("✖ Filter zurücksetzen").clicked() {
                        *filter_kind = EditorActionFilter::All;
                        search_query.clear();
                    }
                }
            });
            ui.add_space(4.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                #[allow(clippy::needless_range_loop)]
                for index in 0..chapter.actions.len() {
                    if !visible_flags[index] {
                        continue;
                    }
                    ui.push_id(index, |ui| {
                        let is_collapsed = collapsed_states[index];
                        let is_selected = Some(index) == *selected_action;
                        let action_issues: Vec<_> = cached_validation
                            .as_ref()
                            .map(|v| v.issues.iter().filter(|i| i.action_index == Some(index)).collect())
                            .unwrap_or_default();
                        let has_err = action_issues.iter().any(|i| i.severity == "error");
                        let has_warn = action_issues.iter().any(|i| i.severity == "warning");
                        
                        let frame_stroke = if has_err {
                            egui::Stroke::new(2.0, egui::Color32::LIGHT_RED)
                        } else if is_selected {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 200, 255))
                        } else if has_warn {
                            egui::Stroke::new(1.5, egui::Color32::YELLOW)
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
                                        Action::SetVar { .. } => ui.label("🚩 Variable setzen"),
                                        Action::AddVar { .. } => ui.label("➕ Variable ändern"),
                                        Action::JumpIf { .. } => ui.label("🔀 Bedingter Sprung"),
                                        Action::ScreenEffect { .. } => ui.label("✨ Bildschirm-Effekt"),
                                    };
                                    if !action_issues.is_empty() {
                                        let badge = if has_err {
                                            egui::RichText::new(format!("❌ {}", action_issues.len())).color(egui::Color32::LIGHT_RED)
                                        } else if has_warn {
                                            egui::RichText::new(format!("⚠ {}", action_issues.len())).color(egui::Color32::YELLOW)
                                        } else {
                                            egui::RichText::new(format!("ℹ {}", action_issues.len())).color(egui::Color32::LIGHT_BLUE)
                                        };
                                        let tooltip = action_issues
                                            .iter()
                                            .map(|i| i.message.as_str())
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        ui.label(badge).on_hover_text(tooltip);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("❌").on_hover_text("Aktion löschen").clicked() { action_to_delete = Some(index); }
                                        if ui.button("📋").on_hover_text("Aktion duplizieren").clicked() { action_to_duplicate = Some(index); }
                                        if ui.button("▶").on_hover_text("Ab dieser Aktion testen").clicked() { *pending_play_from = Some(index); }
                                        if index < chapter.actions.len() - 1 && ui.button("⬇").clicked() { action_to_swap = Some((index, index+1)); }
                                        if index > 0 && ui.button("⬆").clicked() { action_to_swap = Some((index, index-1)); }
                                    });
                                });
                                if !is_collapsed {
                                    ui.separator();
                                    match &mut chapter.actions[index] {
                                        Action::SetBackground { image_path, transition } => {
                                            Self::path_edit_with_browser(ui, "Pfad:", image_path, "assets/pictures/backgrounds");
                                            ui.horizontal(|ui| {
                                                ui.label("Übergang:");
                                                let current = transition.unwrap_or_default();
                                                egui::ComboBox::from_id_salt(format!("bg_trans_{}", index))
                                                    .selected_text(current.as_str())
                                                    .show_ui(ui, |ui| {
                                                        for t in [TransitionEffect::Fade, TransitionEffect::Instant, TransitionEffect::FadeToBlack] {
                                                            if ui.selectable_label(current == t, t.as_str()).clicked() {
                                                                *transition = Some(t);
                                                            }
                                                        }
                                                    });
                                            });
                                        }
                                        Action::ShowCharacter { character_id, image_path, expression, position } => {
                                            ui.horizontal(|ui| {
                                                ui.label("ID:");
                                                ui.text_edit_singleline(character_id);
                                                if let Some(proj) = project
                                                    && !proj.characters.is_empty()
                                                {
                                                    egui::ComboBox::from_id_salt(format!("char_proj_pick_{}", index))
                                                        .selected_text("Aus Projekt...")
                                                        .width(120.0)
                                                        .show_ui(ui, |ui| {
                                                            for c in &proj.characters {
                                                                let item = format!("{} ({})", c.display_name, c.id);
                                                                if ui.selectable_label(*character_id == c.id, item).clicked() {
                                                                    *character_id = c.id.clone();
                                                                }
                                                            }
                                                        });
                                                }
                                                ui.label("Position:");
                                                let pos_label = position.map(|p| p.as_str()).unwrap_or("Auto");
                                                egui::ComboBox::from_id_salt(format!("char_pos_{}", index))
                                                    .selected_text(pos_label)
                                                    .width(80.0)
                                                    .show_ui(ui, |ui| {
                                                        if ui.selectable_label(position.is_none(), "Auto").clicked() {
                                                            *position = None;
                                                        }
                                                        for p in [CharacterPosition::Left, CharacterPosition::Center, CharacterPosition::Right] {
                                                            if ui.selectable_label(*position == Some(p), p.as_str()).clicked() {
                                                                *position = Some(p);
                                                            }
                                                        }
                                                    });
                                            });
                                            let expr_keys: Vec<String> = project
                                                .and_then(|p| p.find_character(character_id))
                                                .map(|prof| prof.expressions.keys().cloned().collect())
                                                .unwrap_or_default();
                                            if expr_keys.is_empty() {
                                                Self::optional_text_edit(ui, "Ausdruck:", expression);
                                            } else {
                                                ui.horizontal(|ui| {
                                                    ui.label("Ausdruck:");
                                                    let mut current_text = expression.clone().unwrap_or_default();
                                                    if ui.text_edit_singleline(&mut current_text).changed() {
                                                        *expression = if current_text.trim().is_empty() {
                                                            None
                                                        } else {
                                                            Some(current_text)
                                                        };
                                                    }
                                                    egui::ComboBox::from_id_salt(format!("char_expr_pick_{}", index))
                                                        .selected_text("Vorlage...")
                                                        .width(100.0)
                                                        .show_ui(ui, |ui| {
                                                            for key in &expr_keys {
                                                                if ui
                                                                    .selectable_label(expression.as_deref() == Some(key.as_str()), key)
                                                                    .clicked()
                                                                {
                                                                    *expression = Some(key.clone());
                                                                }
                                                            }
                                                        });
                                                });
                                            }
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
                                                ui.horizontal(|ui| {
                                                    if let Some(cond) = &mut opt.condition {
                                                        Self::edit_condition(ui, ("choice_cond", index, idx), cond);
                                                        if ui.button("🗑 Bed.").clicked() {
                                                            opt.condition = None;
                                                            structural_edit = true;
                                                        }
                                                    } else if ui.button("+ Bedingung").clicked() {
                                                        opt.condition = Some(Condition {
                                                            var: String::new(),
                                                            op: CompareOp::Eq,
                                                            value: VarValue::Bool(true),
                                                        });
                                                        structural_edit = true;
                                                    }
                                                });
                                            }
                                            if let Some(idx) = to_remove { options.remove(idx); structural_edit = true; }
                                            if ui.button("➕ Antwort hinzufügen").clicked() {
                                                options.push(ChoiceOption { text: String::new(), target_label: String::new(), condition: None });
                                                structural_edit = true;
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
                                        Action::SetVar { name, value } => {
                                            ui.horizontal(|ui| {
                                                ui.label("Variable:");
                                                ui.text_edit_singleline(name);
                                                ui.label("=");
                                                Self::edit_var_value(ui, ("setvar", index), value);
                                            });
                                        }
                                        Action::AddVar { name, delta } => {
                                            ui.horizontal(|ui| {
                                                ui.label("Variable:");
                                                ui.text_edit_singleline(name);
                                                ui.label("+=");
                                                ui.add(egui::DragValue::new(delta));
                                            });
                                        }
                                        Action::JumpIf { condition, target_label } => {
                                            ui.horizontal(|ui| {
                                                Self::edit_condition(ui, ("jumpif", index), condition);
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label("➡ Ziel-Label:");
                                                ui.text_edit_singleline(target_label);
                                                if !existing_labels.is_empty() {
                                                    let current = if target_label.trim().is_empty() { "Label wählen..." } else { target_label.as_str() };
                                                    egui::ComboBox::from_id_salt(format!("jumpif_combo_{}", index))
                                                        .selected_text(current)
                                                        .show_ui(ui, |ui| {
                                                            for lbl in &existing_labels {
                                                                ui.selectable_value(target_label, lbl.clone(), lbl);
                                                            }
                                                        });
                                                }
                                            });
                                        }
                                        Action::ScreenEffect { effect, duration_secs } => {
                                            ui.horizontal(|ui| {
                                                ui.label("Effekt:");
                                                egui::ComboBox::from_id_salt(format!("fx_kind_{}", index))
                                                    .selected_text(effect.as_str())
                                                    .show_ui(ui, |ui| {
                                                        for kind in [
                                                            ScreenEffectKind::Shake,
                                                            ScreenEffectKind::FlashWhite,
                                                            ScreenEffectKind::FlashRed,
                                                        ] {
                                                            ui.selectable_value(effect, kind, kind.as_str());
                                                        }
                                                    });
                                                ui.label("Dauer:");
                                                ui.add(egui::DragValue::new(duration_secs).range(0.05..=10.0).speed(0.05).suffix(" s"));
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
                structural_edit = true;
            }
            if let Some(idx) = action_to_duplicate {
                let cloned = chapter.actions[idx].clone();
                let is_col = collapsed_states[idx];
                chapter.actions.insert(idx + 1, cloned);
                collapsed_states.insert(idx + 1, is_col);
                *selected_action = Some(idx + 1);
                structural_edit = true;
            }
            if let Some(idx) = action_to_delete { 
                chapter.actions.remove(idx); 
                collapsed_states.remove(idx); 
                if Some(idx) == *selected_action { *selected_action = None; }
                else if let Some(sel) = selected_action
                    && *sel > idx { *sel -= 1; }
                structural_edit = true;
            }
        });

        if let Some(path) = pending_load_path {
            match self.load_from_path(&path) {
                Ok(()) => did_load = true,
                Err(err) => self.error_message = Some(err),
            }
        } else if let Some(path) = pending_save_path
            && let Err(err) = self.save_to_path(&path)
        {
            self.error_message = Some(err);
        }

        if !did_load {
            if trigger_undo {
                self.undo();
            } else if trigger_redo {
                self.redo();
            } else if structural_edit || (!typing && self.chapter != self.snapshot_chapter) {
                let prev = self.snapshot_chapter.clone();
                self.push_undo_snapshot(prev);
            }
        }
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
                Action::SetBackground { image_path: "assets/pictures/bg.png".to_string(), transition: None },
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

    #[test]
    fn test_editor_undo_redo_and_stack_clamp() {
        let mut editor = VnEditor::new();
        assert!(!editor.undo());
        assert!(!editor.redo());

        for i in 0..55 {
            let prev = editor.snapshot_chapter.clone();
            editor.chapter.title = format!("Titel {}", i);
            editor.push_undo_snapshot(prev);
        }
        assert_eq!(editor.undo_stack.len(), MAX_UNDO_STEPS);
        assert_eq!(editor.chapter.title, "Titel 54");

        assert!(editor.undo());
        assert_eq!(editor.chapter.title, "Titel 53");
        assert!(editor.redo());
        assert_eq!(editor.chapter.title, "Titel 54");
    }

    #[test]
    fn test_editor_validation_cache_detects_broken_jump() {
        let chapter = Chapter {
            title: "Broken".to_string(),
            theme: None,
            actions: vec![Action::Jump { target_label: "missing_lbl".to_string() }],
        };
        let mut editor = VnEditor::with_chapter(chapter);
        editor.refresh_validation_cache(None);
        let res = editor.cached_validation.as_ref().expect("validation cached");
        assert!(!res.valid);
        assert_eq!(res.errors_count, 1);
    }

    fn make_editor_harness(editor: VnEditor) -> egui_kittest::Harness<'static, VnEditor> {
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(1200.0, 800.0))
            .build_ui_state(
                |ui, ed: &mut VnEditor| {
                    let settings = Settings::default();
                    ed.ui(ui, &settings, None);
                },
                editor,
            )
    }

    #[test]
    fn test_ui_editor_add_collapse_and_undo_redo() {
        use egui_kittest::kittest::Queryable;

        let mut harness = make_editor_harness(VnEditor::new());
        harness.step();
        assert!(!harness.state().is_dirty());

        harness.get_by_label("➕ Dialog").click();
        harness.run_steps(2);
        assert_eq!(harness.state().chapter.actions.len(), 1);
        assert!(harness.state().is_dirty());

        harness.get_by_label("➕ BG").click();
        harness.run_steps(2);
        assert_eq!(harness.state().chapter.actions.len(), 2);

        harness.get_by_label("↩ Undo").click();
        harness.run_steps(2);
        assert_eq!(harness.state().chapter.actions.len(), 1);

        harness.get_by_label("↪ Redo").click();
        harness.run_steps(2);
        assert_eq!(harness.state().chapter.actions.len(), 2);

        harness.get_by_label("🔼 Alle zu").click();
        harness.run_steps(2);
        assert!(harness.state().collapsed_states.iter().all(|&c| c));

        harness.get_by_label("🔽 Alle auf").click();
        harness.run_steps(2);
        assert!(harness.state().collapsed_states.iter().all(|&c| !c));
    }

    #[test]
    fn test_ui_editor_live_validation_panel_and_play_from_here() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "ValUI".to_string(),
            theme: None,
            actions: vec![Action::Jump {
                target_label: "missing_lbl".to_string(),
            }],
        };
        let mut harness = make_editor_harness(VnEditor::with_chapter(chapter));
        harness.run_steps(2);

        harness.get_by_label("❌ 1 · ⚠ 0").click();
        harness.run_steps(2);
        assert!(harness.query_by_label_contains("missing_lbl").is_some());

        harness.get_by_label("▶ Kapitel testen").click();
        harness.run_steps(2);
        assert_eq!(harness.state().pending_play_from, Some(0));
    }

    #[test]
    fn test_ui_editor_typing_s_and_delete_does_not_fire_shortcuts() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "SafeTyping".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: None,
                text: "Hallo".to_string(),
                audio_path: None,
            }],
        };
        let mut editor = VnEditor::with_chapter(chapter);
        editor.selected_action = Some(0);
        let mut harness = make_editor_harness(editor);
        harness.run_steps(2);

        // First TextInput in editor is the chapter title field
        harness
            .get_all_by_role(egui::accesskit::Role::TextInput)
            .next()
            .expect("title text input exists")
            .click();
        harness.run_steps(2);
        assert!(harness.ctx.egui_wants_keyboard_input());

        harness.key_press(egui::Key::S);
        harness.step();
        harness.key_press(egui::Key::Delete);
        harness.step();

        assert_eq!(harness.state().chapter.actions.len(), 1);
    }

    #[test]
    fn test_ui_editor_story_graph_panel_shows_nodes_unreachable_and_selects_action() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "GraphUI".to_string(),
            theme: None,
            actions: vec![
                Action::Jump {
                    target_label: "end".to_string(),
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Nie erreicht".to_string(),
                    audio_path: None,
                },
                Action::Label {
                    name: "end".to_string(),
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Ende".to_string(),
                    audio_path: None,
                },
            ],
        };
        let mut editor = VnEditor::with_chapter(chapter);
        editor.collapsed_states = vec![true; 4];
        let mut harness = make_editor_harness(editor);
        harness.run_steps(2);

        harness.get_by_label("🗺 Story-Graph (⚠ 1)").click();
        harness.run_steps(2);
        assert!(harness.query_by_label_contains("Unerreichbare Aktionen").is_some());
        assert!(harness.query_by_label("#1").is_some());

        harness.get_by_label("#1").click();
        harness.run_steps(2);
        assert_eq!(harness.state().selected_action, Some(1));
        assert!(!harness.state().collapsed_states[1]);
    }

    #[test]
    fn test_editor_save_to_path_and_load_from_path_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "vn_creator_editor_saveload_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("saved_chapter.json");

        let chapter = Chapter {
            title: "SaveTest".to_string(),
            theme: None,
            actions: vec![Action::Dialogue {
                speaker_name: Some("Alice".to_string()),
                text: "Gespeichert!".to_string(),
                audio_path: None,
            }],
        };

        let mut editor = VnEditor::with_chapter(chapter);
        editor.chapter.title = "Geändert".to_string();
        assert!(editor.is_dirty());
        assert!(editor.current_file_path.is_none());

        editor.save_to_path(&path).expect("save_to_path succeeds");
        assert!(!editor.is_dirty());
        assert_eq!(editor.current_file_path.as_deref(), Some(path.as_path()));

        let mut loader = VnEditor::new();
        loader.load_from_path(&path).expect("load_from_path succeeds");
        assert_eq!(loader.chapter.title, "Geändert");
        assert_eq!(loader.current_file_path.as_deref(), Some(path.as_path()));
        assert!(!loader.is_dirty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_ui_editor_search_and_type_filter_hides_non_matching_actions() {
        use egui_kittest::kittest::Queryable;

        let chapter = Chapter {
            title: "FilterUI".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground {
                    image_path: "assets/bg.png".to_string(),
                    transition: None,
                },
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Hallo Welt".to_string(),
                    audio_path: None,
                },
                Action::SetVar {
                    name: "met_alice".to_string(),
                    value: VarValue::Bool(true),
                },
            ],
        };

        let mut editor = VnEditor::with_chapter(chapter);
        editor.filter_kind = EditorActionFilter::Dialogue;
        editor.search_query = "Hallo".to_string();
        let mut harness = make_editor_harness(editor);
        harness.run_steps(2);

        assert!(harness.query_by_label("💬 Dialog").is_some());
        assert!(harness.query_by_label("🌄 Hintergrund").is_none());
        assert!(harness.query_by_label_contains("1 / 3 Aktionen").is_some());

        harness.get_by_label("✖ Filter zurücksetzen").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("🌄 Hintergrund").is_some());
        assert_eq!(harness.state().filter_kind, EditorActionFilter::All);
        assert!(harness.state().search_query.is_empty());
    }
}
