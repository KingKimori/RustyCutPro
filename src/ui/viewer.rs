use crate::color::render_scope;
use crate::model::{format_timecode, ClipKind, Project, ScopeMode, TitleStyle};
use crate::ui::theme::*;
use egui::{Color32, ColorImage, CornerRadius, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use uuid::Uuid;

pub enum ViewerAction {
    TogglePlay,
    JumpStart,
    OpenColorInspector,
    EnableGreenScreen,
    PickKeyColor([u8; 3]),
}

pub struct ViewerState {
    pub viewer_tex: Option<TextureHandle>,
    pub scope_tex: Option<TextureHandle>,
    pub transform_overlay: bool,
    pub safe_zones: bool,
    pub eyedropper_active: bool,
    pub zoom_mode: ViewerZoom,
    pub scope_mode: ScopeMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerZoom {
    Fit,
    Half,
    Full,
}

impl ViewerZoom {
    pub fn label(&self) -> &'static str {
        match self {
            ViewerZoom::Fit => "Fit",
            ViewerZoom::Half => "50%",
            ViewerZoom::Full => "100%",
        }
    }
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            viewer_tex: None,
            scope_tex: None,
            transform_overlay: false,
            safe_zones: false,
            eyedropper_active: false,
            zoom_mode: ViewerZoom::Fit,
            scope_mode: ScopeMode::Off,
        }
    }
}

impl ViewerState {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        playhead: f64,
        is_playing: bool,
        shuttle_speed: f32,
        peak_l: f32,
        peak_r: f32,
        selected_clip_id: Option<Uuid>,
        frame_rgba: &[u8],
        frame_w: u32,
        frame_h: u32,
        frame_dirty: bool,
        is_skimming_browser: bool,
    ) -> Vec<ViewerAction> {
        let mut actions = Vec::new();

        // 1. Top Viewer Bar (★ Nothing Loaded / Project Name   |   Fit v   View v)
        ui.horizontal(|ui| {
            let title_text = if is_skimming_browser {
                "★ Event Skimmer".to_string()
            } else if project.timeline.clips.is_empty() {
                "★ Nothing Loaded".to_string()
            } else {
                format!("★ {}", project.timeline.name)
            };

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("View v", |ui| {
                    ui.checkbox(&mut self.safe_zones, "Title/Action Safe Zones");
                    ui.checkbox(&mut self.transform_overlay, "Transform Overlay (Shift+T)");
                    ui.separator();
                    ui.label(egui::RichText::new("VIDEO SCOPES (Cmd+7)").size(10.0).color(TEXT_MUTED));
                    for m in [
                        ScopeMode::Off,
                        ScopeMode::LumaWaveform,
                        ScopeMode::RgbParade,
                        ScopeMode::Vectorscope,
                        ScopeMode::Histogram,
                    ] {
                        ui.selectable_value(&mut self.scope_mode, m, m.label());
                    }
                })
                .response
                .on_hover_text("Toggle Safe Zones, Transform Overlay, and Video Scopes (Cmd+7)");

                egui::ComboBox::from_id_salt("viewer_zoom_cb")
                    .selected_text(self.zoom_mode.label())
                    .width(52.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.zoom_mode, ViewerZoom::Fit, "Fit");
                        ui.selectable_value(&mut self.zoom_mode, ViewerZoom::Half, "50%");
                        ui.selectable_value(&mut self.zoom_mode, ViewerZoom::Full, "100%");
                    })
                    .response
                    .on_hover_text("Viewer Zoom Level (Fit / 50% / 100%)");

                ui.with_layout(
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        ui.label(
                            egui::RichText::new(title_text)
                                .size(12.0)
                                .color(if is_skimming_browser { FCP_AMBER } else { TEXT_SECONDARY }),
                        );
                    },
                );
            });
        });

        // Update Viewer Texture only when frame changed (zero-waste idle repaints)
        let expected = (frame_w * frame_h * 4) as usize;
        if (frame_dirty || self.viewer_tex.is_none())
            && frame_rgba.len() == expected
            && frame_w > 0
            && frame_h > 0
        {
            let img = ColorImage::from_rgba_unmultiplied(
                [frame_w as usize, frame_h as usize],
                frame_rgba,
            );
            match &mut self.viewer_tex {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.viewer_tex = Some(ui.ctx().load_texture(
                        "viewer_frame",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }

            if self.scope_mode != ScopeMode::Off {
                if let Some(scope_img) = render_scope(frame_rgba, frame_w, frame_h, self.scope_mode)
                {
                    match &mut self.scope_tex {
                        Some(tex) => tex.set(scope_img, egui::TextureOptions::LINEAR),
                        None => {
                            self.scope_tex = Some(ui.ctx().load_texture(
                                "viewer_scope",
                                scope_img,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
            }
        } else if self.scope_mode != ScopeMode::Off && self.scope_tex.is_none() && frame_rgba.len() == expected {
            if let Some(scope_img) = render_scope(frame_rgba, frame_w, frame_h, self.scope_mode) {
                self.scope_tex = Some(ui.ctx().load_texture(
                    "viewer_scope",
                    scope_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }

        // 2. Main Viewer + Optional Scopes split (leaving 32px for bottom transport bar)
        let avail = ui.available_size();
        let transport_h = 32.0;
        let canvas_h = (avail.y - transport_h - 6.0).max(120.0);
        let show_scopes = self.scope_mode != ScopeMode::Off && self.scope_tex.is_some();
        let scope_w = if show_scopes { (avail.x * 0.32).clamp(180.0, 320.0) } else { 0.0 };
        let canvas_avail = Vec2::new((avail.x - scope_w - 8.0).max(120.0), canvas_h);

        ui.horizontal_top(|ui| {
            if show_scopes {
                if let Some(stex) = &self.scope_tex {
                    let (s_rect, _) = ui.allocate_exact_size(
                        Vec2::new(scope_w, canvas_avail.y),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(s_rect, CornerRadius::same(4), BG_WELL);
                    let img_h = (scope_w * 160.0 / 256.0).min(s_rect.height() - 24.0);
                    let draw_rect = Rect::from_center_size(
                        s_rect.center(),
                        Vec2::new(scope_w - 8.0, img_h),
                    );
                    ui.painter().image(
                        stex.id(),
                        draw_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().text(
                        s_rect.min + Vec2::new(8.0, 6.0),
                        egui::Align2::LEFT_TOP,
                        self.scope_mode.label(),
                        egui::FontId::proportional(11.0),
                        TEXT_SECONDARY,
                    );
                }
            }

            let (outer_rect, resp) = ui.allocate_exact_size(canvas_avail, Sense::click_and_drag());
            ui.painter().rect_filled(outer_rect, CornerRadius::ZERO, Color32::BLACK);

            let aspect = (project.timeline.width as f32 / project.timeline.height.max(1) as f32)
                .clamp(0.2, 4.0);
            let mut draw_w = outer_rect.width() - 8.0;
            let mut draw_h = draw_w / aspect;
            if draw_h > outer_rect.height() - 8.0 {
                draw_h = outer_rect.height() - 8.0;
                draw_w = draw_h * aspect;
            }
            let mult = match self.zoom_mode {
                ViewerZoom::Fit => 1.0,
                ViewerZoom::Half => 0.5,
                ViewerZoom::Full => 1.25,
            };
            let video_rect = Rect::from_center_size(
                outer_rect.center(),
                Vec2::new(draw_w * mult, draw_h * mult),
            );

            if let Some(tex) = &self.viewer_tex {
                ui.painter().image(
                    tex.id(),
                    video_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }

            if self.eyedropper_active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                ui.painter().text(
                    video_rect.left_top() + Vec2::new(10.0, 10.0),
                    egui::Align2::LEFT_TOP,
                    "Click to sample Green Screen color",
                    egui::FontId::proportional(12.0),
                    FCP_AMBER,
                );
                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        if video_rect.contains(pos) && frame_w > 0 && frame_h > 0 {
                            let fx = ((pos.x - video_rect.left()) / video_rect.width().max(1.0)).clamp(0.0, 0.999);
                            let fy = ((pos.y - video_rect.top()) / video_rect.height().max(1.0)).clamp(0.0, 0.999);
                            let px = (fx * frame_w as f32) as usize;
                            let py = (fy * frame_h as f32) as usize;
                            let idx = (py * frame_w as usize + px) * 4;
                            if idx + 2 < frame_rgba.len() {
                                actions.push(ViewerAction::PickKeyColor([
                                    frame_rgba[idx],
                                    frame_rgba[idx + 1],
                                    frame_rgba[idx + 2],
                                ]));
                                self.eyedropper_active = false;
                            }
                        }
                    }
                }
            }

            // Render active Title Clips crisply on top
            if !is_skimming_browser {
                for clip in project.timeline.active_video_clips_at(playhead) {
                    if clip.kind == ClipKind::Title {
                        if let Some(t) = &clip.title {
                            let color = Color32::from_rgba_unmultiplied(
                                t.color[0], t.color[1], t.color[2], t.color[3],
                            );
                            let scale = video_rect.height() / 1080.0;
                            let font_px = (t.font_size * scale).max(12.0);
                            match t.style {
                                TitleStyle::Basic | TitleStyle::CenteredCinematic => {
                                    ui.painter().text(
                                        video_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &t.text,
                                        egui::FontId::proportional(font_px),
                                        color,
                                    );
                                }
                                TitleStyle::KineticBold => {
                                    let box_rect = Rect::from_center_size(
                                        video_rect.center(),
                                        Vec2::new(video_rect.width() * 0.65, font_px * 1.8),
                                    );
                                    ui.painter().rect_filled(
                                        box_rect,
                                        CornerRadius::same(4),
                                        Color32::from_black_alpha(170),
                                    );
                                    ui.painter().text(
                                        box_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &t.text,
                                        egui::FontId::proportional(font_px),
                                        color,
                                    );
                                }
                                TitleStyle::LowerThird => {
                                    let lt_pos = Pos2::new(
                                        video_rect.left() + video_rect.width() * 0.07,
                                        video_rect.bottom() - video_rect.height() * 0.16,
                                    );
                                    let bg_rect = Rect::from_min_size(
                                        lt_pos - Vec2::new(10.0, 6.0),
                                        Vec2::new(video_rect.width() * 0.42, font_px * 1.9),
                                    );
                                    ui.painter().rect_filled(
                                        bg_rect,
                                        CornerRadius::same(4),
                                        Color32::from_black_alpha(180),
                                    );
                                    ui.painter().line_segment(
                                        [bg_rect.left_top(), bg_rect.left_bottom()],
                                        Stroke::new(4.0_f32, FCP_BLUE),
                                    );
                                    ui.painter().text(
                                        lt_pos,
                                        egui::Align2::LEFT_TOP,
                                        &t.text,
                                        egui::FontId::proportional(font_px * 0.72),
                                        color,
                                    );
                                    if !t.subtitle.is_empty() {
                                        ui.painter().text(
                                            lt_pos + Vec2::new(0.0, font_px * 0.85),
                                            egui::Align2::LEFT_TOP,
                                            &t.subtitle,
                                            egui::FontId::proportional(font_px * 0.45),
                                            TEXT_SECONDARY,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if self.safe_zones {
                let action_rect = video_rect.shrink2(video_rect.size() * 0.05);
                let title_rect = video_rect.shrink2(video_rect.size() * 0.10);
                ui.painter().rect_stroke(
                    action_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, Color32::from_white_alpha(90)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().rect_stroke(
                    title_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, FCP_BLUE.gamma_multiply(0.65)),
                    egui::StrokeKind::Inside,
                );
            }

            if self.transform_overlay {
                if let Some(sel_id) = selected_clip_id {
                    if let Some(clip) = project.timeline.clips.iter_mut().find(|c| c.id == sel_id) {
                        if resp.dragged() {
                            let d = resp.drag_delta();
                            clip.transform.position_x += (d.x / (video_rect.width() * 0.5)).clamp(-2.0, 2.0);
                            clip.transform.position_y -= (d.y / (video_rect.height() * 0.5)).clamp(-2.0, 2.0);
                        }
                        let cx = video_rect.center().x + clip.transform.position_x * video_rect.width() * 0.5;
                        let cy = video_rect.center().y - clip.transform.position_y * video_rect.height() * 0.5;
                        let box_sz = Vec2::new(
                            video_rect.width() * clip.transform.scale_x,
                            video_rect.height() * clip.transform.scale_y,
                        );
                        let t_rect = Rect::from_center_size(Pos2::new(cx, cy), box_sz);
                        ui.painter().rect_stroke(
                            t_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.5_f32, FCP_BLUE),
                            egui::StrokeKind::Inside,
                        );
                        for corner in [
                            t_rect.left_top(),
                            t_rect.right_top(),
                            t_rect.left_bottom(),
                            t_rect.right_bottom(),
                        ] {
                            ui.painter().circle_filled(corner, 4.5, Color32::WHITE);
                            ui.painter().circle_stroke(corner, 4.5, Stroke::new(1.5_f32, FCP_BLUE));
                        }
                    }
                }
            }
        });

        // 3. Bottom Viewer Transport Bar (Apple-style vector controls + clear beginner labels)
        ui.horizontal_centered(|ui| {
            ui.set_height(transport_h);
            if apple_icon_button(
                ui,
                "vw_transform",
                AppleIcon::Transform,
                self.transform_overlay,
                "Transform On-Screen Controls (Shift+T)",
            )
            .clicked()
            {
                self.transform_overlay = !self.transform_overlay;
            }

            ui.menu_button("Color v", |ui| {
                if ui.button("Open Color Inspector").clicked() {
                    actions.push(ViewerAction::OpenColorInspector);
                    ui.close_menu();
                }
                if ui.button("Apply Green Screen Keyer").clicked() {
                    actions.push(ViewerAction::EnableGreenScreen);
                    ui.close_menu();
                }
            })
            .response
            .on_hover_text("Color & Green Screen Enhancements");

            ui.menu_button("Speed v", |ui| {
                if let Some(sel_id) = selected_clip_id {
                    if let Some(c) = project.timeline.clips.iter_mut().find(|c| c.id == sel_id) {
                        if ui.button("Slow (50%)").clicked() {
                            c.speed = 0.5;
                            ui.close_menu();
                        }
                        if ui.button("Normal (100%)").clicked() {
                            c.speed = 1.0;
                            c.reversed = false;
                            ui.close_menu();
                        }
                        if ui.button("Fast (200%)").clicked() {
                            c.speed = 2.0;
                            ui.close_menu();
                        }
                        if ui.button("Reverse Clip").clicked() {
                            c.reversed = !c.reversed;
                            ui.close_menu();
                        }
                    }
                } else {
                    ui.label("Select a clip to retime");
                }
            })
            .response
            .on_hover_text("Retime Speed Presets");

            ui.separator();
            if apple_icon_button(ui, "vw_start", AppleIcon::JumpStart, false, "Jump to Start (Home)").clicked() {
                actions.push(ViewerAction::JumpStart);
            }
            let play_icon = if is_playing { AppleIcon::Pause } else { AppleIcon::Play };
            if apple_icon_button(ui, "vw_play", play_icon, is_playing, "Play / Pause (Space)").clicked() {
                actions.push(ViewerAction::TogglePlay);
            }
            let tc = format_timecode(playhead, project.timeline.fps);
            let spd = if is_playing && (shuttle_speed - 1.0).abs() > 0.01 {
                format!(" {}x", shuttle_speed)
            } else {
                String::new()
            };
            ui.label(
                egui::RichText::new(format!("{}{}", tc, spd))
                    .font(egui::FontId::monospace(15.0))
                    .color(TEXT_SECONDARY),
            );

            // Dual Vertical Stereo Audio Meter Bars (||)
            let (m_rect, m_resp) = ui
                .allocate_exact_size(Vec2::new(14.0, 20.0), Sense::hover());
            m_resp.on_hover_text("Stereo Output Audio Level Meter (L / R)");
            ui.painter().rect_filled(m_rect, CornerRadius::same(2), BG_WELL);
            let lh = (peak_l * (m_rect.height() - 2.0)).clamp(1.0, m_rect.height() - 2.0);
            let rh = (peak_r * (m_rect.height() - 2.0)).clamp(1.0, m_rect.height() - 2.0);
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(m_rect.left() + 2.0, m_rect.bottom() - 1.0 - lh),
                    Pos2::new(m_rect.left() + 6.0, m_rect.bottom() - 1.0),
                ),
                CornerRadius::ZERO,
                if peak_l > 0.85 { FCP_RED } else { FCP_GREEN },
            );
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(m_rect.left() + 8.0, m_rect.bottom() - 1.0 - rh),
                    Pos2::new(m_rect.left() + 12.0, m_rect.bottom() - 1.0),
                ),
                CornerRadius::ZERO,
                if peak_r > 0.85 { FCP_RED } else { FCP_GREEN },
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if apple_icon_button(ui, "vw_fit", AppleIcon::Fit, self.zoom_mode == ViewerZoom::Fit, "Fit Viewer").clicked() {
                    self.zoom_mode = ViewerZoom::Fit;
                }
            });
        });

        actions
    }
}
