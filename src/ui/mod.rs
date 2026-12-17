pub mod browser;
pub mod inspector;
pub mod theme;
pub mod timeline;
pub mod viewer;

use crate::audio::AudioEngine;
use crate::media::{
    enqueue_frame_decode, extract_audio_and_peaks, generate_filmstrip, probe_media,
    render_timeline_frame, run_export, BackgroundEvent, FrameCache,
};
use crate::model::{
    AppSettings, BrowserTab, ClipRating, DockSlot, EffectInstance, EffectType, ExportFormat,
    ExportResolution, ExportSettings, InspectorTab, Marker, MarkerKind, MediaAsset, MediaKind,
    PanelId, PerformanceTier, PreviewQuality, Project, RenderEngine, ThemePreset, TimelineClip,
    ToolMode, TransitionInstance,
};
use crate::ai_editor::{
    parse_effect_name, parse_transition_name, recommended_model_params, AiChatMessage,
    AiChatState, AiEditOp,
};
use crate::sysinfo::{SystemSpecs, SystemTelemetry};
use browser::{BrowserAction, BrowserState};
use crossbeam_channel::{unbounded, Receiver, Sender};
use egui::{Color32, Key, Pos2, Rect, Sense, Vec2};
use inspector::{InspectorAction, InspectorState};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;
use theme::*;
use timeline::{TimelineAction, TimelineState};
use uuid::Uuid;
use viewer::{ViewerAction, ViewerState};

fn default_dock_browser() -> DockSlot { DockSlot::Left }
fn default_dock_viewer() -> DockSlot { DockSlot::Center }
fn default_dock_inspector() -> DockSlot { DockSlot::Right }
fn default_dock_timeline() -> DockSlot { DockSlot::Bottom }

#[derive(Serialize, Deserialize)]
struct SavedSession {
    project: Project,
    project_path: Option<PathBuf>,
    playhead: f64,
    library_open: bool,
    project_open: bool,
    px_per_sec: f32,
    scroll_x: f32,
    show_browser: bool,
    show_timeline: bool,
    show_inspector: bool,
    #[serde(default = "default_dock_browser")]
    dock_browser: DockSlot,
    #[serde(default = "default_dock_viewer")]
    dock_viewer: DockSlot,
    #[serde(default = "default_dock_inspector")]
    dock_inspector: DockSlot,
    #[serde(default = "default_dock_timeline")]
    dock_timeline: DockSlot,
    #[serde(default)]
    app_settings: AppSettings,
}

fn session_file_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/RustyCutPro"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("RustyCutPro"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(|x| PathBuf::from(x).join("rusty-cut-pro"))
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share/rusty-cut-pro"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("session.rcp")
}

fn projects_root_dir() -> PathBuf {
    session_file_path()
        .parent()
        .map(|p| p.join("projects"))
        .unwrap_or_else(|| PathBuf::from("projects"))
}

fn list_saved_projects() -> Vec<(PathBuf, String)> {
    let root = projects_root_dir();
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if dir.is_dir() && dir.join("project.rcp").exists() {
            let name = std::fs::read_to_string(dir.join("name.txt"))
                .map(|t| t.trim().to_string())
                .unwrap_or_else(|_| {
                    dir.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Untitled".to_string())
                });
            out.push((dir, name));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

pub struct FcpApp {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub undo_stack: Vec<Project>,
    pub redo_stack: Vec<Project>,
    pub clipboard_clip: Option<TimelineClip>,

    pub browser: BrowserState,
    pub viewer: ViewerState,
    pub timeline: TimelineState,
    pub inspector: InspectorState,

    pub show_browser: bool,
    pub show_timeline: bool,
    pub show_inspector: bool,
    pub popout_browser: bool,
    pub popout_viewer: bool,
    pub popout_inspector: bool,
    pub popout_timeline: bool,
    pub dock_browser: DockSlot,
    pub dock_viewer: DockSlot,
    pub dock_inspector: DockSlot,
    pub dock_timeline: DockSlot,
    pub dragging_panel: Option<PanelId>,

    pub show_export_modal: bool,
    pub show_project_settings: bool,
    pub show_shortcuts_help: bool,
    pub show_settings_modal: bool,
    pub show_ai_editor: bool,
    pub ai_editor: AiChatState,
    pub settings_advanced: bool,
    pub app_settings: AppSettings,
    pub system_specs: Option<SystemSpecs>,
    pub specs_rx: Option<Receiver<SystemSpecs>>,
    pub telemetry: Option<SystemTelemetry>,
    pub telemetry_rx: Option<Receiver<SystemTelemetry>>,
    pub last_telemetry_poll: Instant,
    pub auto_status_label: String,

    pub playhead: f64,
    pub is_playing: bool,
    pub shuttle_speed: f32,
    pub last_tick: Instant,

    pub skim_preview: Option<(Uuid, f64)>,

    pub audio: AudioEngine,
    pub frame_cache: FrameCache,
    pub pending_frames: HashSet<(Uuid, i64)>,
    pub bg_tx: Sender<BackgroundEvent>,
    pub bg_rx: Receiver<BackgroundEvent>,
    pub active_bg_tasks: usize,

    pub export_format: ExportFormat,
    pub export_resolution: ExportResolution,
    pub export_fps_idx: usize,
    pub export_crf: u8,
    pub export_audio_bitrate: u32,
    pub export_audio_sample_rate: u32,
    pub export_preview_tex: Option<egui::TextureHandle>,
    pub export_preview_key: Option<(i64, u32, u32, bool)>,
    pub export_progress: Option<(f32, String)>,
    pub status_message: Option<(String, Instant)>,

    pub frame_cache_epoch: u64,
    pub last_viewer_key: Option<(i64, Option<(Uuid, i64)>, u32, u32, u64)>,
    pub last_viewer_rgba: Vec<u8>,
    pub preview_w: u32,
    pub preview_h: u32,
    pub last_autosave: Instant,
    pub last_interaction: Instant,
    pub bg_image_tex: Option<egui::TextureHandle>,
    pub bg_image_loaded_path: Option<PathBuf>,
    pub last_theme_key: Option<(u8, [u8; 3], [u8; 3])>,
    pub show_projects_home: bool,
    pub active_project_dir: Option<PathBuf>,
}

impl FcpApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_fcp_theme(&cc.egui_ctx);
        let (bg_tx, bg_rx) = unbounded();
        let mut app = Self {
            project: Project::default(),
            project_path: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clipboard_clip: None,
            browser: BrowserState::default(),
            viewer: ViewerState::default(),
            timeline: TimelineState::default(),
            inspector: InspectorState::default(),
            show_browser: true,
            show_timeline: true,
            show_inspector: true,
            popout_browser: false,
            popout_viewer: false,
            popout_inspector: false,
            popout_timeline: false,
            dock_browser: DockSlot::Left,
            dock_viewer: DockSlot::Center,
            dock_inspector: DockSlot::Right,
            dock_timeline: DockSlot::Bottom,
            dragging_panel: None,
            show_export_modal: false,
            show_project_settings: false,
            show_shortcuts_help: false,
            show_settings_modal: false,
            show_ai_editor: false,
            ai_editor: AiChatState::default(),
            settings_advanced: false,
            app_settings: AppSettings::default(),
            system_specs: None,
            specs_rx: None,
            telemetry: None,
            telemetry_rx: None,
            last_telemetry_poll: Instant::now() - std::time::Duration::from_secs(10),
            auto_status_label: "Auto (Adaptive): Initializing…".to_string(),
            playhead: 0.0,
            is_playing: false,
            shuttle_speed: 1.0,
            last_tick: Instant::now(),
            skim_preview: None,
            audio: AudioEngine::new(),
            frame_cache: FrameCache::new(180),
            pending_frames: HashSet::new(),
            bg_tx,
            bg_rx,
            active_bg_tasks: 0,
            export_format: ExportFormat::H264Mp4,
            export_resolution: ExportResolution::FullHd1080p,
            export_fps_idx: 0,
            export_crf: 18,
            export_audio_bitrate: 192,
            export_audio_sample_rate: 48000,
            export_preview_tex: None,
            export_preview_key: None,
            export_progress: None,
            status_message: None,
            frame_cache_epoch: 0,
            last_viewer_key: None,
            last_viewer_rgba: Vec::new(),
            preview_w: 640,
            preview_h: 360,
            last_autosave: Instant::now(),
            last_interaction: Instant::now(),
            bg_image_tex: None,
            bg_image_loaded_path: None,
            last_theme_key: None,
            show_projects_home: false,
            active_project_dir: None,
        };
        app.load_session();
        app
    }

    fn save_session(&self) {
        let path = session_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let session = SavedSession {
            project: self.project.clone(),
            project_path: self.project_path.clone(),
            playhead: self.playhead,
            library_open: self.browser.library_open,
            project_open: self.timeline.project_open,
            px_per_sec: self.timeline.px_per_sec,
            scroll_x: self.timeline.scroll_x,
            show_browser: self.show_browser,
            show_timeline: self.show_timeline,
            show_inspector: self.show_inspector,
            dock_browser: self.dock_browser,
            dock_viewer: self.dock_viewer,
            dock_inspector: self.dock_inspector,
            dock_timeline: self.dock_timeline,
            app_settings: self.app_settings.clone(),
        };
        if let Ok(json) = serde_json::to_string(&session) {
            let _ = crate::safe_io::write_atomic(&path, &json);
        }
    }

    fn apply_app_settings(&mut self) {
        let (w, h) = self.app_settings.preview_quality.dimensions();
        self.preview_w = w;
        self.preview_h = h;
        self.export_crf = self.app_settings.export_crf_default.clamp(10, 28);
        self.export_format = self.app_settings.default_export_format;
        self.export_resolution = self.app_settings.default_export_resolution;
        self.export_fps_idx = self.app_settings.default_export_fps_idx.min(8);
        self.export_audio_bitrate = self.app_settings.default_audio_bitrate_kbps;
        self.export_audio_sample_rate = self.app_settings.default_audio_sample_rate;
        self.frame_cache.set_capacity(self.app_settings.frame_cache_limit);
    }

    fn current_theme_colors(&self) -> ([u8; 3], [u8; 3], bool) {
        match self.app_settings.theme_preset {
            ThemePreset::Rusty => ([26, 23, 24], [229, 107, 56], false),
            ThemePreset::OledBlack => ([0, 0, 0], self.app_settings.theme_accent_rgb, true),
            ThemePreset::Custom => (self.app_settings.theme_bg_rgb, self.app_settings.theme_accent_rgb, false),
        }
    }

    fn apply_current_theme(&self, ctx: &egui::Context) {
        let (bg, accent, is_oled) = self.current_theme_colors();
        theme::apply_custom_theme(ctx, bg, accent, is_oled);
    }

    fn sync_bg_image_texture(&mut self, ctx: &egui::Context) {
        if self.bg_image_loaded_path == self.app_settings.bg_image_path {
            return;
        }
        self.bg_image_loaded_path = self.app_settings.bg_image_path.clone();
        self.bg_image_tex = None;
        if let Some(ref img_path) = self.app_settings.bg_image_path {
            if let Ok(dyn_img) = image::open(img_path) {
                let rgba = dyn_img.thumbnail(1920, 1080).to_rgba8();
                let (w, h) = rgba.dimensions();
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    rgba.as_raw(),
                );
                self.bg_image_tex = Some(ctx.load_texture(
                    "custom_bg_image",
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    fn paint_bg_image(&self, ui: &egui::Ui) {
        let alpha = self.app_settings.bg_image_opacity.clamp(0.0, 0.35);
        if alpha <= 0.001 {
            return;
        }
        if let Some(tex) = &self.bg_image_tex {
            let rect = ui.max_rect();
            let tint = Color32::from_rgba_unmultiplied(255, 255, 255, (alpha * 255.0).round() as u8);
            ui.painter().image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        }
    }

    fn reset_layout(&mut self) {
        self.dock_browser = DockSlot::Left;
        self.dock_viewer = DockSlot::Center;
        self.dock_inspector = DockSlot::Right;
        self.dock_timeline = DockSlot::Bottom;
        self.show_browser = true;
        self.show_inspector = true;
        self.show_timeline = true;
        self.popout_browser = false;
        self.popout_viewer = false;
        self.popout_inspector = false;
        self.popout_timeline = false;
        self.dragging_panel = None;
        self.set_status("Workspace layout reset to default");
    }

    fn panel_slot(&self, panel: PanelId) -> DockSlot {
        match panel {
            PanelId::Browser => self.dock_browser,
            PanelId::Viewer => self.dock_viewer,
            PanelId::Inspector => self.dock_inspector,
            PanelId::Timeline => self.dock_timeline,
        }
    }

    fn set_panel_slot(&mut self, panel: PanelId, slot: DockSlot) {
        match panel {
            PanelId::Browser => self.dock_browser = slot,
            PanelId::Viewer => self.dock_viewer = slot,
            PanelId::Inspector => self.dock_inspector = slot,
            PanelId::Timeline => self.dock_timeline = slot,
        }
    }

    fn move_panel_to_slot(&mut self, panel: PanelId, target: DockSlot) {
        let old_slot = self.panel_slot(panel);
        if old_slot != target {
            for other in [PanelId::Browser, PanelId::Viewer, PanelId::Inspector, PanelId::Timeline] {
                if other != panel && self.panel_slot(other) == target {
                    self.set_panel_slot(other, old_slot);
                }
            }
            self.set_panel_slot(panel, target);
        }
        match panel {
            PanelId::Browser => {
                self.show_browser = true;
                self.popout_browser = false;
            }
            PanelId::Viewer => {
                self.popout_viewer = false;
            }
            PanelId::Inspector => {
                self.show_inspector = true;
                self.popout_inspector = false;
            }
            PanelId::Timeline => {
                self.show_timeline = true;
                self.popout_timeline = false;
            }
        }
        self.set_status(format!("Moved {} to {}", panel.label(), target.label()));
    }

    fn panel_at_slot(&self, slot: DockSlot) -> Option<PanelId> {
        let candidates = [
            (PanelId::Timeline, self.show_timeline && !self.popout_timeline, self.dock_timeline),
            (PanelId::Browser, self.show_browser && !self.popout_browser, self.dock_browser),
            (PanelId::Inspector, self.show_inspector && !self.popout_inspector, self.dock_inspector),
            (PanelId::Viewer, !self.popout_viewer, self.dock_viewer),
        ];
        candidates
            .into_iter()
            .find(|(_, visible, s)| *visible && *s == slot)
            .map(|(p, _, _)| p)
    }

    fn render_panel_by_id(&mut self, panel: PanelId, ui: &mut egui::Ui) {
        match panel {
            PanelId::Browser => self.render_browser_panel(ui),
            PanelId::Viewer => self.render_viewer_panel(ui),
            PanelId::Inspector => self.render_inspector_panel(ui),
            PanelId::Timeline => self.render_timeline_panel(ui),
        }
    }

    fn trigger_hw_scan(&mut self) {
        let (tx, rx) = unbounded();
        self.specs_rx = Some(rx);
        std::thread::spawn(move || {
            let specs = SystemSpecs::detect();
            let _ = tx.send(specs);
        });
    }

    fn load_session(&mut self) {
        let path = session_file_path();
        let Some(data) = crate::safe_io::read_with_backup(&path) else {
            return;
        };
        let Ok(s) = serde_json::from_str::<SavedSession>(&data) else {
            return;
        };
        self.project = s.project;
        self.project_path = s.project_path;
        self.playhead = s.playhead;
        self.browser.library_open = s.library_open;
        self.timeline.project_open = s.project_open;
        self.timeline.px_per_sec = s.px_per_sec.clamp(1.0, 600.0);
        self.timeline.scroll_x = s.scroll_x.max(0.0);
        self.show_browser = s.show_browser;
        self.show_timeline = s.show_timeline;
        self.show_inspector = s.show_inspector;
        self.dock_browser = s.dock_browser;
        self.dock_viewer = s.dock_viewer;
        self.dock_inspector = s.dock_inspector;
        self.dock_timeline = s.dock_timeline;
        self.app_settings = s.app_settings;
        self.apply_app_settings();
        for asset in self.project.assets.values().cloned() {
            let aid = asset.id;
            self.active_bg_tasks += 1;
            let tx = self.bg_tx.clone();
            std::thread::spawn(move || {
                let mut probed = asset;
                probe_media(&mut probed);
                let filmstrip = generate_filmstrip(&probed);
                let (audio, peaks) = extract_audio_and_peaks(&probed);
                let _ = tx.send(BackgroundEvent::AssetReady {
                    asset_id: aid,
                    probe: probed,
                    filmstrip,
                    audio,
                    peaks,
                });
            });
        }
        if !self.project.assets.is_empty() || !self.project.timeline.clips.is_empty() {
            self.set_status("Session restored");
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.project.clone());
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.project.clone());
            self.project = prev;
            self.set_status("Undo");
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.project.clone());
            self.project = next;
            self.set_status("Redo");
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    fn solo_clip(&self) -> Option<Uuid> {
        if self.timeline.solo_selected {
            self.timeline.selected_clip_id
        } else {
            None
        }
    }

    fn toggle_play(&mut self) {
        if self.is_playing {
            self.is_playing = false;
            self.shuttle_speed = 1.0;
            self.audio.stop();
        } else {
            let dur = self.project.timeline.total_duration();
            if self.playhead >= dur && dur > 0.0 {
                self.playhead = 0.0;
            }
            self.is_playing = true;
            self.shuttle_speed = 1.0;
            self.last_tick = Instant::now();
            let solo = self.solo_clip();
            self.audio
                .start_playback(&self.project.timeline, self.playhead, 1.0, solo);
        }
    }

    fn import_media_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .add_filter(
                "Media Files",
                &[
                    "mp4", "mov", "m4v", "mkv", "avi", "webm", "mts", "m2ts", "mxf", "ts",
                    "wav", "mp3", "aac", "flac", "m4a", "ogg", "opus", "aiff", "aif", "caf",
                    "png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif", "heic",
                ],
            )
            .pick_files();

        if let Some(paths) = files {
            self.import_paths(paths, false);
        }
    }

    fn import_paths(&mut self, paths: Vec<PathBuf>, add_to_timeline: bool) {
        let mut valid_paths = Vec::new();
        for path in paths {
            if path.is_dir() {
                continue;
            }
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let kind = match ext.as_str() {
                "wav" | "mp3" | "aac" | "flac" | "m4a" | "ogg" | "opus" | "wma" | "alac"
                | "aiff" | "aif" | "caf" => Some(MediaKind::Audio),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tiff" | "tif" | "heic" => {
                    Some(MediaKind::Image)
                }
                "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" | "mts" | "m2ts" | "mxf"
                | "ts" | "prores" | "dv" | "mpg" | "mpeg" => Some(MediaKind::Video),
                _ => None,
            };
            if let Some(k) = kind {
                valid_paths.push((path, k));
            }
        }

        if valid_paths.is_empty() {
            self.set_status("No supported video, audio, or image files found");
            return;
        }

        self.browser.library_open = true;
        if add_to_timeline {
            self.timeline.project_open = true;
        }
        self.push_undo();
        let count = valid_paths.len();
        for (path, kind) in valid_paths {
            let mut asset = MediaAsset::new(path, kind);
            if kind == MediaKind::Image {
                asset.duration = self.app_settings.default_still_duration_secs.max(0.5);
            }
            let aid = asset.id;
            self.project.assets.insert(aid, asset.clone());
            if let Some(ev) = self.project.events.get_mut(self.browser.selected_event_idx) {
                ev.asset_ids.push(aid);
            }
            self.browser.selected_asset_id = Some(aid);

            if add_to_timeline {
                let cid = self.project.timeline.append_clip(&asset);
                self.timeline.selected_clip_id = Some(cid);
            }

            self.active_bg_tasks += 1;
            let tx = self.bg_tx.clone();
            std::thread::spawn(move || {
                let mut probed = asset;
                probe_media(&mut probed);
                let filmstrip = generate_filmstrip(&probed);
                let (audio, peaks) = extract_audio_and_peaks(&probed);
                let _ = tx.send(BackgroundEvent::AssetReady {
                    asset_id: aid,
                    probe: probed,
                    filmstrip,
                    audio,
                    peaks,
                });
            });
        }
        if add_to_timeline {
            self.set_status(format!("Imported & added {} clip(s) to timeline…", count));
        } else {
            self.set_status(format!("Importing {} media file(s) in background…", count));
        }
    }

    fn save_project_dialog(&mut self) {
        let path = if let Some(p) = &self.project_path {
            Some(p.clone())
        } else {
            rfd::FileDialog::new()
                .set_file_name(format!("{}.fcprust", self.project.name))
                .add_filter("Final Cut Rust Project", &["fcprust"])
                .save_file()
        };
        if let Some(p) = path {
            if let Ok(json) = serde_json::to_string_pretty(&self.project) {
                if std::fs::write(&p, json).is_ok() {
                    self.project_path = Some(p);
                    self.set_status("Project saved");
                }
            }
        }
    }

    fn open_project_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Final Cut Rust Project", &["fcprust"])
            .pick_file()
        {
            if let Ok(data) = std::fs::read_to_string(&p) {
                if let Ok(proj) = serde_json::from_str::<Project>(&data) {
                    self.project = proj;
                    self.project_path = Some(p);
                    self.browser.library_open = true;
                    self.timeline.project_open = true;
                    self.playhead = 0.0;
                    self.is_playing = false;
                    self.audio.stop();
                    for asset in self.project.assets.values().cloned() {
                        let aid = asset.id;
                        self.active_bg_tasks += 1;
                        let tx = self.bg_tx.clone();
                        std::thread::spawn(move || {
                            let mut probed = asset;
                            probe_media(&mut probed);
                            let filmstrip = generate_filmstrip(&probed);
                            let (audio, peaks) = extract_audio_and_peaks(&probed);
                            let _ = tx.send(BackgroundEvent::AssetReady {
                                asset_id: aid,
                                probe: probed,
                                filmstrip,
                                audio,
                                peaks,
                            });
                        });
                    }
                    self.set_status("Project opened");
                }
            }
        }
    }

    fn apply_auto_optimization(&mut self) {
        if self.app_settings.tier != PerformanceTier::Auto {
            return;
        }
        let cores = self.system_specs.as_ref().map(|s| s.cpu_cores).unwrap_or(4);
        let rec_tier = self
            .system_specs
            .as_ref()
            .map(|s| s.recommended_tier)
            .unwrap_or(PerformanceTier::Balanced);
        let (cpu_pct, ram_pct) = self
            .telemetry
            .as_ref()
            .map(|t| (t.cpu_usage_pct, t.ram_pressure_pct))
            .unwrap_or((25.0, 45.0));

        if ram_pct >= 86.0 || cpu_pct >= 88.0 {
            self.preview_w = 480;
            self.preview_h = 270;
            self.app_settings.fast_scrub_proxy = true;
            self.frame_cache.set_capacity(80);
            self.app_settings.worker_threads = (cores / 2).clamp(1, 4);
            self.auto_status_label = format!(
                "Auto: Power-Save Proxy (CPU {:.0}%, RAM {:.0}%)",
                cpu_pct, ram_pct
            );
        } else if ram_pct >= 72.0 || cpu_pct >= 70.0 || rec_tier == PerformanceTier::LowEnd {
            self.preview_w = 640;
            self.preview_h = 360;
            self.app_settings.fast_scrub_proxy = true;
            self.frame_cache.set_capacity(160);
            self.app_settings.worker_threads = (cores * 3 / 4).clamp(2, 12);
            self.auto_status_label = format!(
                "Auto: Smooth Balanced (CPU {:.0}%, RAM {:.0}%)",
                cpu_pct, ram_pct
            );
        } else if rec_tier == PerformanceTier::Beefy {
            self.preview_w = 1280;
            self.preview_h = 720;
            self.app_settings.fast_scrub_proxy = false;
            self.frame_cache.set_capacity(420);
            self.app_settings.worker_threads = cores.clamp(2, 16);
            self.auto_status_label = format!(
                "Auto: Full HD Preview (CPU {:.0}%, RAM {:.0}%)",
                cpu_pct, ram_pct
            );
        } else {
            self.preview_w = 960;
            self.preview_h = 540;
            self.app_settings.fast_scrub_proxy = false;
            self.frame_cache.set_capacity(240);
            self.app_settings.worker_threads = cores.clamp(2, 12);
            self.auto_status_label = format!(
                "Auto: Standard 540p (CPU {:.0}%, RAM {:.0}%)",
                cpu_pct, ram_pct
            );
        }
    }

    fn poll_background_events(&mut self) {
        self.ai_editor.poll();
        if let Some(rx) = &self.specs_rx {
            if let Ok(specs) = rx.try_recv() {
                // Keep loaded agent memory intact
                self.system_specs = Some(specs);
                self.specs_rx = None;
                self.apply_auto_optimization();
            }
        }
        if let Some(rx) = &self.telemetry_rx {
            if let Ok(tel) = rx.try_recv() {
                if self.ai_editor.spill_old_context_if_needed(tel.ram_pressure_pct) {
                    self.set_status("High RAM pressure — spilled older agent context to disk");
                }
                self.telemetry = Some(tel);
                self.telemetry_rx = None;
                self.apply_auto_optimization();
            }
        }
        while let Ok(ev) = self.bg_rx.try_recv() {
            match ev {
                BackgroundEvent::AssetReady {
                    asset_id,
                    probe,
                    filmstrip,
                    audio,
                    peaks,
                } => {
                    self.active_bg_tasks = self.active_bg_tasks.saturating_sub(1);
                    if let Some(a) = self.project.assets.get_mut(&asset_id) {
                        a.duration = probe.duration;
                        a.width = probe.width;
                        a.height = probe.height;
                        a.fps = probe.fps;
                        a.has_audio = probe.has_audio;
                        a.audio_channels = probe.audio_channels;
                        a.sample_rate = probe.sample_rate;
                        a.codec = probe.codec;
                        a.filmstrip_paths = filmstrip;
                        a.waveform_peaks = peaks;
                        a.metadata_loaded = true;
                        for c in &mut self.project.timeline.clips {
                            if c.asset_id == Some(asset_id) && (c.duration - 10.0).abs() < 0.05 {
                                c.duration = probe.duration;
                            }
                        }
                        self.project.timeline.ripple_repack();
                    }
                    if let Some(decoded) = audio {
                        self.audio.cache.insert(asset_id, decoded);
                    }
                }
                BackgroundEvent::FrameReady {
                    asset_id,
                    bucket_ms,
                    frame,
                } => {
                    self.pending_frames.remove(&(asset_id, bucket_ms));
                    self.frame_cache.insert(asset_id, bucket_ms, frame);
                    self.frame_cache_epoch = self.frame_cache_epoch.wrapping_add(1);
                }
                BackgroundEvent::FrameBatch {
                    asset_id,
                    requested_bucket_ms,
                    frames,
                } => {
                    self.pending_frames.remove(&(asset_id, requested_bucket_ms));
                    for (b_ms, frame) in frames {
                        self.pending_frames.remove(&(asset_id, b_ms));
                        self.frame_cache.insert(asset_id, b_ms, frame);
                    }
                    self.frame_cache_epoch = self.frame_cache_epoch.wrapping_add(1);
                }
                BackgroundEvent::FrameFailed {
                    asset_id,
                    bucket_ms,
                } => {
                    self.pending_frames.remove(&(asset_id, bucket_ms));
                }
                BackgroundEvent::ExportProgress(p, msg) => {
                    self.export_progress = Some((p, msg));
                }
                BackgroundEvent::ExportFinished(res) => {
                    self.export_progress = None;
                    match res {
                        Ok(path) => {
                            self.show_export_modal = false;
                            self.set_status(format!("Export complete: {}", path.display()));
                        }
                        Err(err) => {
                            self.set_status(format!("Export failed: {}", err));
                        }
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }

        let cmd = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);

        if cmd && ctx.input(|i| i.key_pressed(Key::Z)) {
            if shift {
                self.redo();
            } else {
                self.undo();
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::I)) {
            self.import_media_dialog();
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::E)) {
            self.show_export_modal = true;
            if self.system_specs.is_none() {
                self.trigger_hw_scan();
            }
            return;
        }
        if cmd && shift && ctx.input(|i| i.key_pressed(Key::S)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                self.project.timeline.detach_audio(sel, &self.project.assets);
                self.set_status("Audio detached");
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::S)) {
            self.save_project_dialog();
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::C)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                if let Some(c) = self.project.timeline.clips.iter().find(|c| c.id == sel) {
                    self.clipboard_clip = Some(c.clone());
                    self.set_status(format!("Copied {}", c.name));
                }
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::X)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                if let Some(c) = self.project.timeline.clips.iter().find(|c| c.id == sel).cloned() {
                    self.push_undo();
                    self.clipboard_clip = Some(c.clone());
                    self.project.timeline.delete_clip(sel, shift);
                    self.timeline.selected_clip_id = None;
                    self.set_status(format!("Cut {}", c.name));
                }
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::V)) {
            if let Some(template) = self.clipboard_clip.clone() {
                if shift {
                    if let Some(sel) = self.timeline.selected_clip_id {
                        self.push_undo();
                        if let Some(target) = self.project.timeline.clips.iter_mut().find(|c| c.id == sel) {
                            target.color = template.color;
                            target.effects = template.effects;
                            target.keyer = template.keyer;
                            target.audio = template.audio;
                            target.transform = template.transform;
                            self.set_status("Pasted Attributes");
                        }
                    }
                } else {
                    self.push_undo();
                    self.timeline.project_open = true;
                    let allow_overlap = self.timeline.tool == ToolMode::Position || template.lane != 0;
                    let new_id = self.project.timeline.paste_clip_at(&template, self.playhead, allow_overlap);
                    self.timeline.selected_clip_id = Some(new_id);
                    self.set_status(format!("Pasted {}", template.name));
                }
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::D)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                if let Some(c) = self.project.timeline.clips.iter().find(|c| c.id == sel).cloned() {
                    self.push_undo();
                    let new_id = self.project.timeline.paste_clip_at(&c, self.playhead, true);
                    self.timeline.selected_clip_id = Some(new_id);
                    self.set_status(format!("Duplicated {}", c.name));
                }
            }
            return;
        }
        if cmd && shift && ctx.input(|i| i.key_pressed(Key::A)) {
            self.timeline.selected_clip_id = None;
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::B)) {
            self.push_undo();
            if shift {
                self.project.timeline.blade_all_at_playhead(self.playhead);
                self.set_status("Bladed all clips at playhead");
            } else {
                self.project
                    .timeline
                    .blade_at_playhead(self.playhead, self.timeline.selected_clip_id);
            }
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::Num4)) {
            self.show_inspector = !self.show_inspector;
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::Num7)) {
            self.viewer.scope_mode = if self.viewer.scope_mode == crate::model::ScopeMode::Off {
                crate::model::ScopeMode::LumaWaveform
            } else {
                crate::model::ScopeMode::Off
            };
            return;
        }

        if ctx.input(|i| i.key_pressed(Key::Space)) {
            self.toggle_play();
        }
        if ctx.input(|i| i.key_pressed(Key::K)) {
            self.is_playing = false;
            self.shuttle_speed = 1.0;
            self.audio.stop();
        }
        if ctx.input(|i| i.key_pressed(Key::L)) {
            if !self.is_playing || self.shuttle_speed < 0.0 {
                self.shuttle_speed = 1.0;
                self.is_playing = true;
                self.last_tick = Instant::now();
                let solo = self.solo_clip();
                self.audio
                    .start_playback(&self.project.timeline, self.playhead, 1.0, solo);
            } else {
                self.shuttle_speed = (self.shuttle_speed * 2.0).min(8.0);
            }
        }
        if ctx.input(|i| i.key_pressed(Key::J)) {
            self.is_playing = true;
            self.audio.stop();
            self.shuttle_speed = if self.shuttle_speed > 0.0 {
                -1.0
            } else {
                (self.shuttle_speed * 2.0).max(-8.0)
            };
            self.last_tick = Instant::now();
        }

        let step = (if shift { 10.0 } else { 1.0 }) / self.project.timeline.fps.max(1.0);
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
            self.is_playing = false;
            self.audio.stop();
            self.playhead = (self.playhead - step).max(0.0);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
            self.is_playing = false;
            self.audio.stop();
            self.playhead = (self.playhead + step).min(self.project.timeline.total_duration());
        }
        if ctx.input(|i| i.key_pressed(Key::Home)) {
            self.playhead = 0.0;
        }

        if ctx.input(|i| i.key_pressed(Key::A)) {
            self.timeline.tool = ToolMode::Select;
        }
        if ctx.input(|i| i.key_pressed(Key::T)) {
            if shift {
                self.viewer.transform_overlay = !self.viewer.transform_overlay;
            } else {
                self.timeline.tool = ToolMode::Trim;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::P)) {
            self.timeline.tool = ToolMode::Position;
        }
        if ctx.input(|i| i.key_pressed(Key::R)) {
            self.timeline.tool = ToolMode::RangeSelect;
        }
        if ctx.input(|i| i.key_pressed(Key::B)) && !cmd {
            self.timeline.tool = ToolMode::Blade;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
            let old = self.timeline.px_per_sec;
            self.timeline.px_per_sec = (self.timeline.px_per_sec * 1.35).clamp(1.0, 600.0);
            self.timeline.scroll_x = (self.timeline.scroll_x + self.playhead as f32 * (self.timeline.px_per_sec - old)).max(0.0);
            return;
        }
        if cmd && ctx.input(|i| i.key_pressed(Key::Minus)) {
            let old = self.timeline.px_per_sec;
            self.timeline.px_per_sec = (self.timeline.px_per_sec / 1.35).clamp(1.0, 600.0);
            self.timeline.scroll_x = (self.timeline.scroll_x + self.playhead as f32 * (self.timeline.px_per_sec - old)).max(0.0);
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Z)) && !cmd {
            if shift {
                let dur = self.project.timeline.total_duration().max(5.0);
                self.timeline.px_per_sec = (700.0 / dur as f32).clamp(1.0, 600.0);
                self.timeline.scroll_x = 0.0;
            } else {
                self.timeline.tool = ToolMode::Zoom;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::H)) {
            self.timeline.tool = ToolMode::Hand;
        }

        if ctx.input(|i| i.key_pressed(Key::N)) {
            self.timeline.snapping = !self.timeline.snapping;
        }
        if ctx.input(|i| i.key_pressed(Key::S)) && !cmd {
            if alt {
                self.timeline.solo_selected = !self.timeline.solo_selected;
            } else if shift {
                self.timeline.audio_skimming = !self.timeline.audio_skimming;
            } else {
                self.timeline.skimming = !self.timeline.skimming;
            }
        }
        if alt && ctx.input(|i| i.key_pressed(Key::OpenBracket)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                let mag = self.timeline.tool != ToolMode::Position;
                self.project.timeline.trim_start_to(sel, self.playhead, mag);
            }
        }
        if alt && ctx.input(|i| i.key_pressed(Key::CloseBracket)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                let mag = self.timeline.tool != ToolMode::Position;
                self.project.timeline.trim_end_to(sel, self.playhead, mag);
            }
        }
        if !cmd && ctx.input(|i| i.key_pressed(Key::Comma)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                let mag = self.timeline.tool != ToolMode::Position;
                self.project.timeline.nudge_clip(sel, -step, mag);
            }
        }
        if !cmd && ctx.input(|i| i.key_pressed(Key::Period)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                let mag = self.timeline.tool != ToolMode::Position;
                self.project.timeline.nudge_clip(sel, step, mag);
            }
        }
        if ctx.input(|i| i.key_pressed(Key::M)) {
            self.push_undo();
            self.project.timeline.markers.push(Marker {
                id: Uuid::new_v4(),
                time: self.playhead,
                name: format!(
                    "Marker {}",
                    self.project.timeline.markers.len() + 1
                ),
                kind: MarkerKind::Standard,
            });
        }
        if ctx.input(|i| i.key_pressed(Key::I)) && !cmd {
            self.project.timeline.range_in = Some(self.playhead);
        }
        if ctx.input(|i| i.key_pressed(Key::O)) && !cmd {
            self.project.timeline.range_out = Some(self.playhead);
        }
        if alt && ctx.input(|i| i.key_pressed(Key::X)) {
            self.project.timeline.range_in = None;
            self.project.timeline.range_out = None;
        }
        if alt && ctx.input(|i| i.key_pressed(Key::W)) {
            self.push_undo();
            let gap = TimelineClip::new_gap(self.playhead, 2.0);
            self.project.timeline.clips.push(gap);
            self.project.timeline.ripple_repack();
        }
        if ctx.input(|i| i.key_pressed(Key::V)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == sel) {
                    c.enabled = !c.enabled;
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::F)) {
            if let Some(aid) = self.browser.selected_asset_id {
                if let Some(a) = self.project.assets.get_mut(&aid) {
                    a.rating = ClipRating::Favorite;
                }
            }
        }

        if let Some(aid) = self.browser.selected_asset_id {
            if let Some(asset) = self.project.assets.get(&aid).cloned() {
                if ctx.input(|i| i.key_pressed(Key::E)) && !cmd {
                    self.push_undo();
                    let cid = self.project.timeline.append_clip(&asset);
                    self.timeline.selected_clip_id = Some(cid);
                }
                if ctx.input(|i| i.key_pressed(Key::W)) && !alt {
                    self.push_undo();
                    let cid = self.project.timeline.insert_at(&asset, self.playhead);
                    self.timeline.selected_clip_id = Some(cid);
                }
                if ctx.input(|i| i.key_pressed(Key::Q)) {
                    self.push_undo();
                    let cid = self.project.timeline.connect_at(&asset, self.playhead);
                    self.timeline.selected_clip_id = Some(cid);
                }
                if ctx.input(|i| i.key_pressed(Key::D)) {
                    self.push_undo();
                    let cid = self.project.timeline.overwrite_at(&asset, self.playhead);
                    self.timeline.selected_clip_id = Some(cid);
                }
            }
        }

        if ctx.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete)) {
            if let Some(sel) = self.timeline.selected_clip_id {
                self.push_undo();
                self.project.timeline.delete_clip(sel, shift);
                self.timeline.selected_clip_id = None;
            }
        }
    }

    fn render_timeline_panel(&mut self, ui: &mut egui::Ui) {
        let hdr = panel_header_bar(ui, "hdr_timeline", "Timeline", self.popout_timeline, Some(self.dock_timeline));
        if hdr.toggle_popout {
            self.popout_timeline = !self.popout_timeline;
            self.show_timeline = true;
        }
        if hdr.drag_started {
            self.dragging_panel = Some(PanelId::Timeline);
        }
        if let Some(slot) = hdr.move_to_slot {
            self.move_panel_to_slot(PanelId::Timeline, slot);
        }
        let actions = self.timeline.ui(
            ui,
            &mut self.project,
            &mut self.browser,
            self.playhead,
            self.is_playing,
            self.app_settings.timeline_snap_px,
            self.app_settings.default_transition_secs,
        );
        for act in actions {
            match act {
                TimelineAction::PushUndo => self.push_undo(),
                TimelineAction::Seek(t) => {
                    self.playhead = t.max(0.0);
                    if self.is_playing {
                        let solo = self.solo_clip();
                        self.audio.start_playback(
                            &self.project.timeline,
                            self.playhead,
                            self.shuttle_speed,
                            solo,
                        );
                    }
                }
                TimelineAction::StepFrame(dir) => {
                    self.is_playing = false;
                    self.audio.stop();
                    let step = (dir as f64) / self.project.timeline.fps.max(1.0);
                    self.playhead = (self.playhead + step)
                        .clamp(0.0, self.project.timeline.total_duration());
                }
                TimelineAction::DeleteClip(cid, gap) => {
                    self.push_undo();
                    self.project.timeline.delete_clip(cid, gap);
                    if self.timeline.selected_clip_id == Some(cid) {
                        self.timeline.selected_clip_id = None;
                    }
                }
                TimelineAction::AddMarker(t) => {
                    self.push_undo();
                    self.project.timeline.markers.push(Marker {
                        id: Uuid::new_v4(),
                        time: t,
                        name: format!(
                            "Marker {}",
                            self.project.timeline.markers.len() + 1
                        ),
                        kind: MarkerKind::Standard,
                    });
                }
                TimelineAction::BladeAtPlayhead => {
                    self.push_undo();
                    self.project
                        .timeline
                        .blade_at_playhead(self.playhead, self.timeline.selected_clip_id);
                }
                TimelineAction::DetachAudio(cid) => {
                    self.push_undo();
                    self.project
                        .timeline
                        .detach_audio(cid, &self.project.assets);
                }
                TimelineAction::ConnectSelected => {
                    if let Some(aid) = self.browser.selected_asset_id {
                        if let Some(a) = self.project.assets.get(&aid).cloned() {
                            self.push_undo();
                            self.timeline.project_open = true;
                            let cid = self.project.timeline.connect_at(&a, self.playhead);
                            self.timeline.selected_clip_id = Some(cid);
                        }
                    }
                }
                TimelineAction::InsertSelected => {
                    if let Some(aid) = self.browser.selected_asset_id {
                        if let Some(a) = self.project.assets.get(&aid).cloned() {
                            self.push_undo();
                            self.timeline.project_open = true;
                            let cid = self.project.timeline.insert_at(&a, self.playhead);
                            self.timeline.selected_clip_id = Some(cid);
                        }
                    }
                }
                TimelineAction::AppendSelected => {
                    if let Some(aid) = self.browser.selected_asset_id {
                        if let Some(a) = self.project.assets.get(&aid).cloned() {
                            self.push_undo();
                            self.timeline.project_open = true;
                            let cid = self.project.timeline.append_clip(&a);
                            self.timeline.selected_clip_id = Some(cid);
                        }
                    }
                }
                TimelineAction::OverwriteSelected => {
                    if let Some(aid) = self.browser.selected_asset_id {
                        if let Some(a) = self.project.assets.get(&aid).cloned() {
                            self.push_undo();
                            self.timeline.project_open = true;
                            let cid = self.project.timeline.overwrite_at(&a, self.playhead);
                            self.timeline.selected_clip_id = Some(cid);
                        }
                    }
                }
                TimelineAction::ToggleEffectsBrowser => {
                    self.show_browser = true;
                    self.browser.active_tab = BrowserTab::Effects;
                }
                TimelineAction::ToggleTransitionsBrowser => {
                    self.show_browser = true;
                    self.browser.active_tab = BrowserTab::Transitions;
                }
                TimelineAction::CreateProject => {
                    self.browser.library_open = true;
                    self.timeline.project_open = true;
                }
            }
        }
    }

    fn render_browser_panel(&mut self, ui: &mut egui::Ui) {
        self.paint_bg_image(ui);
        let hdr = panel_header_bar(ui, "hdr_browser", "Browser & Media", self.popout_browser, Some(self.dock_browser));
        if hdr.toggle_popout {
            self.popout_browser = !self.popout_browser;
            self.show_browser = true;
        }
        if hdr.drag_started {
            self.dragging_panel = Some(PanelId::Browser);
        }
        if let Some(slot) = hdr.move_to_slot {
            self.move_panel_to_slot(PanelId::Browser, slot);
        }
        let actions = self.browser.ui(
            ui,
            &mut self.project,
            self.timeline.selected_clip_id,
            self.playhead,
        );
        for act in actions {
            match act {
                BrowserAction::ImportMedia => self.import_media_dialog(),
                BrowserAction::OpenLibrary => self.open_project_dialog(),
                BrowserAction::AppendClip(aid) => {
                    if let Some(a) = self.project.assets.get(&aid).cloned() {
                        self.push_undo();
                        self.browser.library_open = true;
                        self.timeline.project_open = true;
                        let cid = self.project.timeline.append_clip(&a);
                        self.timeline.selected_clip_id = Some(cid);
                    }
                }
                BrowserAction::InsertClip(aid) => {
                    if let Some(a) = self.project.assets.get(&aid).cloned() {
                        self.push_undo();
                        self.browser.library_open = true;
                        self.timeline.project_open = true;
                        let cid = self.project.timeline.insert_at(&a, self.playhead);
                        self.timeline.selected_clip_id = Some(cid);
                    }
                }
                BrowserAction::ConnectClip(aid) => {
                    if let Some(a) = self.project.assets.get(&aid).cloned() {
                        self.push_undo();
                        self.browser.library_open = true;
                        self.timeline.project_open = true;
                        let cid = self.project.timeline.connect_at(&a, self.playhead);
                        self.timeline.selected_clip_id = Some(cid);
                    }
                }
                BrowserAction::OverwriteClip(aid) => {
                    if let Some(a) = self.project.assets.get(&aid).cloned() {
                        self.push_undo();
                        self.browser.library_open = true;
                        self.timeline.project_open = true;
                        let cid = self.project.timeline.overwrite_at(&a, self.playhead);
                        self.timeline.selected_clip_id = Some(cid);
                    }
                }
                BrowserAction::AddTitle(style) => {
                    self.push_undo();
                    self.browser.library_open = true;
                    self.timeline.project_open = true;
                    let lane = self.project.timeline.next_available_lane(
                        self.playhead,
                        self.playhead + 4.0,
                        true,
                    );
                    let parent = self.project.timeline.find_primary_at(self.playhead);
                    let title_clip =
                        TimelineClip::new_title(style, self.playhead, lane, parent);
                    let tid = title_clip.id;
                    self.project.timeline.clips.push(title_clip);
                    self.timeline.selected_clip_id = Some(tid);
                    self.inspector.active_tab = InspectorTab::Title;
                }
                BrowserAction::AddEffectToSelected(eff) => {
                    if let Some(sel) = self.timeline.selected_clip_id {
                        self.push_undo();
                        if let Some(c) =
                            self.project.timeline.clips.iter_mut().find(|c| c.id == sel)
                        {
                            if eff == EffectType::Keyer {
                                c.keyer.enabled = true;
                                self.show_inspector = true;
                                self.inspector.active_tab = InspectorTab::Video;
                            }
                            c.effects.push(EffectInstance::new(eff));
                        }
                    }
                }
                BrowserAction::AddTransitionToSelected(tr) => {
                    if let Some(sel) = self.timeline.selected_clip_id {
                        self.push_undo();
                        if let Some(c) =
                            self.project.timeline.clips.iter_mut().find(|c| c.id == sel)
                        {
                            let dur = self.app_settings.default_transition_secs.max(0.1);
                            c.transition_in = Some(TransitionInstance {
                                kind: tr,
                                duration: dur,
                            });
                            c.transition_out = Some(TransitionInstance {
                                kind: tr,
                                duration: dur,
                            });
                        }
                    }
                }
                BrowserAction::SkimAsset(skim) => {
                    self.skim_preview = skim;
                }
            }
        }
    }

    fn render_inspector_panel(&mut self, ui: &mut egui::Ui) {
        self.paint_bg_image(ui);
        let hdr = panel_header_bar(ui, "hdr_inspector", "Inspector", self.popout_inspector, Some(self.dock_inspector));
        if hdr.toggle_popout {
            self.popout_inspector = !self.popout_inspector;
            self.show_inspector = true;
        }
        if hdr.drag_started {
            self.dragging_panel = Some(PanelId::Inspector);
        }
        if let Some(slot) = hdr.move_to_slot {
            self.move_panel_to_slot(PanelId::Inspector, slot);
        }
        let actions = self.inspector.ui(
            ui,
            &mut self.project,
            self.timeline.selected_clip_id,
            self.playhead,
        );
        for act in actions {
            match act {
                InspectorAction::DetachAudio(cid) => {
                    self.push_undo();
                    self.project
                        .timeline
                        .detach_audio(cid, &self.project.assets);
                }
                InspectorAction::ToggleKeyerEyedropper => {
                    self.viewer.eyedropper_active = !self.viewer.eyedropper_active;
                }
            }
        }
    }

    fn render_viewer_panel(&mut self, ui: &mut egui::Ui) {
        let hdr = panel_header_bar(ui, "hdr_viewer", "Preview & Scopes", self.popout_viewer, Some(self.dock_viewer));
        if hdr.toggle_popout {
            self.popout_viewer = !self.popout_viewer;
        }
        if hdr.drag_started {
            self.dragging_panel = Some(PanelId::Viewer);
        }
        if let Some(slot) = hdr.move_to_slot {
            self.move_panel_to_slot(PanelId::Viewer, slot);
        }
        let (pw, ph) = if self.app_settings.fast_scrub_proxy
            && (self.skim_preview.is_some() || (self.is_playing && self.shuttle_speed.abs() > 1.5))
        {
            ((self.preview_w / 2).max(160), (self.preview_h / 2).max(90))
        } else {
            (self.preview_w, self.preview_h)
        };
        let playhead_bucket = (self.playhead * 30.0).round() as i64;
        let skim_key = self
            .skim_preview
            .map(|(id, t)| (id, (t * 10.0).round() as i64));
        let viewer_key = (playhead_bucket, skim_key, pw, ph, self.frame_cache_epoch);
        let pointer_dragging = ui.ctx().input(|i| i.pointer.any_down());
        let expected_len = (pw * ph * 4) as usize;
        let frame_dirty = self.is_playing
            || pointer_dragging
            || self.last_viewer_key != Some(viewer_key)
            || self.last_viewer_rgba.len() != expected_len;

        let is_skim = self.skim_preview.is_some();
        if frame_dirty {
            let frame_rgba = if let Some((aid, skim_t)) = self.skim_preview {
                if let Some(asset) = self.project.assets.get(&aid) {
                    let bucket = if asset.kind == MediaKind::Image {
                        0
                    } else {
                        ((skim_t * 10.0).round() as i64) * 100
                    };
                    if let Some(cached) = self.frame_cache.get(aid, bucket) {
                        cached.rgba.clone()
                    } else {
                        if !self.pending_frames.contains(&(aid, bucket)) {
                            self.pending_frames.insert((aid, bucket));
                            enqueue_frame_decode(
                                aid,
                                bucket,
                                asset.path.clone(),
                                asset.kind,
                                skim_t,
                                pw,
                                ph,
                                self.bg_tx.clone(),
                            );
                        }
                        if let Some(nearest) = self.frame_cache.get_nearest(aid, bucket) {
                            nearest.rgba.clone()
                        } else {
                            vec![0u8; expected_len]
                        }
                    }
                } else {
                    render_timeline_frame(
                        &self.project,
                        self.playhead,
                        pw,
                        ph,
                        &mut self.frame_cache,
                        &mut self.pending_frames,
                        &self.bg_tx,
                        false,
                    )
                }
            } else {
                render_timeline_frame(
                    &self.project,
                    self.playhead,
                    pw,
                    ph,
                    &mut self.frame_cache,
                    &mut self.pending_frames,
                    &self.bg_tx,
                    false,
                )
            };
            self.last_viewer_rgba = frame_rgba;
            self.last_viewer_key = Some(viewer_key);
        }

        let viewer_actions = self.viewer.ui(
            ui,
            &mut self.project,
            self.playhead,
            self.is_playing,
            self.shuttle_speed,
            self.audio.last_peak_l,
            self.audio.last_peak_r,
            self.timeline.selected_clip_id,
            &self.last_viewer_rgba,
            pw,
            ph,
            frame_dirty,
            is_skim,
        );
        for v_act in viewer_actions {
            match v_act {
                ViewerAction::TogglePlay => self.toggle_play(),
                ViewerAction::JumpStart => {
                    self.playhead = 0.0;
                    if self.is_playing {
                        let solo = self.solo_clip();
                        self.audio.start_playback(
                            &self.project.timeline,
                            0.0,
                            self.shuttle_speed,
                            solo,
                        );
                    }
                }
                ViewerAction::OpenColorInspector => {
                    self.show_inspector = true;
                    self.inspector.active_tab = InspectorTab::Color;
                }
                ViewerAction::EnableGreenScreen => {
                    if let Some(sel) = self.timeline.selected_clip_id {
                        self.push_undo();
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == sel) {
                            c.keyer.enabled = true;
                            if !c.effects.iter().any(|e| e.kind == EffectType::Keyer) {
                                c.effects.push(EffectInstance::new(EffectType::Keyer));
                            }
                        }
                        self.show_inspector = true;
                        self.inspector.active_tab = InspectorTab::Video;
                    } else {
                        self.set_status("Select a foreground clip on the timeline to apply Green Screen Keyer");
                    }
                }
                ViewerAction::PickKeyColor(rgb) => {
                    if let Some(sel) = self.timeline.selected_clip_id {
                        self.push_undo();
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == sel) {
                            c.keyer.enabled = true;
                            c.keyer.key_color = rgb;
                        }
                        self.set_status(format!("Keyer sampled RGB({}, {}, {})", rgb[0], rgb[1], rgb[2]));
                    }
                }
            }
        }
    }

    fn render_export_contents(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let fps_options: &[( &str, Option<f64> )] = &[
            ("Match Timeline", None),
            ("23.976 fps (Cinema)", Some(23.976)),
            ("24 fps (Film)", Some(24.0)),
            ("25 fps (PAL)", Some(25.0)),
            ("29.97 fps (NTSC)", Some(29.97)),
            ("30 fps (Standard)", Some(30.0)),
            ("50 fps (Smooth PAL)", Some(50.0)),
            ("60 fps (Smooth Action)", Some(60.0)),
            ("120 fps (High Frame Rate)", Some(120.0)),
        ];
        let target_fps = fps_options[self.export_fps_idx]
            .1
            .unwrap_or(self.project.timeline.fps.max(1.0));
        let (out_w, out_h) = self.export_resolution.dimensions();

        // Liquid Glass System & Auto Max Speed Banner
        apple_glass_card(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(specs) = self.system_specs.clone() {
                    let gpu_enc = specs.encoders.iter().find(|e| e.is_gpu);
                    let has_gpu = gpu_enc.is_some();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} • {} cores • {:.0} GB RAM",
                                    specs.cpu_name, specs.cpu_cores, specs.ram_gb
                                ))
                                .strong()
                                .size(12.5)
                                .color(Color32::WHITE),
                            );
                            let speed_label = if self.app_settings.render_engine == RenderEngine::AutoGpu {
                                if let Some(ge) = gpu_enc {
                                    format!("Auto Max Speed • {}", ge.name)
                                } else {
                                    format!("Auto Max Speed • {}T CPU", specs.cpu_cores)
                                }
                            } else {
                                self.app_settings.render_engine.label().to_string()
                            };
                            apple_telemetry_pill(ui, "Engine", &speed_label, if has_gpu { FCP_GREEN } else { FCP_BLUE });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if let Some(tel) = &self.telemetry {
                                let cpu_col = if tel.cpu_usage_pct > 85.0 { FCP_RED } else if tel.cpu_usage_pct > 65.0 { FCP_AMBER } else { FCP_GREEN };
                                let ram_col = if tel.ram_pressure_pct > 85.0 { FCP_RED } else if tel.ram_pressure_pct > 70.0 { FCP_AMBER } else { FCP_BLUE };
                                apple_telemetry_pill(ui, "CPU", &format!("{:.0}%", tel.cpu_usage_pct), cpu_col);
                                apple_telemetry_pill(ui, "RAM", &format!("{:.0}%", tel.ram_pressure_pct), ram_col);
                                apple_telemetry_pill(ui, "Disk Free", &format!("{:.1} GB", tel.disk_free_gb), TEXT_SECONDARY);
                            }
                            let pixels = (out_w as u64) * (out_h as u64);
                            let (load_txt, load_col) = if self.export_format.is_audio_only() {
                                ("Instant audio export", FCP_GREEN)
                            } else if pixels >= 6144 * 3160 && specs.recommended_tier == PerformanceTier::LowEnd {
                                ("Heavy for your specs — lower resolution or use B-Tier H.264", FCP_RED)
                            } else if pixels >= 3840 * 2160 && !has_gpu {
                                ("4K+ CPU render — may take a while", FCP_AMBER)
                            } else if has_gpu && !matches!(self.export_format, ExportFormat::Av1Mp4 | ExportFormat::Vp9Webm) {
                                ("★ Hardware GPU + Multi-Core Accelerated", FCP_GREEN)
                            } else {
                                ("Multi-core CPU optimized", FCP_BLUE)
                            };
                            ui.label(egui::RichText::new(load_txt).size(11.0).color(load_col));
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("★ Apply Recommended").on_hover_text("Automatically pick the best Format, Resolution & Quality for your system specs").clicked() {
                            match specs.recommended_tier {
                                PerformanceTier::Beefy => {
                                    self.export_format = ExportFormat::HevcMp4;
                                    self.export_resolution = ExportResolution::Uhd4K;
                                    self.export_crf = 16;
                                    self.export_audio_bitrate = 256;
                                }
                                PerformanceTier::LowEnd => {
                                    self.export_format = ExportFormat::H264CompactMp4;
                                    self.export_resolution = ExportResolution::Hd720p;
                                    self.export_crf = 22;
                                    self.export_audio_bitrate = 128;
                                }
                                _ => {
                                    self.export_format = ExportFormat::H264Mp4;
                                    self.export_resolution = ExportResolution::FullHd1080p;
                                    self.export_crf = 18;
                                    self.export_audio_bitrate = 192;
                                }
                            }
                            self.export_fps_idx = 0;
                            self.set_status("Applied system-recommended export settings");
                        }
                    });
                } else {
                    ui.spinner();
                    ui.label("Detecting your system specs for export recommendations…");
                }
            });
        });

        ui.add_space(10.0);

        ui.columns(2, |cols| {
            // LEFT COLUMN: Format Tier List, Resolution Tier List, FPS, Quality, Audio
            cols[0].vertical(|ui| {
                apple_glass_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Format (Best to Lowest)").strong().color(Color32::WHITE));
                        let tier_col = match self.export_format.tier_badge() {
                            "BEST / MASTER" => FCP_AMBER,
                            "HIGH QUALITY" => FCP_GREEN,
                            "STANDARD" => FCP_BLUE,
                            "LIGHT / COMPACT" => TEXT_SECONDARY,
                            _ => FCP_PURPLE,
                        };
                        egui::Frame::new()
                            .fill(tier_col.gamma_multiply(0.2))
                            .stroke(egui::Stroke::new(1.0_f32, tier_col))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(self.export_format.tier_badge()).size(10.0).strong().color(tier_col));
                            });
                    });

                    egui::ComboBox::from_id_salt("exp_fmt_cb")
                        .selected_text(self.export_format.label())
                        .width(ui.available_width() - 4.0)
                        .show_ui(ui, |ui| {
                            let mut last_cat = "";
                            for &fmt in ExportFormat::all() {
                                let cat = fmt.category_name();
                                if cat != last_cat {
                                    if !last_cat.is_empty() {
                                        ui.separator();
                                    }
                                    ui.label(egui::RichText::new(cat).size(10.5).strong().color(FCP_BLUE));
                                    last_cat = cat;
                                }
                                ui.selectable_value(&mut self.export_format, fmt, fmt.label());
                            }
                        });
                    ui.label(
                        egui::RichText::new(self.export_format.description())
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );

                    if !self.export_format.is_audio_only() {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Resolution (8K down to CRT)").strong().color(Color32::WHITE));
                        egui::ComboBox::from_id_salt("exp_res_cb")
                            .selected_text(self.export_resolution.label())
                            .width(ui.available_width() - 4.0)
                            .show_ui(ui, |ui| {
                                for &res in ExportResolution::all() {
                                    ui.selectable_value(&mut self.export_resolution, res, res.label());
                                }
                            });

                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Frame Rate").strong().color(Color32::WHITE));
                        let fps_lbl = if self.export_fps_idx == 0 {
                            format!("Match Timeline ({:.2} fps)", self.project.timeline.fps)
                        } else {
                            fps_options[self.export_fps_idx].0.to_string()
                        };
                        egui::ComboBox::from_id_salt("exp_fps_cb")
                            .selected_text(fps_lbl)
                            .width(ui.available_width() - 4.0)
                            .show_ui(ui, |ui| {
                                for (i, (lbl, _)) in fps_options.iter().enumerate() {
                                    let txt = if i == 0 {
                                        format!("Match Timeline ({:.2} fps)", self.project.timeline.fps)
                                    } else {
                                        lbl.to_string()
                                    };
                                    ui.selectable_value(&mut self.export_fps_idx, i, txt);
                                }
                            });

                        ui.add_space(8.0);
                        let q_desc = match self.export_crf {
                            10..=14 => "Master Quality (Huge file)",
                            15..=18 => "High Quality (Visually crisp)",
                            19..=22 => "Balanced (Great size & look)",
                            _ => "Compact / Web (Smaller file)",
                        };
                        ui.label(egui::RichText::new(format!("Video Quality: CRF {} — {}", self.export_crf, q_desc)).strong().color(Color32::WHITE));
                        ui.add(egui::Slider::new(&mut self.export_crf, 10..=28).text("Lower = sharper"));
                    }

                    if self.export_format.has_audio() {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Audio Settings").strong().color(Color32::WHITE));
                        ui.horizontal(|ui| {
                            if self.export_format != ExportFormat::AudioWav {
                                egui::ComboBox::from_id_salt("exp_abit_cb")
                                    .selected_text(format!("{} kbps", self.export_audio_bitrate))
                                    .width(110.0)
                                    .show_ui(ui, |ui| {
                                        for br in [96u32, 128, 192, 256, 320] {
                                            ui.selectable_value(&mut self.export_audio_bitrate, br, format!("{} kbps", br));
                                        }
                                    });
                            } else {
                                ui.label(egui::RichText::new("Lossless 16-bit PCM").color(TEXT_SECONDARY));
                            }
                            egui::ComboBox::from_id_salt("exp_asr_cb")
                                .selected_text(format!("{:.1} kHz", self.export_audio_sample_rate as f32 / 1000.0))
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    for sr in [44100u32, 48000, 96000] {
                                        ui.selectable_value(
                                            &mut self.export_audio_sample_rate,
                                            sr,
                                            format!("{:.1} kHz", sr as f32 / 1000.0),
                                        );
                                    }
                                });
                        });
                    }
                });
            });

            // RIGHT COLUMN: Live Output Preview + File Size & Export Time Estimator
            cols[1].vertical(|ui| {
                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Live Output Preview").strong().color(Color32::WHITE));
                    ui.add_space(4.0);
                    let prev_box_w = (ui.available_width() - 4.0).max(200.0);
                    let prev_box_h = 160.0;

                    let (sim_w, sim_h) = if self.export_format.is_audio_only() {
                        (320, 180)
                    } else {
                        let quality_scale = match self.export_crf {
                            24..=28 => 0.45,
                            20..=23 => 0.7,
                            _ => 1.0,
                        };
                        let sw = ((out_w as f32 * quality_scale).round() as u32).clamp(160, 480);
                        let sh = ((out_h as f32 * quality_scale).round() as u32).clamp(90, 320);
                        (sw, sh)
                    };
                    let preview_key = (
                        (self.playhead * 10.0).round() as i64,
                        sim_w,
                        sim_h,
                        self.export_format.is_audio_only(),
                    );
                    if !self.export_format.is_audio_only()
                        && (self.export_preview_key != Some(preview_key)
                            || self.export_preview_tex.is_none())
                    {
                        let rgba = render_timeline_frame(
                            &self.project,
                            self.playhead,
                            sim_w,
                            sim_h,
                            &mut self.frame_cache,
                            &mut self.pending_frames,
                            &self.bg_tx,
                            false,
                        );
                        if rgba.len() == (sim_w * sim_h * 4) as usize {
                            let img = egui::ColorImage::from_rgba_unmultiplied(
                                [sim_w as usize, sim_h as usize],
                                &rgba,
                            );
                            match &mut self.export_preview_tex {
                                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                                None => {
                                    self.export_preview_tex = Some(ctx.load_texture(
                                        "export_live_preview",
                                        img,
                                        egui::TextureOptions::LINEAR,
                                    ));
                                }
                            }
                            self.export_preview_key = Some(preview_key);
                        }
                    }

                    let (box_rect, _) = ui.allocate_exact_size(Vec2::new(prev_box_w, prev_box_h), Sense::hover());
                    ui.painter().rect_filled(box_rect, egui::CornerRadius::same(10), Color32::BLACK);
                    if self.export_format.is_audio_only() {
                        ui.painter().text(
                            box_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("Audio Only\n{:.1} kHz • {} kbps", self.export_audio_sample_rate as f32 / 1000.0, self.export_audio_bitrate),
                            egui::FontId::proportional(14.0),
                            TEXT_SECONDARY,
                        );
                    } else if let Some(tex) = &self.export_preview_tex {
                        let aspect = (out_w as f32 / out_h.max(1) as f32).clamp(0.4, 3.0);
                        let mut dw = box_rect.width() - 8.0;
                        let mut dh = dw / aspect;
                        if dh > box_rect.height() - 8.0 {
                            dh = box_rect.height() - 8.0;
                            dw = dh * aspect;
                        }
                        let img_rect = Rect::from_center_size(box_rect.center(), Vec2::new(dw, dh));
                        ui.painter().image(
                            tex.id(),
                            img_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.painter().text(
                            box_rect.left_top() + Vec2::new(8.0, 6.0),
                            egui::Align2::LEFT_TOP,
                            format!("{}×{} • {:.2} fps", out_w, out_h, target_fps),
                            egui::FontId::monospace(10.5),
                            Color32::WHITE,
                        );
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);

                    let dur_secs = self.project.timeline.total_duration().max(1.0);
                    let mp_ratio = ((out_w as f64 * out_h as f64) / (1920.0 * 1080.0)).max(0.08);
                    let fps_ratio = (target_fps / 30.0).max(0.4);
                    let crf_factor = 2.0_f64.powf((18.0 - self.export_crf as f64) / 6.0);
                    let video_mbps = match self.export_format {
                        ExportFormat::ProRes4444Mov => 330.0 * mp_ratio * fps_ratio,
                        ExportFormat::ProRes422HQMov => 220.0 * mp_ratio * fps_ratio,
                        ExportFormat::ProRes422Mov => 147.0 * mp_ratio * fps_ratio,
                        ExportFormat::HevcMp4 => 9.0 * mp_ratio * fps_ratio * crf_factor,
                        ExportFormat::Av1Mp4 => 6.5 * mp_ratio * fps_ratio * crf_factor,
                        ExportFormat::Vp9Webm => 8.0 * mp_ratio * fps_ratio * crf_factor,
                        ExportFormat::H264Mp4 => 14.0 * mp_ratio * fps_ratio * crf_factor,
                        ExportFormat::H264CompactMp4 => 6.0 * mp_ratio * fps_ratio * crf_factor,
                        ExportFormat::AnimatedGif => 18.0 * mp_ratio * (fps_ratio.min(0.6)),
                        ExportFormat::AudioWav | ExportFormat::AudioMp3 => 0.0,
                    };
                    let audio_mbps = if !self.export_format.has_audio() {
                        0.0
                    } else if self.export_format == ExportFormat::AudioWav {
                        (self.export_audio_sample_rate as f64 * 2.0 * 16.0) / 1_000_000.0
                    } else {
                        self.export_audio_bitrate as f64 / 1000.0
                    };
                    let est_mb = ((video_mbps + audio_mbps) * dur_secs) / 8.0;
                    let size_str = if est_mb >= 1024.0 {
                        format!("{:.2} GB", est_mb / 1024.0)
                    } else {
                        format!("{:.1} MB", est_mb)
                    };

                    let cores = self.system_specs.as_ref().map(|s| s.cpu_cores).unwrap_or(4) as f64;
                    let has_gpu = self.system_specs.as_ref().map(|s| s.encoders.iter().any(|e| e.is_gpu)).unwrap_or(false);
                    let codec_slowness = match self.export_format {
                        ExportFormat::Av1Mp4 => 3.5,
                        ExportFormat::Vp9Webm => 2.8,
                        ExportFormat::ProRes4444Mov | ExportFormat::ProRes422HQMov | ExportFormat::ProRes422Mov => 0.55,
                        ExportFormat::HevcMp4 => if has_gpu { 0.45 } else { 2.2 },
                        ExportFormat::H264Mp4 | ExportFormat::H264CompactMp4 => if has_gpu { 0.3 } else { 1.1 },
                        ExportFormat::AnimatedGif => 1.5,
                        ExportFormat::AudioWav | ExportFormat::AudioMp3 => 0.05,
                    };
                    let est_secs = (dur_secs * mp_ratio.powf(0.85) * fps_ratio * codec_slowness * (4.0 / cores.max(2.0))).max(1.0);
                    let time_str = if est_secs < 60.0 {
                        format!("~{} sec", est_secs.round() as u64)
                    } else if est_secs < 3600.0 {
                        let m = (est_secs / 60.0).floor() as u64;
                        let s = (est_secs % 60.0).round() as u64;
                        format!("~{} min {} sec", m, s)
                    } else {
                        let h = (est_secs / 3600.0).floor() as u64;
                        let m = ((est_secs % 3600.0) / 60.0).round() as u64;
                        format!("~{} hr {} min", h, m)
                    };

                    egui::Grid::new("export_est_grid")
                        .num_columns(2)
                        .spacing([14.0, 5.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Timeline Duration:").color(TEXT_MUTED));
                            ui.label(format!("{:.1} sec", dur_secs));
                            ui.end_row();

                            ui.label(egui::RichText::new("Estimated File Size:").color(TEXT_MUTED));
                            ui.label(egui::RichText::new(size_str).strong().color(FCP_BLUE));
                            ui.end_row();

                            ui.label(egui::RichText::new("Estimated Export Time:").color(TEXT_MUTED));
                            ui.label(egui::RichText::new(time_str).strong().color(Color32::WHITE));
                            ui.end_row();

                            ui.label(egui::RichText::new("Audio Output:").color(TEXT_MUTED));
                            let aud_sum = if !self.export_format.has_audio() {
                                "Silent (No Audio)".to_string()
                            } else if self.export_format == ExportFormat::AudioWav {
                                format!("Stereo • {:.1} kHz • PCM", self.export_audio_sample_rate as f32 / 1000.0)
                            } else {
                                format!("Stereo • {:.1} kHz • {} kbps", self.export_audio_sample_rate as f32 / 1000.0, self.export_audio_bitrate)
                            };
                            ui.label(aud_sum);
                            ui.end_row();
                        });
                });
            });
        });

        ui.add_space(10.0);
        if let Some((prog, msg)) = &self.export_progress {
            ui.add(egui::ProgressBar::new(*prog).text(msg));
        } else {
            ui.horizontal(|ui| {
                if ui.button("Export File…").on_hover_text("Choose destination and render your video or audio file").clicked() {
                    let ext = self.export_format.extension();
                    if let Some(out_path) = rfd::FileDialog::new()
                        .set_file_name(format!("{}.{}", self.project.name, ext))
                        .add_filter(ext, &[ext])
                        .save_file()
                    {
                        let settings = ExportSettings {
                            format: self.export_format,
                            width: out_w,
                            height: out_h,
                            fps: target_fps,
                            crf: self.export_crf,
                            audio_bitrate_kbps: self.export_audio_bitrate,
                            audio_sample_rate: self.export_audio_sample_rate,
                            output_path: out_path,
                            render_engine: self.app_settings.render_engine,
                            worker_threads: self.app_settings.worker_threads,
                            custom_ffmpeg_flags: self.app_settings.custom_ffmpeg_flags.clone(),
                        };
                        let proj = self.project.clone();
                        let acache = self.audio.cache.clone();
                        let tx = self.bg_tx.clone();
                        self.export_progress = Some((0.01, "Starting export…".to_string()));
                        std::thread::spawn(move || {
                            run_export(proj, acache, settings, tx);
                        });
                    }
                }
                if ui.button("Close").on_hover_text("Close Share / Export window").clicked() {
                    self.show_export_modal = false;
                }
            });
        }
    }

    fn render_project_settings_contents(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Project Name:");
            ui.text_edit_singleline(&mut self.project.name);
        });
        ui.horizontal(|ui| {
            ui.label("Resolution:");
            ui.add(egui::DragValue::new(&mut self.project.timeline.width).range(320..=7680));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut self.project.timeline.height).range(240..=4320));
        });
        egui::ComboBox::from_label("Frame Rate")
            .selected_text(format!("{:.2} fps", self.project.timeline.fps))
            .show_ui(ui, |ui| {
                for fps in [23.976, 24.0, 25.0, 29.97, 30.0, 50.0, 60.0, 120.0] {
                    ui.selectable_value(&mut self.project.timeline.fps, fps, format!("{} fps", fps));
                }
            });
        ui.add_space(10.0);
        if ui.button("Done").clicked() {
            self.show_project_settings = false;
        }
    }

    fn render_shortcuts_contents(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (k, d) in [
                ("Space / J / K / L", "Play/Pause & Shuttle (-8x .. +8x)"),
                ("← / → (Shift)", "Step 1 frame (or 10 frames)"),
                ("E / W / Q / D", "Append / Insert / Connect / Overwrite"),
                ("A / T / P / R / B / Z / H", "Select / Trim / Position / Range / Blade / Zoom / Hand"),
                ("Cmd+C / Cmd+X / Cmd+V", "Copy / Cut / Paste (overlapping in Position mode)"),
                ("Cmd+Shift+V / Cmd+D", "Paste Attributes / Duplicate Clip"),
                ("Cmd+B / Cmd+Shift+B", "Blade Selected / Blade All Lanes"),
                ("Opt+[ / Opt+] / , / .", "Trim Start / Trim End / Nudge 1 Frame"),
                ("Cmd+Shift+S / Opt+S / Shift+S", "Detach Audio / Solo Clip / Audio Skimming"),
                ("V / M / N / S", "Enable Clip / Marker / Snapping / Skimming"),
                ("F / I / O / Opt+X / Opt+W", "Favorite / In / Out / Clear Range / Insert Gap"),
                ("Backspace / Shift+Backspace", "Ripple Delete / Delete with Gap"),
                ("Cmd+I / Cmd+E / Cmd+Z / Cmd+4 / Cmd+7", "Import / Export / Undo / Inspector / Scopes"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(k).strong().monospace().color(FCP_BLUE));
                    ui.label(d);
                });
            }
            ui.add_space(10.0);
            if ui.button("Close").clicked() {
                self.show_shortcuts_help = false;
            }
        });
    }

    fn render_settings_contents(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Rusty Cut Pro")
                    .strong()
                    .size(17.0)
                    .color(Color32::WHITE),
            );
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(229, 107, 56, 36))
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(229, 107, 56, 130)))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("v1.0.0")
                            .size(11.0)
                            .strong()
                            .color(FCP_BLUE),
                    );
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(24, 19, 20, 220))
                    .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ui.selectable_label(self.settings_advanced, "Advanced").on_hover_text("Show timeline, color, cache & FFmpeg settings").clicked() {
                                self.settings_advanced = true;
                            }
                            if ui.selectable_label(!self.settings_advanced, "Basic").on_hover_text("Show live telemetry, hardware specs, performance & export defaults").clicked() {
                                self.settings_advanced = false;
                            }
                        });
                    });
            });
        });
        ui.add_space(10.0);

        let cores = self.system_specs.as_ref().map(|s| s.cpu_cores).unwrap_or(4);
        let mut changed = false;

        egui::ScrollArea::vertical().show(ui, |ui| {
            if !self.settings_advanced {
                // Live Task Manager Telemetry Card
                apple_glass_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Live System Telemetry")
                                .strong()
                                .size(13.5)
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mode_col = if self.app_settings.tier == PerformanceTier::Auto { FCP_GREEN } else { TEXT_SECONDARY };
                            let mode_txt = if self.app_settings.tier == PerformanceTier::Auto {
                                self.auto_status_label.as_str()
                            } else {
                                "Manual Profile Active"
                            };
                            apple_telemetry_pill(ui, "Mode", mode_txt, mode_col);
                        });
                    });
                    ui.add_space(6.0);
                    if let Some(tel) = &self.telemetry {
                        ui.horizontal_wrapped(|ui| {
                            let cpu_col = if tel.cpu_usage_pct > 85.0 { FCP_RED } else if tel.cpu_usage_pct > 65.0 { FCP_AMBER } else { FCP_GREEN };
                            let ram_col = if tel.ram_pressure_pct > 85.0 { FCP_RED } else if tel.ram_pressure_pct > 70.0 { FCP_AMBER } else { FCP_BLUE };
                            apple_telemetry_pill(ui, "CPU", &format!("{:.0}%", tel.cpu_usage_pct), cpu_col);
                            apple_telemetry_pill(
                                ui,
                                "RAM",
                                &format!("{:.1} / {:.1} GB ({:.0}%)", tel.ram_used_gb, tel.ram_total_gb, tel.ram_pressure_pct),
                                ram_col,
                            );
                            apple_telemetry_pill(ui, "Disk Free", &format!("{:.1} GB", tel.disk_free_gb), TEXT_SECONDARY);
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new("Sampling CPU, RAM & Disk telemetry…").size(11.5).color(TEXT_MUTED));
                        });
                    }
                });

                ui.add_space(10.0);

                apple_glass_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("System Hardware Specifications")
                                .strong()
                                .size(13.5)
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Re-Scan").on_hover_text("Re-detect CPU, RAM, GPU, Disk, and hardware video encoders").clicked() {
                                self.system_specs = None;
                                self.trigger_hw_scan();
                            }
                        });
                    });
                    ui.add_space(6.0);

                    if let Some(specs) = self.system_specs.clone() {
                        let cpu_clock = specs
                            .cpu_ghz
                            .map(|g| format!("{:.2} GHz", g))
                            .unwrap_or_else(|| "Dynamic Boost".to_string());
                        let ram_speed = specs
                            .ram_mhz
                            .map(|m| format!("{} MHz ({})", m, specs.ram_type))
                            .unwrap_or_else(|| specs.ram_type.clone());

                        egui::Grid::new("hw_specs_grid")
                            .num_columns(2)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new("Operating System").color(TEXT_MUTED));
                                ui.label(&specs.os_name);
                                ui.end_row();

                                ui.label(egui::RichText::new("Processor (CPU)").color(TEXT_MUTED));
                                ui.label(format!("{}  •  {} cores  •  {}", specs.cpu_name, specs.cpu_cores, cpu_clock));
                                ui.end_row();

                                ui.label(egui::RichText::new("Memory (RAM)").color(TEXT_MUTED));
                                ui.label(format!("{:.1} GB  •  {}", specs.ram_gb, ram_speed));
                                ui.end_row();

                                ui.label(egui::RichText::new("Storage (Free)").color(TEXT_MUTED));
                                ui.label(format!("{:.1} GB available", specs.disk_free_gb));
                                ui.end_row();

                                ui.label(egui::RichText::new("Graphics (GPU)").color(TEXT_MUTED));
                                if specs.gpus.is_empty() {
                                    ui.label("No dedicated GPU detected (CPU rendering)");
                                } else {
                                    ui.vertical(|ui| {
                                        for g in &specs.gpus {
                                            ui.label(format!("{} ({})", g.name, g.vram_label));
                                        }
                                    });
                                }
                                ui.end_row();
                            });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Available Video Renderers")
                                .strong()
                                .size(12.0)
                                .color(FCP_BLUE),
                        );
                        ui.add_space(4.0);
                        if specs.encoders.is_empty() {
                            ui.label(
                                egui::RichText::new("FFmpeg not detected — install ffmpeg to enable GPU & CPU video export.")
                                    .size(11.5)
                                    .color(FCP_AMBER),
                            );
                        } else {
                            for enc in &specs.encoders {
                                ui.horizontal(|ui| {
                                    let badge_col = if enc.is_gpu { FCP_GREEN } else { TEXT_MUTED };
                                    let badge_txt = if enc.is_gpu { "GPU" } else { "CPU" };
                                    ui.label(
                                        egui::RichText::new(format!("[{}]", badge_txt))
                                            .strong()
                                            .monospace()
                                            .color(badge_col),
                                    );
                                    ui.label(egui::RichText::new(&enc.name).strong());
                                    ui.label(
                                        egui::RichText::new(format!("— {} • {}", enc.kind_label, enc.supported_formats))
                                            .size(11.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                });
                            }
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Scanning CPU, RAM, GPU, and hardware video encoders…");
                        });
                    }
                });

                ui.add_space(10.0);

                apple_glass_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Performance & Auto Optimization")
                                .strong()
                                .size(13.5)
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(specs) = self.system_specs.clone() {
                                if ui.button("Apply Recommended").on_hover_text("Automatically configure Rusty Cut Pro for your computer's hardware").clicked() {
                                    self.app_settings.apply_preset(specs.recommended_tier, specs.cpu_cores);
                                    self.apply_app_settings();
                                    self.set_status("Applied recommended performance profile");
                                }
                            }
                        });
                    });
                    ui.label(
                        egui::RichText::new("Auto (Adaptive) monitors live CPU & RAM to keep scrubbing smooth, or choose a fixed / custom profile.")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        if ui.selectable_label(self.app_settings.tier == PerformanceTier::Auto, "Auto (Adaptive)").on_hover_text("Dynamically scales preview & cache based on live CPU/RAM usage while keeping exports full-speed").clicked() {
                            self.app_settings.apply_preset(PerformanceTier::Auto, cores);
                            self.apply_app_settings();
                            self.apply_auto_optimization();
                        }
                        if ui.selectable_label(self.app_settings.tier == PerformanceTier::LowEnd, "Low-Spec").on_hover_text("Ultra-lightweight 360p preview, compact 720p export, low RAM usage").clicked() {
                            self.app_settings.apply_preset(PerformanceTier::LowEnd, cores);
                            self.apply_app_settings();
                        }
                        if ui.selectable_label(self.app_settings.tier == PerformanceTier::Balanced, "Mid-Range").on_hover_text("Balanced 480p preview & 1080p H.264 export for everyday laptops").clicked() {
                            self.app_settings.apply_preset(PerformanceTier::Balanced, cores);
                            self.apply_app_settings();
                        }
                        if ui.selectable_label(self.app_settings.tier == PerformanceTier::Beefy, "High-Performance").on_hover_text("Full 720p preview, 4K HEVC export & high RAM cache").clicked() {
                            self.app_settings.apply_preset(PerformanceTier::Beefy, cores);
                            self.apply_app_settings();
                        }
                        if ui.selectable_label(self.app_settings.tier == PerformanceTier::Custom, "Custom").on_hover_text("Force any manual preview or export resolution (may stutter on slower hardware)").clicked() {
                            self.app_settings.tier = PerformanceTier::Custom;
                        }
                    });
                    ui.add_space(8.0);
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Viewer Preview Quality").strong());
                            ui.label(egui::RichText::new("Lower resolution keeps scrubbing responsive on lower-power GPUs").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("basic_preview_q")
                                .selected_text(self.app_settings.preview_quality.label())
                                .show_ui(ui, |ui| {
                                    for &q in PreviewQuality::all() {
                                        if ui.selectable_value(&mut self.app_settings.preview_quality, q, q.label()).changed() {
                                            self.app_settings.tier = PerformanceTier::Custom;
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Video Render Engine").strong());
                            ui.label(egui::RichText::new("Select GPU hardware acceleration or CPU encoding for exports").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("basic_render_eng")
                                .selected_text(self.app_settings.render_engine.label())
                                .show_ui(ui, |ui| {
                                    for &eng in RenderEngine::all() {
                                        if ui.selectable_value(&mut self.app_settings.render_engine, eng, eng.label()).changed() {
                                            self.app_settings.tier = PerformanceTier::Custom;
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();

                    if let Some(specs) = self.system_specs.clone() {
                        if !specs.gpus.is_empty() {
                            let gpu_label = |idx: Option<usize>| -> String {
                                match idx {
                                    None => "Auto (Smart)".to_string(),
                                    Some(i) => specs
                                        .gpus
                                        .get(i)
                                        .map(|g| g.name.clone())
                                        .unwrap_or_else(|| "Auto (Smart)".to_string()),
                                }
                            };
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Video Editor / Export GPU").strong());
                                    ui.label(egui::RichText::new("Assign a GPU for timeline playback & export").size(11.0).color(TEXT_MUTED));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    egui::ComboBox::from_id_salt("set_editor_gpu")
                                        .selected_text(gpu_label(self.app_settings.editor_gpu_idx))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.app_settings.editor_gpu_idx, None, "Auto (Smart)");
                                            for (i, g) in specs.gpus.iter().enumerate() {
                                                ui.selectable_value(&mut self.app_settings.editor_gpu_idx, Some(i), &g.name);
                                            }
                                        });
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("Editing Agent GPU").strong());
                                    ui.label(egui::RichText::new("Optionally run the local agent on a separate GPU / iGPU").size(11.0).color(TEXT_MUTED));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    egui::ComboBox::from_id_salt("set_agent_gpu")
                                        .selected_text(gpu_label(self.app_settings.agent_gpu_idx))
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.app_settings.agent_gpu_idx, None, "Auto (Smart)");
                                            for (i, g) in specs.gpus.iter().enumerate() {
                                                ui.selectable_value(&mut self.app_settings.agent_gpu_idx, Some(i), &g.name);
                                            }
                                        });
                                });
                            });
                            ui.separator();
                        }
                    }

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Auto-Save Interval").strong());
                            ui.label(egui::RichText::new("Automatically preserves your project, playhead, and timeline").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("basic_autosave")
                                .selected_text(format!("Every {}s", self.app_settings.autosave_secs))
                                .show_ui(ui, |ui| {
                                    for secs in [5u64, 10, 30, 60] {
                                        ui.selectable_value(&mut self.app_settings.autosave_secs, secs, format!("Every {} seconds", secs));
                                    }
                                });
                        });
                    });
                });

                ui.add_space(10.0);
                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Default Export & Share Settings (Synced with Share)").strong().size(13.5).color(Color32::WHITE));
                    ui.label(egui::RichText::new("Any format, resolution (8K down to CRT), FPS, or audio setting chosen here is immediately applied to Share / Export.").size(11.0).color(TEXT_MUTED));
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Default Format (Best to Lowest)").strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("set_def_fmt")
                                .selected_text(self.app_settings.default_export_format.label())
                                .width(240.0)
                                .show_ui(ui, |ui| {
                                    let mut last_cat = "";
                                    for &fmt in ExportFormat::all() {
                                        let cat = fmt.category_name();
                                        if cat != last_cat {
                                            if !last_cat.is_empty() {
                                                ui.separator();
                                            }
                                            ui.label(egui::RichText::new(cat).size(10.5).strong().color(FCP_BLUE));
                                            last_cat = cat;
                                        }
                                        if ui.selectable_value(&mut self.app_settings.default_export_format, fmt, fmt.label()).changed() {
                                            self.app_settings.tier = PerformanceTier::Custom;
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Default Resolution (8K – CRT)").strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("set_def_res")
                                .selected_text(self.app_settings.default_export_resolution.label())
                                .width(240.0)
                                .show_ui(ui, |ui| {
                                    for &res in ExportResolution::all() {
                                        if ui.selectable_value(&mut self.app_settings.default_export_resolution, res, res.label()).changed() {
                                            self.app_settings.tier = PerformanceTier::Custom;
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();

                    let fps_labels = [
                        "Match Timeline",
                        "23.976 fps (Cinema)",
                        "24 fps (Film)",
                        "25 fps (PAL)",
                        "29.97 fps (NTSC)",
                        "30 fps (Standard)",
                        "50 fps (Smooth PAL)",
                        "60 fps (Smooth Action)",
                        "120 fps (High Frame Rate)",
                    ];
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Default Frame Rate").strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let idx = self.app_settings.default_export_fps_idx.min(fps_labels.len() - 1);
                            egui::ComboBox::from_id_salt("set_def_fps")
                                .selected_text(fps_labels[idx])
                                .width(200.0)
                                .show_ui(ui, |ui| {
                                    for (i, lbl) in fps_labels.iter().enumerate() {
                                        if ui.selectable_value(&mut self.app_settings.default_export_fps_idx, i, *lbl).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Default Audio Output").strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("set_def_asr")
                                .selected_text(format!("{:.1} kHz", self.app_settings.default_audio_sample_rate as f32 / 1000.0))
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    for sr in [44100u32, 48000, 96000] {
                                        if ui.selectable_value(&mut self.app_settings.default_audio_sample_rate, sr, format!("{:.1} kHz", sr as f32 / 1000.0)).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            egui::ComboBox::from_id_salt("set_def_abr")
                                .selected_text(format!("{} kbps", self.app_settings.default_audio_bitrate_kbps))
                                .width(105.0)
                                .show_ui(ui, |ui| {
                                    for br in [96u32, 128, 192, 256, 320] {
                                        if ui.selectable_value(&mut self.app_settings.default_audio_bitrate_kbps, br, format!("{} kbps", br)).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                });
                ui.add_space(10.0);
                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Appearance, Theme & Background Image").strong().size(13.5).color(Color32::WHITE));
                    ui.label(egui::RichText::new("Customize colors or add a subtle translucent background image (never shown inside the Timeline).").size(11.0).color(TEXT_MUTED));
                    ui.add_space(6.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Theme Preset:").strong());
                        for preset in [ThemePreset::Rusty, ThemePreset::OledBlack, ThemePreset::Custom] {
                            if ui.selectable_label(self.app_settings.theme_preset == preset, preset.label()).clicked() {
                                self.app_settings.theme_preset = preset;
                                if preset == ThemePreset::Rusty {
                                    self.app_settings.theme_accent_rgb = [229, 107, 56];
                                    self.app_settings.theme_bg_rgb = [26, 23, 24];
                                }
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Accent Color:").strong());
                        if ui.color_edit_button_srgb(&mut self.app_settings.theme_accent_rgb).changed() {
                            if self.app_settings.theme_preset == ThemePreset::Rusty {
                                self.app_settings.theme_preset = ThemePreset::Custom;
                            }
                            changed = true;
                        }
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("Surface Color:").strong());
                        if ui.color_edit_button_srgb(&mut self.app_settings.theme_bg_rgb).changed() {
                            self.app_settings.theme_preset = ThemePreset::Custom;
                            changed = true;
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Background Image:").strong());
                        if ui.button("Choose Image…").on_hover_text("Pick a PNG, JPG, or WebP image to display subtly behind panels (not in Timeline)").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                                .pick_file()
                            {
                                self.app_settings.bg_image_path = Some(path);
                                changed = true;
                            }
                        }
                        if self.app_settings.bg_image_path.is_some() {
                            if ui.button("Clear").on_hover_text("Remove custom background image").clicked() {
                                self.app_settings.bg_image_path = None;
                                changed = true;
                            }
                        }
                    });
                    if let Some(ref bgp) = self.app_settings.bg_image_path {
                        let name = bgp.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(egui::RichText::new(format!("Active: {}", name)).size(11.0).color(TEXT_SECONDARY));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Image Opacity:").size(11.5).color(TEXT_SECONDARY));
                            ui.add(egui::Slider::new(&mut self.app_settings.bg_image_opacity, 0.0..=0.30).fixed_decimals(2));
                        });
                    }
                });
            } else {
                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Timeline & Editing Defaults").strong().size(13.5).color(Color32::WHITE));
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Still Image Duration").strong());
                            ui.label(egui::RichText::new("Default clip length when adding photos or graphics").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::DragValue::new(&mut self.app_settings.default_still_duration_secs).speed(0.1).range(0.5..=60.0).suffix(" s"));
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Default Transition Duration").strong());
                            ui.label(egui::RichText::new("Duration of Cross Dissolve and Fade transitions").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::DragValue::new(&mut self.app_settings.default_transition_secs).speed(0.05).range(0.1..=5.0).suffix(" s"));
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Magnetic Snapping Tolerance").strong());
                            ui.label(egui::RichText::new("Snap radius in pixels around playhead, markers, and clip edits").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(egui::Slider::new(&mut self.app_settings.timeline_snap_px, 2.0..=24.0).suffix(" px"));
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Video Skimming").strong());
                            ui.label(egui::RichText::new("Preview frames under the pointer (S)").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            apple_toggle(ui, &mut self.timeline.skimming);
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Audio Skimming").strong());
                            ui.label(egui::RichText::new("Scrub audio under the pointer (Shift+S)").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            apple_toggle(ui, &mut self.timeline.audio_skimming);
                        });
                    });
                });

                ui.add_space(10.0);

                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Playback, Color & Proxy Pipeline").strong().size(13.5).color(Color32::WHITE));
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Hardware-Accelerated Decode").strong());
                            ui.label(egui::RichText::new("Use VideoToolbox / NVDEC / VA-API for H.264, HEVC, and ProRes").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if apple_toggle(ui, &mut self.app_settings.hw_decode_accel).changed() {
                                self.app_settings.tier = PerformanceTier::Custom;
                            }
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Fast Scrubbing Proxy Mode").strong());
                            ui.label(egui::RichText::new("Reduces decode overhead while dragging the playhead or skimming").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if apple_toggle(ui, &mut self.app_settings.fast_scrub_proxy).changed() {
                                self.app_settings.tier = PerformanceTier::Custom;
                                changed = true;
                            }
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Wide-Gamut Color Pipeline").strong());
                            ui.label(egui::RichText::new("High-precision color wheels, Log-to-Rec.709 LUTs, and Green Screen Keyer").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            apple_toggle(ui, &mut self.app_settings.gpu_color_pipeline);
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Background Proxy Transcoding").strong());
                            ui.label(egui::RichText::new("Generate lightweight proxy media for high-bitrate 4K and ProRes clips").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if apple_toggle(ui, &mut self.app_settings.background_proxy_transcode).changed() {
                                self.app_settings.tier = PerformanceTier::Custom;
                            }
                        });
                    });
                });

                ui.add_space(10.0);

                apple_glass_card(ui, |ui| {
                    ui.label(egui::RichText::new("Memory Cache, Worker Threads & FFmpeg").strong().size(13.5).color(Color32::WHITE));
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("RAM Frame Cache Capacity").strong());
                            ui.label(egui::RichText::new(format!("Currently caching {} decoded frame(s) in RAM", self.frame_cache.len())).size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Clear Cache").clicked() {
                                self.frame_cache.clear();
                                self.pending_frames.clear();
                                self.set_status("Frame cache cleared");
                            }
                            if ui.add(egui::Slider::new(&mut self.app_settings.frame_cache_limit, 40..=1024).suffix(" frames")).changed() {
                                self.app_settings.tier = PerformanceTier::Custom;
                                changed = true;
                            }
                        });
                    });
                    ui.separator();

                    let max_threads = cores.max(2).max(16);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("FFmpeg Worker Threads").strong());
                            ui.label(egui::RichText::new("CPU threads allocated for rendering and export jobs").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Slider::new(&mut self.app_settings.worker_threads, 1..=max_threads).suffix(" threads")).changed() {
                                self.app_settings.tier = PerformanceTier::Custom;
                                changed = true;
                            }
                        });
                    });
                    ui.separator();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Default Export Quality (CRF)").strong());
                            ui.label(egui::RichText::new("Lower values mean higher quality (18 = visually lossless)").size(11.0).color(TEXT_MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Slider::new(&mut self.app_settings.export_crf_default, 10..=28)).changed() {
                                changed = true;
                            }
                        });
                    });
                    ui.separator();

                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("Custom FFmpeg Extra Export Flags").strong());
                        ui.label(egui::RichText::new("Optional space-separated flags appended to export commands (e.g. -movflags +faststart)").size(11.0).color(TEXT_MUTED));
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.app_settings.custom_ffmpeg_flags)
                                .desired_width(f32::INFINITY)
                                .hint_text("-movflags +faststart"),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("Rusty Cut Pro v1.0.0  •  {} ({})", std::env::consts::OS, std::env::consts::ARCH))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Reset All Settings to Defaults").on_hover_text("Restore all performance, timeline, and export settings to factory defaults").clicked() {
                                self.app_settings = AppSettings::default();
                                self.apply_app_settings();
                                self.set_status("Settings reset to defaults");
                            }
                        });
                    });
                });
            }

            if changed {
                self.apply_app_settings();
            }
        });
    }

    fn find_clip_id_by_name_or_selected(&self, name: &str) -> Option<Uuid> {
        let needle = name.trim().to_lowercase();
        if needle.is_empty() || needle == "selected" || needle == "current" {
            if let Some(sel) = self.timeline.selected_clip_id {
                return Some(sel);
            }
        }
        if let Some(c) = self
            .project
            .timeline
            .clips
            .iter()
            .find(|c| c.name.to_lowercase() == needle)
        {
            return Some(c.id);
        }
        if let Some(c) = self
            .project
            .timeline
            .clips
            .iter()
            .find(|c| c.name.to_lowercase().contains(&needle))
        {
            return Some(c.id);
        }
        self.timeline
            .selected_clip_id
            .or_else(|| self.project.timeline.clips.first().map(|c| c.id))
    }

    fn apply_ai_ops(&mut self, ops: &[AiEditOp]) -> Vec<String> {
        let mut log = Vec::new();
        if ops.is_empty() {
            return log;
        }
        let needs_undo = ops.iter().any(|o| !matches!(o, AiEditOp::Undo | AiEditOp::Redo | AiEditOp::Seek { .. }));
        if needs_undo {
            self.push_undo();
        }
        for op in ops {
            match op {
                AiEditOp::AppendAsset { asset_name } => {
                    let needle = asset_name.trim().to_lowercase();
                    let asset = self
                        .project
                        .assets
                        .values()
                        .find(|a| a.name.to_lowercase().contains(&needle))
                        .cloned()
                        .or_else(|| self.project.assets.values().next().cloned());
                    if let Some(a) = asset {
                        let id = self.project.timeline.append_clip(&a);
                        self.timeline.selected_clip_id = Some(id);
                        log.push(format!("Added \"{}\" to timeline", a.name));
                    } else {
                        log.push(format!("Skipped AppendAsset: no matching asset for '{}'", asset_name));
                    }
                }
                AiEditOp::BladeAt { time } => {
                    let t = time.max(0.0);
                    if self
                        .project
                        .timeline
                        .blade_at_playhead(t, self.timeline.selected_clip_id)
                    {
                        crate::haptics::trigger(crate::haptics::HapticPattern::Generic);
                        log.push(format!("Cut clip at {:.2}s", t));
                    } else {
                        log.push(format!("No clip at {:.2}s to cut", t));
                    }
                }
                AiEditOp::DetachAudio { clip_name } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(aud_id) =
                            self.project.timeline.detach_audio(id, &self.project.assets)
                        {
                            self.timeline.selected_clip_id = Some(aud_id);
                            log.push(format!("Detached audio from \"{}\"", clip_name));
                        } else {
                            log.push(format!("Could not detach audio from \"{}\"", clip_name));
                        }
                    }
                }
                AiEditOp::EnableGreenScreen { clip_name } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id)
                        {
                            if !c.effects.iter().any(|e| e.kind == EffectType::Keyer) {
                                c.effects.push(EffectInstance::new(EffectType::Keyer));
                            }
                            log.push(format!("Enabled Green Screen Keyer on \"{}\"", c.name));
                        }
                    }
                }
                AiEditOp::ApplyEffect { clip_name, effect } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        let eff = parse_effect_name(effect);
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id)
                        {
                            c.effects.push(EffectInstance::new(eff));
                            log.push(format!("Applied {} to \"{}\"", eff.label(), c.name));
                        }
                    }
                }
                AiEditOp::AddTransition {
                    clip_name,
                    transition,
                    duration,
                } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        let tr = parse_transition_name(transition);
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id)
                        {
                            c.transition_in = Some(TransitionInstance {
                                kind: tr,
                                duration: duration.unwrap_or(0.6).clamp(0.1, 3.0),
                            });
                            log.push(format!("Added {} transition to \"{}\"", tr.label(), c.name));
                        }
                    }
                }
                AiEditOp::MoveClipToLane { clip_name, lane } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id)
                        {
                            c.lane = (*lane).clamp(-16, 16);
                            log.push(format!("Moved \"{}\" to lane {}", c.name, c.lane));
                        }
                    }
                }
                AiEditOp::SetClipMute { clip_name, muted } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id)
                        {
                            c.audio.muted = *muted;
                            log.push(format!(
                                "{} \"{}\"",
                                if *muted { "Muted" } else { "Unmuted" },
                                c.name
                            ));
                        }
                    }
                }
                AiEditOp::Seek { time } => {
                    self.playhead = time.max(0.0);
                    log.push(format!("Moved playhead to {:.2}s", self.playhead));
                }
                AiEditOp::DeleteClip { clip_name } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        self.project.timeline.delete_clip(id, false);
                        if self.timeline.selected_clip_id == Some(id) {
                            self.timeline.selected_clip_id = None;
                        }
                        log.push(format!("Deleted clip \"{}\"", clip_name));
                    }
                }
                AiEditOp::SetColorGrade {
                    clip_name,
                    exposure,
                    contrast,
                    saturation,
                    temperature,
                    tint,
                } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id) {
                            c.color.enabled = true;
                            if let Some(v) = exposure { c.color.exposure = v.clamp(-2.0, 2.0); }
                            if let Some(v) = contrast { c.color.contrast = v.clamp(0.5, 1.5); }
                            if let Some(v) = saturation { c.color.saturation = v.clamp(0.0, 2.0); }
                            if let Some(v) = temperature { c.color.temperature = v.clamp(-1.0, 1.0); }
                            if let Some(v) = tint { c.color.tint = v.clamp(-1.0, 1.0); }
                            log.push(format!("Updated color grade on \"{}\"", c.name));
                        }
                    }
                }
                AiEditOp::SetVolume { clip_name, volume_db } => {
                    if let Some(id) = self.find_clip_id_by_name_or_selected(clip_name) {
                        if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == id) {
                            c.audio.volume_db = volume_db.clamp(-60.0, 12.0);
                            log.push(format!("Set volume on \"{}\" to {:+.1} dB", c.name, c.audio.volume_db));
                        }
                    }
                }
                AiEditOp::Undo => {
                    self.undo();
                    log.push("Rewound / Undid last edit".to_string());
                }
                AiEditOp::Redo => {
                    self.redo();
                    log.push("Redid last undone edit".to_string());
                }
            }
        }
        log
    }

    fn render_ai_editor_contents(&mut self, ui: &mut egui::Ui) {
        let accent = {
            let (_, a, _) = self.current_theme_colors();
            Color32::from_rgb(a[0], a[1], a[2])
        };

        // Header
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Editing Agent").size(16.0).strong().color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let setup_lbl = egui::RichText::new("Setup").color(if self.ai_editor.show_settings { Color32::WHITE } else { TEXT_PRIMARY });
                if ui
                    .selectable_label(self.ai_editor.show_settings, setup_lbl)
                    .on_hover_text("Server IP, model import, token window & memory")
                    .clicked()
                {
                    self.ai_editor.show_settings = !self.ai_editor.show_settings;
                }
            });
        });
        ui.add_space(4.0);

        // Compact Hardware & Token Bar
        let ram_gb = self.system_specs.as_ref().map(|sp| sp.ram_gb).unwrap_or(16.0);
        let (ram_free_gb, cpu_pct) = self
            .telemetry
            .as_ref()
            .map(|t| ((t.ram_total_gb - t.ram_used_gb).max(0.5), t.cpu_usage_pct))
            .unwrap_or((ram_gb * 0.5, 25.0));
        let has_gpu = self.system_specs.as_ref().map(|sp| !sp.gpus.is_empty()).unwrap_or(false);
        let (rec_size, rec_note) = recommended_model_params(ram_gb, ram_free_gb, cpu_pct, has_gpu);
        let used_tok = self.ai_editor.estimated_tokens();
        let max_tok = self.ai_editor.max_context_tokens;

        apple_glass_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(tel) = &self.telemetry {
                    let cpu_col = if tel.cpu_usage_pct > 85.0 { FCP_RED } else { FCP_GREEN };
                    let ram_col = if tel.ram_pressure_pct > 85.0 { FCP_RED } else { accent };
                    apple_telemetry_pill(ui, "CPU", &format!("{:.0}%", tel.cpu_usage_pct), cpu_col);
                    apple_telemetry_pill(ui, "RAM", &format!("{:.1}/{:.0}GB", tel.ram_used_gb, tel.ram_total_gb), ram_col);
                } else {
                    apple_telemetry_pill(ui, "RAM", &format!("{:.0}GB", ram_gb), accent);
                }
                if let Some(sp) = &self.system_specs {
                    if let Some(gpu) = sp.gpus.first() {
                        let base_name = gpu.name.split(" (").next().unwrap_or(&gpu.name);
                        let gshort = if base_name.len() > 22 {
                            format!("{}…", &base_name[..21])
                        } else {
                            base_name.to_string()
                        };
                        apple_telemetry_pill(ui, "GPU", &gshort, FCP_GREEN);
                    }
                }
                apple_telemetry_pill(ui, "Best", rec_size, FCP_AMBER);
                apple_telemetry_pill(ui, "Tok", &format!("{}/{}k", used_tok, max_tok / 1024), TEXT_SECONDARY);
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let user_models = self.ai_editor.all_user_models();
                let sel_text = if self.ai_editor.selected_model.is_empty() {
                    "Add or scan model".to_string()
                } else {
                    let m = &self.ai_editor.selected_model;
                    if m.len() > 26 { format!("{}…", &m[..25]) } else { m.clone() }
                };
                egui::ComboBox::from_id_salt("agent_model_cb")
                    .selected_text(sel_text)
                    .width((ui.available_width() - 68.0).clamp(120.0, 260.0))
                    .show_ui(ui, |ui| {
                        if user_models.is_empty() {
                            ui.label(egui::RichText::new("No models added yet — open Setup").size(11.0).color(TEXT_MUTED));
                        } else {
                            for m in user_models {
                                if ui.selectable_value(&mut self.ai_editor.selected_model, m.clone(), &m).clicked() {
                                    self.ai_editor.dirty_memory = true;
                                }
                            }
                        }
                    });
                if ui.button("Scan").on_hover_text("Scan Ollama / LM Studio server").clicked() {
                    self.ai_editor.scan_local_models();
                }
            });
            if !self.ai_editor.scan_status.is_empty() {
                ui.label(egui::RichText::new(&self.ai_editor.scan_status).size(10.0).color(TEXT_MUTED));
            } else {
                ui.label(egui::RichText::new(rec_note).size(10.0).color(TEXT_MUTED));
            }
        });

        // Setup Drawer (Server/IP, Model Import, Token Window, Low-RAM, Memory)
        if self.ai_editor.show_settings {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(BG_PANEL_ALT)
                .stroke(egui::Stroke::new(1.0_f32, GLASS_RIM))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Server:").size(11.0).color(TEXT_SECONDARY));
                        if ui.small_button("Ollama").clicked() {
                            self.ai_editor.endpoint_url = "http://localhost:11434/api/chat".to_string();
                            self.ai_editor.dirty_memory = true;
                        }
                        if ui.small_button("LM Studio").clicked() {
                            self.ai_editor.endpoint_url = "http://localhost:1234/v1/chat/completions".to_string();
                            self.ai_editor.dirty_memory = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("IP/URL:").size(11.0).color(TEXT_SECONDARY));
                        if ui.add(
                            egui::TextEdit::singleline(&mut self.ai_editor.endpoint_url)
                                .hint_text("Enter local or remote server URL")
                                .desired_width(f32::INFINITY),
                        ).changed() {
                            self.ai_editor.dirty_memory = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.ai_editor.custom_model_input)
                                .hint_text("Model ID (e.g. llama3.2:4b)")
                                .desired_width((ui.available_width() - 120.0).max(100.0)),
                        );
                        if ui.small_button("Add").clicked() {
                            let val = self.ai_editor.custom_model_input.clone();
                            self.ai_editor.custom_model_input.clear();
                            self.ai_editor.add_custom_model(val);
                        }
                        if ui.small_button("Import").on_hover_text("Pick a .gguf model file (internal or external drive)").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("GGUF Models", &["gguf", "bin"])
                                .pick_file()
                            {
                                let name = path.file_stem()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.display().to_string());
                                self.ai_editor.add_custom_model(name);
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Tokens:").size(11.0).color(TEXT_SECONDARY));
                        for tok in [2048usize, 4096, 8192, 16384, 32768] {
                            let lbl = format!("{}K", tok / 1024);
                            let active = self.ai_editor.max_context_tokens == tok;
                            let rt = egui::RichText::new(lbl).color(if active { Color32::WHITE } else { TEXT_PRIMARY });
                            if ui.selectable_label(active, rt).clicked() {
                                self.ai_editor.max_context_tokens = tok;
                                self.ai_editor.dirty_memory = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut self.ai_editor.low_ram_mode, "Low-RAM mode").on_hover_text("Shrinks context to 2K and enables Ollama low_vram for 8GB machines").changed() {
                            self.ai_editor.dirty_memory = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Clear Memory").on_hover_text("Wipe saved chat & preferences when done with this video").clicked() {
                                self.ai_editor.clear_memory();
                            }
                        });
                    });
                });
        }

        ui.add_space(6.0);

        // Scrollable Chat Bubbles
        let mut quick_prompt: Option<String> = None;
        let avail_h = (ui.available_height() - 104.0).max(140.0);
        egui::ScrollArea::vertical()
            .id_salt("agent_chat_scroll")
            .max_height(avail_h)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for msg in &self.ai_editor.messages {
                    if msg.is_user {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            egui::Frame::new()
                                .fill(accent.gamma_multiply(0.30))
                                .stroke(egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.65)))
                                .corner_radius(egui::CornerRadius::same(12))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    let bw = (ui.available_width() - 36.0).clamp(160.0, 420.0);
                                    ui.set_max_width(bw);
                                    ui.add(egui::Label::new(egui::RichText::new(&msg.text).size(12.0).color(Color32::WHITE)).wrap());
                                });
                        });
                    } else {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(36, 30, 32, 232))
                                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)))
                                .corner_radius(egui::CornerRadius::same(12))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    let bw = (ui.available_width() - 24.0).clamp(180.0, 400.0);
                                    ui.set_max_width(bw);
                                    ui.add(egui::Label::new(egui::RichText::new(&msg.text).size(12.0).color(TEXT_PRIMARY)).wrap());
                                });
                        });
                    }
                    ui.add_space(5.0);
                }
                if self.ai_editor.is_thinking {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new("Thinking…").size(11.0).italics().color(TEXT_SECONDARY));
                    });
                }
            });

        // Permission Approval Bubble
        if let Some(proposal) = self.ai_editor.pending_proposal.clone() {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(Color32::from_rgb(24, 38, 28))
                .stroke(egui::Stroke::new(1.0_f32, FCP_GREEN))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Approve edits?").size(11.0).strong().color(FCP_GREEN));
                    for op in &proposal.ops {
                        ui.label(egui::RichText::new(format!("• {}", op.describe())).size(11.0).color(TEXT_PRIMARY));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("Allow").strong().color(FCP_GREEN)).clicked() {
                            let applied = self.apply_ai_ops(&proposal.ops);
                            self.ai_editor.pending_proposal = None;
                            self.ai_editor.messages.push(AiChatMessage {
                                is_user: false,
                                text: format!("Applied: {}. Good?", applied.join(", ")),
                            });
                            self.ai_editor.dirty_memory = true;
                        }
                        if ui.button(egui::RichText::new("Deny").color(FCP_RED)).clicked() {
                            self.ai_editor.pending_proposal = None;
                            self.ai_editor.messages.push(AiChatMessage {
                                is_user: false,
                                text: "Cancelled.".to_string(),
                            });
                            self.ai_editor.dirty_memory = true;
                        }
                    });
                });
        }

        // Concise Quick Chips
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
            for (label, prompt) in [
                ("Review", "Review my edit for YouTube pacing"),
                ("Cut", "Cut at playhead"),
                ("Split Audio", "Detach audio"),
                ("Warm Grade", "Make it warmer and brighter"),
            ] {
                if ui.small_button(label).clicked() {
                    quick_prompt = Some(prompt.to_string());
                }
            }
        });

        // Non-clipping Input Bar
        ui.add_space(4.0);
        let mut trigger_send = false;
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 62.0).max(120.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.ai_editor.input)
                    .hint_text("Message Editing Agent…")
                    .desired_width(input_w),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                trigger_send = true;
            }
            if ui.button("Send").clicked() {
                trigger_send = true;
            }
        });

        if let Some(qp) = quick_prompt {
            if !self.ai_editor.is_thinking {
                if let Some(specs) = &self.system_specs {
                    self.ai_editor.send_prompt(qp, &self.project, self.playhead, specs);
                }
            }
        } else if trigger_send && !self.ai_editor.is_thinking {
            let prompt = self.ai_editor.input.trim().to_string();
            if !prompt.is_empty() {
                self.ai_editor.input.clear();
                if let Some(specs) = &self.system_specs {
                    self.ai_editor.send_prompt(prompt, &self.project, self.playhead, specs);
                }
            }
        }
    }
}

impl eframe::App for FcpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let preset_code = match self.app_settings.theme_preset {
            ThemePreset::Rusty => 0u8,
            ThemePreset::OledBlack => 1u8,
            ThemePreset::Custom => 2u8,
        };
        let theme_key = (preset_code, self.app_settings.theme_bg_rgb, self.app_settings.theme_accent_rgb);
        if self.last_theme_key != Some(theme_key) {
            self.last_theme_key = Some(theme_key);
            self.apply_current_theme(ctx);
        }
        self.sync_bg_image_texture(ctx);
        if self.system_specs.is_none() && self.specs_rx.is_none() {
            self.trigger_hw_scan();
        }
        if self.telemetry_rx.is_none() && self.last_telemetry_poll.elapsed().as_secs_f32() >= 1.5 {
            self.last_telemetry_poll = Instant::now();
            let total_ram = self.system_specs.as_ref().map(|s| s.ram_gb).unwrap_or(16.0);
            let cores = self.system_specs.as_ref().map(|s| s.cpu_cores).unwrap_or(4);
            let (tx, rx) = unbounded();
            self.telemetry_rx = Some(rx);
            std::thread::spawn(move || {
                let tel = SystemTelemetry::sample(total_ram, cores);
                let _ = tx.send(tel);
            });
        }
        self.poll_background_events();
        self.handle_shortcuts(ctx);

        let dropped_paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped_paths.is_empty() {
            let pointer_in_timeline = ctx
                .input(|i| i.pointer.latest_pos())
                .map(|pos| {
                    let h = ctx.screen_rect().height();
                    self.show_timeline && pos.y > h * 0.58
                })
                .unwrap_or(false);
            let add_to_timeline = pointer_in_timeline || self.project.timeline.clips.is_empty();
            self.import_paths(dropped_paths, add_to_timeline);
        }

        if !ctx.input(|i| i.raw.hovered_files.is_empty()) {
            egui::Area::new(egui::Id::new("os_drop_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(36, 22, 16, 232))
                        .stroke(egui::Stroke::new(2.0_f32, FCP_BLUE))
                        .corner_radius(egui::CornerRadius::same(14))
                        .inner_margin(egui::Margin::symmetric(28, 18))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Drop Video, Audio, or Image Files to Import")
                                    .size(16.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                egui::RichText::new("Drop over the timeline to append directly, or anywhere else to add to Browser")
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                });
        }

        // Advance playback clock
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().min(0.1);
        self.last_tick = now;
        if self.is_playing {
            self.playhead += dt * self.shuttle_speed as f64;
            let dur = self.project.timeline.total_duration();
            if self.playhead >= dur {
                self.playhead = dur;
                self.is_playing = false;
                self.audio.stop();
            } else if self.playhead < 0.0 {
                self.playhead = 0.0;
                self.is_playing = false;
                self.audio.stop();
            }
            ctx.request_repaint();
        }
        let solo = self.solo_clip();
        self.audio
            .update_meters(&self.project.timeline, self.playhead, self.is_playing, solo);

        if self.last_autosave.elapsed().as_secs() >= self.app_settings.autosave_secs.max(5) {
            self.save_session();
            self.last_autosave = Instant::now();
        }

        // TOP TOOLBAR
        egui::TopBottomPanel::top("fcp_top_toolbar")
            .frame(egui::Frame::new().fill(BG_TOOLBAR).inner_margin(egui::Margin::symmetric(8, 4)).stroke(egui::Stroke::new(1.0_f32, GLASS_RIM)))
            .exact_height(38.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.menu_button(egui::RichText::new("+").size(15.0), |ui| {
                        if ui.button("New / Create Project").clicked() {
                            self.browser.library_open = true;
                            self.timeline.project_open = true;
                            ui.close_menu();
                        }
                        if ui.button("Open Library / Project…").clicked() {
                            self.open_project_dialog();
                            ui.close_menu();
                        }
                        if ui.button("Save Project (Cmd+S)").clicked() {
                            self.save_project_dialog();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Project Properties…").clicked() {
                            self.show_project_settings = true;
                            ui.close_menu();
                        }
                    })
                    .response
                    .on_hover_text("Library / Project Menu");

                    let proj_lbl = egui::RichText::new("Projects").size(11.5).color(if self.show_projects_home { Color32::WHITE } else { TEXT_PRIMARY });
                    if ui.selectable_label(self.show_projects_home, proj_lbl).on_hover_text("Switch between saved video projects (each keeps its own Editing Agent memory)").clicked() {
                        self.show_projects_home = !self.show_projects_home;
                    }
                    if ui.button("Import").on_hover_text("Import Media (Cmd/Ctrl+I) — or drag & drop files anywhere").clicked() {
                        self.import_media_dialog();
                    }

                    if apple_icon_button(ui, "tb_keyer", AppleIcon::Keyer, false, "Apply Green Screen Keyer to Selected Clip").clicked() {
                        if let Some(sel) = self.timeline.selected_clip_id {
                            self.push_undo();
                            if let Some(c) = self.project.timeline.clips.iter_mut().find(|c| c.id == sel) {
                                c.keyer.enabled = true;
                                if !c.effects.iter().any(|e| e.kind == EffectType::Keyer) {
                                    c.effects.push(EffectInstance::new(EffectType::Keyer));
                                }
                                self.show_inspector = true;
                                self.inspector.active_tab = InspectorTab::Video;
                                self.set_status("Green Screen Keyer enabled on selected clip");
                            }
                        } else {
                            self.set_status("Select a foreground clip on the timeline first");
                        }
                    }

                    if self.active_bg_tasks > 0 {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(format!("{}", self.active_bg_tasks))
                                .size(11.0)
                                .color(FCP_BLUE),
                        );
                    } else {
                        apple_icon_button(ui, "tb_tasks", AppleIcon::Tasks, false, "Background Tasks: Idle");
                    }

                    let any_popped = self.popout_browser
                        || self.popout_viewer
                        || self.popout_inspector
                        || self.popout_timeline;
                    if any_popped {
                        if ui
                            .button(egui::RichText::new("Snap All Back").size(11.5).color(FCP_BLUE))
                            .on_hover_text("Restore all popped-out panels back into the main window")
                            .clicked()
                        {
                            self.popout_browser = false;
                            self.popout_viewer = false;
                            self.popout_inspector = false;
                            self.popout_timeline = false;
                            self.show_browser = true;
                            self.show_inspector = true;
                            self.show_timeline = true;
                        }
                    }

                    if ui
                        .selectable_label(
                            self.show_ai_editor,
                            egui::RichText::new("Editing Agent").size(11.5).color(if self.show_ai_editor { Color32::WHITE } else { TEXT_PRIMARY }),
                        )
                        .on_hover_text("Open AI Video Editor Assistant (Model Selector & Chat)")
                        .clicked()
                    {
                        self.show_ai_editor = !self.show_ai_editor;
                        if self.show_ai_editor {
                            if self.system_specs.is_none() {
                                self.trigger_hw_scan();
                            }
                            self.ai_editor.scan_local_models();
                        }
                    }

                    ui.separator();
                    let can_undo = !self.undo_stack.is_empty();
                    let can_redo = !self.redo_stack.is_empty();
                    if ui
                        .add_enabled(
                            can_undo,
                            egui::Button::new(egui::RichText::new("Undo").size(11.5).color(if can_undo { TEXT_PRIMARY } else { TEXT_MUTED })),
                        )
                        .on_hover_text(format!("Rewind / Undo last edit (Cmd+Z) — {} step(s)", self.undo_stack.len()))
                        .clicked()
                    {
                        self.undo();
                    }
                    if ui
                        .add_enabled(
                            can_redo,
                            egui::Button::new(egui::RichText::new("Redo").size(11.5).color(if can_redo { TEXT_PRIMARY } else { TEXT_MUTED })),
                        )
                        .on_hover_text(format!("Redo last undone edit (Cmd+Shift+Z) — {} step(s)", self.redo_stack.len()))
                        .clicked()
                    {
                        self.redo();
                    }
                    ui.separator();

                    if ui
                        .button(egui::RichText::new("Reset Layout").size(11.5).color(TEXT_SECONDARY))
                        .on_hover_text("Reset workspace to default layout (Browser Left, Preview Center, Inspector Right, Timeline Bottom)")
                        .clicked()
                    {
                        self.reset_layout();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.selectable_label(self.show_export_modal, "Export").on_hover_text("Share / Export Movie (Cmd/Ctrl+E)").clicked() {
                            self.show_export_modal = true;
                            if self.system_specs.is_none() {
                                self.trigger_hw_scan();
                            }
                        }
                        if ui.selectable_label(self.show_settings_modal, "Settings").on_hover_text("Hardware Specs, Theme & Performance Settings").clicked() {
                            self.show_settings_modal = !self.show_settings_modal;
                            if self.show_settings_modal && self.system_specs.is_none() {
                                self.trigger_hw_scan();
                            }
                        }
                        if apple_icon_button(ui, "tb_help", AppleIcon::Help, self.show_shortcuts_help, "Keyboard Shortcuts").clicked() {
                            self.show_shortcuts_help = !self.show_shortcuts_help;
                        }
                        ui.separator();
                        if apple_icon_button(ui, "tb_inspector", AppleIcon::Inspector, self.show_inspector, "Show/Hide Inspector (Cmd+4)").clicked() {
                            self.show_inspector = !self.show_inspector;
                        }
                        if apple_icon_button(ui, "tb_timeline", AppleIcon::Timeline, self.show_timeline, "Show/Hide Timeline").clicked() {
                            self.show_timeline = !self.show_timeline;
                        }
                        if apple_icon_button(ui, "tb_browser", AppleIcon::Browser, self.show_browser, "Show/Hide Browser").clicked() {
                            self.show_browser = !self.show_browser;
                        }
                    });
                });
            });

        // BOTTOM STATUS BAR
        egui::TopBottomPanel::bottom("fcp_status_bar")
            .exact_height(22.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let msg = if let Some((m, t)) = &self.status_message {
                        if t.elapsed().as_secs_f32() < 6.0 {
                            m.as_str()
                        } else {
                            "Ready"
                        }
                    } else {
                        "Rusty Cut Pro v1.0.0 • Ready • Magnetic Timeline Active"
                    };
                    ui.label(egui::RichText::new(msg).size(11.0).color(TEXT_SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} × {} • {:.2} fps • {} clips",
                                self.project.timeline.width,
                                self.project.timeline.height,
                                self.project.timeline.fps,
                                self.project.timeline.clips.len()
                            ))
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });
                });
            });

        // DOCKED PANELS (customizable via drag-and-drop or dock menu)
        if let Some(p) = self.panel_at_slot(DockSlot::Top) {
            egui::TopBottomPanel::top("fcp_dock_top")
                .resizable(true)
                .default_height(260.0)
                .min_height(150.0)
                .show(ctx, |ui| {
                    self.render_panel_by_id(p, ui);
                });
        }

        if let Some(p) = self.panel_at_slot(DockSlot::Bottom) {
            egui::TopBottomPanel::bottom("fcp_dock_bottom")
                .resizable(true)
                .default_height(285.0)
                .min_height(160.0)
                .show(ctx, |ui| {
                    self.render_panel_by_id(p, ui);
                });
        }

        if let Some(p) = self.panel_at_slot(DockSlot::Left) {
            egui::SidePanel::left("fcp_dock_left")
                .resizable(true)
                .default_width(340.0)
                .min_width(220.0)
                .show(ctx, |ui| {
                    self.render_panel_by_id(p, ui);
                });
        }

        if let Some(p) = self.panel_at_slot(DockSlot::Right) {
            egui::SidePanel::right("fcp_dock_right")
                .resizable(true)
                .default_width(300.0)
                .min_width(220.0)
                .show(ctx, |ui| {
                    self.render_panel_by_id(p, ui);
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_DEEP).inner_margin(egui::Margin::same(6)))
            .show(ctx, |ui| {
                if let Some(p) = self.panel_at_slot(DockSlot::Center) {
                    self.render_panel_by_id(p, ui);
                } else if self.popout_viewer {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(40.0);
                            ui.label(
                                egui::RichText::new("Preview is popped out in a separate window")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(10.0);
                            if ui.button("Snap Preview Back Here").on_hover_text("Dock Preview back into the main window").clicked() {
                                self.popout_viewer = false;
                            }
                        });
                    });
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(40.0);
                            ui.label(
                                egui::RichText::new("Workspace Center Empty")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(8.0);
                            if ui.button("Reset Layout").on_hover_text("Restore default workspace layout").clicked() {
                                self.reset_layout();
                            }
                        });
                    });
                }
            });

        // ── DRAG-AND-DROP DOCKING ZONE OVERLAY ──
        if let Some(dragged) = self.dragging_panel {
            let screen = ctx.screen_rect();
            let ws = Rect::from_min_max(
                Pos2::new(screen.min.x + 4.0, screen.min.y + 42.0),
                Pos2::new(screen.max.x - 4.0, screen.max.y - 26.0),
            );
            let top_h = (ws.height() * 0.22).max(60.0);
            let bot_h = (ws.height() * 0.22).max(60.0);
            let side_w = (ws.width() * 0.22).max(110.0);
            let mid_top = ws.min.y + top_h + 6.0;
            let mid_bot = ws.max.y - bot_h - 6.0;

            let zones = [
                (DockSlot::Top, Rect::from_min_max(ws.min, Pos2::new(ws.max.x, ws.min.y + top_h))),
                (DockSlot::Bottom, Rect::from_min_max(Pos2::new(ws.min.x, ws.max.y - bot_h), ws.max)),
                (DockSlot::Left, Rect::from_min_max(Pos2::new(ws.min.x, mid_top), Pos2::new(ws.min.x + side_w, mid_bot))),
                (DockSlot::Right, Rect::from_min_max(Pos2::new(ws.max.x - side_w, mid_top), Pos2::new(ws.max.x, mid_bot))),
                (DockSlot::Center, Rect::from_min_max(Pos2::new(ws.min.x + side_w + 6.0, mid_top), Pos2::new(ws.max.x - side_w - 6.0, mid_bot))),
            ];

            let pointer_pos = ctx.input(|i| i.pointer.latest_pos());
            let mut hovered_slot = None;
            for (slot, rect) in &zones {
                if pointer_pos.map(|p| rect.contains(p)).unwrap_or(false) {
                    hovered_slot = Some(*slot);
                    break;
                }
            }

            egui::Area::new(egui::Id::new("dock_drop_overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(ws.min)
                .show(ctx, |ui| {
                    let painter = ui.painter();
                    painter.rect_filled(ws, egui::CornerRadius::same(8), Color32::from_rgba_unmultiplied(10, 8, 9, 130));
                    for (slot, rect) in &zones {
                        let is_hov = hovered_slot == Some(*slot);
                        let fill = if is_hov {
                            Color32::from_rgba_unmultiplied(229, 107, 56, 80)
                        } else {
                            Color32::from_rgba_unmultiplied(36, 30, 32, 160)
                        };
                        let stroke = if is_hov {
                            egui::Stroke::new(2.5_f32, FCP_BLUE)
                        } else {
                            egui::Stroke::new(1.0_f32, GLASS_RIM)
                        };
                        painter.rect_filled(*rect, egui::CornerRadius::same(10), fill);
                        painter.rect_stroke(*rect, egui::CornerRadius::same(10), stroke, egui::StrokeKind::Inside);
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("Snap {} -> {}", dragged.label(), slot.label()),
                            egui::FontId::proportional(13.5),
                            if is_hov { Color32::WHITE } else { TEXT_SECONDARY },
                        );
                    }
                });

            if !ctx.input(|i| i.pointer.any_down()) {
                if let Some(target) = hovered_slot {
                    self.move_panel_to_slot(dragged, target);
                }
                self.dragging_panel = None;
            }
        }

        // ── REAL NATIVE OS WINDOWS FOR POPPED-OUT PANELS (MULTI-MONITOR READY) ──
        if self.popout_browser {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_popout_browser"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Browser & Media")
                    .with_inner_size([380.0, 640.0])
                    .with_min_inner_size([260.0, 320.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.popout_browser = false;
                        self.show_browser = true;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(8)))
                        .show(vp_ctx, |ui| {
                            self.render_browser_panel(ui);
                        });
                },
            );
        }

        if self.popout_viewer {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_popout_viewer"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Preview & Scopes")
                    .with_inner_size([860.0, 560.0])
                    .with_min_inner_size([400.0, 300.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.popout_viewer = false;
                        return;
                    }
                    if self.is_playing {
                        vp_ctx.request_repaint();
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_DEEP).inner_margin(egui::Margin::same(8)))
                        .show(vp_ctx, |ui| {
                            self.render_viewer_panel(ui);
                        });
                },
            );
        }

        if self.popout_inspector {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_popout_inspector"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Inspector")
                    .with_inner_size([340.0, 660.0])
                    .with_min_inner_size([260.0, 360.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.popout_inspector = false;
                        self.show_inspector = true;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(8)))
                        .show(vp_ctx, |ui| {
                            self.render_inspector_panel(ui);
                        });
                },
            );
        }

        if self.popout_timeline {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_popout_timeline"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Magnetic Timeline")
                    .with_inner_size([1120.0, 360.0])
                    .with_min_inner_size([520.0, 220.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.popout_timeline = false;
                        self.show_timeline = true;
                        return;
                    }
                    if self.is_playing {
                        vp_ctx.request_repaint();
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(8)))
                        .show(vp_ctx, |ui| {
                            self.render_timeline_panel(ui);
                        });
                },
            );
        }

        // ── REAL NATIVE OS WINDOWS FOR EXPORT, SETTINGS, PROJECT PROPERTIES, SHORTCUTS ──
        if self.show_export_modal {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_export_window"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Share / Export Movie")
                    .with_inner_size([840.0, 560.0])
                    .with_min_inner_size([680.0, 460.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_export_modal = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(16)))
                        .show(vp_ctx, |ui| {
                            self.render_export_contents(vp_ctx, ui);
                        });
                },
            );
        }

        if self.show_project_settings {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_project_settings_window"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Project Properties")
                    .with_inner_size([380.0, 210.0])
                    .with_min_inner_size([320.0, 180.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_project_settings = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(16)))
                        .show(vp_ctx, |ui| {
                            self.render_project_settings_contents(ui);
                        });
                },
            );
        }

        if self.show_settings_modal {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_settings_window"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Settings")
                    .with_inner_size([720.0, 620.0])
                    .with_min_inner_size([540.0, 440.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_settings_modal = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(16)))
                        .show(vp_ctx, |ui| {
                            self.render_settings_contents(ui);
                        });
                },
            );
        }

        if self.show_shortcuts_help {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_shortcuts_window"),
                egui::ViewportBuilder::default()
                    .with_title("Rusty Cut Pro — Keyboard Shortcuts")
                    .with_inner_size([560.0, 440.0])
                    .with_min_inner_size([440.0, 320.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_shortcuts_help = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(16)))
                        .show(vp_ctx, |ui| {
                            self.render_shortcuts_contents(ui);
                        });
                },
            );
        }

        // Adaptive High Refresh Rate (ProMotion / VRR-style):
        // - Active interaction / playback / animations -> full native display refresh rate (120Hz / 240Hz / 320Hz+ via VSync)
        // - Completely idle -> drop down to 1 Hz to save CPU, GPU, and battery
        let user_active = ctx.input(|i| {
            i.pointer.delta() != Vec2::ZERO
                || i.pointer.any_down()
                || i.pointer.any_released()
                || i.raw_scroll_delta != Vec2::ZERO
                || (i.zoom_delta() - 1.0).abs() > 0.001
                || !i.events.is_empty()
        });
        let busy = self.is_playing
            || self.timeline.drag_state.is_some()
            || self.dragging_panel.is_some()
            || self.active_bg_tasks > 0
            || self.export_progress.is_some()
            || self.ai_editor.is_thinking;
        if user_active || busy {
            self.last_interaction = Instant::now();
            ctx.request_repaint();
        } else if self.last_interaction.elapsed().as_millis() < 400 {
            // Smooth settle tail so animations finish at full native refresh rate
            ctx.request_repaint();
        } else {
            // Idle power-save mode: drop down to 1 Hz
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        if self.show_ai_editor {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_ai_editor_window"),
                egui::ViewportBuilder::default()
                    .with_title("Editing Agent — Rusty Cut Pro v1.0.0")
                    .with_inner_size([580.0, 660.0])
                    .with_min_inner_size([560.0, 620.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_ai_editor = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(12)))
                        .show(vp_ctx, |ui| {
                            self.render_ai_editor_contents(ui);
                        });
                },
            );
        }
        if self.show_projects_home {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("rcp_projects_home"),
                egui::ViewportBuilder::default()
                    .with_title("Projects — Rusty Cut Pro v1.0.0")
                    .with_inner_size([540.0, 440.0])
                    .with_min_inner_size([420.0, 320.0]),
                |vp_ctx, _class| {
                    self.apply_current_theme(vp_ctx);
                    if vp_ctx.input(|i| i.viewport().close_requested()) {
                        self.show_projects_home = false;
                        return;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL).inner_margin(egui::Margin::same(14)))
                        .show(vp_ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Projects").size(17.0).strong().color(Color32::WHITE));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("+ New Video").clicked() {
                                        // Save current project first if tracked
                                        if let Some(ref cur_dir) = self.active_project_dir.clone() {
                                            let _ = std::fs::create_dir_all(cur_dir);
                                            if let Ok(j) = serde_json::to_string(&self.project) {
                                                let _ = crate::safe_io::write_atomic(&cur_dir.join("project.rcp"), &j);
                                            }
                                            let _ = crate::safe_io::write_atomic(&cur_dir.join("name.txt"), &self.project.name);
                                            self.ai_editor.save_to_path(&cur_dir.join("agent_memory.json"));
                                        }
                                        let id = Uuid::new_v4().to_string();
                                        let dir = projects_root_dir().join(&id);
                                        let _ = std::fs::create_dir_all(&dir);
                                        let count = list_saved_projects().len() + 1;
                                        let mut np = Project::default();
                                        np.name = format!("Video {}", count);
                                        let _ = crate::safe_io::write_atomic(&dir.join("name.txt"), &np.name);
                                        if let Ok(j) = serde_json::to_string(&np) {
                                            let _ = crate::safe_io::write_atomic(&dir.join("project.rcp"), &j);
                                        }
                                        self.project = np;
                                        self.playhead = 0.0;
                                        self.is_playing = false;
                                        self.audio.stop();
                                        self.timeline.selected_clip_id = None;
                                        self.timeline.project_open = true;
                                        self.browser.library_open = true;
                                        self.ai_editor.load_from_path(&dir.join("agent_memory.json"));
                                        self.active_project_dir = Some(dir);
                                        self.show_projects_home = false;
                                        self.set_status("Created new video project");
                                    }
                                });
                            });
                            ui.label(egui::RichText::new("Each project saves its own timeline and Editing Agent memory.").size(11.0).color(TEXT_MUTED));
                            ui.add_space(8.0);
                            let saved = list_saved_projects();
                            if saved.is_empty() {
                                ui.label(egui::RichText::new("No saved projects yet. Click \"+ New Video\" to start one.").color(TEXT_SECONDARY));
                            } else {
                                egui::ScrollArea::vertical().show(ui, |ui| {
                                    for (dir, name) in saved {
                                        let is_cur = self.active_project_dir.as_ref() == Some(&dir);
                                        apple_glass_card(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(&name).strong().color(if is_cur { FCP_BLUE } else { Color32::WHITE }));
                                                if is_cur {
                                                    ui.label(egui::RichText::new("(Active)").size(10.5).color(TEXT_MUTED));
                                                }
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if ui.small_button("Delete").on_hover_text("Delete project, its agent memory, and temp files").clicked() {
                                                        let _ = std::fs::remove_dir_all(&dir);
                                                        crate::ai_editor::AiChatState::cleanup_spill_buffer();
                                                        if is_cur {
                                                            self.active_project_dir = None;
                                                        }
                                                        self.set_status(format!("Deleted project \"{}\"", name));
                                                    }
                                                    if ui.small_button("Open").clicked() {
                                                        // Save current first
                                                        if let Some(ref cur_dir) = self.active_project_dir.clone() {
                                                            if let Ok(j) = serde_json::to_string(&self.project) {
                                                                let _ = crate::safe_io::write_atomic(&cur_dir.join("project.rcp"), &j);
                                                            }
                                                            let _ = crate::safe_io::write_atomic(&cur_dir.join("name.txt"), &self.project.name);
                                                            self.ai_editor.save_to_path(&cur_dir.join("agent_memory.json"));
                                                        }
                                                        if let Some(raw) = crate::safe_io::read_with_backup(&dir.join("project.rcp")) {
                                                            if let Ok(proj) = serde_json::from_str::<Project>(&raw) {
                                                                self.project = proj;
                                                                self.playhead = 0.0;
                                                                self.is_playing = false;
                                                                self.audio.stop();
                                                                self.timeline.selected_clip_id = None;
                                                                self.timeline.project_open = true;
                                                                self.browser.library_open = true;
                                                                self.ai_editor.load_from_path(&dir.join("agent_memory.json"));
                                                                self.active_project_dir = Some(dir);
                                                                self.show_projects_home = false;
                                                                self.set_status(format!("Opened \"{}\"", name));
                                                            }
                                                        }
                                                    }
                                                });
                                            });
                                        });
                                        ui.add_space(6.0);
                                    }
                                });
                            }
                        });
                },
            );
        }

    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(ref cur_dir) = self.active_project_dir {
            let _ = std::fs::create_dir_all(cur_dir);
            if let Ok(j) = serde_json::to_string(&self.project) {
                let _ = crate::safe_io::write_atomic(&cur_dir.join("project.rcp"), &j);
            }
            let _ = crate::safe_io::write_atomic(&cur_dir.join("name.txt"), &self.project.name);
            self.ai_editor.save_to_path(&cur_dir.join("agent_memory.json"));
        }
        crate::ai_editor::AiChatState::cleanup_spill_buffer();
        self.save_session();
    }
}
