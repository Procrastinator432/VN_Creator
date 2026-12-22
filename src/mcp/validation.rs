use crate::models::{Action, Chapter, ProjectManifest};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: String, // "error" | "warning" | "info"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_index: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterStats {
    pub total_actions: usize,
    pub dialogue_count: usize,
    pub total_words: usize,
    pub character_count: usize,
    pub characters: Vec<String>,
    pub choices_count: usize,
    pub labels_count: usize,
    pub jumps_count: usize,
    pub backgrounds_used: Vec<String>,
    pub music_used: Vec<String>,
    pub sfx_used: Vec<String>,
    pub voice_lines_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors_count: usize,
    pub warnings_count: usize,
    pub issues: Vec<ValidationIssue>,
    pub stats: ChapterStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryLabelEntry {
    pub name: String,
    pub action_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryEdge {
    pub label: Option<String>,
    pub target_index: Option<usize>,
    pub condition_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryNode {
    pub kind: String,
    pub action_index: usize,
    pub summary: String,
    pub outgoing_targets: Vec<StoryEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryEnding {
    pub action_index: usize,
    pub kind: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryGraphAnalysis {
    pub title: String,
    pub total_actions: usize,
    pub labels: Vec<StoryLabelEntry>,
    pub nodes: Vec<StoryNode>,
    pub unreachable_action_indices: Vec<usize>,
    pub endings: Vec<StoryEnding>,
}

pub fn analyze_story_graph(chapter: &Chapter) -> StoryGraphAnalysis {
    let mut label_map: HashMap<String, usize> = HashMap::new();
    let mut labels = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        if let Action::Label { name } = action {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !label_map.contains_key(trimmed) {
                label_map.insert(trimmed.to_string(), idx);
                labels.push(StoryLabelEntry {
                    name: trimmed.to_string(),
                    action_index: idx,
                });
            }
        }
    }

    let mut nodes = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        match action {
            Action::Label { name } => nodes.push(StoryNode {
                kind: "label".to_string(),
                action_index: idx,
                summary: format!("Label '{}'", name),
                outgoing_targets: if idx + 1 < chapter.actions.len() {
                    vec![StoryEdge {
                        label: None,
                        target_index: Some(idx + 1),
                        condition_text: None,
                    }]
                } else {
                    vec![]
                },
            }),
            Action::Jump { target_label } => nodes.push(StoryNode {
                kind: "jump".to_string(),
                action_index: idx,
                summary: format!("Jump -> '{}'", target_label),
                outgoing_targets: vec![StoryEdge {
                    label: Some(target_label.clone()),
                    target_index: label_map.get(target_label.trim()).copied(),
                    condition_text: None,
                }],
            }),
            Action::Choice { question, options } => nodes.push(StoryNode {
                kind: "choice".to_string(),
                action_index: idx,
                summary: format!("Choice: \"{}\"", question),
                outgoing_targets: options
                    .iter()
                    .map(|opt| StoryEdge {
                        label: Some(opt.target_label.clone()),
                        target_index: label_map.get(opt.target_label.trim()).copied(),
                        condition_text: Some(opt.text.clone()),
                    })
                    .collect(),
            }),
            Action::LoadChapter { chapter_path } => nodes.push(StoryNode {
                kind: "load_chapter".to_string(),
                action_index: idx,
                summary: format!("LoadChapter '{}'", chapter_path),
                outgoing_targets: vec![],
            }),
            Action::JumpIf { condition, target_label } => {
                let mut outgoing = vec![StoryEdge {
                    label: Some(target_label.clone()),
                    target_index: label_map.get(target_label.trim()).copied(),
                    condition_text: Some(format!(
                        "{} {} {:?}",
                        condition.var,
                        condition.op.as_str(),
                        condition.value
                    )),
                }];
                if idx + 1 < chapter.actions.len() {
                    outgoing.push(StoryEdge {
                        label: None,
                        target_index: Some(idx + 1),
                        condition_text: Some("else".to_string()),
                    });
                }
                nodes.push(StoryNode {
                    kind: "jump_if".to_string(),
                    action_index: idx,
                    summary: format!(
                        "JumpIf {} {} {:?} -> '{}'",
                        condition.var,
                        condition.op.as_str(),
                        condition.value,
                        target_label
                    ),
                    outgoing_targets: outgoing,
                });
            }
            _ => {}
        }
    }

    // Exact reachability BFS from action index 0
    let mut reachable = HashSet::new();
    let mut queue = VecDeque::new();
    if !chapter.actions.is_empty() {
        queue.push_back(0usize);
    }
    while let Some(idx) = queue.pop_front() {
        if idx >= chapter.actions.len() || !reachable.insert(idx) {
            continue;
        }
        match &chapter.actions[idx] {
            Action::Jump { target_label } => {
                if let Some(&target_idx) = label_map.get(target_label.trim()) {
                    queue.push_back(target_idx);
                }
            }
            Action::JumpIf { target_label, .. } => {
                if let Some(&target_idx) = label_map.get(target_label.trim()) {
                    queue.push_back(target_idx);
                }
                if idx + 1 < chapter.actions.len() {
                    queue.push_back(idx + 1);
                }
            }
            Action::Choice { options, .. } => {
                for opt in options {
                    if let Some(&target_idx) = label_map.get(opt.target_label.trim()) {
                        queue.push_back(target_idx);
                    }
                }
            }
            Action::LoadChapter { .. } => {}
            _ => {
                if idx + 1 < chapter.actions.len() {
                    queue.push_back(idx + 1);
                }
            }
        }
    }

    let unreachable_action_indices: Vec<usize> = (0..chapter.actions.len())
        .filter(|i| !reachable.contains(i))
        .collect();

    let mut endings = Vec::new();
    for (idx, action) in chapter.actions.iter().enumerate() {
        if !reachable.contains(&idx) {
            continue;
        }
        match action {
            Action::LoadChapter { chapter_path } => endings.push(StoryEnding {
                action_index: idx,
                kind: "load_chapter".to_string(),
                description: format!("Übergang zu Folgekapitel '{}'", chapter_path),
            }),
            Action::Choice { options, .. } if options.is_empty() => endings.push(StoryEnding {
                action_index: idx,
                kind: "dead_end_choice".to_string(),
                description: "Choice ohne auswählbare Optionen".to_string(),
            }),
            Action::Jump { .. } | Action::Choice { .. } => {}
            _ if idx + 1 == chapter.actions.len() => endings.push(StoryEnding {
                action_index: idx,
                kind: "chapter_end".to_string(),
                description: "Ende des Kapitels".to_string(),
            }),
            _ => {}
        }
    }

    StoryGraphAnalysis {
        title: chapter.title.clone(),
        total_actions: chapter.actions.len(),
        labels,
        nodes,
        unreachable_action_indices,
        endings,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceScriptLine {
    pub action_index: usize,
    pub speaker: Option<String>,
    pub character_id: Option<String>,
    pub voice_profile: Option<String>,
    pub text: String,
    pub audio_path: Option<String>,
    pub needs_voice: bool,
    pub suggested_filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingAssetItem {
    pub category: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_index: Option<usize>,
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterProductionPlan {
    pub chapter_title: String,
    pub total_dialogues: usize,
    pub voiced_dialogues: usize,
    pub missing_voice_count: usize,
    pub voice_lines: Vec<VoiceScriptLine>,
    pub missing_assets: Vec<MissingAssetItem>,
}

fn sanitize_slug(input: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_underscore = false;
        } else if !last_underscore && !out.is_empty() {
            out.push('_');
            last_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn build_production_plan(
    chapter: &Chapter,
    chapter_slug: &str,
    base_dir: Option<&Path>,
    project: Option<&ProjectManifest>,
) -> ChapterProductionPlan {
    let slug = sanitize_slug(chapter_slug, "chapter");
    let asset_exists = |p: &str| -> bool {
        if p.trim().is_empty() {
            return false;
        }
        match base_dir {
            Some(root) => root.join(p).exists(),
            None => true,
        }
    };

    let mut total_dialogues = 0;
    let mut voiced_dialogues = 0;
    let mut missing_voice_count = 0;
    let mut voice_lines = Vec::new();
    let mut missing_assets = Vec::new();

    let effective_theme = chapter
        .theme
        .as_ref()
        .or_else(|| project.and_then(|p| p.default_theme.as_ref()));
    if let Some(theme) = effective_theme
        && let Some(frame) = theme.character_frame_image.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && !asset_exists(frame)
    {
        missing_assets.push(MissingAssetItem {
            category: "frame".to_string(),
            action_index: None,
            path: frame.to_string(),
            detail: "Charakter-Rahmen (Theme)".to_string(),
        });
    }

    for (idx, action) in chapter.actions.iter().enumerate() {
        match action {
            Action::SetBackground { image_path, .. } => {
                if image_path.trim().is_empty() || !asset_exists(image_path) {
                    missing_assets.push(MissingAssetItem {
                        category: "background".to_string(),
                        action_index: Some(idx),
                        path: image_path.clone(),
                        detail: "Hintergrundbild".to_string(),
                    });
                }
            }
            Action::ShowCharacter {
                character_id,
                image_path,
                expression,
                ..
            } => {
                let resolved = project
                    .map(|p| p.resolve_character_sprite(character_id, image_path, expression.as_deref()))
                    .unwrap_or_else(|| image_path.clone());
                if resolved.trim().is_empty() || !asset_exists(&resolved) {
                    missing_assets.push(MissingAssetItem {
                        category: "character".to_string(),
                        action_index: Some(idx),
                        path: resolved,
                        detail: format!(
                            "Charakter '{}' (Ausdruck: {})",
                            character_id,
                            expression.as_deref().unwrap_or("-")
                        ),
                    });
                }
            }
            Action::PlayMusic { audio_path } => {
                if !audio_path.trim().is_empty() && !asset_exists(audio_path) {
                    missing_assets.push(MissingAssetItem {
                        category: "music".to_string(),
                        action_index: Some(idx),
                        path: audio_path.clone(),
                        detail: "Hintergrundmusik".to_string(),
                    });
                }
            }
            Action::PlaySound { audio_path } => {
                if audio_path.trim().is_empty() || !asset_exists(audio_path) {
                    missing_assets.push(MissingAssetItem {
                        category: "sfx".to_string(),
                        action_index: Some(idx),
                        path: audio_path.clone(),
                        detail: "Soundeffekt".to_string(),
                    });
                }
            }
            Action::LoadChapter { chapter_path } => {
                if chapter_path.trim().is_empty() || !asset_exists(chapter_path) {
                    missing_assets.push(MissingAssetItem {
                        category: "chapter".to_string(),
                        action_index: Some(idx),
                        path: chapter_path.clone(),
                        detail: "Folgekapitel".to_string(),
                    });
                }
            }
            Action::Dialogue {
                speaker_name,
                text,
                audio_path,
            } => {
                total_dialogues += 1;
                let profile = project.and_then(|p| {
                    speaker_name
                        .as_deref()
                        .and_then(|s| p.find_character(s))
                });
                let character_id = profile.map(|p| p.id.clone());
                let voice_profile = profile.and_then(|p| p.voice_profile.clone());
                let speaker = speaker_name
                    .clone()
                    .or_else(|| profile.map(|p| p.display_name.clone()));

                let speaker_slug = sanitize_slug(
                    character_id
                        .as_deref()
                        .or(speaker_name.as_deref())
                        .unwrap_or("narrator"),
                    "narrator",
                );
                let suggested_filename =
                    format!("assets/audio/voices/{}_{:03}_{}.mp3", slug, idx, speaker_slug);

                let audio_clean = audio_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let audio_exists = audio_clean.map(asset_exists).unwrap_or(false);
                let needs_voice = !audio_exists;
                if needs_voice {
                    missing_voice_count += 1;
                    if let Some(p) = audio_clean {
                        missing_assets.push(MissingAssetItem {
                            category: "voice".to_string(),
                            action_index: Some(idx),
                            path: p.to_string(),
                            detail: speaker_name
                                .clone()
                                .unwrap_or_else(|| "Erzähler".to_string()),
                        });
                    }
                } else {
                    voiced_dialogues += 1;
                }

                voice_lines.push(VoiceScriptLine {
                    action_index: idx,
                    speaker,
                    character_id,
                    voice_profile,
                    text: text.clone(),
                    audio_path: audio_path.clone(),
                    needs_voice,
                    suggested_filename,
                });
            }
            _ => {}
        }
    }

    ChapterProductionPlan {
        chapter_title: chapter.title.clone(),
        total_dialogues,
        voiced_dialogues,
        missing_voice_count,
        voice_lines,
        missing_assets,
    }
}

pub fn validate_chapter_data(chapter: &Chapter, base_dir: Option<&Path>) -> ValidationResult {
    validate_chapter_data_with_project(chapter, base_dir, None)
}

pub fn validate_chapter_data_with_project(
    chapter: &Chapter,
    base_dir: Option<&Path>,
    project: Option<&ProjectManifest>,
) -> ValidationResult {
    let mut issues = Vec::new();
    let mut defined_labels: HashMap<String, usize> = HashMap::new();
    let mut jump_targets: Vec<(String, usize)> = Vec::new();
    let mut choice_targets: Vec<(String, String, usize)> = Vec::new();
    let mut characters_set: HashSet<String> = HashSet::new();
    let mut active_characters: HashSet<String> = HashSet::new();
    let mut backgrounds: HashSet<String> = HashSet::new();
    let mut music_tracks: HashSet<String> = HashSet::new();
    let mut sfx_tracks: HashSet<String> = HashSet::new();
    let mut dialogue_count = 0;
    let mut voice_count = 0;
    let mut total_words = 0;
    let mut jumps_count = 0;
    let mut choices_count = 0;

    if chapter.title.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: "warning".to_string(),
            action_index: None,
            message: "Kapitel hat keinen Titel (title ist leer).".to_string(),
        });
    }

    if chapter.actions.is_empty() {
        issues.push(ValidationIssue {
            severity: "warning".to_string(),
            action_index: None,
            message: "Kapitel enthält keine Aktionen (actions ist leer).".to_string(),
        });
    }

    if let Some(theme) = &chapter.theme
        && let Some(frame_img) = &theme.character_frame_image
            && !frame_img.trim().is_empty() {
                check_asset_exists(frame_img, None, "Charakter-Rahmen (Theme)", base_dir, &mut issues);
            }

    for (idx, action) in chapter.actions.iter().enumerate() {
        match action {
            Action::Label { name } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    issues.push(ValidationIssue {
                        severity: "error".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: Label hat einen leeren Namen.", idx),
                    });
                } else if let Some(prev_idx) = defined_labels.get(trimmed) {
                    issues.push(ValidationIssue {
                        severity: "error".to_string(),
                        action_index: Some(idx),
                        message: format!(
                            "Aktion #{}: Doppeltes Label '{}' (bereits bei Aktion #{} definiert).",
                            idx, trimmed, prev_idx
                        ),
                    });
                } else {
                    defined_labels.insert(trimmed.to_string(), idx);
                }
            }
            Action::Jump { target_label } => {
                jumps_count += 1;
                jump_targets.push((target_label.clone(), idx));

                // Warning if immediately followed by an action other than Label
                if idx + 1 < chapter.actions.len()
                    && !matches!(chapter.actions[idx + 1], Action::Label { .. }) {
                        issues.push(ValidationIssue {
                            severity: "info".to_string(),
                            action_index: Some(idx + 1),
                            message: format!(
                                "Aktion #{}: Folgt direkt auf einen unbedingten Jump (Aktion #{}) ohne Label dazwischen. Kann im linearen Ablauf übersprungen werden.",
                                idx + 1, idx
                            ),
                        });
                    }
            }
            Action::Choice { question, options } => {
                choices_count += 1;
                if question.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: Choice-Frage ist leer.", idx),
                    });
                }
                if options.is_empty() {
                    issues.push(ValidationIssue {
                        severity: "error".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: Choice enthält keine Optionen.", idx),
                    });
                }
                for opt in options {
                    if let Some(cond) = &opt.condition
                        && cond.var.trim().is_empty()
                    {
                        issues.push(ValidationIssue {
                            severity: "warning".to_string(),
                            action_index: Some(idx),
                            message: format!("Aktion #{}: Choice-Option '{}' hat eine Bedingung mit leerem Variablennamen.", idx, opt.text),
                        });
                    }
                    choice_targets.push((question.clone(), opt.target_label.clone(), idx));
                }
            }
            Action::Dialogue { speaker_name, text, audio_path } => {
                dialogue_count += 1;
                let word_count = text.split_whitespace().count();
                total_words += word_count;
                if text.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: Dialogtext ist leer.", idx),
                    });
                }
                if let Some(speaker) = speaker_name
                    && !speaker.trim().is_empty() {
                        characters_set.insert(speaker.clone());
                    }
                if let Some(audio) = audio_path
                    && !audio.trim().is_empty() {
                        voice_count += 1;
                        check_asset_exists(audio, Some(idx), "Voice-Audio", base_dir, &mut issues);
                    }
            }
            Action::SetBackground { image_path, .. } => {
                if image_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: SetBackground Bildpfad ist leer.", idx),
                    });
                } else {
                    backgrounds.insert(image_path.clone());
                    check_asset_exists(image_path, Some(idx), "Hintergrundbild", base_dir, &mut issues);
                }
            }
            Action::ShowCharacter { character_id, image_path, expression, .. } => {
                if character_id.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: ShowCharacter character_id ist leer.", idx),
                    });
                } else {
                    characters_set.insert(character_id.clone());
                    active_characters.insert(character_id.clone());
                }

                if let Some(expr) = expression.as_deref().map(str::trim).filter(|e| !e.is_empty())
                    && let Some(proj) = project
                {
                    if let Some(profile) = proj.find_character(character_id) {
                        let has_expr = profile.expressions.keys().any(|k| k.eq_ignore_ascii_case(expr));
                        if !has_expr {
                            issues.push(ValidationIssue {
                                severity: "warning".to_string(),
                                action_index: Some(idx),
                                message: format!(
                                    "Aktion #{}: Ausdruck '{}' ist für Charakter '{}' im Projekt-Manifest nicht definiert.",
                                    idx, expr, character_id
                                ),
                            });
                        }
                    } else {
                        issues.push(ValidationIssue {
                            severity: "warning".to_string(),
                            action_index: Some(idx),
                            message: format!(
                                "Aktion #{}: Charakter '{}' ist im Projekt-Manifest nicht registriert (Ausdruck '{}' nicht prüfbar).",
                                idx, character_id, expr
                            ),
                        });
                    }
                }

                let resolved_sprite = project
                    .map(|p| p.resolve_character_sprite(character_id, image_path, expression.as_deref()))
                    .unwrap_or_else(|| image_path.clone());

                if resolved_sprite.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: ShowCharacter Bildpfad ist leer.", idx),
                    });
                } else {
                    check_asset_exists(&resolved_sprite, Some(idx), "Charakter-Sprite", base_dir, &mut issues);
                }
            }
            Action::HideCharacter { character_id } => {
                if character_id.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: HideCharacter character_id ist leer.", idx),
                    });
                } else if !active_characters.remove(character_id) {
                    issues.push(ValidationIssue {
                        severity: "info".to_string(),
                        action_index: Some(idx),
                        message: format!(
                            "Aktion #{}: HideCharacter für '{}', aber Charakter wurde vorher nicht eingeblendet.",
                            idx, character_id
                        ),
                    });
                }
            }
            Action::PlayMusic { audio_path } => {
                if audio_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "info".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: PlayMusic mit leerem Pfad stoppt die aktuelle Hintergrundmusik.", idx),
                    });
                } else {
                    music_tracks.insert(audio_path.clone());
                    check_asset_exists(audio_path, Some(idx), "Musik", base_dir, &mut issues);
                }
            }
            Action::PlaySound { audio_path } => {
                if audio_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: PlaySound Audiopfad ist leer.", idx),
                    });
                } else {
                    sfx_tracks.insert(audio_path.clone());
                    check_asset_exists(audio_path, Some(idx), "SFX", base_dir, &mut issues);
                }
            }
            Action::LoadChapter { chapter_path } => {
                if chapter_path.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: LoadChapter Pfad ist leer.", idx),
                    });
                } else {
                    check_asset_exists(chapter_path, Some(idx), "Folgekapitel", base_dir, &mut issues);
                }
            }
            Action::SetVar { name, .. } => {
                if name.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: SetVar Variablenname ist leer.", idx),
                    });
                }
            }
            Action::AddVar { name, .. } => {
                if name.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: AddVar Variablenname ist leer.", idx),
                    });
                }
            }
            Action::JumpIf { condition, target_label } => {
                jumps_count += 1;
                if condition.var.trim().is_empty() {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!("Aktion #{}: JumpIf Bedingungs-Variable ist leer.", idx),
                    });
                }
                jump_targets.push((target_label.clone(), idx));
            }
            Action::ScreenEffect { duration_secs, .. } => {
                if !duration_secs.is_finite() || *duration_secs <= 0.0 || *duration_secs > 10.0 {
                    issues.push(ValidationIssue {
                        severity: "warning".to_string(),
                        action_index: Some(idx),
                        message: format!(
                            "Aktion #{}: ScreenEffect duration_secs ({}) sollte zwischen 0.05 und 10.0 Sekunden liegen.",
                            idx, duration_secs
                        ),
                    });
                }
            }
        }
    }

    let mut referenced_labels: HashSet<String> = HashSet::new();

    // Check Jump targets
    for (target, idx) in jump_targets {
        if !defined_labels.contains_key(&target) {
            issues.push(ValidationIssue {
                severity: "error".to_string(),
                action_index: Some(idx),
                message: format!(
                    "Aktion #{}: Jump verweist auf nicht existierendes Label '{}'.",
                    idx, target
                ),
            });
        } else {
            referenced_labels.insert(target);
        }
    }

    // Check Choice targets
    for (_q, target, idx) in choice_targets {
        if !defined_labels.contains_key(&target) {
            issues.push(ValidationIssue {
                severity: "error".to_string(),
                action_index: Some(idx),
                message: format!(
                    "Aktion #{}: Choice-Option verweist auf nicht existierendes Label '{}'.",
                    idx, target
                ),
            });
        } else {
            referenced_labels.insert(target);
        }
    }

    // Check for unused labels
    for (label, idx) in &defined_labels {
        if !referenced_labels.contains(label) {
            issues.push(ValidationIssue {
                severity: "warning".to_string(),
                action_index: Some(*idx),
                message: format!(
                    "Aktion #{}: Label '{}' wird nirgendwo durch Jump oder Choice angesprungen.",
                    idx, label
                ),
            });
        }
    }

    // Detect infinite jump loops without Dialogue or Choice
    let mut reported_cycle_nodes: HashSet<usize> = HashSet::new();
    for (start_idx, action) in chapter.actions.iter().enumerate() {
        if !matches!(action, Action::Jump { .. }) {
            continue;
        }
        let mut visited: HashSet<usize> = HashSet::new();
        let mut cursor = start_idx;
        loop {
            if cursor >= chapter.actions.len() {
                break;
            }
            if !visited.insert(cursor) {
                if reported_cycle_nodes.insert(cursor) {
                    issues.push(ValidationIssue {
                        severity: "error".to_string(),
                        action_index: Some(cursor),
                        message: format!(
                            "Aktion #{}: Endlosschleife erkannt – Jump-Kette enthält einen Zyklus ohne Dialog oder Choice.",
                            cursor
                        ),
                    });
                }
                break;
            }
            match &chapter.actions[cursor] {
                Action::Dialogue { .. }
                | Action::Choice { .. }
                | Action::LoadChapter { .. }
                | Action::JumpIf { .. } => break,
                Action::Jump { target_label } => {
                    if let Some(&target_idx) = defined_labels.get(target_label) {
                        cursor = target_idx;
                    } else {
                        break;
                    }
                }
                _ => {
                    cursor += 1;
                }
            }
        }
    }

    let errors_count = issues.iter().filter(|i| i.severity == "error").count();
    let warnings_count = issues.iter().filter(|i| i.severity == "warning").count();

    let mut characters_vec: Vec<String> = characters_set.into_iter().collect();
    characters_vec.sort();

    let mut backgrounds_vec: Vec<String> = backgrounds.into_iter().collect();
    backgrounds_vec.sort();

    let mut music_vec: Vec<String> = music_tracks.into_iter().collect();
    music_vec.sort();

    let mut sfx_vec: Vec<String> = sfx_tracks.into_iter().collect();
    sfx_vec.sort();

    ValidationResult {
        valid: errors_count == 0,
        errors_count,
        warnings_count,
        issues,
        stats: ChapterStats {
            total_actions: chapter.actions.len(),
            dialogue_count,
            total_words,
            character_count: characters_vec.len(),
            characters: characters_vec,
            choices_count,
            labels_count: defined_labels.len(),
            jumps_count,
            backgrounds_used: backgrounds_vec,
            music_used: music_vec,
            sfx_used: sfx_vec,
            voice_lines_count: voice_count,
        },
    }
}

fn check_asset_exists(
    asset_path: &str,
    action_index: Option<usize>,
    asset_kind: &str,
    base_dir: Option<&Path>,
    issues: &mut Vec<ValidationIssue>,
) {
    let p = Path::new(asset_path);
    let mut exists = p.exists();

    if !exists
        && let Some(base) = base_dir {
            exists = base.join(p).exists();
        }

    if !exists {
        let message = match action_index {
            Some(idx) => format!(
                "Aktion #{}: {} Datei '{}' wurde auf der Festplatte nicht gefunden.",
                idx, asset_kind, asset_path
            ),
            None => format!(
                "{} Datei '{}' wurde auf der Festplatte nicht gefunden.",
                asset_kind, asset_path
            ),
        };
        issues.push(ValidationIssue {
            severity: "warning".to_string(),
            action_index,
            message,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Action, Chapter, ChoiceOption, Theme};

    #[test]
    fn test_valid_chapter() {
        let chapter = Chapter {
            title: "Test Kapitel".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "start".to_string() },
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Hallo Welt!".to_string(),
                    audio_path: None,
                },
                Action::Jump { target_label: "start".to_string() },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(result.valid);
        assert_eq!(result.errors_count, 0);
        assert_eq!(result.stats.dialogue_count, 1);
        assert_eq!(result.stats.characters, vec!["Alice"]);
    }

    #[test]
    fn test_broken_jump_target() {
        let chapter = Chapter {
            title: "Broken Jump".to_string(),
            theme: None,
            actions: vec![
                Action::Jump { target_label: "non_existent_label".to_string() },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(!result.valid);
        assert_eq!(result.errors_count, 1);
        assert!(result.issues[0].message.contains("nicht existierendes Label 'non_existent_label'"));
    }

    #[test]
    fn test_duplicate_labels() {
        let chapter = Chapter {
            title: "Duplicate Labels".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "scene1".to_string() },
                Action::Label { name: "scene1".to_string() },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Hallo".to_string(),
                    audio_path: None,
                },
                Action::Jump { target_label: "scene1".to_string() },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(!result.valid);
        assert_eq!(result.errors_count, 1);
        assert!(result.issues.iter().any(|i| i.message.contains("Doppeltes Label 'scene1'")));
    }

    #[test]
    fn test_broken_choice_target() {
        let chapter = Chapter {
            title: "Choice Test".to_string(),
            theme: None,
            actions: vec![
                Action::Choice {
                    question: "Was tust du?".to_string(),
                    options: vec![
                        ChoiceOption {
                            text: "Nach links gehen".to_string(),
                            target_label: "left".to_string(),
                            condition: None,
                        },
                    ],
                },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(!result.valid);
        assert!(result.issues.iter().any(|i| i.severity == "error" && i.message.contains("nicht existierendes Label 'left'")));
    }

    #[test]
    fn test_character_frame_image_warning() {
        let chapter = Chapter {
            title: "Frame Test".to_string(),
            theme: Some(Theme {
                textbox_color: None,
                frame_color: None,
                show_character_frames: None,
                show_textbox_frame: None,
                character_frame_image: Some("assets/pictures/frames/missing_frame.png".to_string()),
                aspect_ratio: None,
            }),
            actions: vec![
                Action::Dialogue {
                    speaker_name: None,
                    text: "Hallo!".to_string(),
                    audio_path: None,
                },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(result.valid); // Missing asset is a warning, not a hard error
        assert_eq!(result.warnings_count, 1);
        assert!(result.issues[0].message.contains("Charakter-Rahmen (Theme)"));
    }

    #[test]
    fn test_infinite_jump_loop_detected() {
        let chapter = Chapter {
            title: "Infinite Loop".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "a".to_string() },
                Action::SetBackground { image_path: "".to_string(), transition: None },
                Action::Jump { target_label: "a".to_string() },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(!result.valid);
        assert!(result.issues.iter().any(|i| i.severity == "error" && i.message.contains("Endlosschleife")));
    }

    #[test]
    fn test_jump_loop_with_dialogue_is_valid() {
        let chapter = Chapter {
            title: "Valid Loop".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "a".to_string() },
                Action::Dialogue { speaker_name: None, text: "Noch einmal?".to_string(), audio_path: None },
                Action::Jump { target_label: "a".to_string() },
            ],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(result.valid);
        assert_eq!(result.errors_count, 0);
    }

    #[test]
    fn test_theme_frame_image_has_none_action_index() {
        let chapter = Chapter {
            title: "Frame None Index".to_string(),
            theme: Some(Theme {
                textbox_color: None,
                frame_color: None,
                show_character_frames: None,
                show_textbox_frame: None,
                character_frame_image: Some("assets/pictures/frames/nonexistent.png".to_string()),
                aspect_ratio: None,
            }),
            actions: vec![],
        };

        let result = validate_chapter_data(&chapter, None);
        let frame_issue = result
            .issues
            .iter()
            .find(|i| i.message.contains("Charakter-Rahmen (Theme)"))
            .expect("frame issue expected");
        assert_eq!(frame_issue.action_index, None);
    }

    #[test]
    fn test_empty_play_music_is_info_not_warning() {
        let chapter = Chapter {
            title: "Stop Music".to_string(),
            theme: None,
            actions: vec![Action::PlayMusic { audio_path: "".to_string() }],
        };

        let result = validate_chapter_data(&chapter, None);
        assert!(result.valid);
        assert_eq!(result.warnings_count, 0);
        assert!(result.issues.iter().any(|i| i.severity == "info" && i.message.contains("stoppt")));
    }

    #[test]
    fn test_empty_title_actions_and_unused_label_warnings() {
        let empty_chapter = Chapter {
            title: "   ".to_string(),
            theme: None,
            actions: vec![],
        };
        let empty_res = validate_chapter_data(&empty_chapter, None);
        assert!(empty_res.valid);
        assert_eq!(empty_res.warnings_count, 2);

        let unused = Chapter {
            title: "Unused".to_string(),
            theme: None,
            actions: vec![Action::Label { name: "orphan".to_string() }],
        };
        let unused_res = validate_chapter_data(&unused, None);
        assert!(unused_res.valid);
        assert!(unused_res
            .issues
            .iter()
            .any(|i| i.severity == "warning" && i.message.contains("orphan")));
    }

    #[test]
    fn test_empty_label_name_and_empty_choice_options_errors() {
        let chapter = Chapter {
            title: "Errors".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "  ".to_string() },
                Action::Choice { question: "".to_string(), options: vec![] },
            ],
        };
        let res = validate_chapter_data(&chapter, None);
        assert!(!res.valid);
        assert_eq!(res.errors_count, 2);
        assert!(res
            .issues
            .iter()
            .any(|i| i.severity == "warning" && i.message.contains("Choice-Frage ist leer")));
    }

    #[test]
    fn test_empty_dialogue_and_asset_path_warnings() {
        let chapter = Chapter {
            title: "EmptyWarnings".to_string(),
            theme: None,
            actions: vec![
                Action::Dialogue { speaker_name: None, text: "   ".to_string(), audio_path: None },
                Action::SetBackground { image_path: "".to_string(), transition: None },
                Action::ShowCharacter { character_id: "".to_string(), image_path: "".to_string(), expression: None, position: None },
                Action::HideCharacter { character_id: "".to_string() },
                Action::PlaySound { audio_path: "".to_string() },
            ],
        };
        let res = validate_chapter_data(&chapter, None);
        assert!(res.valid);
        assert_eq!(res.warnings_count, 6);
    }

    #[test]
    fn test_hide_character_before_show_vs_after_show() {
        let before = Chapter {
            title: "HideBefore".to_string(),
            theme: None,
            actions: vec![Action::HideCharacter { character_id: "alice".to_string() }],
        };
        let before_res = validate_chapter_data(&before, None);
        assert!(before_res
            .issues
            .iter()
            .any(|i| i.severity == "info" && i.message.contains("vorher nicht eingeblendet")));

        let after = Chapter {
            title: "HideAfter".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "assets/test/characters/alice_happy.png".to_string(),
                    expression: None,
                    position: None,
                },
                Action::HideCharacter { character_id: "alice".to_string() },
            ],
        };
        let after_res = validate_chapter_data(&after, None);
        assert!(!after_res
            .issues
            .iter()
            .any(|i| i.severity == "info" && i.message.contains("HideCharacter")));
    }

    #[test]
    fn test_jump_followed_by_non_label_emits_info() {
        let chapter = Chapter {
            title: "JumpInfo".to_string(),
            theme: None,
            actions: vec![
                Action::Jump { target_label: "end".to_string() },
                Action::Dialogue { speaker_name: None, text: "Übersprungen".to_string(), audio_path: None },
                Action::Label { name: "end".to_string() },
            ],
        };
        let res = validate_chapter_data(&chapter, None);
        assert!(res.valid);
        assert!(res
            .issues
            .iter()
            .any(|i| i.severity == "info" && i.message.contains("unbedingten Jump")));
    }

    #[test]
    fn test_show_character_expression_validated_against_project() {
        use crate::models::CharacterProfile;
        use std::collections::BTreeMap;

        let mut expressions = BTreeMap::new();
        expressions.insert("happy".to_string(), "assets/test/characters/alice_happy.png".to_string());

        let project = ProjectManifest {
            title: "Test".to_string(),
            characters: vec![CharacterProfile {
                id: "alice".to_string(),
                display_name: "Alice".to_string(),
                expressions,
                ..CharacterProfile::default()
            }],
            ..ProjectManifest::default()
        };

        let chapter = Chapter {
            title: "ExprVal".to_string(),
            theme: None,
            actions: vec![
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "".to_string(),
                    expression: Some("happy".to_string()),
                    position: None,
                },
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: "".to_string(),
                    expression: Some("angry".to_string()),
                    position: None,
                },
                Action::ShowCharacter {
                    character_id: "unknown_char".to_string(),
                    image_path: "".to_string(),
                    expression: Some("happy".to_string()),
                    position: None,
                },
            ],
        };

        let res = validate_chapter_data_with_project(&chapter, None, Some(&project));
        assert!(res.valid);
        assert!(res.issues.iter().any(|i| i.message.contains("Ausdruck 'angry'")));
        assert!(res.issues.iter().any(|i| i.message.contains("unknown_char")));
    }

    #[test]
    fn test_load_chapter_missing_target_warning_and_stops_jump_cycle() {
        let chapter = Chapter {
            title: "Chain".to_string(),
            theme: None,
            actions: vec![
                Action::Label { name: "next".to_string() },
                Action::LoadChapter { chapter_path: "nonexistent_next_chapter.json".to_string() },
                Action::Jump { target_label: "next".to_string() },
            ],
        };
        let res = validate_chapter_data(&chapter, None);
        assert!(res.valid);
        assert!(res
            .issues
            .iter()
            .any(|i| i.severity == "warning" && i.message.contains("Folgekapitel")));
    }

    #[test]
    fn test_jump_if_and_var_validation() {
        use crate::models::{CompareOp, Condition, VarValue};

        let chapter = Chapter {
            title: "VarsVal".to_string(),
            theme: None,
            actions: vec![
                Action::SetVar { name: "".to_string(), value: VarValue::Bool(true) },
                Action::AddVar { name: "   ".to_string(), delta: 1 },
                Action::Label { name: "loop_top".to_string() },
                Action::AddVar { name: "n".to_string(), delta: 1 },
                Action::JumpIf {
                    condition: Condition {
                        var: "n".to_string(),
                        op: CompareOp::Lt,
                        value: VarValue::Int(3),
                    },
                    target_label: "loop_top".to_string(),
                },
                Action::JumpIf {
                    condition: Condition {
                        var: "".to_string(),
                        op: CompareOp::Eq,
                        value: VarValue::Bool(true),
                    },
                    target_label: "nonexistent".to_string(),
                },
            ],
        };

        let res = validate_chapter_data(&chapter, None);
        assert!(!res.valid);
        assert_eq!(res.errors_count, 1); // only nonexistent target, NOT conditional loop
        assert!(res.issues.iter().any(|i| i.message.contains("SetVar Variablenname")));
        assert!(res.issues.iter().any(|i| i.message.contains("AddVar Variablenname")));
        assert!(res.issues.iter().any(|i| i.message.contains("JumpIf Bedingungs-Variable")));
    }

    #[test]
    fn test_screen_effect_duration_validation() {
        use crate::models::ScreenEffectKind;

        let chapter = Chapter {
            title: "Fx".to_string(),
            theme: None,
            actions: vec![
                Action::ScreenEffect { effect: ScreenEffectKind::Shake, duration_secs: 0.4 },
                Action::ScreenEffect { effect: ScreenEffectKind::FlashRed, duration_secs: 0.0 },
                Action::ScreenEffect { effect: ScreenEffectKind::FlashWhite, duration_secs: 20.0 },
            ],
        };
        let res = validate_chapter_data(&chapter, None);
        assert!(res.valid);
        assert_eq!(res.warnings_count, 2);
    }

    #[test]
    fn test_analyze_story_graph_branches_endings_and_unreachable() {
        use crate::models::{ChoiceOption, CompareOp, Condition, VarValue};

        let chapter = Chapter {
            title: "GraphTest".to_string(),
            theme: None,
            actions: vec![
                Action::JumpIf {
                    condition: Condition {
                        var: "flag".to_string(),
                        op: CompareOp::Eq,
                        value: VarValue::Bool(true),
                    },
                    target_label: "alt".to_string(),
                },
                Action::Choice {
                    question: "Wohin?".to_string(),
                    options: vec![ChoiceOption {
                        text: "Weiter".to_string(),
                        target_label: "next_ch".to_string(),
                        condition: None,
                    }],
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Unerreichbar".to_string(),
                    audio_path: None,
                },
                Action::Label { name: "alt".to_string() },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Alternativ".to_string(),
                    audio_path: None,
                },
                Action::Jump { target_label: "end".to_string() },
                Action::Label { name: "next_ch".to_string() },
                Action::LoadChapter { chapter_path: "ch2.json".to_string() },
                Action::Label { name: "end".to_string() },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Fertig".to_string(),
                    audio_path: None,
                },
            ],
        };

        let graph = analyze_story_graph(&chapter);
        assert_eq!(graph.labels.len(), 3);
        assert_eq!(graph.unreachable_action_indices, vec![2]);
        assert_eq!(graph.endings.len(), 2);
        assert!(graph.endings.iter().any(|e| e.kind == "load_chapter" && e.action_index == 7));
        assert!(graph.endings.iter().any(|e| e.kind == "chapter_end" && e.action_index == 9));
        let jump_if_node = graph.nodes.iter().find(|n| n.kind == "jump_if").unwrap();
        assert_eq!(jump_if_node.outgoing_targets.len(), 2);
    }

    #[test]
    fn test_build_production_plan_voice_profiles_and_missing_assets() {
        use crate::models::CharacterProfile;
        use std::collections::BTreeMap;

        let mut exprs = BTreeMap::new();
        exprs.insert("happy".to_string(), "assets/missing_alice_happy.png".to_string());
        let project = ProjectManifest {
            title: "PlanProj".to_string(),
            characters: vec![CharacterProfile {
                id: "alice".to_string(),
                display_name: "Alice".to_string(),
                expressions: exprs,
                voice_profile: Some("lilynn".to_string()),
                ..CharacterProfile::default()
            }],
            ..ProjectManifest::default()
        };

        let chapter = Chapter {
            title: "Kapitel 1".to_string(),
            theme: None,
            actions: vec![
                Action::SetBackground {
                    image_path: "assets/missing_bg.png".to_string(),
                    transition: None,
                },
                Action::ShowCharacter {
                    character_id: "alice".to_string(),
                    image_path: String::new(),
                    expression: Some("happy".to_string()),
                    position: None,
                },
                Action::Dialogue {
                    speaker_name: Some("Alice".to_string()),
                    text: "Hallo!".to_string(),
                    audio_path: None,
                },
                Action::Dialogue {
                    speaker_name: None,
                    text: "Es war still.".to_string(),
                    audio_path: Some("assets/missing_voice.mp3".to_string()),
                },
            ],
        };

        let plan = build_production_plan(&chapter, "Kapitel 1: Intro", Some(Path::new(".")), Some(&project));
        assert_eq!(plan.total_dialogues, 2);
        assert_eq!(plan.voiced_dialogues, 0);
        assert_eq!(plan.missing_voice_count, 2);
        assert_eq!(plan.voice_lines[0].character_id.as_deref(), Some("alice"));
        assert_eq!(plan.voice_lines[0].voice_profile.as_deref(), Some("lilynn"));
        assert_eq!(
            plan.voice_lines[0].suggested_filename,
            "assets/audio/voices/kapitel_1_intro_002_alice.mp3"
        );
        assert_eq!(
            plan.voice_lines[1].suggested_filename,
            "assets/audio/voices/kapitel_1_intro_003_narrator.mp3"
        );
        assert!(plan.missing_assets.iter().any(|m| m.category == "background"));
        assert!(plan.missing_assets.iter().any(|m| m.category == "character" && m.path == "assets/missing_alice_happy.png"));
        assert!(plan.missing_assets.iter().any(|m| m.category == "voice" && m.path == "assets/missing_voice.mp3"));
    }
}
