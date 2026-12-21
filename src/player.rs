use std::collections::{BTreeMap, HashMap, HashSet};
use eframe::egui;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use crate::models::{
    Chapter, Action, ActiveCharacter, ChoiceOption, ProjectManifest, SaveState, AspectRatio, Theme,
    VarValue, TransitionEffect, ScreenEffectKind, CharacterPosition,
};
use crate::settings::Settings;

struct TextboxActions {
    skip_text: bool,
    advance: bool,
    toggle_auto: bool,
    toggle_skip: bool,
}

pub struct VnPlayer {
    chapter: Chapter,
    project: Option<ProjectManifest>,
    current_index: usize,

    current_background: Option<String>,
    current_bg_aspect: f32,

    active_characters: Vec<ActiveCharacter>,

    current_speaker: Option<String>,
    current_text: String,
    
    text_elapsed_time: f32,
    text_target_duration: f32,

    is_loading: bool,
    preload_uris: Vec<String>,
    failed_assets: Vec<String>,

    is_finished: bool,

    history: Vec<(Option<String>, String)>,
    show_history: bool,
    
    waiting_for_choice: Option<(String, Vec<ChoiceOption>)>,
    variables: BTreeMap<String, VarValue>,

    _audio_stream: Option<MixerDeviceSink>,
    audio_player: Option<Player>,
    bgm_player: Option<Player>,
    sfx_player: Option<Player>,
    
    current_bgm: Option<String>,
    pub is_in_menu: bool,
    pub error_message: Option<String>,
    
    bg_fade: f32,
    previous_background: Option<String>,
    previous_bg_aspect: f32,
    bg_transition: TransitionEffect,
    char_fades: HashMap<String, f32>,
    active_effect: Option<(ScreenEffectKind, f32, f32)>,
    has_applied_initial_aspect: bool,
    layout_override: Option<AspectRatio>,
    auto_mode: bool,
    auto_timer: f32,
    skip_mode: bool,
    skip_timer: f32,
}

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

    fn effective_theme(&self) -> Option<&Theme> {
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
        let stream_handle = DeviceSinkBuilder::open_default_sink().ok();

        let voice_player = stream_handle.as_ref().map(|s| Player::connect_new(s.mixer()));
        let bgm_player = stream_handle.as_ref().map(|s| Player::connect_new(s.mixer()));
        let sfx_player = stream_handle.as_ref().map(|s| Player::connect_new(s.mixer()));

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

        if let Some(bgm) = &player.current_bgm
            && let Some(bgm_player) = &player.bgm_player
            && let Ok(file) = std::fs::File::open(bgm)
            && let Ok(source) = Decoder::try_from(file)
        {
            bgm_player.append(source.repeat_infinite());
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
        
        if let Some(bgm) = &player.current_bgm
            && !bgm.trim().is_empty()
            && let Some(bgm_player) = &player.bgm_player
            && let Ok(file) = std::fs::File::open(bgm)
            && let Ok(source) = Decoder::try_from(file) {
                bgm_player.append(source.repeat_infinite());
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

    fn read_save_slot_label(path: &std::path::Path) -> Option<String> {
        let s = std::fs::read_to_string(path).ok()?;
        let save: SaveState = serde_json::from_str(&s).ok()?;
        Some(format!("{} (#{})", save.chapter.title, save.current_index))
    }

    fn char_fade_for(&self, id: &str) -> f32 {
        self.char_fades.get(id).copied().unwrap_or(1.0)
    }

    fn is_speaker_character(&self, ch: &ActiveCharacter) -> bool {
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

    fn draw_bg_image(ui: &mut egui::Ui, rect: egui::Rect, bg_path: &str, bg_aspect: f32, alpha: f32) {
        let alpha_u8 = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
        if alpha_u8 == 0 || bg_path.trim().is_empty() {
            return;
        }
        let uri = format!("file://{}", bg_path);
        let mut bg_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        bg_ui.set_clip_rect(rect);

        let win_aspect = rect.width() / rect.height().max(1.0);
        let mut target_size = rect.size();
        if win_aspect > bg_aspect {
            target_size.y = rect.width() / bg_aspect.max(0.01);
        } else {
            target_size.x = rect.height() * bg_aspect;
        }

        bg_ui.centered_and_justified(|ui| {
            let tint = egui::Color32::from_white_alpha(alpha_u8);
            let image = egui::Image::new(&uri)
                .fit_to_exact_size(target_size)
                .maintain_aspect_ratio(false)
                .tint(tint);
            ui.add(image);
        });
    }

    fn compute_stage_slot_rect(
        stage_rect: egui::Rect,
        idx: usize,
        total: usize,
        explicit: Option<CharacterPosition>,
        is_vertical: bool,
    ) -> egui::Rect {
        let slot_w = if is_vertical {
            match total {
                1 => stage_rect.width() * 0.90,
                2 => stage_rect.width() * 0.58,
                _ => stage_rect.width() * 0.44,
            }
        } else {
            match total {
                1 => stage_rect.width() * 0.36,
                2 => stage_rect.width() * 0.30,
                _ => stage_rect.width() * 0.24,
            }
        };

        let center_x = match explicit {
            Some(CharacterPosition::Left) => stage_rect.left() + stage_rect.width() * 0.24,
            Some(CharacterPosition::Center) => stage_rect.center().x,
            Some(CharacterPosition::Right) => stage_rect.right() - stage_rect.width() * 0.24,
            None => match total {
                1 => stage_rect.center().x,
                2 => {
                    if idx == 0 {
                        stage_rect.left() + stage_rect.width() * 0.26
                    } else {
                        stage_rect.right() - stage_rect.width() * 0.26
                    }
                }
                _ => {
                    let t = (idx as f32 + 0.5) / total as f32;
                    stage_rect.left() + stage_rect.width() * t
                }
            },
        };

        egui::Rect::from_min_size(
            egui::pos2(center_x - slot_w / 2.0, stage_rect.top()),
            egui::vec2(slot_w, stage_rect.height()),
        )
    }

    fn apply_volumes(&self, settings: &Settings) {
        let master = settings.volume_master;
        if let Some(bgm) = &self.bgm_player {
            bgm.set_volume(settings.volume_bgm * master);
        }
        if let Some(sfx) = &self.sfx_player {
            sfx.set_volume(settings.volume_sfx * master);
        }
        if let Some(audio) = &self.audio_player {
            audio.set_volume(settings.volume_voice * master);
        }
    }

    fn pause_audio(&self) {
        if let Some(bgm) = &self.bgm_player { bgm.pause(); }
        if let Some(sfx) = &self.sfx_player { sfx.pause(); }
        if let Some(voice) = &self.audio_player { voice.pause(); }
    }

    fn resume_audio(&self) {
        if let Some(bgm) = &self.bgm_player { bgm.play(); }
        if let Some(sfx) = &self.sfx_player { sfx.play(); }
        if let Some(voice) = &self.audio_player { voice.play(); }
    }

    fn find_label_index(&self, target_label: &str) -> Option<usize> {
        self.chapter.actions.iter().position(|act| {
            matches!(act, Action::Label { name } if name == target_label)
        })
    }

    fn compute_visible_char_count(&self) -> usize {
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
                    if let Some(sink) = &self._audio_stream {
                        self.bgm_player = Some(Player::connect_new(sink.mixer()));
                        self.apply_volumes(settings);
                        if !audio_path.trim().is_empty() {
                            self.current_bgm = Some(audio_path.clone());
                            if let Ok(file) = std::fs::File::open(audio_path)
                                && let Ok(source) = Decoder::try_from(file)
                                && let Some(bgm) = &self.bgm_player {
                                    bgm.append(source.repeat_infinite());
                                }
                        } else {
                            self.current_bgm = None;
                        }
                    }
                    self.current_index += 1;
                }
                Action::PlaySound { audio_path } => {
                    if let Some(sink) = &self._audio_stream {
                        self.sfx_player = Some(Player::connect_new(sink.mixer()));
                        self.apply_volumes(settings);
                        if !audio_path.trim().is_empty()
                            && let Ok(file) = std::fs::File::open(audio_path)
                            && let Ok(source) = Decoder::try_from(file)
                            && let Some(sfx) = &self.sfx_player {
                                sfx.append(source);
                            }
                    }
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

                    if let Some(path) = audio_path
                        && !path.trim().is_empty()
                        && let Ok(file) = std::fs::File::open(path)
                        && let Ok(source) = Decoder::try_from(file)
                    {
                        if let Some(duration) = source.total_duration() {
                            let dur_secs = duration.as_secs_f32();
                            if dur_secs >= 10.0 {
                                self.text_target_duration = (dur_secs - 1.5_f32).max(0.1_f32);
                            } else {
                                self.text_target_duration = (dur_secs * 0.85_f32).max(0.1_f32);
                            }
                        }

                        if let Some(sink) = &self._audio_stream {
                            let voice = Player::connect_new(sink.mixer());
                            voice.set_volume(settings.volume_voice * settings.volume_master);
                            voice.append(source);
                            self.audio_player = Some(voice);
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

    fn next_action(&mut self, settings: &Settings) {
        self.current_index += 1;
        self.process_actions_until_dialogue(settings);
    }

    fn choose_option(&mut self, target_label: &str, settings: &Settings) {
        self.waiting_for_choice = None;
        if let Some(target_idx) = self.find_label_index(target_label) {
            self.current_index = target_idx;
        } else {
            self.current_index += 1;
        }
        self.process_actions_until_dialogue(settings);
    }

    fn draw_error_modal(&mut self, ui: &mut egui::Ui) {
        if let Some(err) = &self.error_message {
            let mut close = false;
            egui::Window::new("❌ Fehler")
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
    }

    fn draw_textbox_body(&self, ui: &mut egui::Ui, settings: &Settings, is_vertical: bool) -> TextboxActions {
        let mut out = TextboxActions {
            skip_text: false,
            advance: false,
            toggle_auto: false,
            toggle_skip: false,
        };
        let binds = &settings.keybindings;
        let can_interact = !self.is_in_menu
            && !self.show_history
            && self.waiting_for_choice.is_none()
            && self.error_message.is_none();

        ui.vertical(|ui| {
            if let Some(speaker) = &self.current_speaker {
                let name_color = self
                    .project
                    .as_ref()
                    .and_then(|p| p.find_character(speaker))
                    .and_then(|prof| prof.name_color)
                    .map(|c| egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
                    .unwrap_or(egui::Color32::from_rgb(100, 200, 255));
                let text = egui::RichText::new(speaker).color(name_color);
                ui.heading(if is_vertical { text.size(20.0) } else { text });
            } else {
                let text = egui::RichText::new("Erzähler").italics().color(egui::Color32::GRAY);
                ui.heading(if is_vertical { text.size(18.0) } else { text });
            }

            ui.add_space(if is_vertical { 8.0 } else { 10.0 });

            let total_chars = self.current_text.chars().count();
            let visible_chars = self.compute_visible_char_count();
            let visible_text: String = self.current_text.chars().take(visible_chars).collect();

            let footer_h = 44.0;
            let text_max_h = (ui.available_height() - footer_h).max(40.0);
            let font_size = if is_vertical { 18.0 } else { 20.0 };

            let text_clicked = egui::ScrollArea::vertical()
                .id_salt(if is_vertical { "dialogue_scroll_v" } else { "dialogue_scroll_h" })
                .max_height(text_max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&visible_text).size(font_size))
                            .sense(egui::Sense::click()),
                    )
                    .clicked()
                })
                .inner;

            if text_clicked && can_interact {
                if visible_chars < total_chars {
                    out.skip_text = true;
                } else {
                    out.advance = true;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM), |ui| {
                if self.waiting_for_choice.is_none() && !self.is_in_menu {
                    let advance_pressed = binds.player_advance.is_pressed(ui);
                    let skip_pressed = binds.player_skip.is_pressed(ui);

                    if visible_chars < total_chars {
                        if ui.button("⏭ Überspringen").clicked() || skip_pressed {
                            out.skip_text = true;
                        }
                    } else if ui.button("Weiter ➡").clicked() || advance_pressed {
                        out.advance = true;
                    }

                    if ui.selectable_label(self.skip_mode, "⏩ Skip").clicked() {
                        out.toggle_skip = true;
                    }
                    if ui.selectable_label(self.auto_mode, "🔄 Auto").clicked() {
                        out.toggle_auto = true;
                    }
                }
            });
        });

        out
    }

    fn draw_portrait_column(
        &self,
        ui: &mut egui::Ui,
        character: Option<&ActiveCharacter>,
        frame: egui::Frame,
        frame_image: Option<&str>,
        size: egui::Vec2,
        fade: f32,
    ) {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let mut col_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        col_ui.set_clip_rect(rect);

        if let Some(char) = character {
            let uri = format!("file://{}", char.image_path);
            frame.show(&mut col_ui, |ui| {
                let available_size = ui.available_size();
                let (_, inner_rect) = ui.allocate_space(available_size);

                let mut image_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner_rect));
                image_ui.set_clip_rect(inner_rect);

                if let Ok(egui::load::TexturePoll::Ready { texture, .. }) =
                    ui.ctx().try_load_texture(&uri, egui::TextureOptions::default(), egui::SizeHint::default())
                {
                    let image_aspect = texture.size[0] / texture.size[1];
                    let frame_aspect = inner_rect.width() / inner_rect.height();
                    let mut target_size = inner_rect.size();

                    if frame_aspect > image_aspect {
                        target_size.y = inner_rect.width() / image_aspect;
                    } else {
                        target_size.x = inner_rect.height() * image_aspect;
                    }

                    let image_rect = egui::Rect::from_min_size(inner_rect.min, target_size);
                    let tint = egui::Color32::from_white_alpha((fade * 255.0) as u8);
                    let image = egui::Image::new(&uri).fit_to_exact_size(target_size).maintain_aspect_ratio(false).tint(tint);
                    image_ui.put(image_rect, image);
                } else {
                    let mut spinner_ui = image_ui.new_child(egui::UiBuilder::new().max_rect(inner_rect));
                    spinner_ui.centered_and_justified(|ui| { ui.spinner(); });
                }
            });

            if let Some(frame_path) = frame_image
                && !frame_path.trim().is_empty() {
                    let frame_uri = format!("file://{}", frame_path);
                    let tint = egui::Color32::from_white_alpha((fade * 255.0) as u8);
                    let overlay = egui::Image::new(&frame_uri)
                        .fit_to_exact_size(rect.size())
                        .maintain_aspect_ratio(false)
                        .tint(tint);
                    col_ui.put(rect, overlay);
                }
        }
    }

    fn draw_stage_character(
        &self,
        ui: &mut egui::Ui,
        character: &ActiveCharacter,
        frame: egui::Frame,
        frame_image: Option<&str>,
        rect: egui::Rect,
        alpha: f32,
    ) {
        let uri = format!("file://{}", character.image_path);
        let tint = egui::Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8);

        let mut char_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        char_ui.set_clip_rect(rect);

        if let Ok(egui::load::TexturePoll::Ready { texture, .. }) =
            ui.ctx().try_load_texture(&uri, egui::TextureOptions::default(), egui::SizeHint::default())
        {
            let image_aspect = texture.size[0] / texture.size[1];
            let mut target_h = rect.height();
            let mut target_w = target_h * image_aspect;

            if target_w > rect.width() {
                target_w = rect.width();
                target_h = target_w / image_aspect;
            }

            let sprite_x = rect.center().x - target_w / 2.0;
            let sprite_y = rect.bottom() - target_h;
            let sprite_rect = egui::Rect::from_min_size(egui::pos2(sprite_x, sprite_y), egui::vec2(target_w, target_h));

            frame.show(&mut char_ui, |ui| {
                let image = egui::Image::new(&uri)
                    .fit_to_exact_size(egui::vec2(target_w, target_h))
                    .maintain_aspect_ratio(false)
                    .tint(tint);
                ui.put(sprite_rect, image);
            });

            if let Some(frame_path) = frame_image
                && !frame_path.trim().is_empty() {
                    let frame_uri = format!("file://{}", frame_path);
                    let overlay = egui::Image::new(&frame_uri)
                        .fit_to_exact_size(egui::vec2(target_w, target_h))
                        .maintain_aspect_ratio(false)
                        .tint(tint);
                    char_ui.put(sprite_rect, overlay);
                }
        } else {
            let mut spinner_ui = char_ui.new_child(egui::UiBuilder::new().max_rect(rect));
            spinner_ui.centered_and_justified(|ui| { ui.spinner(); });
        }
    }
}

impl VnPlayer {
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        let menu_key_pressed = settings.keybindings.global_menu.is_pressed(ui);
        let mut menu_closed_this_frame = false;

        if !self.is_in_menu && settings.waiting_for_key.is_none() {
            let (quick_save, quick_load) = ui.ctx().input(|i| {
                (i.key_pressed(egui::Key::F5), i.key_pressed(egui::Key::F9))
            });
            if quick_save
                && let Err(e) = self.save_to_path(std::path::Path::new("saves/quicksave.json"))
            {
                self.error_message = Some(e);
            }
            if quick_load {
                match Self::load_from_path(std::path::Path::new("saves/quicksave.json"), settings) {
                    Ok(loaded) => {
                        *self = loaded;
                        return;
                    }
                    Err(e) => {
                        self.error_message = Some(e);
                    }
                }
            }
        }

        if self.is_in_menu {
            let mut loaded_player: Option<VnPlayer> = None;
            egui::Window::new("Pausenmenü")
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.vertical_centered(|ui| {
                        if settings.ui(ui) {
                            self.apply_volumes(settings);
                        }

                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(egui::RichText::new("Schnell-Slots (F5 Quick-Save / F9 Quick-Load)").strong());
                        for slot in 1..=3 {
                            let slot_path = std::path::PathBuf::from(format!("saves/slot_{}.json", slot));
                            let slot_label = Self::read_save_slot_label(&slot_path)
                                .unwrap_or_else(|| "leer".to_string());
                            ui.horizontal(|ui| {
                                ui.label(format!("Slot {}: {}", slot, slot_label));
                                if ui.button("💾").on_hover_text("In Slot speichern").clicked()
                                    && let Err(e) = self.save_to_path(&slot_path)
                                {
                                    self.error_message = Some(e);
                                }
                                if ui
                                    .add_enabled(slot_path.exists(), egui::Button::new("📂"))
                                    .on_hover_text("Aus Slot laden")
                                    .clicked()
                                {
                                    match Self::load_from_path(&slot_path, settings) {
                                        Ok(p) => loaded_player = Some(p),
                                        Err(e) => self.error_message = Some(e),
                                    }
                                }
                            });
                        }
                        ui.separator();

                        ui.add_space(10.0);
                        if ui.button(egui::RichText::new("💾 Als Datei speichern").size(18.0)).clicked()
                            && let Some(path) = rfd::FileDialog::new().add_filter("Save", &["json"]).set_file_name("save.json").save_file()
                            && let Err(e) = self.save_to_path(&path)
                        {
                            self.error_message = Some(e);
                        }
                        if ui.button(egui::RichText::new("📂 Datei laden").size(18.0)).clicked()
                            && let Some(path) = rfd::FileDialog::new().add_filter("Save", &["json"]).pick_file()
                        {
                            match Self::load_from_path(&path, settings) {
                                Ok(p) => loaded_player = Some(p),
                                Err(e) => self.error_message = Some(e),
                            }
                        }
                        ui.add_space(15.0);
                        if ui.button(egui::RichText::new("▶ Weiterlesen").size(20.0)).clicked()
                            || (menu_key_pressed && settings.waiting_for_key.is_none())
                        {
                            self.is_in_menu = false;
                            self.resume_audio();
                            menu_closed_this_frame = true;
                        }
                    });
                });

            if let Some(p) = loaded_player {
                *self = p;
            }
        }

        if self.is_loading {
            let mut ready_count = 0;
            let mut failed_count = 0;
            for uri in &self.preload_uris {
                match ui.ctx().try_load_texture(
                    uri, egui::TextureOptions::default(), egui::SizeHint::default()
                ) {
                    Ok(egui::load::TexturePoll::Ready { .. }) => {
                        ready_count += 1;
                    }
                    Ok(egui::load::TexturePoll::Pending { .. }) => {}
                    Err(_) => {
                        failed_count += 1;
                        if !self.failed_assets.contains(uri) {
                            self.failed_assets.push(uri.clone());
                        }
                    }
                }
            }

            if ready_count + failed_count < self.preload_uris.len() {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading("Lade Kapitel...");
                        ui.add_space(20.0);
                        ui.spinner();
                        ui.add_space(10.0);
                        ui.label(format!("Assets geladen: {} / {}", ready_count + failed_count, self.preload_uris.len()));
                    });
                });
                ui.ctx().request_repaint();
                self.draw_error_modal(ui);
                return;
            } else {
                self.is_loading = false;
                if !self.failed_assets.is_empty() && self.error_message.is_none() {
                    let list = self.failed_assets.join("\n- ");
                    self.error_message = Some(format!(
                        "Folgende Assets konnten nicht geladen werden:\n\n- {}",
                        list
                    ));
                }
            }
        }

        if self.is_finished {
            ui.centered_and_justified(|ui| {
                ui.heading("Kapitel beendet.");
            });
            self.draw_error_modal(ui);
            return;
        }

        let dt = ui.input(|i| i.stable_dt);
        self.text_elapsed_time += dt;
        
        self.bg_fade = (self.bg_fade + dt * 2.0).min(1.0);
        for fade in self.char_fades.values_mut() {
            *fade = (*fade + dt * 2.0).min(1.0);
        }

        let mut shake_offset = egui::Vec2::ZERO;
        let mut flash_overlay: Option<egui::Color32> = None;
        if let Some((kind, elapsed, duration)) = &mut self.active_effect {
            *elapsed += dt;
            let progress = (*elapsed / (*duration).max(0.01)).clamp(0.0, 1.0);
            match kind {
                ScreenEffectKind::Shake => {
                    let mag = (1.0 - progress) * 14.0;
                    shake_offset = egui::vec2((*elapsed * 65.0).sin() * mag, (*elapsed * 47.0).cos() * mag * 0.6);
                }
                ScreenEffectKind::FlashWhite => {
                    let a = ((1.0 - progress) * 200.0) as u8;
                    flash_overlay = Some(egui::Color32::from_rgba_unmultiplied(255, 255, 255, a));
                }
                ScreenEffectKind::FlashRed => {
                    let a = ((1.0 - progress) * 190.0) as u8;
                    flash_overlay = Some(egui::Color32::from_rgba_unmultiplied(220, 40, 40, a));
                }
            }
            if *elapsed >= *duration {
                self.active_effect = None;
            }
        }

        let full_rect = ui.max_rect();
        let stage_full_rect = full_rect.translate(shake_offset);
        let win_aspect = full_rect.width() / full_rect.height().max(1.0);
        let is_window_vertical = win_aspect < 1.0;
        let effective_aspect = self.layout_override.or_else(|| self.chapter_aspect());
        let is_vertical = match effective_aspect {
            Some(AspectRatio::Portrait) => true,
            Some(AspectRatio::Landscape) => false,
            Some(AspectRatio::Auto) | None => is_window_vertical,
        };

        if !self.has_applied_initial_aspect {
            self.has_applied_initial_aspect = true;
            if let Some(theme) = self.effective_theme() {
                if theme.aspect_ratio == Some(AspectRatio::Portrait) && !is_window_vertical {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(450.0, 800.0)));
                } else if theme.aspect_ratio == Some(AspectRatio::Landscape) && is_window_vertical {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1200.0, 800.0)));
                }
            }
        }

        if self.bg_fade < 1.0 && self.bg_transition == TransitionEffect::FadeToBlack {
            ui.painter().rect_filled(stage_full_rect, 0.0, egui::Color32::BLACK);
            if self.bg_fade < 0.5 {
                if let Some(prev) = &self.previous_background {
                    Self::draw_bg_image(ui, stage_full_rect, prev, self.previous_bg_aspect, 1.0 - self.bg_fade * 2.0);
                }
            } else if let Some(bg) = &self.current_background {
                Self::draw_bg_image(ui, stage_full_rect, bg, self.current_bg_aspect, (self.bg_fade - 0.5) * 2.0);
            }
        } else if self.bg_fade < 1.0 && self.bg_transition == TransitionEffect::Fade {
            if let Some(prev) = &self.previous_background {
                Self::draw_bg_image(ui, stage_full_rect, prev, self.previous_bg_aspect, 1.0);
            }
            if let Some(bg) = &self.current_background {
                Self::draw_bg_image(ui, stage_full_rect, bg, self.current_bg_aspect, self.bg_fade);
            }
        } else if let Some(bg) = &self.current_background {
            Self::draw_bg_image(ui, stage_full_rect, bg, self.current_bg_aspect, 1.0);
        }

        let btn_w = if is_vertical { 95.0 } else { 130.0 };
        let btn_h = if is_vertical { 36.0 } else { 42.0 };
        let font_sz = if is_vertical { 15.0 } else { 18.0 };

        let log_rect = egui::Rect::from_min_size(full_rect.min + egui::vec2(15.0, 15.0), egui::vec2(btn_w, btn_h));
        if ui.put(log_rect, egui::Button::new(egui::RichText::new("📜 Log").size(font_sz))).clicked()
            || (!self.is_in_menu && settings.keybindings.player_log.is_pressed(ui))
        {
            self.show_history = !self.show_history;
        }

        let menu_rect = egui::Rect::from_min_size(egui::pos2(full_rect.right() - btn_w - 15.0, full_rect.top() + 15.0), egui::vec2(btn_w, btn_h));
        if ui.put(menu_rect, egui::Button::new(egui::RichText::new("⚙ Menü").size(font_sz))).clicked()
            || (!self.is_in_menu && !menu_closed_this_frame && menu_key_pressed)
        {
            self.is_in_menu = true;
            self.pause_audio();
        }

        let textbox_height = if is_vertical {
            (full_rect.height() * 0.28).clamp(160.0, 260.0)
        } else {
            (full_rect.height() * 0.30).max(180.0)
        };
        let mut textbox_rect = full_rect;
        textbox_rect.set_top(full_rect.bottom() - textbox_height);

        let mut active_char = None;
        let mut inactive_char = None;

        if let Some(speaker) = &self.current_speaker {
            let speaker_lower = speaker.to_lowercase();
            let speaker_profile_id = self
                .project
                .as_ref()
                .and_then(|p| p.find_character(speaker))
                .map(|prof| prof.id.to_lowercase());
            for char in &self.active_characters {
                let char_lower = char.id.to_lowercase();
                if char_lower == speaker_lower
                    || speaker_profile_id.as_deref() == Some(char_lower.as_str())
                {
                    active_char = Some(char);
                } else if inactive_char.is_none() {
                    inactive_char = Some(char);
                }
            }
        } else {
            let mut iter = self.active_characters.iter();
            active_char = iter.next();
            inactive_char = iter.next();
        }

        let mut box_bg = egui::Color32::from_black_alpha(230);
        let mut frame_color = egui::Color32::from_white_alpha(150);
        let mut show_char_frames = false;
        let mut show_text_frame = false;
        let mut char_frame_image = None;

        if let Some(theme) = self.effective_theme() {
            if let Some(c) = theme.textbox_color { box_bg = egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]); }
            if let Some(c) = theme.frame_color { frame_color = egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]); }
            if let Some(scf) = theme.show_character_frames { show_char_frames = scf; }
            if let Some(stf) = theme.show_textbox_frame { show_text_frame = stf; }
            if let Some(cfi) = &theme.character_frame_image { char_frame_image = Some(cfi.clone()); }
        }

        let portrait_frame = if char_frame_image.is_some() {
            egui::Frame::default()
                .fill(egui::Color32::from_black_alpha(80))
                .inner_margin(8.0)
        } else if show_char_frames {
            egui::Frame::default()
                .fill(egui::Color32::from_black_alpha(100))
                .stroke(egui::Stroke::new(3.0, frame_color))
                .corner_radius(10.0)
                .inner_margin(5.0)
        } else {
            egui::Frame::default()
        };

        let mut tb_actions = TextboxActions {
            skip_text: false,
            advance: false,
            toggle_auto: false,
            toggle_skip: false,
        };

        if is_vertical {
            // Mobiles Hochformat: alle aktiven Charaktere auf der Bühne oberhalb der Textbox
            let top_offset = 65.0;
            let stage_h = (textbox_rect.top() - stage_full_rect.top() - top_offset).max(100.0);
            let stage_rect = egui::Rect::from_min_size(
                egui::pos2(stage_full_rect.left(), stage_full_rect.top() + top_offset),
                egui::vec2(stage_full_rect.width(), stage_h),
            );

            let total_chars = self.active_characters.len();
            let mut draw_order: Vec<(usize, bool)> = self
                .active_characters
                .iter()
                .enumerate()
                .map(|(idx, ch)| {
                    let is_active = active_char.is_some_and(|a| a.id == ch.id) || self.is_speaker_character(ch);
                    (idx, is_active)
                })
                .collect();
            draw_order.sort_by_key(|&(_, is_active)| is_active);

            for (idx, is_active) in draw_order {
                let ch = &self.active_characters[idx];
                let slot_rect = Self::compute_stage_slot_rect(stage_rect, idx, total_chars, ch.position, true);
                let alpha_mult = if total_chars > 1 && !is_active { 0.72 } else { 1.0 };
                self.draw_stage_character(
                    ui,
                    ch,
                    portrait_frame,
                    char_frame_image.as_deref(),
                    slot_rect,
                    self.char_fade_for(&ch.id) * alpha_mult,
                );
            }

            // Textbox über volle Breite am unteren Rand
            let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(textbox_rect));
            egui::Frame::default()
                .fill(box_bg)
                .stroke(if show_text_frame { egui::Stroke::new(2.0, frame_color) } else { egui::Stroke::NONE })
                .inner_margin(16.0)
                .show(&mut text_ui, |ui| {
                    tb_actions = self.draw_textbox_body(ui, settings, true);
                });
        } else {
            // Querformat: zusätzliche Charaktere (ab 3. oder explizit Center) auf der Bühne
            let extra_chars: Vec<(usize, &ActiveCharacter)> = self
                .active_characters
                .iter()
                .enumerate()
                .filter(|(_, ch)| {
                    let in_left = active_char.is_some_and(|a| a.id == ch.id);
                    let in_right = inactive_char.is_some_and(|b| b.id == ch.id);
                    (!in_left && !in_right) || ch.position == Some(CharacterPosition::Center)
                })
                .collect();
            if !extra_chars.is_empty() {
                let top_offset = 70.0;
                let stage_h = (textbox_rect.top() - stage_full_rect.top() - top_offset).max(100.0);
                let stage_rect = egui::Rect::from_min_size(
                    egui::pos2(stage_full_rect.left(), stage_full_rect.top() + top_offset),
                    egui::vec2(stage_full_rect.width(), stage_h),
                );
                let extra_total = extra_chars.len();
                for (slot_idx, (_, ch)) in extra_chars.iter().enumerate() {
                    let slot_rect = Self::compute_stage_slot_rect(stage_rect, slot_idx, extra_total, ch.position, false);
                    let alpha_mult = if self.is_speaker_character(ch) { 1.0 } else { 0.85 };
                    self.draw_stage_character(
                        ui,
                        ch,
                        portrait_frame,
                        char_frame_image.as_deref(),
                        slot_rect,
                        self.char_fade_for(&ch.id) * alpha_mult,
                    );
                }
            }

            // Querformat: Porträts in Spalten links und rechts der Textbox
            let mut text_ui = ui.new_child(egui::UiBuilder::new().max_rect(textbox_rect));
            egui::Frame::default()
                .fill(box_bg)
                .stroke(if show_text_frame { egui::Stroke::new(2.0, frame_color) } else { egui::Stroke::NONE })
                .inner_margin(0.0)
                .show(&mut text_ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                    let portrait_width = textbox_height * 0.8;
                    let text_width = (textbox_rect.width() - (portrait_width * 2.0)).max(100.0);

                    ui.horizontal(|ui| {
                        self.draw_portrait_column(
                            ui,
                            active_char,
                            portrait_frame,
                            char_frame_image.as_deref(),
                            egui::vec2(portrait_width, textbox_height),
                            active_char.map(|c| self.char_fade_for(&c.id)).unwrap_or(1.0),
                        );

                        let (mid_rect, _) = ui.allocate_exact_size(egui::vec2(text_width, textbox_height), egui::Sense::hover());
                        let mut mid_ui = ui.new_child(egui::UiBuilder::new().max_rect(mid_rect));

                        egui::Frame::default().inner_margin(20.0).show(&mut mid_ui, |ui| {
                            tb_actions = self.draw_textbox_body(ui, settings, false);
                        });

                        self.draw_portrait_column(
                            ui,
                            inactive_char,
                            portrait_frame,
                            char_frame_image.as_deref(),
                            egui::vec2(portrait_width, textbox_height),
                            inactive_char.map(|c| self.char_fade_for(&c.id)).unwrap_or(1.0),
                        );
                    });
                });
        }

        if tb_actions.toggle_auto {
            self.auto_mode = !self.auto_mode;
            self.auto_timer = 0.0;
            if self.auto_mode {
                self.skip_mode = false;
                self.skip_timer = 0.0;
            }
        }
        if tb_actions.toggle_skip {
            self.skip_mode = !self.skip_mode;
            self.skip_timer = 0.0;
            if self.skip_mode {
                self.auto_mode = false;
                self.auto_timer = 0.0;
            }
        }

        let mut skip_text = tb_actions.skip_text;
        let mut advance_chapter = tb_actions.advance;

        if !self.is_in_menu
            && !self.show_history
            && self.waiting_for_choice.is_none()
            && self.error_message.is_none()
        {
            let total_chars = self.current_text.chars().count();
            let visible_chars = self.compute_visible_char_count();
            if self.skip_mode {
                self.skip_timer += dt;
                ui.ctx().request_repaint();
                if self.skip_timer >= 0.08 {
                    self.skip_timer = 0.0;
                    if visible_chars < total_chars {
                        skip_text = true;
                    } else {
                        advance_chapter = true;
                    }
                }
            } else if self.auto_mode {
                let voice_done = self.audio_player.as_ref().is_none_or(|p| p.empty());
                if visible_chars >= total_chars && voice_done {
                    self.auto_timer += dt;
                    ui.ctx().request_repaint();
                    if self.auto_timer >= 1.0 {
                        self.auto_timer = 0.0;
                        advance_chapter = true;
                    }
                } else {
                    self.auto_timer = 0.0;
                }
            }
        }

        if skip_text {
            self.text_elapsed_time = self.text_target_duration;
            self.auto_timer = 0.0;
        }

        if let Some((_, options)) = &self.waiting_for_choice {
            let mut choice_made = None;
            let btn_width = (full_rect.width() - 40.0).clamp(240.0, 420.0);
            
            egui::Window::new("Entscheidung")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, -50.0])
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE.inner_margin(16.0).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            for opt in options {
                                ui.add_space(8.0);
                                if ui.add_sized([btn_width, 48.0], egui::Button::new(egui::RichText::new(&opt.text).size(18.0))).clicked() {
                                    choice_made = Some(opt.target_label.clone());
                                }
                            }
                            ui.add_space(8.0);
                        });
                    });
                });

            if let Some(label) = choice_made {
                self.choose_option(&label, settings);
            }
        }

        if self.show_history {
            let log_w = (full_rect.width() - 30.0).clamp(280.0, 800.0);
            let log_h = (full_rect.height() - 50.0).clamp(350.0, 600.0);
            egui::Window::new("Logbuch")
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .fixed_size([log_w, log_h])
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((log_h - 90.0).max(120.0))
                        .auto_shrink([false, true])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                        for (speaker, text) in &self.history {
                            if let Some(s) = speaker {
                                ui.label(egui::RichText::new(s).color(egui::Color32::from_rgb(100, 200, 255)).strong().size(18.0));
                            } else {
                                ui.label(egui::RichText::new("Erzähler / Entscheidung").italics().color(egui::Color32::GRAY).size(18.0));
                            }
                            ui.label(egui::RichText::new(text).size(16.0));
                            ui.add_space(15.0);
                            ui.separator();
                        }
                    });
                    ui.add_space(10.0);
                    if ui.button("❌ Schließen").clicked() {
                        self.show_history = false;
                    }
                });
        }

        let is_animating = self.bg_fade < 1.0
            || self.char_fades.values().any(|&v| v < 1.0)
            || self.active_effect.is_some()
            || (self.text_target_duration > 0.0 && self.text_elapsed_time < self.text_target_duration);

        if let Some(flash_color) = flash_overlay {
            ui.painter().rect_filled(full_rect, 0.0, flash_color);
        }

        if is_animating {
            ui.ctx().request_repaint();
        }

        if advance_chapter && !self.is_in_menu && self.waiting_for_choice.is_none() {
            self.auto_timer = 0.0;
            self.skip_timer = 0.0;
            self.next_action(settings);
        }

        self.draw_error_modal(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CharacterProfile;
    use std::collections::BTreeMap;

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
}
