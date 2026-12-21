use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct ProjectManifest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub start_chapter: Option<String>,
    #[serde(default)]
    pub default_theme: Option<Theme>,
    #[serde(default)]
    pub characters: Vec<CharacterProfile>,
    #[serde(default)]
    pub chapters: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct CharacterProfile {
    pub id: String,
    pub display_name: String,
    #[serde(default)]
    pub name_color: Option<[u8; 4]>,
    #[serde(default)]
    pub default_sprite: Option<String>,
    #[serde(default)]
    pub expressions: BTreeMap<String, String>,
    #[serde(default)]
    pub voice_profile: Option<String>,
}

impl ProjectManifest {
    pub fn load_from(path: &Path) -> Option<Self> {
        let content = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&content).ok()
    }

    pub fn load_default() -> Option<Self> {
        Self::load_from(Path::new("project.json"))
    }

    pub fn find_character(&self, id_or_name: &str) -> Option<&CharacterProfile> {
        let target = id_or_name.trim().to_lowercase();
        if target.is_empty() {
            return None;
        }
        self.characters.iter().find(|c| {
            c.id.to_lowercase() == target || c.display_name.to_lowercase() == target
        })
    }

    pub fn resolve_character_sprite(
        &self,
        character_id: &str,
        image_path: &str,
        expression: Option<&str>,
    ) -> String {
        if !image_path.trim().is_empty() {
            return image_path.to_string();
        }
        if let Some(profile) = self.find_character(character_id) {
            if let Some(expr) = expression.map(str::trim).filter(|e| !e.is_empty())
                && let Some((_, sprite)) = profile
                    .expressions
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(expr))
                && !sprite.trim().is_empty()
            {
                return sprite.clone();
            }
            if let Some(default_sprite) = profile
                .default_sprite
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                return default_sprite.to_string();
            }
        }
        String::new()
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub theme: Option<Theme>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectRatio {
    #[default]
    Landscape,
    Portrait,
    Auto,
}

impl AspectRatio {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Landscape => "Landscape (16:9)",
            Self::Portrait => "Portrait (9:16)",
            Self::Auto => "Auto (Responsiv)",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct Theme {
    pub textbox_color: Option<[u8; 4]>,
    pub frame_color: Option<[u8; 4]>,
    pub show_character_frames: Option<bool>,
    pub show_textbox_frame: Option<bool>,
    #[serde(default)]
    pub character_frame_image: Option<String>,
    #[serde(default)]
    pub aspect_ratio: Option<AspectRatio>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(untagged)]
pub enum VarValue {
    Bool(bool),
    Int(i64),
    Text(String),
}

impl Default for VarValue {
    fn default() -> Self {
        Self::Bool(false)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompareOp {
    #[default]
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl CompareOp {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Condition {
    pub var: String,
    #[serde(default)]
    pub op: CompareOp,
    pub value: VarValue,
}

impl Condition {
    pub fn evaluate(&self, vars: &BTreeMap<String, VarValue>) -> bool {
        let fallback = match &self.value {
            VarValue::Bool(_) => VarValue::Bool(false),
            VarValue::Int(_) => VarValue::Int(0),
            VarValue::Text(_) => VarValue::Text(String::new()),
        };
        let actual = vars.get(self.var.trim()).unwrap_or(&fallback);
        match (actual, &self.value, self.op) {
            (a, b, CompareOp::Eq) => a == b,
            (a, b, CompareOp::Ne) => a != b,
            (VarValue::Int(a), VarValue::Int(b), CompareOp::Gt) => a > b,
            (VarValue::Int(a), VarValue::Int(b), CompareOp::Gte) => a >= b,
            (VarValue::Int(a), VarValue::Int(b), CompareOp::Lt) => a < b,
            (VarValue::Int(a), VarValue::Int(b), CompareOp::Lte) => a <= b,
            (VarValue::Text(a), VarValue::Text(b), CompareOp::Gt) => a > b,
            (VarValue::Text(a), VarValue::Text(b), CompareOp::Gte) => a >= b,
            (VarValue::Text(a), VarValue::Text(b), CompareOp::Lt) => a < b,
            (VarValue::Text(a), VarValue::Text(b), CompareOp::Lte) => a <= b,
            _ => false,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionEffect {
    #[default]
    Fade,
    Instant,
    FadeToBlack,
}

impl TransitionEffect {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fade => "Crossfade",
            Self::Instant => "Sofort",
            Self::FadeToBlack => "Über Schwarz",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum ScreenEffectKind {
    Shake,
    FlashWhite,
    FlashRed,
}

impl ScreenEffectKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Shake => "Shake",
            Self::FlashWhite => "Weißer Blitz",
            Self::FlashRed => "Roter Blitz",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
pub enum CharacterPosition {
    Left,
    #[default]
    Center,
    Right,
}

impl CharacterPosition {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Left => "Links",
            Self::Center => "Mitte",
            Self::Right => "Rechts",
        }
    }
}

fn default_effect_duration() -> f32 {
    0.4
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum Action {
    SetBackground {
        image_path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transition: Option<TransitionEffect>,
    },
    ShowCharacter {
        character_id: String,
        #[serde(default)]
        image_path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expression: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        position: Option<CharacterPosition>,
    },
    HideCharacter { character_id: String },
    Dialogue { speaker_name: Option<String>, text: String, audio_path: Option<String> },
    PlayMusic { audio_path: String },
    PlaySound { audio_path: String },
    Label { name: String },
    Jump { target_label: String },
    Choice { question: String, options: Vec<ChoiceOption> },
    LoadChapter { chapter_path: String },
    SetVar { name: String, value: VarValue },
    AddVar { name: String, delta: i64 },
    JumpIf { condition: Condition, target_label: String },
    ScreenEffect {
        effect: ScreenEffectKind,
        #[serde(default = "default_effect_duration")]
        duration_secs: f32,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct ChoiceOption {
    pub text: String,
    pub target_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<Condition>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct ActiveCharacter {
    pub id: String,
    pub image_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<CharacterPosition>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct SaveState {
    pub chapter: Chapter,
    pub current_index: usize,
    pub current_background: Option<String>,
    pub current_bg_aspect: f32,
    pub active_characters: Vec<ActiveCharacter>,
    pub current_speaker: Option<String>,
    pub current_text: String,
    pub history: Vec<(Option<String>, String)>,
    pub current_bgm: Option<String>,
    #[serde(default)]
    pub waiting_for_choice: Option<(String, Vec<ChoiceOption>)>,
    #[serde(default)]
    pub variables: BTreeMap<String, VarValue>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aspect_ratio_default_and_as_str() {
        assert_eq!(AspectRatio::default(), AspectRatio::Landscape);
        assert!(!AspectRatio::Landscape.as_str().is_empty());
        assert!(!AspectRatio::Portrait.as_str().is_empty());
        assert!(!AspectRatio::Auto.as_str().is_empty());
    }

    #[test]
    fn test_all_action_variants_serde_roundtrip() {
        let chapter = Chapter {
            title: "Roundtrip".to_string(),
            theme: Some(Theme {
                textbox_color: Some([10, 20, 30, 200]),
                frame_color: Some([255, 255, 255, 255]),
                show_character_frames: Some(true),
                show_textbox_frame: Some(false),
                character_frame_image: Some("assets/pictures/frames/f.png".to_string()),
                aspect_ratio: Some(AspectRatio::Auto),
            }),
            actions: vec![
                Action::SetBackground {
                    image_path: "bg.png".to_string(),
                    transition: Some(TransitionEffect::FadeToBlack),
                },
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "a.png".to_string(),
                    expression: Some("happy".to_string()),
                    position: Some(CharacterPosition::Left),
                },
                Action::HideCharacter { character_id: "alice".to_string() },
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Hallo!".to_string(),
                    audio_path: Some("v.ogg".to_string()),
                },
                Action::PlayMusic { audio_path: "m.ogg".to_string() },
                Action::PlaySound { audio_path: "s.wav".to_string() },
                Action::Label { name: "lbl".to_string() },
                Action::Jump { target_label: "lbl".to_string() },
                Action::Choice {
                    question: "Weiter?".to_string(),
                    options: vec![ChoiceOption {
                        text: "Ja".to_string(),
                        target_label: "lbl".to_string(),
                        condition: Some(Condition {
                            var: "met_alice".to_string(),
                            op: CompareOp::Eq,
                            value: VarValue::Bool(true),
                        }),
                    }],
                },
                Action::LoadChapter { chapter_path: "chapter_2.json".to_string() },
                Action::SetVar { name: "met_alice".to_string(), value: VarValue::Bool(true) },
                Action::AddVar { name: "trust".to_string(), delta: 2 },
                Action::JumpIf {
                    condition: Condition {
                        var: "trust".to_string(),
                        op: CompareOp::Gte,
                        value: VarValue::Int(2),
                    },
                    target_label: "lbl".to_string(),
                },
                Action::ScreenEffect {
                    effect: ScreenEffectKind::Shake,
                    duration_secs: 0.5,
                },
            ],
        };

        let json = serde_json::to_string(&chapter).expect("serialize chapter");
        let back: Chapter = serde_json::from_str(&json).expect("deserialize chapter");
        assert_eq!(back, chapter);
    }

    #[test]
    fn test_var_value_and_condition_evaluate() {
        let mut vars = BTreeMap::new();
        // Missing var defaults
        assert!(Condition { var: "flag".into(), op: CompareOp::Eq, value: VarValue::Bool(false) }.evaluate(&vars));
        assert!(Condition { var: "score".into(), op: CompareOp::Eq, value: VarValue::Int(0) }.evaluate(&vars));
        assert!(Condition { var: "name".into(), op: CompareOp::Eq, value: VarValue::Text(String::new()) }.evaluate(&vars));

        vars.insert("flag".into(), VarValue::Bool(true));
        vars.insert("score".into(), VarValue::Int(5));
        vars.insert("rank".into(), VarValue::Text("b".into()));

        assert!(Condition { var: "flag".into(), op: CompareOp::Ne, value: VarValue::Bool(false) }.evaluate(&vars));
        assert!(!Condition { var: "flag".into(), op: CompareOp::Gt, value: VarValue::Bool(false) }.evaluate(&vars));
        assert!(Condition { var: "score".into(), op: CompareOp::Gt, value: VarValue::Int(4) }.evaluate(&vars));
        assert!(Condition { var: "score".into(), op: CompareOp::Gte, value: VarValue::Int(5) }.evaluate(&vars));
        assert!(Condition { var: "score".into(), op: CompareOp::Lt, value: VarValue::Int(6) }.evaluate(&vars));
        assert!(Condition { var: "score".into(), op: CompareOp::Lte, value: VarValue::Int(5) }.evaluate(&vars));
        assert!(Condition { var: "rank".into(), op: CompareOp::Gt, value: VarValue::Text("a".into()) }.evaluate(&vars));
        assert!(!Condition { var: "score".into(), op: CompareOp::Gt, value: VarValue::Text("1".into()) }.evaluate(&vars));
    }

    #[test]
    fn test_project_manifest_sprite_resolution_and_find() {
        let mut expressions = BTreeMap::new();
        expressions.insert("happy".to_string(), "assets/pictures/characters/alice_happy.png".to_string());
        expressions.insert("sad".to_string(), "assets/pictures/characters/alice_sad.png".to_string());

        let project = ProjectManifest {
            title: "Demo Projekt".to_string(),
            description: Some("Test".to_string()),
            start_chapter: Some("kapitel_1.json".to_string()),
            default_theme: None,
            characters: vec![CharacterProfile {
                id: "alice".to_string(),
                display_name: "Alice".to_string(),
                name_color: Some([120, 200, 255, 255]),
                default_sprite: Some("assets/pictures/characters/alice_neutral.png".to_string()),
                expressions,
                voice_profile: Some("lilynn".to_string()),
            }],
            chapters: vec!["kapitel_1.json".to_string()],
        };

        assert!(project.find_character("ALICE").is_some());
        assert_eq!(
            project.resolve_character_sprite("alice", "custom.png", Some("happy")),
            "custom.png"
        );
        assert_eq!(
            project.resolve_character_sprite("alice", "", Some("HAPPY")),
            "assets/pictures/characters/alice_happy.png"
        );
        assert_eq!(
            project.resolve_character_sprite("alice", "", Some("unknown")),
            "assets/pictures/characters/alice_neutral.png"
        );
        assert_eq!(
            project.resolve_character_sprite("bob", "", Some("happy")),
            ""
        );
    }

    #[test]
    fn test_show_character_legacy_json_without_expression() {
        let legacy = r#"{"ShowCharacter":{"character_id":"alice","image_path":"assets/a.png"}}"#;
        let parsed: Action = serde_json::from_str(legacy).expect("legacy ShowCharacter parses");
        assert_eq!(
            parsed,
            Action::ShowCharacter {
                character_id: "alice".to_string(),
                image_path: "assets/a.png".to_string(),
                expression: None,
                position: None,
            }
        );
    }

    #[test]
    fn test_transition_and_position_legacy_deserialization() {
        let bg_json = r#"{"SetBackground":{"image_path":"bg.png"}}"#;
        let bg: Action = serde_json::from_str(bg_json).unwrap();
        assert_eq!(
            bg,
            Action::SetBackground {
                image_path: "bg.png".to_string(),
                transition: None,
            }
        );

        let eff_json = r#"{"ScreenEffect":{"effect":"FlashWhite"}}"#;
        let eff: Action = serde_json::from_str(eff_json).unwrap();
        assert_eq!(
            eff,
            Action::ScreenEffect {
                effect: ScreenEffectKind::FlashWhite,
                duration_secs: 0.4,
            }
        );

        assert_eq!(TransitionEffect::default(), TransitionEffect::Fade);
        assert_eq!(CharacterPosition::default(), CharacterPosition::Center);
    }

    #[test]
    fn test_load_chapter_serde_roundtrip() {
        let action = Action::LoadChapter {
            chapter_path: "chapters/ch2.json".to_string(),
        };
        let json = serde_json::to_string(&action).unwrap();
        let back: Action = serde_json::from_str(&json).unwrap();
        assert_eq!(back, action);
    }
}
