use crate::haptics::{self, HapticPattern};
use crate::model::{
    format_timecode, ClipKind, EffectInstance, EffectType, MarkerKind, Project, TimelineClip,
    ToolMode, TransitionInstance,
};
use crate::ui::browser::{BrowserDragPayload, BrowserState};
use crate::ui::theme::*;
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use uuid::Uuid;

pub enum TimelineAction {
    PushUndo,
    Seek(f64),
    StepFrame(i32),
    DeleteClip(Uuid, bool),
    AddMarker(f64),
    BladeAtPlayhead,
    DetachAudio(Uuid),
    ConnectSelected,
    InsertSelected,
    AppendSelected,
    OverwriteSelected,
    ToggleEffectsBrowser,
    ToggleTransitionsBrowser,
    CreateProject,
}

pub struct TimelineState {
    pub project_open: bool,
    pub tool: ToolMode,
    pub snapping: bool,
    pub skimming: bool,
    pub audio_skimming: bool,
    pub solo_selected: bool,
    pub px_per_sec: f32,
    pub clip_height: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub video_lanes: i32,
    pub audio_lanes: i32,
    pub show_index: bool,
    pub index_search: String,
    pub selected_clip_id: Option<Uuid>,
    pub drag_state: Option<DragOp>,
    pub last_snap_time: Option<f64>,
    pub last_drag_lane: Option<i32>,
    pub last_haptic_frame: Option<i64>,
}

#[derive(Clone)]
pub enum DragOp {
    MoveClip {
        clip_id: Uuid,
        orig_start: f64,
        orig_lane: i32,
        accum_dx: f32,
        accum_dy: f32,
        undo_pushed: bool,
    },
    TrimLeft {
        clip_id: Uuid,
        orig_start: f64,
        orig_dur: f64,
        orig_src_in: f64,
        accum_dx: f32,
        undo_pushed: bool,
    },
    TrimRight {
        clip_id: Uuid,
        orig_dur: f64,
        accum_dx: f32,
        undo_pushed: bool,
    },
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            project_open: false,
            tool: ToolMode::Select,
            snapping: true,
            skimming: true,
            audio_skimming: false,
            solo_selected: false,
            px_per_sec: 48.0,
            clip_height: 54.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            video_lanes: 2,
            audio_lanes: 2,
            show_index: false,
            index_search: String::new(),
            selected_clip_id: None,
            drag_state: None,
            last_snap_time: None,
            last_drag_lane: None,
            last_haptic_frame: None,
        }
    }
}

impl TimelineState {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        browser: &mut BrowserState,
        playhead: f64,
        is_playing: bool,
        snap_px: f32,
        default_transition_secs: f64,
    ) -> Vec<TimelineAction> {
        let mut actions = Vec::new();

        // 1. Timeline Top Control Bar (non-overlapping single row with horizontal scroll fallback on narrow windows)
        egui::ScrollArea::horizontal()
            .id_salt("tl_toolbar_scroll")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.toggle_value(&mut self.show_index, "Index")
                        .on_hover_text("Show/Hide Timeline Index");
                    ui.separator();

                    // 4 FCP Storyline Edit Buttons (Connect Q, Insert W, Append E, Overwrite D)
                    if ui.button("Q").on_hover_text("Connect to Storyline (Q)").clicked() {
                        actions.push(TimelineAction::ConnectSelected);
                    }
                    if ui.button("W").on_hover_text("Insert at Playhead (W)").clicked() {
                        actions.push(TimelineAction::InsertSelected);
                    }
                    if ui.button("E").on_hover_text("Append to Storyline (E)").clicked() {
                        actions.push(TimelineAction::AppendSelected);
                    }
                    if ui.button("D").on_hover_text("Overwrite at Playhead (D)").clicked() {
                        actions.push(TimelineAction::OverwriteSelected);
                    }
                    ui.separator();

                    // FCP Tool Selector Dropdown (Select A, Trim T, Position P, Range R, Blade B, Zoom Z, Hand H)
                    egui::ComboBox::from_id_salt("fcp_tool_cb")
                        .selected_text(format!("{} ({})", self.tool.label(), self.tool.shortcut()))
                        .width(105.0)
                        .show_ui(ui, |ui| {
                            for t in [
                                ToolMode::Select,
                                ToolMode::Trim,
                                ToolMode::Position,
                                ToolMode::RangeSelect,
                                ToolMode::Blade,
                                ToolMode::Zoom,
                                ToolMode::Hand,
                            ] {
                                ui.selectable_value(
                                    &mut self.tool,
                                    t,
                                    format!("{} ({})", t.label(), t.shortcut()),
                                );
                            }
                        })
                        .response
                        .on_hover_text("Select Editing Tool (Select A, Trim T, Position P, Range R, Blade B, Zoom Z, Hand H)");

                    if ui
                        .button("Cut")
                        .on_hover_text("Blade at Playhead (Cmd+B)")
                        .clicked()
                    {
                        actions.push(TimelineAction::BladeAtPlayhead);
                    }
                    if ui
                        .button("M")
                        .on_hover_text("Add Marker at Playhead (M)")
                        .clicked()
                    {
                        actions.push(TimelineAction::AddMarker(playhead));
                    }
                    ui.separator();
                    if ui
                        .button("+V")
                        .on_hover_text("Add Video / Overlay Track (right-click any V# label to delete)")
                        .clicked()
                    {
                        self.video_lanes = (self.video_lanes + 1).min(16);
                        haptics::trigger(HapticPattern::Generic);
                    }
                    if ui
                        .button("+A")
                        .on_hover_text("Add Audio Track (right-click any A# label to delete)")
                        .clicked()
                    {
                        self.audio_lanes = (self.audio_lanes + 1).min(16);
                        haptics::trigger(HapticPattern::Generic);
                    }

                    ui.separator();
                    if ui.button("<").on_hover_text("Previous Frame (Left Arrow)").clicked() {
                        actions.push(TimelineAction::StepFrame(-1));
                    }
                    let dur = project.timeline.total_duration();
                    let ph_tc = format_timecode(playhead, project.timeline.fps);
                    let dur_tc = format_timecode(dur, project.timeline.fps);
                    ui.label(
                        egui::RichText::new(ph_tc)
                            .font(egui::FontId::monospace(11.0))
                            .color(TEXT_PRIMARY),
                    )
                    .on_hover_text(format!("Playhead Timecode (Total Timeline: {})", dur_tc));
                    if ui.button(">").on_hover_text("Next Frame (Right Arrow)").clicked() {
                        actions.push(TimelineAction::StepFrame(1));
                    }

                    ui.separator();
                    ui.toggle_value(&mut self.skimming, "Skim")
                        .on_hover_text("Video Skimming (S)");
                    ui.toggle_value(&mut self.audio_skimming, "Vol")
                        .on_hover_text("Audio Skimming");
                    ui.toggle_value(&mut self.solo_selected, "Solo")
                        .on_hover_text("Solo Selected");
                    ui.toggle_value(&mut self.snapping, "Snap")
                        .on_hover_text("Snapping (N)");

                    ui.separator();
                    if ui.button("-").on_hover_text("Zoom Out (Cmd+-)").clicked() {
                        let old = self.px_per_sec;
                        self.px_per_sec = (self.px_per_sec / 1.35).clamp(1.0, 600.0);
                        self.scroll_x = (self.scroll_x + playhead as f32 * (self.px_per_sec - old)).max(0.0);
                    }
                    let old_pps = self.px_per_sec;
                    let z_resp = ui.add(
                        egui::Slider::new(&mut self.px_per_sec, 1.0..=600.0)
                            .logarithmic(true)
                            .show_value(false)
                            .custom_formatter(|v, _| format!("{:.1} px/s", v)),
                    ).on_hover_text("Timeline Zoom (Cmd+= / Cmd+- or Pinch)");
                    if z_resp.changed() {
                        self.scroll_x = (self.scroll_x + playhead as f32 * (self.px_per_sec - old_pps)).max(0.0);
                    }
                    if ui.button("+").on_hover_text("Zoom In (Cmd+=)").clicked() {
                        let old = self.px_per_sec;
                        self.px_per_sec = (self.px_per_sec * 1.35).clamp(1.0, 600.0);
                        self.scroll_x = (self.scroll_x + playhead as f32 * (self.px_per_sec - old)).max(0.0);
                    }
                    if ui
                        .button("Fit")
                        .on_hover_text("Zoom Timeline to Fit (Shift+Z)")
                        .clicked()
                    {
                        let dur = project.timeline.total_duration().max(5.0);
                        let w = (ui.available_width() - 40.0).max(300.0);
                        self.px_per_sec = (w / dur as f32).clamp(1.0, 600.0);
                        self.scroll_x = 0.0;
                    }
                    ui.menu_button("Height", |ui| {
                        ui.label(egui::RichText::new("Clip Appearance").strong().size(11.0));
                        ui.add(
                            egui::Slider::new(&mut self.clip_height, 30.0..=110.0)
                                .text("Clip Height"),
                        );
                        if ui.button("Reset Default (54 px)").clicked() {
                            self.clip_height = 54.0;
                        }
                    })
                    .response
                    .on_hover_text("Clip Height & Appearance");

                    ui.separator();
                    let eff_on = browser.active_tab == crate::model::BrowserTab::Effects;
                    if ui
                        .selectable_label(eff_on, "FX")
                        .on_hover_text("Effects Browser (Green Screen Keyer)")
                        .clicked()
                    {
                        actions.push(TimelineAction::ToggleEffectsBrowser);
                    }
                    let tr_on = browser.active_tab == crate::model::BrowserTab::Transitions;
                    if ui
                        .selectable_label(tr_on, "Tr")
                        .on_hover_text("Transitions Browser")
                        .clicked()
                    {
                        actions.push(TimelineAction::ToggleTransitionsBrowser);
                    }
                });
            });

        ui.separator();

        // 2. Optional Timeline Index Drawer + Main Timeline Canvas
        let avail = ui.available_size();
        let index_w = if self.show_index { 220.0 } else { 0.0 };

        ui.horizontal_top(|ui| {
            if self.show_index {
                ui.vertical(|ui| {
                    ui.set_width(index_w);
                    ui.set_height(avail.y);
                    ui.label(egui::RichText::new("TIMELINE INDEX").strong().size(11.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.index_search)
                            .hint_text("Search clips & markers…"),
                    );
                    ui.separator();
                    let q = self.index_search.to_lowercase();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let mut sorted_clips = project.timeline.clips.clone();
                        sorted_clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
                        for c in sorted_clips {
                            if !q.is_empty() && !c.name.to_lowercase().contains(&q) {
                                continue;
                            }
                            let is_sel = self.selected_clip_id == Some(c.id);
                            let tc = format_timecode(c.start, project.timeline.fps);
                            if ui
                                .selectable_label(is_sel, format!("{}  {}", tc, c.name))
                                .clicked()
                            {
                                self.selected_clip_id = Some(c.id);
                                actions.push(TimelineAction::Seek(c.start));
                            }
                        }
                        if !project.timeline.markers.is_empty() {
                            ui.separator();
                            ui.label(egui::RichText::new("MARKERS").size(10.0).color(TEXT_MUTED));
                            for m in &project.timeline.markers {
                                let tc = format_timecode(m.time, project.timeline.fps);
                                if ui
                                    .selectable_label(false, format!("M {}  {}", tc, m.name))
                                    .clicked()
                                {
                                    actions.push(TimelineAction::Seek(m.time));
                                }
                            }
                        }
                    });
                });
                ui.separator();
            }

            // Main Timeline Canvas
            let canvas_size = Vec2::new(
                (avail.x - index_w - if self.show_index { 12.0 } else { 0.0 }).max(200.0),
                avail.y.max(180.0),
            );
            let (tl_rect, tl_resp) = ui.allocate_exact_size(canvas_size, Sense::click_and_drag());
            ui.painter().rect_filled(tl_rect, CornerRadius::ZERO, BG_DEEP);

            if !self.project_open && project.timeline.clips.is_empty() {
                // Allow dropping media/title onto empty timeline to auto-create project
                if let Some(payload) = tl_resp.dnd_release_payload::<BrowserDragPayload>() {
                    self.project_open = true;
                    actions.push(TimelineAction::CreateProject);
                    match (*payload).clone() {
                        BrowserDragPayload::MediaAsset(aid) => {
                            if let Some(asset) = project.assets.get(&aid).cloned() {
                                actions.push(TimelineAction::PushUndo);
                                let cid = project.timeline.append_clip(&asset);
                                self.selected_clip_id = Some(cid);
                            }
                        }
                        BrowserDragPayload::Title(style) => {
                            actions.push(TimelineAction::PushUndo);
                            let tclip = TimelineClip::new_title(style, 0.0, 1, None);
                            let tid = tclip.id;
                            project.timeline.clips.push(tclip);
                            self.selected_clip_id = Some(tid);
                        }
                        _ => {}
                    }
                } else {
                    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(tl_rect));
                    child_ui.vertical_centered(|ui| {
                        ui.add_space((tl_rect.height() * 0.28).max(28.0));
                        let (btn_rect, btn_resp) = ui
                            .allocate_exact_size(Vec2::splat(44.0), Sense::click());
                        let btn_resp = btn_resp.on_hover_text("Create a new Project Timeline");
                        ui.painter().circle_filled(
                            btn_rect.center(),
                            21.0,
                            FCP_EMPTY_CIRCLE_BG,
                        );
                        ui.painter().text(
                            btn_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "New",
                            egui::FontId::proportional(20.0),
                            FCP_EMPTY_CIRCLE_FG,
                        );
                        if btn_resp.clicked() {
                            self.project_open = true;
                            actions.push(TimelineAction::CreateProject);
                        }
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Create Project")
                                .strong()
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "You must create or open a Library\nbefore creating a Project.",
                            )
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });
                }
            } else {
                // Handle trackpad gestures: pinch-to-zoom, horizontal frame scrubbing & bounded vertical track scroll
            let track_left_pad = 38.0;
            let ruler_h = 26.0;
            let ruler_rect = Rect::from_min_size(tl_rect.min, Vec2::new(tl_rect.width(), ruler_h));
            let tracks_rect = Rect::from_min_max(
                Pos2::new(tl_rect.left(), ruler_rect.bottom()),
                tl_rect.max,
            );
            let lane_h = self.clip_height;
            let lane_pitch = lane_h + 6.0;
            let max_v = self.video_lanes.max(project.timeline.clips.iter().map(|c| c.lane).max().unwrap_or(0));
            let max_a = self.audio_lanes.max(project.timeline.clips.iter().map(|c| -c.lane).max().unwrap_or(0));
            let base_primary_y = tl_rect.top() + (tl_rect.height() * 0.52).max(ruler_h + lane_h);
            let top_pad = 10.0;
            let bot_pad = 10.0;
            let content_top_base = base_primary_y - (max_v as f32) * lane_pitch;
            let content_bot_base = base_primary_y + (max_a as f32) * lane_pitch + lane_h;
            let content_h = (content_bot_base - content_top_base) + top_pad + bot_pad;
            let view_h = tracks_rect.height().max(1.0);
            let (min_sy, max_sy) = if content_h <= view_h {
                // Center all tracks inside the timeline viewport when they all fit
                let target_center = tracks_rect.center().y;
                let content_center = (content_top_base + content_bot_base) * 0.5;
                let centered = target_center - content_center;
                (centered, centered)
            } else {
                let max_sy = (ruler_rect.bottom() + top_pad) - content_top_base;
                let min_sy = (tl_rect.bottom() - bot_pad) - content_bot_base;
                (min_sy, max_sy)
            };
            self.scroll_y = self.scroll_y.clamp(min_sy, max_sy);

            if ui.rect_contains_pointer(tl_rect) {
                let anchor_t = ui
                    .ctx()
                    .pointer_hover_pos()
                    .filter(|p| tl_rect.contains(*p))
                    .map(|p| ((p.x - tl_rect.left() - track_left_pad + self.scroll_x) / self.px_per_sec).max(0.0) as f64)
                    .unwrap_or(playhead);

                let pinch = ui.input(|i| i.zoom_delta());
                if (pinch - 1.0).abs() > 0.001 {
                    let old = self.px_per_sec;
                    self.px_per_sec = (self.px_per_sec * pinch).clamp(1.0, 600.0);
                    self.scroll_x = (self.scroll_x + anchor_t as f32 * (self.px_per_sec - old)).max(0.0);
                }

                // Use raw_scroll_delta for 1:1 native macOS trackpad inertia & zero lag on fast swipes
                let scroll_delta = ui.input(|i| i.raw_scroll_delta);
                let mods = ui.input(|i| i.modifiers);
                if mods.command || mods.ctrl {
                    if scroll_delta.y.abs() > 0.1 {
                        let old = self.px_per_sec;
                        let factor = if scroll_delta.y > 0.0 { 1.10 } else { 0.90 };
                        self.px_per_sec = (self.px_per_sec * factor).clamp(1.0, 600.0);
                        self.scroll_x = (self.scroll_x + anchor_t as f32 * (self.px_per_sec - old)).max(0.0);
                    }
                } else {
                    // Two-finger trackpad left/right scrubs the playhead frame-by-frame (live preview + CrownTick haptics);
                    // two-finger up/down pans vertically across stacked video/audio tracks with hard stop points.
                    let (dx, dy) = if mods.shift && scroll_delta.x.abs() < 0.01 {
                        (scroll_delta.y, scroll_delta.x)
                    } else {
                        (scroll_delta.x, scroll_delta.y)
                    };
                    self.scroll_y = (self.scroll_y + dy).clamp(min_sy, max_sy);

                    if dx.abs() > 0.05 {
                        let max_t = project.timeline.total_duration().max(playhead).max(0.1);
                        let dt = -(dx as f64) / (self.px_per_sec as f64).max(1.0);
                        let new_ph = (playhead + dt).clamp(0.0, max_t);
                        let fps = project.timeline.fps.max(1.0);
                        let frame = (new_ph * fps).floor() as i64;
                        if self.last_haptic_frame != Some(frame) {
                            self.last_haptic_frame = Some(frame);
                            haptics::trigger(HapticPattern::CrownTick);
                        }
                        actions.push(TimelineAction::Seek(new_ph));

                        // Keep scrubbed playhead visible inside the timeline viewport
                        let new_ph_x = tl_rect.left() + track_left_pad + (new_ph as f32 * self.px_per_sec) - self.scroll_x;
                        let left_bound = tl_rect.left() + track_left_pad + 24.0;
                        let right_bound = tl_rect.right() - 24.0;
                        if new_ph_x > right_bound {
                            self.scroll_x = (self.scroll_x + (new_ph_x - right_bound)).max(0.0);
                        } else if new_ph_x < left_bound {
                            self.scroll_x = (self.scroll_x - (left_bound - new_ph_x)).max(0.0);
                        }
                    }
                }
            }

            let ruler_painter = ui.painter().with_clip_rect(ruler_rect);
            let tracks_painter = ui.painter().with_clip_rect(tracks_rect);
            let tl_painter = ui.painter().with_clip_rect(tl_rect);

            ruler_painter.rect_filled(ruler_rect, CornerRadius::ZERO, BG_TOOLBAR);

            // Primary Storyline + Stacked Video/Audio Lanes
            let primary_y = base_primary_y + self.scroll_y;
            for lane in (-max_a)..=max_v {
                let ly = primary_y - (lane as f32) * lane_pitch;
                if ly + lane_h < ruler_rect.bottom() || ly > tl_rect.bottom() {
                    continue;
                }
                let lane_rect = Rect::from_min_size(
                    Pos2::new(tl_rect.left(), ly),
                    Vec2::new(tl_rect.width(), lane_h),
                );
                let lane_bg = if lane == 0 {
                    Color32::from_rgb(24, 24, 28)
                } else if lane > 0 {
                    Color32::from_rgb(19, 20, 25)
                } else {
                    Color32::from_rgb(17, 22, 20)
                };
                tracks_painter.rect_filled(lane_rect, CornerRadius::ZERO, lane_bg);
                tracks_painter.line_segment(
                    [Pos2::new(tl_rect.left(), ly + lane_h), Pos2::new(tl_rect.right(), ly + lane_h)],
                    Stroke::new(1.0_f32, Color32::from_rgb(32, 33, 38)),
                );
                let badge_text = if lane == 0 {
                    "Main".to_string()
                } else if lane > 0 {
                    format!("V{}", lane)
                } else {
                    format!("A{}", -lane)
                };
                let badge_col = if lane == 0 {
                    TEXT_SECONDARY
                } else if lane > 0 {
                    FCP_BLUE
                } else {
                    FCP_GREEN
                };
                let badge_rect = Rect::from_min_size(Pos2::new(tl_rect.left(), ly), Vec2::new(34.0, lane_h));
                let badge_vis = badge_rect.intersect(tracks_rect);
                let badge_resp = ui.interact(
                    badge_vis,
                    ui.id().with(("tl_lane_badge", lane)),
                    Sense::click(),
                );
                let badge_bg = if badge_resp.hovered() && lane != 0 {
                    Color32::from_rgb(42, 34, 34)
                } else {
                    Color32::from_rgb(16, 17, 20)
                };
                tracks_painter.rect_filled(badge_rect, CornerRadius::ZERO, badge_bg);
                tracks_painter.text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &badge_text,
                    egui::FontId::monospace(10.0),
                    badge_col,
                );
                if lane != 0 {
                    let badge_resp = badge_resp.on_hover_text(format!(
                        "Right-click to delete track {} (Undo restores it)",
                        badge_text
                    ));
                    badge_resp.context_menu(|ui| {
                        if ui.button(format!("Delete Track {}", badge_text)).clicked() {
                            actions.push(TimelineAction::PushUndo);
                            project.timeline.clips.retain(|c| c.lane != lane);
                            if lane > 0 {
                                for c in &mut project.timeline.clips {
                                    if c.lane > lane {
                                        c.lane -= 1;
                                    }
                                }
                                self.video_lanes = (self.video_lanes - 1).max(0);
                            } else {
                                for c in &mut project.timeline.clips {
                                    if c.lane < lane {
                                        c.lane += 1;
                                    }
                                }
                                self.audio_lanes = (self.audio_lanes - 1).max(0);
                            }
                            if let Some(sel) = self.selected_clip_id {
                                if !project.timeline.clips.iter().any(|c| c.id == sel) {
                                    self.selected_clip_id = None;
                                }
                            }
                            haptics::trigger(HapticPattern::Generic);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("+ Add Video Track").clicked() {
                            self.video_lanes = (self.video_lanes + 1).min(16);
                            ui.close_menu();
                        }
                        if ui.button("+ Add Audio Track").clicked() {
                            self.audio_lanes = (self.audio_lanes + 1).min(16);
                            ui.close_menu();
                        }
                    });
                }
            }

            let pps = self.px_per_sec;
            let sx = self.scroll_x;
            let time_to_x = |t: f64| -> f32 {
                tl_rect.left() + track_left_pad + (t as f32 * pps) - sx
            };
            let x_to_time = |x: f32| -> f64 {
                ((x - tl_rect.left() - track_left_pad + sx) / pps).max(0.0) as f64
            };

            // Draw Ruler Ticks & Timecodes
            let sec_step = if self.px_per_sec > 140.0 {
                1.0
            } else if self.px_per_sec > 55.0 {
                2.0
            } else if self.px_per_sec > 22.0 {
                5.0
            } else if self.px_per_sec > 10.0 {
                10.0
            } else if self.px_per_sec > 4.0 {
                30.0
            } else {
                60.0
            };
            let start_sec = (x_to_time(tl_rect.left()) / sec_step).floor() * sec_step;
            let end_sec = x_to_time(tl_rect.right()) + sec_step;
            let mut t = start_sec.max(0.0);
            while t <= end_sec {
                let x = time_to_x(t);
                if x >= tl_rect.left() && x <= tl_rect.right() {
                    ui.painter().line_segment(
                        [
                            Pos2::new(x, ruler_rect.bottom() - 8.0),
                            Pos2::new(x, ruler_rect.bottom()),
                        ],
                        Stroke::new(1.0, TEXT_MUTED),
                    );
                    ui.painter().text(
                        Pos2::new(x + 3.0, ruler_rect.top() + 4.0),
                        egui::Align2::LEFT_TOP,
                        format_timecode(t, project.timeline.fps),
                        egui::FontId::monospace(10.0),
                        TEXT_SECONDARY,
                    );
                }
                t += sec_step;
            }

            // In / Out Range Highlight on Ruler
            if let (Some(rin), Some(rout)) = (project.timeline.range_in, project.timeline.range_out) {
                if rout > rin {
                    let rx0 = time_to_x(rin).max(tl_rect.left());
                    let rx1 = time_to_x(rout).min(tl_rect.right());
                    if rx1 > rx0 {
                        let r_rect = Rect::from_min_max(
                            Pos2::new(rx0, ruler_rect.bottom() - 5.0),
                            Pos2::new(rx1, ruler_rect.bottom()),
                        );
                        ui.painter().rect_filled(r_rect, CornerRadius::ZERO, FCP_AMBER);
                    }
                }
            }

            // Ruler Click / Drag to Scrub Playhead with Digital Crown frame-by-frame haptics
            let ruler_resp = ui.interact(ruler_rect, ui.id().with("tl_ruler"), Sense::click_and_drag());
            if ruler_resp.clicked() || ruler_resp.dragged() {
                if let Some(pos) = ruler_resp.interact_pointer_pos() {
                    let new_ph = x_to_time(pos.x);
                    let fps = project.timeline.fps.max(1.0);
                    let frame = (new_ph * fps).floor() as i64;
                    if self.last_haptic_frame != Some(frame) {
                        self.last_haptic_frame = Some(frame);
                        haptics::trigger(HapticPattern::CrownTick);
                    }
                    actions.push(TimelineAction::Seek(new_ph));
                }
            }

            // Draw Markers on Ruler
            for m in &project.timeline.markers {
                let mx = time_to_x(m.time);
                if mx >= tl_rect.left() && mx <= tl_rect.right() {
                    let col = match m.kind {
                        MarkerKind::Standard => FCP_BLUE,
                        MarkerKind::ToDo => FCP_RED,
                        MarkerKind::Chapter => FCP_AMBER,
                    };
                    ui.painter().circle_filled(Pos2::new(mx, ruler_rect.bottom() - 4.0), 4.0, col);
                }
            }

            // Draw Connection Stems first (behind clips)
            let clip_lookup = project.timeline.clips.clone();
            for clip in &clip_lookup {
                if clip.lane != 0 {
                    let cx = time_to_x(clip.start + 0.05);
                    let cy = primary_y - (clip.lane as f32) * lane_pitch + lane_h * 0.5;
                    let py = primary_y + lane_h * 0.5;
                    if cx >= tl_rect.left() && cx <= tl_rect.right() {
                        tracks_painter.line_segment(
                            [Pos2::new(cx, cy), Pos2::new(cx, py)],
                            Stroke::new(1.5_f32, Color32::from_rgb(100, 100, 115)),
                        );
                    }
                }
            }

            // Draw All Clips & Handle Per-Clip Interactions
            let clip_count = project.timeline.clips.len();
            let mut blade_target: Option<(usize, f64)> = None;

            for i in 0..clip_count {
                let clip = project.timeline.clips[i].clone();
                let x0 = time_to_x(clip.start);
                let x1 = time_to_x(clip.end());
                if x1 < tl_rect.left() || x0 > tl_rect.right() {
                    continue;
                }
                let y0 = primary_y - (clip.lane as f32) * lane_pitch;
                let c_rect = Rect::from_min_max(
                    Pos2::new(x0.max(tl_rect.left()), y0),
                    Pos2::new(x1.min(tl_rect.right()), y0 + lane_h),
                );
                let c_vis_rect = c_rect.intersect(tracks_rect);
                if c_vis_rect.width() < 2.0 || !c_vis_rect.is_positive() {
                    continue;
                }

                let is_sel = self.selected_clip_id == Some(clip.id);
                let (base_col, header_col) = match clip.kind {
                    ClipKind::Video | ClipKind::Image => (FCP_BLUE_DARK, FCP_BLUE),
                    ClipKind::Audio => (FCP_GREEN_DARK, FCP_GREEN),
                    ClipKind::Title => (FCP_PURPLE_DARK, FCP_PURPLE),
                    ClipKind::Gap => (Color32::from_rgb(40, 40, 44), Color32::from_rgb(65, 65, 72)),
                };
                let alpha_dim = if clip.enabled { 1.0 } else { 0.35 };
                let body_col = base_col.gamma_multiply(alpha_dim);
                let head_col = header_col.gamma_multiply(alpha_dim);

                tracks_painter.rect_filled(c_rect, CornerRadius::same(4), body_col);

                // Filmstrip thumbnails inside Video/Image clips
                if (clip.kind == ClipKind::Video || clip.kind == ClipKind::Image) && clip.enabled {
                    if let Some(aid) = clip.asset_id {
                        if let Some(asset) = project.assets.get(&aid) {
                            if !asset.filmstrip_paths.is_empty() {
                                let thumb_rect = Rect::from_min_max(
                                    Pos2::new(c_rect.left() + 1.0, c_rect.top() + 15.0),
                                    Pos2::new(c_rect.right() - 1.0, c_rect.bottom() - 14.0),
                                );
                                if thumb_rect.height() > 8.0 {
                                    let tile_w = (thumb_rect.height() * 16.0 / 9.0).max(24.0);
                                    let tiles = ((thumb_rect.width() / tile_w).ceil() as usize).max(1);
                                    for t_idx in 0..tiles {
                                        let p_idx = (t_idx * asset.filmstrip_paths.len() / tiles)
                                            .min(asset.filmstrip_paths.len() - 1);
                                        let tx0 = thumb_rect.left() + t_idx as f32 * tile_w;
                                        let tx1 = (tx0 + tile_w).min(thumb_rect.right());
                                        if let Some(tex) =
                                            browser.get_or_load_thumb(ui.ctx(), &asset.filmstrip_paths[p_idx])
                                        {
                                            tracks_painter.image(
                                                tex.id(),
                                                Rect::from_min_max(
                                                    Pos2::new(tx0, thumb_rect.top()),
                                                    Pos2::new(tx1, thumb_rect.bottom()),
                                                ),
                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Audio Waveform Peaks
                if clip.kind == ClipKind::Audio || (clip.kind == ClipKind::Video && !clip.audio_detached) {
                    if let Some(aid) = clip.asset_id {
                        if let Some(asset) = project.assets.get(&aid) {
                            if !asset.waveform_peaks.is_empty() {
                                let wf_top = if clip.kind == ClipKind::Audio {
                                    c_rect.top() + 16.0
                                } else {
                                    c_rect.bottom() - 14.0
                                };
                                let wf_rect = Rect::from_min_max(
                                    Pos2::new(c_rect.left() + 2.0, wf_top),
                                    Pos2::new(c_rect.right() - 2.0, c_rect.bottom() - 2.0),
                                );
                                let gain = clip.audio.linear_gain().clamp(0.0, 2.0);
                                let step_px = 3.0;
                                let bars = ((wf_rect.width() / step_px) as usize).max(1);
                                for b in 0..bars {
                                    let frac = b as f32 / bars as f32;
                                    let p_idx = ((frac * asset.waveform_peaks.len() as f32) as usize)
                                        .min(asset.waveform_peaks.len() - 1);
                                    let amp = (asset.waveform_peaks[p_idx] * gain).clamp(0.0, 1.0);
                                    let bx = wf_rect.left() + b as f32 * step_px;
                                    let bh = (amp * wf_rect.height()).max(1.0);
                                    tracks_painter.line_segment(
                                        [
                                            Pos2::new(bx, wf_rect.bottom()),
                                            Pos2::new(bx, wf_rect.bottom() - bh),
                                        ],
                                        Stroke::new(2.0, FCP_GREEN.gamma_multiply(0.85)),
                                    );
                                }
                            }
                        }
                    }
                }

                // Volume Rubber-Band Line (FCP horizontal gain line)
                if (clip.kind == ClipKind::Audio || (clip.kind == ClipKind::Video && !clip.audio_detached)) && clip.enabled {
                    let wf_top = if clip.kind == ClipKind::Audio { c_rect.top() + 16.0 } else { c_rect.bottom() - 14.0 };
                    let wf_bot = c_rect.bottom() - 2.0;
                    let norm_db = ((clip.audio.volume_db + 60.0) / 72.0).clamp(0.0, 1.0);
                    let vol_y = wf_bot - norm_db * (wf_bot - wf_top);
                    tracks_painter.line_segment(
                        [Pos2::new(c_rect.left() + 2.0, vol_y), Pos2::new(c_rect.right() - 2.0, vol_y)],
                        Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(240, 240, 245, 200)),
                    );
                }

                // Header Bar & Clip Name + Retime Bar
                let header_rect = Rect::from_min_size(c_rect.min, Vec2::new(c_rect.width(), 14.0));
                let is_retimed = (clip.speed - 1.0).abs() > 0.02 || clip.reversed;
                let bar_col = if is_retimed {
                    if clip.speed > 1.0 { FCP_BLUE } else { FCP_AMBER }
                } else {
                    head_col
                };
                tracks_painter.rect_filled(header_rect, CornerRadius::same(3), bar_col);
                if c_rect.width() > 36.0 {
                    let title_str = if is_retimed {
                        format!("{} ({:.0}%{})", clip.name, clip.speed * 100.0, if clip.reversed { " REV" } else { "" })
                    } else {
                        clip.name.clone()
                    };
                    tracks_painter.text(
                        c_rect.min + Vec2::new(5.0, 1.5),
                        egui::Align2::LEFT_TOP,
                        title_str,
                        egui::FontId::proportional(10.0),
                        Color32::WHITE,
                    );
                }

                // Transition Badges
                if clip.transition_in.is_some() {
                    let b_rect = Rect::from_min_size(c_rect.min, Vec2::new(14.0, c_rect.height()));
                    tracks_painter.rect_filled(b_rect, CornerRadius::same(2), Color32::from_white_alpha(70));
                    tracks_painter.text(
                        b_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Tr",
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
                if clip.transition_out.is_some() {
                    let b_rect = Rect::from_min_size(
                        Pos2::new(c_rect.right() - 14.0, c_rect.top()),
                        Vec2::new(14.0, c_rect.height()),
                    );
                    tracks_painter.rect_filled(b_rect, CornerRadius::same(2), Color32::from_white_alpha(70));
                }

                // Keyframe Diamonds
                for kf in &clip.keyframes {
                    let kx = time_to_x(clip.start + kf.time_offset);
                    if kx >= c_rect.left() && kx <= c_rect.right() {
                        tracks_painter.circle_filled(
                            Pos2::new(kx, c_rect.center().y),
                            3.5,
                            FCP_AMBER,
                        );
                    }
                }

                // Clip Interaction
                let c_resp = ui.interact(
                    c_vis_rect,
                    ui.id().with(("tl_clip", clip.id)),
                    Sense::click_and_drag(),
                );

                let edge_zone = (c_rect.width() * 0.25).clamp(4.0, 10.0);
                let hover_pos = ui.ctx().pointer_hover_pos();
                let hover_left = c_resp.hovered()
                    && hover_pos.map(|p| (p.x - x0).abs() <= edge_zone).unwrap_or(false);
                let hover_right = c_resp.hovered()
                    && hover_pos.map(|p| (p.x - x1).abs() <= edge_zone).unwrap_or(false);

                // Selection Border & FCP-style Trim Handles (resize either edge)
                if is_sel {
                    tracks_painter.rect_stroke(
                        c_rect,
                        CornerRadius::same(4),
                        Stroke::new(2.0_f32, FCP_AMBER),
                        egui::StrokeKind::Inside,
                    );
                }
                if self.tool != ToolMode::Blade && (is_sel || hover_left || hover_right) && c_rect.width() >= 14.0 {
                    let handle_h = (c_rect.height() * 0.42).clamp(10.0, 22.0);
                    let hy0 = c_rect.center().y - handle_h * 0.5;
                    let left_col = if hover_left { Color32::WHITE } else { FCP_AMBER };
                    let right_col = if hover_right { Color32::WHITE } else { FCP_AMBER };
                    if is_sel || hover_left {
                        let lr = Rect::from_min_size(Pos2::new(c_rect.left() + 1.0, hy0), Vec2::new(3.5, handle_h));
                        tracks_painter.rect_filled(lr, CornerRadius::same(2), left_col);
                    }
                    if is_sel || hover_right {
                        let rr = Rect::from_min_size(Pos2::new(c_rect.right() - 4.5, hy0), Vec2::new(3.5, handle_h));
                        tracks_painter.rect_filled(rr, CornerRadius::same(2), right_col);
                    }
                }
                if self.tool != ToolMode::Blade && (hover_left || hover_right) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }

                if self.tool == ToolMode::Blade {
                    if c_resp.hovered() {
                        if let Some(pos) = ui.ctx().pointer_hover_pos() {
                            if ui.input(|i| i.modifiers.shift) {
                                actions.push(TimelineAction::Seek(x_to_time(pos.x)));
                            }
                            tracks_painter.line_segment(
                                [Pos2::new(pos.x, c_rect.top()), Pos2::new(pos.x, c_rect.bottom())],
                                Stroke::new(2.0, FCP_AMBER),
                            );
                        }
                    }
                    if c_resp.clicked() {
                        if let Some(pos) = c_resp.interact_pointer_pos() {
                            blade_target = Some((i, x_to_time(pos.x)));
                        }
                    }
                } else {
                    // Accept Effect / Transition drop directly onto this clip
                    if let Some(payload) = c_resp.dnd_release_payload::<BrowserDragPayload>() {
                        match (*payload).clone() {
                            BrowserDragPayload::Effect(eff) => {
                                actions.push(TimelineAction::PushUndo);
                                if let Some(target) = project.timeline.clips.iter_mut().find(|c| c.id == clip.id) {
                                    if eff == EffectType::Keyer {
                                        target.keyer.enabled = true;
                                    }
                                    target.effects.push(EffectInstance::new(eff));
                                }
                                self.selected_clip_id = Some(clip.id);
                            }
                            BrowserDragPayload::Transition(tr) => {
                                actions.push(TimelineAction::PushUndo);
                                if let Some(target) = project.timeline.clips.iter_mut().find(|c| c.id == clip.id) {
                                    target.transition_in = Some(TransitionInstance { kind: tr, duration: default_transition_secs });
                                    target.transition_out = Some(TransitionInstance { kind: tr, duration: default_transition_secs });
                                }
                                self.selected_clip_id = Some(clip.id);
                            }
                            _ => {}
                        }
                    }

                    if c_resp.clicked() {
                        self.selected_clip_id = Some(clip.id);
                    }

                    // Edge detection for trimming vs moving
                    if c_resp.drag_started() {
                        self.selected_clip_id = Some(clip.id);
                        if let Some(pos) = c_resp.interact_pointer_pos() {
                            let edge_zone = (c_rect.width() * 0.25).clamp(4.0, 10.0);
                            let near_left = (pos.x - x0).abs() <= edge_zone;
                            let near_right = (pos.x - x1).abs() <= edge_zone;
                            self.drag_state = Some(if near_left {
                                DragOp::TrimLeft {
                                    clip_id: clip.id,
                                    orig_start: clip.start,
                                    orig_dur: clip.duration,
                                    orig_src_in: clip.source_in,
                                    accum_dx: 0.0,
                                    undo_pushed: false,
                                }
                            } else if near_right {
                                DragOp::TrimRight {
                                    clip_id: clip.id,
                                    orig_dur: clip.duration,
                                    accum_dx: 0.0,
                                    undo_pushed: false,
                                }
                            } else {
                                DragOp::MoveClip {
                                    clip_id: clip.id,
                                    orig_start: clip.start,
                                    orig_lane: clip.lane,
                                    accum_dx: 0.0,
                                    accum_dy: 0.0,
                                    undo_pushed: false,
                                }
                            });
                        }
                    }
                }

                c_resp.context_menu(|ui| {
                    if ui.button("Blade / Cut at Playhead (Cmd+B)").clicked() {
                        haptics::trigger(HapticPattern::Generic);
                        actions.push(TimelineAction::BladeAtPlayhead);
                        ui.close_menu();
                    }
                    if clip.kind == ClipKind::Video && !clip.audio_detached {
                        if ui.button("Vol Split / Detach Audio (Cmd+Shift+S)").clicked() {
                            haptics::trigger(HapticPattern::Generic);
                            actions.push(TimelineAction::DetachAudio(clip.id));
                            ui.close_menu();
                        }
                    }
                    if ui.button("Up Move Up a Track").clicked() {
                        actions.push(TimelineAction::PushUndo);
                        if let Some(target) = project.timeline.clips.iter_mut().find(|c| c.id == clip.id) {
                            target.lane = (target.lane + 1).min(16);
                            if target.lane > self.video_lanes {
                                self.video_lanes = target.lane;
                            }
                        }
                        haptics::trigger(HapticPattern::Alignment);
                        ui.close_menu();
                    }
                    if ui.button("Down Move Down a Track").clicked() {
                        actions.push(TimelineAction::PushUndo);
                        if let Some(target) = project.timeline.clips.iter_mut().find(|c| c.id == clip.id) {
                            target.lane = (target.lane - 1).max(-16);
                            if -target.lane > self.audio_lanes {
                                self.audio_lanes = -target.lane;
                            }
                        }
                        haptics::trigger(HapticPattern::Alignment);
                        ui.close_menu();
                    }
                    if clip.kind == ClipKind::Video || clip.kind == ClipKind::Audio {
                        let mute_label = if clip.audio.muted {
                            "Vol Unmute Audio"
                        } else {
                            "Mute Mute Audio"
                        };
                        if ui.button(mute_label).clicked() {
                            haptics::trigger(HapticPattern::Generic);
                            actions.push(TimelineAction::PushUndo);
                            if let Some(target) = project.timeline.clips.iter_mut().find(|c| c.id == clip.id) {
                                target.audio.muted = !target.audio.muted;
                            }
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Del Delete (Ripple) [Backspace]").clicked() {
                        actions.push(TimelineAction::DeleteClip(clip.id, false));
                        ui.close_menu();
                    }
                    if clip.lane == 0 && clip.kind != ClipKind::Gap {
                        if ui.button("Delete & Leave Gap [Shift+Backspace]").clicked() {
                            actions.push(TimelineAction::DeleteClip(clip.id, true));
                            ui.close_menu();
                        }
                    }
                });
            }

            // Execute Blade click
            if let Some((idx, cut_t)) = blade_target {
                haptics::trigger(HapticPattern::Generic);
                actions.push(TimelineAction::PushUndo);
                project.timeline.blade_clip(idx, cut_t);
            }

            // Execute active Drag Operation
            if let Some(mut op) = self.drag_state.take() {
                let dragging = ui.input(|i| i.pointer.primary_down());
                let delta = ui.input(|i| i.pointer.delta());
                if dragging {
                    match &mut op {
                        DragOp::MoveClip {
                            clip_id,
                            orig_start,
                            orig_lane,
                            accum_dx,
                            accum_dy,
                            undo_pushed,
                        } => {
                            *accum_dx += delta.x;
                            *accum_dy += delta.y;
                            if !*undo_pushed && (accum_dx.abs() > 2.0 || accum_dy.abs() > 2.0) {
                                actions.push(TimelineAction::PushUndo);
                                *undo_pushed = true;
                            }
                            let dt = *accum_dx as f64 / self.px_per_sec as f64;
                            let mut new_start = (*orig_start + dt).max(0.0);
                            let lane_shift = (*accum_dy / (lane_h + 6.0)).round() as i32;
                            let new_lane = (*orig_lane - lane_shift).clamp(-16, 16);
                            if new_lane > self.video_lanes {
                                self.video_lanes = new_lane;
                            }
                            if -new_lane > self.audio_lanes {
                                self.audio_lanes = -new_lane;
                            }
                            if self.last_drag_lane != Some(new_lane) {
                                if self.last_drag_lane.is_some() {
                                    haptics::trigger(HapticPattern::Alignment);
                                }
                                self.last_drag_lane = Some(new_lane);
                            }
                            let mut snapped_to: Option<f64> = None;
                            if self.snapping {
                                let thresh_t = (snap_px as f64) / (self.px_per_sec as f64).max(1.0);
                                let mut best_dist = thresh_t;
                                if (new_start - playhead).abs() < best_dist {
                                    best_dist = (new_start - playhead).abs();
                                    snapped_to = Some(playhead);
                                }
                                for other in &project.timeline.clips {
                                    if other.id == *clip_id {
                                        continue;
                                    }
                                    for edge in [other.start, other.end()] {
                                        let d = (new_start - edge).abs();
                                        if d < best_dist {
                                            best_dist = d;
                                            snapped_to = Some(edge);
                                        }
                                    }
                                }
                                for m in &project.timeline.markers {
                                    let d = (new_start - m.time).abs();
                                    if d < best_dist {
                                        best_dist = d;
                                        snapped_to = Some(m.time);
                                    }
                                }
                                if let Some(st) = snapped_to {
                                    new_start = st;
                                    let sx_snap = time_to_x(st);
                                    tracks_painter.line_segment(
                                        [Pos2::new(sx_snap, ruler_rect.bottom()), Pos2::new(sx_snap, tl_rect.bottom())],
                                        Stroke::new(1.5_f32, FCP_AMBER),
                                    );
                                }
                            }
                            if snapped_to != self.last_snap_time {
                                if snapped_to.is_some() {
                                    haptics::trigger(HapticPattern::Alignment);
                                }
                                self.last_snap_time = snapped_to;
                            }
                            let parent_id = if new_lane != 0 {
                                project.timeline.find_primary_at(new_start)
                            } else {
                                None
                            };
                            if let Some(c) = project.timeline.clips.iter_mut().find(|c| c.id == *clip_id) {
                                c.start = new_start;
                                c.lane = new_lane;
                                c.parent_id = parent_id;
                            }
                        }
                        DragOp::TrimLeft {
                            clip_id,
                            orig_start,
                            orig_dur,
                            orig_src_in,
                            accum_dx,
                            undo_pushed,
                        } => {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            *accum_dx += delta.x;
                            if !*undo_pushed && accum_dx.abs() > 2.0 {
                                actions.push(TimelineAction::PushUndo);
                                *undo_pushed = true;
                            }
                            let fps = project.timeline.fps.max(1.0);
                            let min_dur = (1.0 / fps).max(0.04);
                            let raw_dt = *accum_dx as f64 / self.px_per_sec as f64;
                            let mut new_start = (*orig_start + raw_dt).clamp(0.0, (*orig_start + *orig_dur - min_dur).max(0.0));
                            if self.snapping {
                                let thresh_t = (snap_px as f64) / (self.px_per_sec as f64).max(1.0);
                                if (new_start - playhead).abs() < thresh_t {
                                    new_start = playhead.clamp(0.0, (*orig_start + *orig_dur - min_dur).max(0.0));
                                }
                            }
                            let actual_dt = new_start - *orig_start;
                            let new_dur = (*orig_dur - actual_dt).max(min_dur);
                            if self.snapping && (new_start - playhead).abs() < 0.001 {
                                if self.last_snap_time != Some(playhead) {
                                    self.last_snap_time = Some(playhead);
                                    haptics::trigger(HapticPattern::Alignment);
                                }
                            } else {
                                self.last_snap_time = None;
                            }
                            if let Some(c) = project.timeline.clips.iter_mut().find(|c| c.id == *clip_id) {
                                c.start = new_start;
                                c.duration = new_dur;
                                c.source_in = (*orig_src_in + actual_dt * c.speed as f64).max(0.0);
                                let tx = time_to_x(new_start);
                                tracks_painter.text(
                                    Pos2::new(tx + 4.0, (primary_y - (c.lane as f32) * lane_pitch - 14.0).max(ruler_rect.bottom() + 2.0)),
                                    egui::Align2::LEFT_TOP,
                                    format!("{} ({:+.2}s)", format_timecode(new_dur, fps), new_dur - *orig_dur),
                                    egui::FontId::monospace(10.0),
                                    FCP_AMBER,
                                );
                            }
                        }
                        DragOp::TrimRight {
                            clip_id,
                            orig_dur,
                            accum_dx,
                            undo_pushed,
                        } => {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            *accum_dx += delta.x;
                            if !*undo_pushed && accum_dx.abs() > 2.0 {
                                actions.push(TimelineAction::PushUndo);
                                *undo_pushed = true;
                            }
                            let fps = project.timeline.fps.max(1.0);
                            let min_dur = (1.0 / fps).max(0.04);
                            let raw_dt = *accum_dx as f64 / self.px_per_sec as f64;
                            let mut new_dur = (*orig_dur + raw_dt).max(min_dur);
                            let clip_start = project.timeline.clips.iter().find(|c| c.id == *clip_id).map(|c| c.start).unwrap_or(0.0);
                            if self.snapping {
                                let thresh_t = (snap_px as f64) / (self.px_per_sec as f64).max(1.0);
                                let new_end = clip_start + new_dur;
                                if (new_end - playhead).abs() < thresh_t && playhead > clip_start + min_dur {
                                    new_dur = playhead - clip_start;
                                }
                            }
                            if self.snapping && ((clip_start + new_dur) - playhead).abs() < 0.001 {
                                if self.last_snap_time != Some(playhead) {
                                    self.last_snap_time = Some(playhead);
                                    haptics::trigger(HapticPattern::Alignment);
                                }
                            } else {
                                self.last_snap_time = None;
                            }
                            if let Some(c) = project.timeline.clips.iter_mut().find(|c| c.id == *clip_id) {
                                c.duration = new_dur;
                                let tx = time_to_x(c.end());
                                tracks_painter.text(
                                    Pos2::new(tx - 4.0, (primary_y - (c.lane as f32) * lane_pitch - 14.0).max(ruler_rect.bottom() + 2.0)),
                                    egui::Align2::RIGHT_TOP,
                                    format!("{} ({:+.2}s)", format_timecode(new_dur, fps), new_dur - *orig_dur),
                                    egui::FontId::monospace(10.0),
                                    FCP_AMBER,
                                );
                            }
                        }
                    }
                    self.drag_state = Some(op);
                } else {
                    self.last_snap_time = None;
                    // Drag finished: magnetic repack if Select/Trim tool!
                    if self.tool != ToolMode::Position {
                        project.timeline.ripple_repack();
                    }
                }
            }

            // Hand / Zoom tool on empty timeline background
            if tl_resp.dragged() && self.tool == ToolMode::Hand && self.drag_state.is_none() {
                self.scroll_x = (self.scroll_x - tl_resp.drag_delta().x).max(0.0);
            }
            if tl_resp.clicked() && self.tool == ToolMode::Zoom {
                let shift = ui.input(|i| i.modifiers.shift);
                let factor = if shift { 0.75 } else { 1.35 };
                self.px_per_sec = (self.px_per_sec * factor).clamp(1.0, 600.0);
            }

            // Accept Media / Title drops onto the Timeline canvas
            if let Some(payload) = tl_resp.dnd_release_payload::<BrowserDragPayload>() {
                if let Some(drop_pos) = ui.ctx().pointer_interact_pos() {
                    let drop_t = x_to_time(drop_pos.x);
                    let in_primary = drop_pos.y >= primary_y && drop_pos.y <= primary_y + lane_h;
                    match (*payload).clone() {
                        BrowserDragPayload::MediaAsset(aid) => {
                            if let Some(asset) = project.assets.get(&aid).cloned() {
                                actions.push(TimelineAction::PushUndo);
                                let cid = if in_primary {
                                    project.timeline.insert_at(&asset, drop_t)
                                } else {
                                    project.timeline.connect_at(&asset, drop_t)
                                };
                                self.selected_clip_id = Some(cid);
                            }
                        }
                        BrowserDragPayload::Title(style) => {
                            actions.push(TimelineAction::PushUndo);
                            let lane = project.timeline.next_available_lane(drop_t, drop_t + 4.0, true);
                            let parent = project.timeline.find_primary_at(drop_t);
                            let tclip = TimelineClip::new_title(style, drop_t, lane, parent);
                            let tid = tclip.id;
                            project.timeline.clips.push(tclip);
                            self.selected_clip_id = Some(tid);
                        }
                        _ => {}
                    }
                }
            }

            // Skimmer Line
            if self.skimming && tl_resp.hovered() && !is_playing {
                if let Some(pos) = ui.ctx().pointer_hover_pos() {
                    if tracks_rect.contains(pos) {
                        tracks_painter.line_segment(
                            [Pos2::new(pos.x, ruler_rect.bottom()), Pos2::new(pos.x, tl_rect.bottom())],
                            Stroke::new(1.0_f32, FCP_RED.gamma_multiply(0.6)),
                        );
                    }
                }
            }

            // Playhead Line + Grabbable Handle (Click & Drag anywhere on line with Digital Crown frame haptics)
            let ph_x = tl_rect.left() + track_left_pad + (playhead as f32 * self.px_per_sec) - self.scroll_x;
            if ph_x >= tl_rect.left() - 8.0 && ph_x <= tl_rect.right() + 8.0 {
                let ph_hit_rect = Rect::from_min_max(
                    Pos2::new(ph_x - 7.0, ruler_rect.top()),
                    Pos2::new(ph_x + 7.0, tl_rect.bottom()),
                );
                let ph_resp = ui.interact(ph_hit_rect, ui.id().with("tl_playhead_drag"), Sense::click_and_drag());
                if ph_resp.hovered() || ph_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if ph_resp.dragged() {
                    if let Some(pos) = ph_resp.interact_pointer_pos() {
                        let new_ph = x_to_time(pos.x);
                        let fps = project.timeline.fps.max(1.0);
                        let frame = (new_ph * fps).floor() as i64;
                        if self.last_haptic_frame != Some(frame) {
                            self.last_haptic_frame = Some(frame);
                            haptics::trigger(HapticPattern::CrownTick);
                        }
                        actions.push(TimelineAction::Seek(new_ph));
                    }
                } else if !ruler_resp.dragged() && ui.input(|i| i.raw_scroll_delta.x.abs() < 0.05) {
                    self.last_haptic_frame = None;
                }
                ph_resp.context_menu(|ui| {
                    if ui.button("Blade / Cut at Playhead (Cmd+B)").clicked() {
                        haptics::trigger(HapticPattern::Generic);
                        actions.push(TimelineAction::BladeAtPlayhead);
                        ui.close_menu();
                    }
                    if ui.button("Blade All Tracks at Playhead (Cmd+Shift+B)").clicked() {
                        haptics::trigger(HapticPattern::Generic);
                        actions.push(TimelineAction::PushUndo);
                        project.timeline.blade_all_at_playhead(playhead);
                        ui.close_menu();
                    }
                    if ui.button("M Add Marker at Playhead (M)").clicked() {
                        actions.push(TimelineAction::AddMarker(playhead));
                        ui.close_menu();
                    }
                });
                let active_drag = ph_resp.hovered() || ph_resp.dragged();
                let line_col = if active_drag { FCP_AMBER } else { Color32::WHITE };
                tl_painter.line_segment(
                    [Pos2::new(ph_x, ruler_rect.top()), Pos2::new(ph_x, tl_rect.bottom())],
                    Stroke::new(if active_drag { 2.5_f32 } else { 2.0_f32 }, line_col),
                );
                // Playhead triangle cap
                tl_painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(ph_x - 7.0, ruler_rect.top()),
                        Pos2::new(ph_x + 7.0, ruler_rect.top()),
                        Pos2::new(ph_x, ruler_rect.top() + 11.0),
                    ],
                    if active_drag { FCP_AMBER } else { FCP_RED },
                    Stroke::NONE,
                ));
                if active_drag {
                    let fps = project.timeline.fps.max(1.0);
                    let frame_num = (playhead * fps).floor() as i64;
                    tl_painter.text(
                        Pos2::new(ph_x + 9.0, ruler_rect.bottom() + 4.0),
                        egui::Align2::LEFT_TOP,
                        format!("{} • f{}", format_timecode(playhead, fps), frame_num),
                        egui::FontId::monospace(10.0),
                        FCP_AMBER,
                    );
                }
            }
            }
        });

        actions
    }
}
