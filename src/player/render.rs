use eframe::egui;
use crate::models::{ActiveCharacter, AspectRatio, CharacterPosition, ScreenEffectKind, TransitionEffect};
use crate::settings::Settings;
use super::{TextboxActions, VnPlayer};

impl VnPlayer {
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
