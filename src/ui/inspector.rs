use crate::model::{
    format_timecode, BlendMode, ClipKind, ColorGrade, ColorWheel, InspectorTab, Keyframe,
    KeyframeProperty, LutPreset, Project, TitleStyle, TransformSettings,
};
use crate::ui::theme::*;
use egui::{Color32, Sense, Stroke, Vec2};
use uuid::Uuid;

pub enum InspectorAction {
    DetachAudio(Uuid),
    ToggleKeyerEyedropper,
}

pub struct InspectorState {
    pub active_tab: InspectorTab,
    pub uniform_scale: bool,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            active_tab: InspectorTab::Video,
            uniform_scale: true,
        }
    }
}

impl InspectorState {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        selected_clip_id: Option<Uuid>,
        playhead: f64,
    ) -> Vec<InspectorAction> {
        let mut actions = Vec::new();

        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.active_tab, InspectorTab::Video, "Video")
                .on_hover_text("Video Transform, Crop, Retime, Effects & Green Screen");
            ui.selectable_value(&mut self.active_tab, InspectorTab::Color, "Color")
                .on_hover_text("Color Wheels, Exposure, Saturation & LUTs");
            ui.selectable_value(&mut self.active_tab, InspectorTab::Audio, "Audio")
                .on_hover_text("Volume, Pan, Fades, Voice Isolation & Detach Audio");
            ui.selectable_value(&mut self.active_tab, InspectorTab::Title, "Title")
                .on_hover_text("Title Text, Font Size, Style & Transitions");
            ui.selectable_value(&mut self.active_tab, InspectorTab::Info, "Info")
                .on_hover_text("Clip Metadata, Codec, Resolution & File Path");
        });
        ui.separator();

        let Some(clip_id) = selected_clip_id else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Nothing to Inspect")
                        .size(16.0)
                        .color(TEXT_MUTED),
                );
            });
            return actions;
        };

        let Some(clip_idx) = project.timeline.clips.iter().position(|c| c.id == clip_id) else {
            return actions;
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            let clip = &mut project.timeline.clips[clip_idx];
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&clip.name).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(&mut clip.enabled, "Enabled");
                });
            });
            ui.add_space(4.0);

            match self.active_tab {
                InspectorTab::Video => {
                    egui::CollapsingHeader::new("Compositing")
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::ComboBox::from_label("Blend Mode")
                                .selected_text(clip.transform.blend_mode.label())
                                .show_ui(ui, |ui| {
                                    for m in [
                                        BlendMode::Normal,
                                        BlendMode::Add,
                                        BlendMode::Multiply,
                                        BlendMode::Screen,
                                    ] {
                                        ui.selectable_value(&mut clip.transform.blend_mode, m, m.label());
                                    }
                                });

                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Slider::new(&mut clip.transform.opacity, 0.0..=1.0)
                                        .text("Opacity"),
                                );
                                if ui
                                    .small_button("+KF")
                                    .on_hover_text("Add Opacity Keyframe at Playhead")
                                    .clicked()
                                {
                                    let t_off = (playhead - clip.start).clamp(0.0, clip.duration);
                                    let val = clip.transform.opacity;
                                    clip.keyframes.push(Keyframe {
                                        time_offset: t_off,
                                        property: KeyframeProperty::Opacity,
                                        value: val,
                                    });
                                }
                            });
                        });

                    egui::CollapsingHeader::new("Transform")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Slider::new(&mut clip.transform.position_x, -2.0..=2.0)
                                    .text("Position X"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.transform.position_y, -2.0..=2.0)
                                    .text("Position Y"),
                            );
                            ui.checkbox(&mut self.uniform_scale, "Uniform Scale");
                            if self.uniform_scale {
                                let mut s = clip.transform.scale_x;
                                if ui
                                    .add(egui::Slider::new(&mut s, 0.1..=4.0).text("Scale"))
                                    .changed()
                                {
                                    clip.transform.scale_x = s;
                                    clip.transform.scale_y = s;
                                }
                            } else {
                                ui.add(
                                    egui::Slider::new(&mut clip.transform.scale_x, 0.1..=4.0)
                                        .text("Scale X"),
                                );
                                ui.add(
                                    egui::Slider::new(&mut clip.transform.scale_y, 0.1..=4.0)
                                        .text("Scale Y"),
                                );
                            }
                            ui.add(
                                egui::Slider::new(&mut clip.transform.rotation_deg, -180.0..=180.0)
                                    .suffix("°")
                                    .text("Rotation"),
                            );
                            if ui
                                .small_button("Reset Transform")
                                .on_hover_text("Reset Position, Scale & Rotation to default")
                                .clicked()
                            {
                                clip.transform = TransformSettings::default();
                            }
                        });

                    egui::CollapsingHeader::new("Crop")
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Slider::new(&mut clip.transform.crop_left, 0.0..=0.45)
                                    .text("Left"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.transform.crop_right, 0.0..=0.45)
                                    .text("Right"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.transform.crop_top, 0.0..=0.45)
                                    .text("Top"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.transform.crop_bottom, 0.0..=0.45)
                                    .text("Bottom"),
                            );
                        });

                    egui::CollapsingHeader::new("Retime / Speed")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Slider::new(&mut clip.speed, 0.25..=4.0)
                                    .suffix("x")
                                    .text("Speed"),
                            );
                            ui.checkbox(&mut clip.reversed, "Reverse Clip");
                        });

                    egui::CollapsingHeader::new(format!("Effects ({})", clip.effects.len()))
                        .default_open(true)
                        .show(ui, |ui| {
                            let mut remove_idx = None;
                            for (i, eff) in clip.effects.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut eff.enabled, eff.kind.label());
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("X")
                                                .on_hover_text("Remove this effect from the clip")
                                                .clicked()
                                            {
                                                remove_idx = Some(i);
                                            }
                                        },
                                    );
                                });
                                ui.add(
                                    egui::Slider::new(&mut eff.amount, 0.0..=1.0).text("Amount"),
                                );
                            }
                            if let Some(i) = remove_idx {
                                clip.effects.remove(i);
                            }
                        });

                    egui::CollapsingHeader::new("Keyer (Green Screen)")
                        .default_open(clip.keyer.enabled)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut clip.keyer.enabled, "Enable Chroma Keyer");
                                if ui
                                    .small_button("Auto Green")
                                    .on_hover_text("Apply smooth, anti-aliased green screen settings in 1 click")
                                    .clicked()
                                {
                                    clip.keyer.enabled = true;
                                    clip.keyer.key_color = [35, 190, 65];
                                    clip.keyer.strength = 0.42;
                                    clip.keyer.softness = 0.28;
                                    clip.keyer.fill_holes = 0.20;
                                    clip.keyer.spill_suppression = 0.72;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("View:");
                                ui.selectable_value(&mut clip.keyer.matte_view, false, "Composite");
                                ui.selectable_value(&mut clip.keyer.matte_view, true, "Matte");
                            });
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("Green")
                                    .on_hover_text("Preset for standard Green Screen")
                                    .clicked()
                                {
                                    clip.keyer.enabled = true;
                                    clip.keyer.key_color = [35, 190, 65];
                                }
                                if ui
                                    .small_button("Blue")
                                    .on_hover_text("Preset for standard Blue Screen")
                                    .clicked()
                                {
                                    clip.keyer.enabled = true;
                                    clip.keyer.key_color = [30, 85, 210];
                                }
                                if ui
                                    .small_button("Sample Color")
                                    .on_hover_text("Click on the Viewer to sample the screen color")
                                    .clicked()
                                {
                                    clip.keyer.enabled = true;
                                    actions.push(InspectorAction::ToggleKeyerEyedropper);
                                }
                                ui.color_edit_button_srgb(&mut clip.keyer.key_color);
                            });
                            ui.add(
                                egui::Slider::new(&mut clip.keyer.strength, 0.0..=1.0)
                                    .text("Strength"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.keyer.softness, 0.0..=1.0)
                                    .text("Edge Smoothness"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.keyer.fill_holes, 0.0..=1.0)
                                    .text("Fill Holes"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.keyer.spill_suppression, 0.0..=1.0)
                                    .text("Spill Suppression"),
                            );
                            ui.checkbox(&mut clip.keyer.invert, "Invert Matte");
                        });
                }
                InspectorTab::Color => {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut clip.color.enabled, "Color Corrections");
                        if ui
                            .small_button("Reset Color")
                            .on_hover_text("Reset all color wheels, exposure, and LUTs")
                            .clicked()
                        {
                            clip.color = ColorGrade::default();
                        }
                    });
                    ui.add_space(4.0);

                    egui::ComboBox::from_label("Color LUT")
                        .selected_text(clip.color.lut.label())
                        .show_ui(ui, |ui| {
                            for &lut in LutPreset::all() {
                                ui.selectable_value(&mut clip.color.lut, lut, lut.label());
                            }
                        });

                    ui.add_space(6.0);
                    egui::CollapsingHeader::new("Color Wheels")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.columns(2, |cols| {
                                color_wheel_widget(&mut cols[0], "Global", &mut clip.color.wheel_global);
                                color_wheel_widget(&mut cols[1], "Shadows", &mut clip.color.wheel_shadows);
                            });
                            ui.add_space(6.0);
                            ui.columns(2, |cols| {
                                color_wheel_widget(&mut cols[0], "Midtones", &mut clip.color.wheel_midtones);
                                color_wheel_widget(&mut cols[1], "Highlights", &mut clip.color.wheel_highlights);
                            });
                        });

                    egui::CollapsingHeader::new("Exposure & Color")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Slider::new(&mut clip.color.exposure, -2.0..=2.0)
                                    .text("Exposure"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.contrast, 0.5..=1.5)
                                    .text("Contrast"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.saturation, 0.0..=2.0)
                                    .text("Saturation"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.temperature, -1.0..=1.0)
                                    .text("Temp"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.tint, -1.0..=1.0).text("Tint"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.highlights, -1.0..=1.0)
                                    .text("Highlights"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.color.shadows, -1.0..=1.0)
                                    .text("Shadows"),
                            );
                        });
                }
                InspectorTab::Audio => {
                    egui::CollapsingHeader::new("Volume & Pan")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.checkbox(&mut clip.audio.muted, "Mute Audio");
                            ui.add(
                                egui::Slider::new(&mut clip.audio.volume_db, -60.0..=12.0)
                                    .suffix(" dB")
                                    .text("Volume"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.audio.pan, -1.0..=1.0).text("Pan"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.audio.fade_in, 0.0..=5.0)
                                    .suffix(" s")
                                    .text("Fade In"),
                            );
                            ui.add(
                                egui::Slider::new(&mut clip.audio.fade_out, 0.0..=5.0)
                                    .suffix(" s")
                                    .text("Fade Out"),
                            );
                            ui.checkbox(&mut clip.audio.voice_isolation, "Voice Isolation");
                        });

                    if clip.kind == ClipKind::Video && !clip.audio_detached {
                        ui.add_space(6.0);
                        if ui
                            .button("Vol Detach Audio (Ctrl+Shift+S)")
                            .on_hover_text("Separate audio into its own connected lane below the video")
                            .clicked()
                        {
                            actions.push(InspectorAction::DetachAudio(clip.id));
                        }
                    }
                }
                InspectorTab::Title => {
                    if let Some(title) = &mut clip.title {
                        ui.label("Title Text");
                        ui.text_edit_singleline(&mut title.text);
                        ui.label("Subtitle");
                        ui.text_edit_singleline(&mut title.subtitle);
                        egui::ComboBox::from_label("Style")
                            .selected_text(title.style.label())
                            .show_ui(ui, |ui| {
                                for &st in TitleStyle::all() {
                                    ui.selectable_value(&mut title.style, st, st.label());
                                }
                            });
                        ui.add(
                            egui::Slider::new(&mut title.font_size, 18.0..=160.0).text("Size"),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Text Color");
                            ui.color_edit_button_srgba_unmultiplied(&mut title.color);
                        });
                    } else {
                        ui.label(
                            egui::RichText::new("Selected clip is not a Title.")
                                .color(TEXT_MUTED),
                        );
                    }

                    ui.separator();
                    ui.label(egui::RichText::new("Transitions").strong());
                    if let Some(tr) = &mut clip.transition_in {
                        ui.horizontal(|ui| {
                            ui.label(format!("In: {}", tr.kind.label()));
                            ui.add(
                                egui::Slider::new(&mut tr.duration, 0.1..=3.0).suffix("s"),
                            );
                        });
                    }
                    if let Some(tr) = &mut clip.transition_out {
                        ui.horizontal(|ui| {
                            ui.label(format!("Out: {}", tr.kind.label()));
                            ui.add(
                                egui::Slider::new(&mut tr.duration, 0.1..=3.0).suffix("s"),
                            );
                        });
                    }
                }
                InspectorTab::Info => {
                    ui.label(format!("Clip: {}", clip.name));
                    ui.label(format!(
                        "Start: {}",
                        format_timecode(clip.start, project.timeline.fps)
                    ));
                    ui.label(format!(
                        "Duration: {}",
                        format_timecode(clip.duration, project.timeline.fps)
                    ));
                    ui.label(format!("Lane: {}", clip.lane));
                    if let Some(aid) = clip.asset_id {
                        if let Some(asset) = project.assets.get(&aid) {
                            ui.separator();
                            ui.label(format!("Resolution: {} × {}", asset.width, asset.height));
                            ui.label(format!("Frame Rate: {:.2} fps", asset.fps));
                            ui.label(format!("Codec: {}", asset.codec));
                            ui.label(format!("Audio Channels: {}", asset.audio_channels));
                            ui.label(
                                egui::RichText::new(asset.path.to_string_lossy().to_string())
                                    .size(10.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    }
                }
            }
        });

        actions
    }
}

fn color_wheel_widget(ui: &mut egui::Ui, title: &str, wheel: &mut ColorWheel) {
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(title).size(11.0).color(TEXT_SECONDARY));
        let size = 76.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::drag());
        let center = rect.center();
        let radius = size * 0.46;

        // Draw color wheel ring segments
        let painter = ui.painter();
        painter.circle_filled(center, radius, Color32::from_rgb(24, 24, 28));
        for deg in (0..360).step_by(6) {
            let a = (deg as f32).to_radians();
            let hue = deg as f32 / 360.0;
            let rgb = hsv_to_rgb(hue, 0.85, 0.9);
            let p1 = center + Vec2::new(a.cos(), a.sin()) * (radius - 5.0);
            let p2 = center + Vec2::new(a.cos(), a.sin()) * radius;
            painter.line_segment([p1, p2], Stroke::new(3.0, rgb));
        }

        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let delta = (pos - center) / radius;
                let len = delta.length();
                let clamped = if len > 1.0 { delta / len } else { delta };
                wheel.x = clamped.x;
                wheel.y = -clamped.y;
            }
        }
        if resp.double_clicked() {
            *wheel = ColorWheel::default();
        }

        let puck = center + Vec2::new(wheel.x * radius, -wheel.y * radius);
        painter.circle_filled(puck, 4.5, Color32::WHITE);
        painter.circle_stroke(puck, 4.5, Stroke::new(1.5, Color32::BLACK));

        ui.add(
            egui::Slider::new(&mut wheel.luma, -0.5..=0.5)
                .show_value(false)
                .trailing_fill(true),
        );
    });
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let i = (h * 6.0).floor() as i32;
    let f = h * 6.0 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}
