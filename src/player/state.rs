use std::collections::{BTreeMap, HashMap, HashSet};
use crate::models::{Action, ActiveCharacter, AspectRatio, Chapter, ChoiceOption, ProjectManifest, SaveState, Theme, TransitionEffect, VarValue};
use crate::settings::Settings;
use super::VnPlayer;

impl VnPlayer {
    fn collect_preload_uris(chapter: &Chapter, project: Option<&ProjectManifest>) -> Vec<String> {
        let mut preload_uris = Vec::new();
        let effective_theme = chapter
            .theme
            .as_ref()
            .or_else(|| project.and_then(|p| p.default_theme.as_ref()));
        if let Some(theme) = effective_theme
            && let Some(frame_path) = &theme.character_frame_image
            && !frame_path.trim().is_empty()
        {
            let uri = format!("file://{}", frame_path);
            if !preload_uris.contains(&uri) {
                preload_uris.push(uri);
            }
        }
        for action in &chapter.actions {
            match action {
                Action::SetBackground { image_path, .. } if !image_path.trim().is_empty() => {
                    let uri = format!("file://{}", image_path);
                    if !preload_uris.contains(&uri) {
                        preload_uris.push(uri);
                    }
                }
                Action::ShowCharacter {
                    character_id,
                    image_path,
                    expression,
                    ..
                } => {
                    let resolved = project
                        .map(|p| {
                            p.resolve_character_sprite(
                                character_id,
                                image_path,
                                expression.as_deref(),
                            )
                        })
                        .unwrap_or_else(|| image_path.clone());
                    if !resolved.trim().is_empty() {
                        let uri = format!("file://{}", resolved);
                        if !preload_uris.contains(&uri) {
                            preload_uris.push(uri);
                        }
                    }
                }
                _ => {}
            }
        }
        preload_uris
    }

    pub(super) fn effective_theme(&self) -> Option<&Theme> {
        self.chapter
            .theme
            .as_ref()
            .or_else(|| self.project.as_ref().and_then(|p| p.default_theme.as_ref()))
    }

    fn create_empty(
        chapter: Chapter,
        settings: &Settings,
        project: Option<ProjectManifest>,
    ) -> Self {
        let stream_handle = Self::open_audio_stream();

        let voice_player = Self::create_player(stream_handle.as_ref());
        let bgm_player = Self::create_player(stream_handle.as_ref());
        let sfx_player = Self::create_player(stream_handle.as_ref());

        let preload_uris = Self::collect_preload_uris(&chapter, project.as_ref());
        let is_loading = !preload_uris.is_empty();

        let vn_player = Self {
            chapter,
            project,
            current_index: 0,
            current_background: None,
            current_bg_aspect: 16.0 / 9.0,
            active_characters: vec![],
            current_speaker: None,
            current_text: String::new(),
            text_elapsed_time: 0.0,
            text_target_duration: 0.0,
            is_loading,
            preload_uris,
            failed_assets: Vec::new(),
            is_finished: false,
            history: Vec::new(),
            show_history: false,
            waiting_for_choice: None,
            variables: BTreeMap::new(),
            _audio_stream: stream_handle,
            audio_player: voice_player,
            bgm_player,
            sfx_player,
            current_bgm: None,
            is_in_menu: false,
            error_message: None,
            bg_fade: 1.0,
            previous_background: None,
            previous_bg_aspect: 16.0 / 9.0,
            bg_transition: TransitionEffect::Fade,
            char_fades: HashMap::new(),
            active_effect: None,
            has_applied_initial_aspect: false,
            layout_override: None,
            auto_mode: false,
            auto_timer: 0.0,
            skip_mode: false,
            skip_timer: 0.0,
        };

        vn_player.apply_volumes(settings);
        vn_player
    }

    pub fn new(chapter: Chapter) -> Self {
        let settings = Settings::load();
        Self::new_with_settings(chapter, &settings)
    }

    pub fn new_with_settings(chapter: Chapter, settings: &Settings) -> Self {
        Self::new_with_project(chapter, settings, ProjectManifest::load_default())
    }

    pub fn new_with_project(
        chapter: Chapter,
        settings: &Settings,
        project: Option<ProjectManifest>,
    ) -> Self {
        let mut vn_player = Self::create_empty(chapter, settings, project);
        vn_player.process_actions_until_dialogue(settings);
        vn_player
    }

    pub fn new_at_index(
        chapter: Chapter,
        start_index: usize,
        settings: &Settings,
        project: Option<ProjectManifest>,
    ) -> Self {
        let mut player = Self::create_empty(chapter, settings, project);
        let target = start_index.min(player.chapter.actions.len());

        let mut bg: Option<String> = None;
        let mut bg_aspect = 16.0_f32 / 9.0_f32;
        let mut active_chars: Vec<ActiveCharacter> = Vec::new();
        let mut vars: BTreeMap<String, VarValue> = BTreeMap::new();
        let mut last_bgm: Option<String> = None;

        for action in &player.chapter.actions[..target] {
            match action {
                Action::SetBackground { image_path, .. } => {
                    bg = Some(image_path.clone());
                    bg_aspect = image::image_dimensions(image_path)
                        .map(|d| d.0 as f32 / d.1 as f32)
                        .unwrap_or(16.0 / 9.0);
                }
                Action::ShowCharacter { character_id, image_path, expression, position } => {
                    let resolved = player
                        .project
                        .as_ref()
                        .map(|p| p.resolve_character_sprite(character_id, image_path, expression.as_deref()))
                        .unwrap_or_else(|| image_path.clone());
                    active_chars.retain(|c| c.id != *character_id);
                    active_chars.push(ActiveCharacter {
                        id: character_id.clone(),
                        image_path: resolved,
                        position: *position,
                    });
                }
                Action::HideCharacter { character_id } => {
                    active_chars.retain(|c| c.id != *character_id);
                }
                Action::SetVar { name, value } => {
                    let key = name.trim();
                    if !key.is_empty() {
                        vars.insert(key.to_string(), value.clone());
                    }
                }
                Action::AddVar { name, delta } => {
                    Self::apply_add_var(&mut vars, name, *delta);
                }
                Action::PlayMusic { audio_path } => {
                    last_bgm = if audio_path.trim().is_empty() {
                        None
                    } else {
                        Some(audio_path.clone())
                    };
                }
                _ => {}
            }
        }

        player.current_background = bg;
        player.current_bg_aspect = bg_aspect;
        for ch in &active_chars {
            player.char_fades.insert(ch.id.clone(), 1.0);
        }
        player.active_characters = active_chars;
        player.variables = vars;
        player.current_bgm = last_bgm;

        if let Some(bgm) = &player.current_bgm {
            player.append_bgm_loop(bgm);
        }

        player.current_index = target;
        player.process_actions_until_dialogue(settings);
        player
    }

    fn apply_add_var(vars: &mut BTreeMap<String, VarValue>, name: &str, delta: i64) {
        let key = name.trim();
        if key.is_empty() {
            return;
        }
        let current = match vars.get(key) {
            Some(VarValue::Int(n)) => *n,
            _ => 0,
        };
        vars.insert(key.to_string(), VarValue::Int(current.saturating_add(delta)));
    }

    pub fn from_save(save: SaveState, settings: &Settings) -> Self {
        let mut player = Self::create_empty(save.chapter, settings, ProjectManifest::load_default());
        player.current_index = save.current_index;
        player.current_background = save.current_background;
        player.current_bg_aspect = save.current_bg_aspect;
        for ch in &save.active_characters {
            player.char_fades.insert(ch.id.clone(), 1.0);
        }
        player.active_characters = save.active_characters;
        player.current_speaker = save.current_speaker;
        player.current_text = save.current_text;
        player.history = save.history;
        player.current_bgm = save.current_bgm.clone();
        player.waiting_for_choice = save.waiting_for_choice;
        player.variables = save.variables;
        
        if let Some(bgm) = &player.current_bgm {
            player.append_bgm_loop(bgm);
        }
        
        player.is_loading = !player.preload_uris.is_empty();
        player
    }

    pub fn export_save(&self) -> SaveState {
        SaveState {
            chapter: self.chapter.clone(),
            current_index: self.current_index,
            current_background: self.current_background.clone(),
            current_bg_aspect: self.current_bg_aspect,
            active_characters: self.active_characters.clone(),
            current_speaker: self.current_speaker.clone(),
            current_text: self.current_text.clone(),
            history: self.history.clone(),
            current_bgm: self.current_bgm.clone(),
            waiting_for_choice: self.waiting_for_choice.clone(),
            variables: self.variables.clone(),
        }
    }

    pub fn chapter_aspect(&self) -> Option<AspectRatio> {
        self.effective_theme().and_then(|t| t.aspect_ratio)
    }

    pub fn set_layout_override(&mut self, aspect: AspectRatio) {
        self.layout_override = Some(aspect);
    }

    pub fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Konnte Save-Ordner '{}' nicht anlegen:\n\n{}", parent.display(), e))?;
        }
        let save = self.export_save();
        let json_str = serde_json::to_string_pretty(&save)
            .map_err(|e| format!("Fehler bei der Serialisierung:\n\n{}", e))?;
        std::fs::write(path, json_str)
            .map_err(|e| format!("Fehler beim Speichern von '{}':\n\n{}", path.display(), e))
    }

    pub fn load_from_path(path: &std::path::Path, settings: &Settings) -> Result<Self, String> {
        let s = std::fs::read_to_string(path)
            .map_err(|e| format!("Konnte Spielstand '{}' nicht öffnen:\n\n{}", path.display(), e))?;
        let save: SaveState = serde_json::from_str(&s)
            .map_err(|e| format!("Fehler beim Parsen von '{}':\n\n{}", path.display(), e))?;
        Ok(Self::from_save(save, settings))
    }

    pub(super) fn read_save_slot_label(path: &std::path::Path) -> Option<String> {
        let s = std::fs::read_to_string(path).ok()?;
        let save: SaveState = serde_json::from_str(&s).ok()?;
        Some(format!("{} (#{})", save.chapter.title, save.current_index))
    }

    pub(super) fn char_fade_for(&self, id: &str) -> f32 {
        self.char_fades.get(id).copied().unwrap_or(1.0)
    }

    pub(super) fn is_speaker_character(&self, ch: &ActiveCharacter) -> bool {
        if let Some(speaker) = &self.current_speaker {
            let speaker_lower = speaker.to_lowercase();
            let char_lower = ch.id.to_lowercase();
            if char_lower == speaker_lower {
                return true;
            }
            if let Some(prof) = self.project.as_ref().and_then(|p| p.find_character(speaker)) {
                return prof.id.to_lowercase() == char_lower;
            }
        }
        false
    }

    fn find_label_index(&self, target_label: &str) -> Option<usize> {
        self.chapter.actions.iter().position(|act| {
            matches!(act, Action::Label { name } if name == target_label)
        })
    }

    pub(super) fn compute_visible_char_count(&self) -> usize {
        let total_chars = self.current_text.chars().count();
        if self.text_target_duration > 0.0 && self.text_elapsed_time < self.text_target_duration {
            let ratio = (self.text_elapsed_time / self.text_target_duration).clamp(0.0, 1.0);
            (total_chars as f32 * ratio).floor() as usize
        } else {
            total_chars
        }
    }

    fn process_actions_until_dialogue(&mut self, settings: &Settings) {
        const MAX_NON_DIALOGUE_STEPS: usize = 5_000;
        let mut visited_jumps = HashSet::new();
        let mut chapter_hops = 0usize;
        let mut non_dialogue_steps = 0usize;

        while self.current_index < self.chapter.actions.len() {
            non_dialogue_steps += 1;
            if non_dialogue_steps > MAX_NON_DIALOGUE_STEPS {
                self.error_message = Some(format!(
                    "Ausführungslimit ({}) erreicht bei Aktion #{} – mögliche Endlosschleife.",
                    MAX_NON_DIALOGUE_STEPS, self.current_index
                ));
                self.is_finished = true;
                break;
            }
            let action = &self.chapter.actions[self.current_index];

            match action {
                Action::SetBackground { image_path, transition } => {
                    self.previous_background = self.current_background.take();
                    self.previous_bg_aspect = self.current_bg_aspect;
                    self.current_background = Some(image_path.clone());
                    if let Ok(dimensions) = image::image_dimensions(image_path) {
                        self.current_bg_aspect = dimensions.0 as f32 / dimensions.1 as f32;
                    } else {
                        self.current_bg_aspect = 16.0 / 9.0;
                    }
                    self.bg_transition = transition.unwrap_or(TransitionEffect::Fade);
                    self.bg_fade = if self.bg_transition == TransitionEffect::Instant { 1.0 } else { 0.0 };
                    self.current_index += 1;
                }
                Action::ShowCharacter { character_id, image_path, expression, position } => {
                    let resolved_path = self
                        .project
                        .as_ref()
                        .map(|p| p.resolve_character_sprite(character_id, image_path, expression.as_deref()))
                        .unwrap_or_else(|| image_path.clone());
                    self.active_characters.retain(|c| c.id != *character_id);
                    self.active_characters.push(ActiveCharacter {
                        id: character_id.clone(),
                        image_path: resolved_path,
                        position: *position,
                    });
                    self.char_fades.insert(character_id.clone(), 0.0);
                    self.current_index += 1;
                }
                Action::HideCharacter { character_id } => {
                    self.active_characters.retain(|c| c.id != *character_id);
                    self.char_fades.remove(character_id);
                    self.current_index += 1;
                }
                Action::PlayMusic { audio_path } => {
                    let path = audio_path.clone();
                    self.play_bgm_file(&path, settings);
                    self.current_index += 1;
                }
                Action::PlaySound { audio_path } => {
                    let path = audio_path.clone();
                    self.play_sfx_file(&path, settings);
                    self.current_index += 1;
                }
                Action::Label { .. } => {
                    self.current_index += 1;
                }
                Action::Jump { target_label } => {
                    if !visited_jumps.insert(self.current_index) {
                        self.error_message = Some(format!(
                            "Endlosschleife erkannt bei Jump zu Label '{}' (Aktion #{}).",
                            target_label, self.current_index
                        ));
                        self.is_finished = true;
                        break;
                    }
                    if let Some(target_idx) = self.find_label_index(target_label) {
                        self.current_index = target_idx;
                    } else {
                        self.current_index += 1;
                    }
                }
                Action::Choice { question, options } => {
                    let visible_options: Vec<ChoiceOption> = options
                        .iter()
                        .filter(|opt| {
                            opt.condition
                                .as_ref()
                                .is_none_or(|c| c.evaluate(&self.variables))
                        })
                        .cloned()
                        .collect();
                    if visible_options.is_empty() {
                        self.current_index += 1;
                        continue;
                    }
                    self.auto_mode = false;
                    self.skip_mode = false;
                    self.auto_timer = 0.0;
                    self.skip_timer = 0.0;
                    self.waiting_for_choice = Some((question.clone(), visible_options));
                    self.current_speaker = None;
                    self.current_text = question.clone();
                    self.text_elapsed_time = 0.0;
                    self.text_target_duration = 0.0;
                    self.history.push((None, question.clone()));
                    break;
                }
                Action::SetVar { name, value } => {
                    let key = name.trim();
                    if !key.is_empty() {
                        self.variables.insert(key.to_string(), value.clone());
                    }
                    self.current_index += 1;
                }
                Action::AddVar { name, delta } => {
                    Self::apply_add_var(&mut self.variables, name, *delta);
                    self.current_index += 1;
                }
                Action::JumpIf { condition, target_label } => {
                    let cond_met = condition.evaluate(&self.variables);
                    let target = target_label.clone();
                    if cond_met && let Some(target_idx) = self.find_label_index(&target) {
                        self.current_index = target_idx;
                    } else {
                        self.current_index += 1;
                    }
                }
                Action::Dialogue { speaker_name, text, audio_path } => {
                    self.current_speaker = speaker_name.clone();
                    self.current_text = text.clone();
                    self.text_elapsed_time = 0.0;
                    self.history.push((speaker_name.clone(), text.clone()));
                    self.text_target_duration = text.chars().count() as f32 * 0.035;

                    if let Some(path) = audio_path.clone()
                        && let Some(dur_secs) = self.play_voice_file(&path, settings)
                    {
                        if dur_secs >= 10.0 {
                            self.text_target_duration = (dur_secs - 1.5_f32).max(0.1_f32);
                        } else {
                            self.text_target_duration = (dur_secs * 0.85_f32).max(0.1_f32);
                        }
                    }

                    self.text_target_duration /= settings.text_speed_multiplier.max(0.05);
                    break;
                }
                Action::LoadChapter { chapter_path } => {
                    let next_path = chapter_path.clone();
                    if next_path.trim().is_empty() {
                        self.current_index += 1;
                        continue;
                    }
                    if chapter_hops >= 16 {
                        self.error_message = Some(format!(
                            "Kapitel-Wechsellimit (16) erreicht bei '{}' – mögliche Endlosschleife.",
                            next_path
                        ));
                        self.is_finished = true;
                        break;
                    }
                    match std::fs::read_to_string(&next_path) {
                        Ok(content) => match serde_json::from_str::<Chapter>(&content) {
                            Ok(next_chapter) => {
                                chapter_hops += 1;
                                self.chapter = next_chapter;
                                self.current_index = 0;
                                self.active_characters.clear();
                                self.char_fades.clear();
                                self.previous_background = None;
                                self.active_effect = None;
                                self.waiting_for_choice = None;
                                self.failed_assets.clear();
                                visited_jumps.clear();
                                self.has_applied_initial_aspect = false;
                                self.preload_uris = Self::collect_preload_uris(&self.chapter, self.project.as_ref());
                                self.is_loading = !self.preload_uris.is_empty();
                            }
                            Err(e) => {
                                self.error_message = Some(format!(
                                    "Fehler beim Parsen des Folgekapitels '{}':\n\n{}",
                                    next_path, e
                                ));
                                self.is_finished = true;
                                break;
                            }
                        },
                        Err(e) => {
                            self.error_message = Some(format!(
                                "Konnte Folgekapitel '{}' nicht laden:\n\n{}",
                                next_path, e
                            ));
                            self.is_finished = true;
                            break;
                        }
                    }
                }
                Action::ScreenEffect { effect, duration_secs } => {
                    self.active_effect = Some((*effect, 0.0, duration_secs.clamp(0.05, 10.0)));
                    self.current_index += 1;
                }
            }
        }

        if self.current_index >= self.chapter.actions.len() {
            self.is_finished = true;
        }
    }

    pub(super) fn next_action(&mut self, settings: &Settings) {
        self.current_index += 1;
        self.process_actions_until_dialogue(settings);
    }

    pub(super) fn choose_option(&mut self, target_label: &str, settings: &Settings) {
        self.waiting_for_choice = None;
        if let Some(target_idx) = self.find_label_index(target_label) {
            self.current_index = target_idx;
        } else {
            self.current_index += 1;
        }
        self.process_actions_until_dialogue(settings);
    }

}
