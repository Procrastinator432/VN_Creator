mod audio;
mod render;
mod state;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use rodio::{MixerDeviceSink, Player};
use crate::models::{
    ActiveCharacter, AspectRatio, Chapter, ChoiceOption, ProjectManifest, ScreenEffectKind,
    TransitionEffect, VarValue,
};

pub(super) struct TextboxActions {
    pub(super) skip_text: bool,
    pub(super) advance: bool,
    pub(super) toggle_auto: bool,
    pub(super) toggle_skip: bool,
}

pub struct VnPlayer {
    pub(super) chapter: Chapter,
    pub(super) project: Option<ProjectManifest>,
    pub(super) current_index: usize,

    pub(super) current_background: Option<String>,
    pub(super) current_bg_aspect: f32,

    pub(super) active_characters: Vec<ActiveCharacter>,

    pub(super) current_speaker: Option<String>,
    pub(super) current_text: String,

    pub(super) text_elapsed_time: f32,
    pub(super) text_target_duration: f32,

    pub(super) is_loading: bool,
    pub(super) preload_uris: Vec<String>,
    pub(super) failed_assets: Vec<String>,

    pub(super) is_finished: bool,

    pub(super) history: Vec<(Option<String>, String)>,
    pub(super) show_history: bool,

    pub(super) waiting_for_choice: Option<(String, Vec<ChoiceOption>)>,
    pub(super) variables: BTreeMap<String, VarValue>,

    pub(super) _audio_stream: Option<MixerDeviceSink>,
    pub(super) audio_player: Option<Player>,
    pub(super) bgm_player: Option<Player>,
    pub(super) sfx_player: Option<Player>,

    pub(super) current_bgm: Option<String>,
    pub is_in_menu: bool,
    pub error_message: Option<String>,

    pub(super) bg_fade: f32,
    pub(super) previous_background: Option<String>,
    pub(super) previous_bg_aspect: f32,
    pub(super) bg_transition: TransitionEffect,
    pub(super) char_fades: HashMap<String, f32>,
    pub(super) active_effect: Option<(ScreenEffectKind, f32, f32)>,
    pub(super) has_applied_initial_aspect: bool,
    pub(super) layout_override: Option<AspectRatio>,
    pub(super) auto_mode: bool,
    pub(super) auto_timer: f32,
    pub(super) skip_mode: bool,
    pub(super) skip_timer: f32,
}
