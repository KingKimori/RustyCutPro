use crate::model::{
    format_timecode, BrowserTab, ClipRating, EffectType, MediaKind, Project, TimelineClip,
    TitleStyle, TransitionType,
};
use crate::ui::theme::*;
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum BrowserDragPayload {
    MediaAsset(Uuid),
    Title(TitleStyle),
    Effect(EffectType),
    Transition(TransitionType),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartFilter {
    All,
    Video,
    Audio,
    Stills,
    Favorites,
}

pub enum BrowserAction {
    ImportMedia,
    OpenLibrary,
    AppendClip(Uuid),
    InsertClip(Uuid),
    ConnectClip(Uuid),
    OverwriteClip(Uuid),
    AddTitle(TitleStyle),
    AddEffectToSelected(EffectType),
    AddTransitionToSelected(TransitionType),
    SkimAsset(Option<(Uuid, f64)>),
}

pub struct BrowserState {
    pub active_tab: BrowserTab,
    pub library_open: bool,
    pub selected_event_idx: usize,
    pub smart_filter: SmartFilter,
    pub search_query: String,
    pub selected_asset_id: Option<Uuid>,
    pub list_view: bool,
    pub thumb_textures: HashMap<PathBuf, TextureHandle>,
}

impl Default for BrowserState {
    fn default() -> Self {
        Self {
            active_tab: BrowserTab::Libraries,
            library_open: false,
            selected_event_idx: 0,
            smart_filter: SmartFilter::All,
            search_query: String::new(),
            selected_asset_id: None,
            list_view: false,
            thumb_textures: HashMap::new(),
        }
    }
}

impl BrowserState {
    pub fn get_or_load_thumb(
        &mut self,
        ctx: &egui::Context,
        path: &PathBuf,
    ) -> Option<TextureHandle> {
        if let Some(tex) = self.thumb_textures.get(path) {
            return Some(tex.clone());
        }
        if !path.exists() {
            return None;
        }
        if let Ok(img) = image::open(path) {
            let resized = img.thumbnail(160, 90);
            let rgba = resized.to_rgba8();
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            );
            let tex = ctx.load_texture(
                path.to_string_lossy().to_string(),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            self.thumb_textures.insert(path.clone(), tex.clone());
            return Some(tex);
        }
        None
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        selected_timeline_clip: Option<Uuid>,
        playhead: f64,
    ) -> Vec<BrowserAction> {
        let mut actions = Vec::new();
        let mut skimmed_now: Option<(Uuid, f64)> = None;

        // Top Browser Icon Strip (Libraries | Photos/Audio | Titles & Generators | Effects | Transitions)
        ui.horizontal(|ui| {
            let lib_sel = self.active_tab == BrowserTab::Libraries && self.smart_filter != SmartFilter::Audio;
            if apple_icon_button(ui, "br_lib", AppleIcon::Libraries, lib_sel, "Libraries & Media").clicked() {
                self.active_tab = BrowserTab::Libraries;
                if self.smart_filter == SmartFilter::Audio {
                    self.smart_filter = SmartFilter::All;
                }
            }
            let aud_sel = self.active_tab == BrowserTab::Libraries && self.smart_filter == SmartFilter::Audio;
            if apple_icon_button(ui, "br_aud", AppleIcon::Music, aud_sel, "Audio & Music").clicked() {
                self.active_tab = BrowserTab::Libraries;
                self.smart_filter = SmartFilter::Audio;
            }
            if apple_icon_button(ui, "br_title", AppleIcon::TitleIcon, self.active_tab == BrowserTab::Titles, "Titles & Generators").clicked() {
                self.active_tab = BrowserTab::Titles;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if apple_icon_button(ui, "br_trans", AppleIcon::Transitions, self.active_tab == BrowserTab::Transitions, "Transitions").clicked() {
                    self.active_tab = BrowserTab::Transitions;
                }
                if apple_icon_button(ui, "br_eff", AppleIcon::Effects, self.active_tab == BrowserTab::Effects, "Video Effects (Green Screen Keyer)").clicked() {
                    self.active_tab = BrowserTab::Effects;
                }
            });
        });
        ui.separator();

        match self.active_tab {
            BrowserTab::Libraries => {
                if !self.library_open && project.assets.is_empty() {
                    ui.columns(2, |cols| {
                        // Left sub-column: Indigo Create Library card matching Apple FCP
                        let card_avail = cols[0].available_size();
                        let card_h = (card_avail.y - 12.0).max(210.0);
                        let (card_rect, _) = cols[0].allocate_exact_size(
                            Vec2::new((card_avail.x - 4.0).max(120.0), card_h),
                            Sense::hover(),
                        );
                        cols[0].painter().rect_filled(
                            card_rect,
                            CornerRadius::same(6),
                            FCP_CARD_INDIGO,
                        );
                        let mut child_ui = cols[0].new_child(
                            egui::UiBuilder::new().max_rect(card_rect.shrink(10.0)),
                        );
                        child_ui.vertical_centered(|ui| {
                            ui.add_space((card_h * 0.18).max(18.0));
                            let (btn_rect, btn_resp) = ui
                                .allocate_exact_size(Vec2::splat(44.0), Sense::click());
                            let btn_resp = btn_resp.on_hover_text("Create a new Library to store media, events, and projects");
                            ui.painter().circle_filled(
                                btn_rect.center(),
                                21.0,
                                FCP_BLUE,
                            );
                            ui.painter().text(
                                btn_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "+",
                                egui::FontId::proportional(28.0),
                                Color32::WHITE,
                            );
                            if btn_resp.clicked() {
                                self.library_open = true;
                            }
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new("Create Library")
                                    .strong()
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "Libraries hold all of your\nmedia, events, and projects.",
                                )
                                .size(11.0)
                                .color(TEXT_SECONDARY),
                            );
                            ui.add_space(12.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Open Library")
                                            .size(12.0)
                                            .color(FCP_BLUE),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Open an existing Rusty Cut Pro library or project")
                                .clicked()
                            {
                                actions.push(BrowserAction::OpenLibrary);
                            }
                        });

                        // Right sub-column: No Media empty state
                        let r_avail = cols[1].available_size();
                        cols[1].vertical_centered(|ui| {
                            ui.add_space((r_avail.y * 0.24).max(32.0));
                            let (icon_rect, icon_resp) = ui
                                .allocate_exact_size(Vec2::splat(44.0), Sense::click());
                            let icon_resp = icon_resp.on_hover_text("Import video, audio, or image files (Cmd+I)");
                            ui.painter().circle_filled(
                                icon_rect.center(),
                                21.0,
                                FCP_EMPTY_CIRCLE_BG,
                            );
                            ui.painter().text(
                                icon_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "v",
                                egui::FontId::proportional(20.0),
                                FCP_EMPTY_CIRCLE_FG,
                            );
                            if icon_resp.clicked() {
                                self.library_open = true;
                                actions.push(BrowserAction::ImportMedia);
                            }
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new("No Media")
                                    .strong()
                                    .size(13.0)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "Create or open a Library\nbefore importing media.",
                                )
                                .size(11.0)
                                .color(TEXT_MUTED),
                            );
                        });
                    });
                } else {
                // Split sidebar (Events / Smart Collections) + Clip Grid
                ui.columns(2, |cols| {
                    // Left sub-column: Library & Events tree (narrower feel via scroll)
                    cols[0].vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Lib {}", project.library_name))
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        for (idx, ev) in project.events.iter().enumerate() {
                            let is_sel = self.selected_event_idx == idx;
                            if ui
                                .selectable_label(is_sel, format!("★ {}", ev.name))
                                .clicked()
                            {
                                self.selected_event_idx = idx;
                            }
                        }
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("SMART COLLECTIONS")
                                .size(10.0)
                                .color(TEXT_MUTED),
                        );
                        for (f, label) in [
                            (SmartFilter::All, "All Clips"),
                            (SmartFilter::Video, "Video Only"),
                            (SmartFilter::Audio, "Audio Only"),
                            (SmartFilter::Stills, "Stills"),
                            (SmartFilter::Favorites, "Favorites (F)"),
                        ] {
                            if ui
                                .selectable_label(self.smart_filter == f, label)
                                .clicked()
                            {
                                self.smart_filter = f;
                            }
                        }

                        ui.add_space(10.0);
                        if ui
                            .button("v Import Media…")
                            .on_hover_text("Import video, audio, or image files from your computer (Cmd+I)")
                            .clicked()
                        {
                            actions.push(BrowserAction::ImportMedia);
                        }
                    });

                    // Right sub-column: Search, View Toggle, Filmstrip/List Browser
                    cols[1].vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search_query)
                                    .hint_text("Filter clips…")
                                    .desired_width(110.0),
                            );
                            if apple_icon_button(ui, "br_film", AppleIcon::Filmstrip, !self.list_view, "Filmstrip View").clicked() {
                                self.list_view = false;
                            }
                            if apple_icon_button(ui, "br_list", AppleIcon::List, self.list_view, "List View").clicked() {
                                self.list_view = true;
                            }
                        });

                        // Quick Edit Buttons (E, W, Q, D)
                        if let Some(sel_id) = self.selected_asset_id {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("E Append")
                                    .on_hover_text("Append to Primary Storyline (E)")
                                    .clicked()
                                {
                                    actions.push(BrowserAction::AppendClip(sel_id));
                                }
                                if ui
                                    .small_button("W Insert")
                                    .on_hover_text("Insert at Playhead (W)")
                                    .clicked()
                                {
                                    actions.push(BrowserAction::InsertClip(sel_id));
                                }
                                if ui
                                    .small_button("Q Connect")
                                    .on_hover_text("Connect Above/Below Storyline (Q)")
                                    .clicked()
                                {
                                    actions.push(BrowserAction::ConnectClip(sel_id));
                                }
                            });
                        }

                        ui.separator();

                        let event_assets: Vec<Uuid> = project
                            .events
                            .get(self.selected_event_idx)
                            .map(|e| e.asset_ids.clone())
                            .unwrap_or_default();

                        let q = self.search_query.to_lowercase();
                        let filtered_ids: Vec<Uuid> = event_assets
                            .into_iter()
                            .filter(|id| {
                                if let Some(a) = project.assets.get(id) {
                                    if !q.is_empty() && !a.name.to_lowercase().contains(&q) {
                                        return false;
                                    }
                                    match self.smart_filter {
                                        SmartFilter::All => true,
                                        SmartFilter::Video => a.kind == MediaKind::Video,
                                        SmartFilter::Audio => a.kind == MediaKind::Audio,
                                        SmartFilter::Stills => a.kind == MediaKind::Image,
                                        SmartFilter::Favorites => a.rating == ClipRating::Favorite,
                                    }
                                } else {
                                    false
                                }
                            })
                            .collect();

                        if filtered_ids.is_empty() {
                            ui.add_space(24.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("No media in this Event")
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(6.0);
                                if ui
                                    .button("Import Media (Cmd+I)")
                                    .on_hover_text("Import video, audio, or image files from your computer")
                                    .clicked()
                                {
                                    actions.push(BrowserAction::ImportMedia);
                                }
                            });
                        } else {
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for aid in filtered_ids {
                                    let Some(asset) = project.assets.get(&aid).cloned() else {
                                        continue;
                                    };
                                    let is_sel = self.selected_asset_id == Some(aid);

                                    if self.list_view {
                                        let label = format!(
                                            "{}  •  {}",
                                            asset.name,
                                            format_timecode(asset.duration, asset.fps)
                                        );
                                        let resp = ui.selectable_label(is_sel, label);
                                        if resp.clicked() {
                                            self.selected_asset_id = Some(aid);
                                        }
                                        if resp.double_clicked() {
                                            actions.push(BrowserAction::AppendClip(aid));
                                        }
                                    } else {
                                        // Filmstrip Card
                                        let card_w = ui.available_width() - 6.0;
                                        let card_h = 68.0;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(card_w, card_h),
                                            Sense::click_and_drag(),
                                        );

                                        if resp.clicked() {
                                            self.selected_asset_id = Some(aid);
                                        }
                                        if resp.double_clicked() {
                                            actions.push(BrowserAction::AppendClip(aid));
                                        }
                                        if resp.drag_started() {
                                            self.selected_asset_id = Some(aid);
                                            resp.dnd_set_drag_payload(BrowserDragPayload::MediaAsset(aid));
                                        }

                                        let bg = if is_sel {
                                            FCP_BLUE_DARK
                                        } else {
                                            BG_WELL
                                        };
                                        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);

                                        // Filmstrip thumbnails or Audio waveform
                                        let strip_rect = Rect::from_min_max(
                                            rect.min + Vec2::new(2.0, 18.0),
                                            rect.max - Vec2::new(2.0, 2.0),
                                        );

                                        if asset.kind == MediaKind::Audio {
                                            ui.painter().rect_filled(
                                                strip_rect,
                                                CornerRadius::same(2),
                                                FCP_GREEN_DARK,
                                            );
                                            if !asset.waveform_peaks.is_empty() {
                                                let n = asset.waveform_peaks.len();
                                                let mid_y = strip_rect.center().y;
                                                let half_h = strip_rect.height() * 0.44;
                                                for (i, &pk) in asset.waveform_peaks.iter().enumerate() {
                                                    let x = strip_rect.left()
                                                        + (i as f32 / n as f32) * strip_rect.width();
                                                    let h = (pk * half_h).max(1.0);
                                                    ui.painter().line_segment(
                                                        [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                                                        Stroke::new(1.5, FCP_GREEN),
                                                    );
                                                }
                                            }
                                        } else if !asset.filmstrip_paths.is_empty() {
                                            let count = asset.filmstrip_paths.len();
                                            let tile_w = strip_rect.width() / count as f32;
                                            for (i, p) in asset.filmstrip_paths.iter().enumerate() {
                                                let tile_rect = Rect::from_min_size(
                                                    Pos2::new(
                                                        strip_rect.left() + i as f32 * tile_w,
                                                        strip_rect.top(),
                                                    ),
                                                    Vec2::new(tile_w, strip_rect.height()),
                                                );
                                                if let Some(tex) = self.get_or_load_thumb(ui.ctx(), p) {
                                                    ui.painter().image(
                                                        tex.id(),
                                                        tile_rect,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                }
                                            }
                                        }

                                        // Rating bar (Favorite = green, Rejected = red)
                                        match asset.rating {
                                            ClipRating::Favorite => {
                                                ui.painter().line_segment(
                                                    [
                                                        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                                                        Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                                                    ],
                                                    Stroke::new(3.0, FCP_GREEN),
                                                );
                                            }
                                            ClipRating::Rejected => {
                                                ui.painter().line_segment(
                                                    [
                                                        Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                                                        Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                                                    ],
                                                    Stroke::new(3.0, FCP_RED),
                                                );
                                            }
                                            ClipRating::None => {}
                                        }

                                        // Skimmer line on hover
                                        if resp.hovered() {
                                            if let Some(pos) = ui.ctx().pointer_hover_pos() {
                                                if strip_rect.contains(pos) {
                                                    let frac = ((pos.x - strip_rect.left())
                                                        / strip_rect.width().max(1.0))
                                                    .clamp(0.0, 1.0);
                                                    let skim_t = frac as f64 * asset.duration;
                                                    skimmed_now = Some((aid, skim_t));
                                                    ui.painter().line_segment(
                                                        [
                                                            Pos2::new(pos.x, strip_rect.top()),
                                                            Pos2::new(pos.x, strip_rect.bottom()),
                                                        ],
                                                        Stroke::new(1.5, FCP_RED),
                                                    );
                                                }
                                            }
                                        }

                                        // Clip name & duration header
                                        ui.painter().text(
                                            rect.min + Vec2::new(6.0, 4.0),
                                            egui::Align2::LEFT_TOP,
                                            &asset.name,
                                            egui::FontId::proportional(11.0),
                                            TEXT_PRIMARY,
                                        );
                                        ui.painter().text(
                                            Pos2::new(rect.right() - 6.0, rect.top() + 4.0),
                                            egui::Align2::RIGHT_TOP,
                                            format_timecode(asset.duration, asset.fps),
                                            egui::FontId::monospace(10.0),
                                            TEXT_SECONDARY,
                                        );

                                        if is_sel {
                                            ui.painter().rect_stroke(
                                                rect,
                                                CornerRadius::same(4),
                                                Stroke::new(1.5, FCP_AMBER),
                                                egui::StrokeKind::Inside,
                                            );
                                        }

                                        resp.context_menu(|ui| {
                                            if ui.button("Append to Storyline (E)").clicked() {
                                                actions.push(BrowserAction::AppendClip(aid));
                                                ui.close_menu();
                                            }
                                            if ui.button("Insert at Playhead (W)").clicked() {
                                                actions.push(BrowserAction::InsertClip(aid));
                                                ui.close_menu();
                                            }
                                            if ui.button("Connect at Playhead (Q)").clicked() {
                                                actions.push(BrowserAction::ConnectClip(aid));
                                                ui.close_menu();
                                            }
                                            if ui.button("Overwrite at Playhead (D)").clicked() {
                                                actions.push(BrowserAction::OverwriteClip(aid));
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui.button("Mark Favorite (F)").clicked() {
                                                if let Some(a) = project.assets.get_mut(&aid) {
                                                    a.rating = ClipRating::Favorite;
                                                }
                                                ui.close_menu();
                                            }
                                            if ui.button("Unrate (U)").clicked() {
                                                if let Some(a) = project.assets.get_mut(&aid) {
                                                    a.rating = ClipRating::None;
                                                }
                                                ui.close_menu();
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                        }
                    });
                });
                }
            }
            BrowserTab::Titles => {
                ui.label(
                    egui::RichText::new("TITLES & GENERATORS")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(6.0);
                for &style in TitleStyle::all() {
                    let resp = ui
                        .add(
                            egui::Button::new(format!("T  {}", style.label()))
                                .sense(Sense::click_and_drag()),
                        )
                        .on_hover_text("Click to add Title at Playhead, or drag onto Timeline");
                    if resp.clicked() || resp.double_clicked() {
                        actions.push(BrowserAction::AddTitle(style));
                    }
                    if resp.drag_started() {
                        resp.dnd_set_drag_payload(BrowserDragPayload::Title(style));
                    }
                }
                ui.add_space(10.0);
                if ui
                    .button("+ Insert Gap Clip (Option+W)")
                    .on_hover_text("Insert a blank Gap clip at the Playhead")
                    .clicked()
                {
                    let gap = TimelineClip::new_gap(playhead, 2.0);
                    project.timeline.clips.push(gap);
                    project.timeline.ripple_repack();
                }
            }
            BrowserTab::Effects => {
                ui.label(
                    egui::RichText::new("VIDEO EFFECTS")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                ui.label(
                    egui::RichText::new("Drag onto a clip, or click with a clip selected:")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);
                for &eff in EffectType::all() {
                    let resp = ui
                        .add(
                            egui::Button::new(eff.label().to_string())
                                .sense(Sense::click_and_drag()),
                        )
                        .on_hover_text("Drag onto a Timeline clip, or click to apply to selected clip");
                    if resp.clicked() && selected_timeline_clip.is_some() {
                        actions.push(BrowserAction::AddEffectToSelected(eff));
                    }
                    if resp.drag_started() {
                        resp.dnd_set_drag_payload(BrowserDragPayload::Effect(eff));
                    }
                }
            }
            BrowserTab::Transitions => {
                ui.label(
                    egui::RichText::new("TRANSITIONS")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                ui.label(
                    egui::RichText::new("Drag onto a clip, or click with a clip selected:")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);
                for &tr in TransitionType::all() {
                    let resp = ui
                        .add(
                            egui::Button::new(format!("Tr  {}", tr.label()))
                                .sense(Sense::click_and_drag()),
                        )
                        .on_hover_text("Drag onto a Timeline clip, or click to apply to selected clip");
                    if resp.clicked() && selected_timeline_clip.is_some() {
                        actions.push(BrowserAction::AddTransitionToSelected(tr));
                    }
                    if resp.drag_started() {
                        resp.dnd_set_drag_payload(BrowserDragPayload::Transition(tr));
                    }
                }
            }
        }

        actions.push(BrowserAction::SkimAsset(skimmed_now));
        actions
    }
}
