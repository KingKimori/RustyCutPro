use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipRating {
    None,
    Favorite,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAsset {
    pub id: Uuid,
    pub name: String,
    pub path: PathBuf,
    pub kind: MediaKind,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub has_audio: bool,
    pub audio_channels: u32,
    pub sample_rate: u32,
    pub codec: String,
    pub rating: ClipRating,
    pub in_point: Option<f64>,
    pub out_point: Option<f64>,
    #[serde(skip)]
    pub waveform_peaks: Vec<f32>,
    #[serde(skip)]
    pub filmstrip_paths: Vec<PathBuf>,
    #[serde(skip)]
    pub metadata_loaded: bool,
}

impl MediaAsset {
    pub fn new(path: PathBuf, kind: MediaKind) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Untitled Clip".to_string());
        Self {
            id: Uuid::new_v4(),
            name,
            path,
            kind,
            duration: if kind == MediaKind::Image { 5.0 } else { 10.0 },
            width: 1920,
            height: 1080,
            fps: 30.0,
            has_audio: kind != MediaKind::Image,
            audio_channels: if kind != MediaKind::Image { 2 } else { 0 },
            sample_rate: 48000,
            codec: String::new(),
            rating: ClipRating::None,
            in_point: None,
            out_point: None,
            waveform_peaks: Vec::new(),
            filmstrip_paths: Vec::new(),
            metadata_loaded: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendMode {
    Normal,
    Add,
    Multiply,
    Screen,
}

impl BlendMode {
    pub fn label(&self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Add => "Add",
            BlendMode::Multiply => "Multiply",
            BlendMode::Screen => "Screen",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformSettings {
    pub position_x: f32,
    pub position_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub crop_left: f32,
    pub crop_right: f32,
    pub crop_top: f32,
    pub crop_bottom: f32,
}

impl Default for TransformSettings {
    fn default() -> Self {
        Self {
            position_x: 0.0,
            position_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            crop_left: 0.0,
            crop_right: 0.0,
            crop_top: 0.0,
            crop_bottom: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LutPreset {
    None,
    AppleLogToRec709,
    TealAndOrange,
    Kodak2383,
    NoirBW,
    WarmVintage,
    CrispRec709,
}

impl LutPreset {
    pub fn all() -> &'static [LutPreset] {
        &[
            LutPreset::None,
            LutPreset::AppleLogToRec709,
            LutPreset::TealAndOrange,
            LutPreset::Kodak2383,
            LutPreset::NoirBW,
            LutPreset::WarmVintage,
            LutPreset::CrispRec709,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            LutPreset::None => "None",
            LutPreset::AppleLogToRec709 => "Apple Log -> Rec.709",
            LutPreset::TealAndOrange => "Teal & Orange",
            LutPreset::Kodak2383 => "Kodak 2383 Film",
            LutPreset::NoirBW => "Noir B&W",
            LutPreset::WarmVintage => "Warm Vintage",
            LutPreset::CrispRec709 => "Crisp Rec.709",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorWheel {
    pub x: f32, // -1.0 .. 1.0 (red/cyan-ish chroma shift)
    pub y: f32, // -1.0 .. 1.0 (blue/yellow-ish chroma shift)
    pub luma: f32, // -0.5 .. 0.5
}

impl Default for ColorWheel {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            luma: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorGrade {
    pub enabled: bool,
    pub exposure: f32,    // -2.0 .. 2.0 stops
    pub contrast: f32,    // 0.5 .. 1.5
    pub saturation: f32,  // 0.0 .. 2.0
    pub temperature: f32, // -1.0 .. 1.0
    pub tint: f32,        // -1.0 .. 1.0
    pub highlights: f32,  // -1.0 .. 1.0
    pub shadows: f32,     // -1.0 .. 1.0
    pub wheel_global: ColorWheel,
    pub wheel_shadows: ColorWheel,
    pub wheel_midtones: ColorWheel,
    pub wheel_highlights: ColorWheel,
    pub lut: LutPreset,
}

impl Default for ColorGrade {
    fn default() -> Self {
        Self {
            enabled: true,
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            temperature: 0.0,
            tint: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            wheel_global: ColorWheel::default(),
            wheel_shadows: ColorWheel::default(),
            wheel_midtones: ColorWheel::default(),
            wheel_highlights: ColorWheel::default(),
            lut: LutPreset::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSettings {
    pub volume_db: f32, // -60.0 .. 12.0
    pub pan: f32,       // -1.0 .. 1.0
    pub fade_in: f64,
    pub fade_out: f64,
    pub muted: bool,
    pub voice_isolation: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            volume_db: 0.0,
            pan: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            muted: false,
            voice_isolation: false,
        }
    }
}

impl AudioSettings {
    pub fn linear_gain(&self) -> f32 {
        if self.muted || self.volume_db <= -59.5 {
            0.0
        } else {
            10.0_f32.powf(self.volume_db / 20.0)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyerSettings {
    pub enabled: bool,
    pub key_color: [u8; 3],
    pub strength: f32,
    pub softness: f32,
    pub spill_suppression: f32,
    #[serde(default)]
    pub fill_holes: f32,
    #[serde(default)]
    pub matte_view: bool,
    pub invert: bool,
}

impl Default for KeyerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            key_color: [35, 190, 65],
            strength: 0.42,
            softness: 0.18,
            spill_suppression: 0.65,
            fill_holes: 0.15,
            matte_view: false,
            invert: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectType {
    Keyer,
    GaussianBlur,
    Vignette,
    Sharpen,
    Sepia,
    Monochrome,
    Invert,
    FilmGrain,
}

impl EffectType {
    pub fn all() -> &'static [EffectType] {
        &[
            EffectType::Keyer,
            EffectType::GaussianBlur,
            EffectType::Vignette,
            EffectType::Sharpen,
            EffectType::Sepia,
            EffectType::Monochrome,
            EffectType::Invert,
            EffectType::FilmGrain,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            EffectType::Keyer => "Keyer (Green Screen)",
            EffectType::GaussianBlur => "Gaussian Blur",
            EffectType::Vignette => "Vignette",
            EffectType::Sharpen => "Sharpen",
            EffectType::Sepia => "Sepia Tone",
            EffectType::Monochrome => "Black & White",
            EffectType::Invert => "Invert Colors",
            EffectType::FilmGrain => "Film Grain",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectInstance {
    pub id: Uuid,
    pub kind: EffectType,
    pub enabled: bool,
    pub amount: f32, // 0.0 .. 1.0
}

impl EffectInstance {
    pub fn new(kind: EffectType) -> Self {
        Self {
            id: Uuid::new_v4(),
            kind,
            enabled: true,
            amount: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionType {
    CrossDissolve,
    FadeToBlack,
    FadeToWhite,
    WipeLeft,
    WipeRight,
}

impl TransitionType {
    pub fn all() -> &'static [TransitionType] {
        &[
            TransitionType::CrossDissolve,
            TransitionType::FadeToBlack,
            TransitionType::FadeToWhite,
            TransitionType::WipeLeft,
            TransitionType::WipeRight,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            TransitionType::CrossDissolve => "Cross Dissolve",
            TransitionType::FadeToBlack => "Fade to Color (Black)",
            TransitionType::FadeToWhite => "Fade to Color (White)",
            TransitionType::WipeLeft => "Wipe Left",
            TransitionType::WipeRight => "Wipe Right",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionInstance {
    pub kind: TransitionType,
    pub duration: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleStyle {
    Basic,
    LowerThird,
    CenteredCinematic,
    KineticBold,
}

impl TitleStyle {
    pub fn all() -> &'static [TitleStyle] {
        &[
            TitleStyle::Basic,
            TitleStyle::LowerThird,
            TitleStyle::CenteredCinematic,
            TitleStyle::KineticBold,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            TitleStyle::Basic => "Basic Title",
            TitleStyle::LowerThird => "Lower Third",
            TitleStyle::CenteredCinematic => "Centered Cinematic",
            TitleStyle::KineticBold => "Kinetic Bold",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleSettings {
    pub text: String,
    pub subtitle: String,
    pub style: TitleStyle,
    pub font_size: f32,
    pub color: [u8; 4],
    pub bg_opacity: f32,
}

impl Default for TitleSettings {
    fn default() -> Self {
        Self {
            text: "Title Text".to_string(),
            subtitle: "Subtitle".to_string(),
            style: TitleStyle::Basic,
            font_size: 64.0,
            color: [255, 255, 255, 255],
            bg_opacity: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipKind {
    Video,
    Audio,
    Image,
    Title,
    Gap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyframeProperty {
    Opacity,
    PositionX,
    PositionY,
    Scale,
    Rotation,
    VolumeDb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyframe {
    pub time_offset: f64, // relative to clip start
    pub property: KeyframeProperty,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineClip {
    pub id: Uuid,
    pub asset_id: Option<Uuid>,
    pub name: String,
    pub kind: ClipKind,
    /// Lane 0 = Primary Storyline (magnetic). >0 = Connected Video/Title above. <0 = Connected Audio below.
    pub lane: i32,
    /// If connected (lane != 0), anchored to this primary storyline clip ID
    pub parent_id: Option<Uuid>,
    pub start: f64,
    pub duration: f64,
    pub source_in: f64,
    pub speed: f32,
    pub reversed: bool,
    pub enabled: bool,
    pub audio_detached: bool,
    pub transform: TransformSettings,
    pub color: ColorGrade,
    #[serde(default)]
    pub keyer: KeyerSettings,
    pub audio: AudioSettings,
    pub effects: Vec<EffectInstance>,
    pub transition_in: Option<TransitionInstance>,
    pub transition_out: Option<TransitionInstance>,
    pub title: Option<TitleSettings>,
    pub keyframes: Vec<Keyframe>,
}

impl TimelineClip {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }

    pub fn from_asset(asset: &MediaAsset, start: f64, lane: i32, parent_id: Option<Uuid>) -> Self {
        let src_in = asset.in_point.unwrap_or(0.0);
        let src_out = asset.out_point.unwrap_or(asset.duration);
        let dur = (src_out - src_in).max(0.2);
        let kind = match asset.kind {
            MediaKind::Video => ClipKind::Video,
            MediaKind::Audio => ClipKind::Audio,
            MediaKind::Image => ClipKind::Image,
        };
        Self {
            id: Uuid::new_v4(),
            asset_id: Some(asset.id),
            name: asset.name.clone(),
            kind,
            lane,
            parent_id,
            start,
            duration: dur,
            source_in: src_in,
            speed: 1.0,
            reversed: false,
            enabled: true,
            audio_detached: false,
            transform: TransformSettings::default(),
            color: ColorGrade::default(),
            keyer: KeyerSettings::default(),
            audio: AudioSettings::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            title: None,
            keyframes: Vec::new(),
        }
    }

    pub fn new_title(style: TitleStyle, start: f64, lane: i32, parent_id: Option<Uuid>) -> Self {
        let mut title = TitleSettings::default();
        title.style = style;
        title.text = match style {
            TitleStyle::Basic => "Basic Title".to_string(),
            TitleStyle::LowerThird => "John Appleseed".to_string(),
            TitleStyle::CenteredCinematic => "FINAL CUT RUST".to_string(),
            TitleStyle::KineticBold => "BOLD STATEMENT".to_string(),
        };
        title.subtitle = match style {
            TitleStyle::LowerThird => "Creative Director".to_string(),
            _ => String::new(),
        };
        Self {
            id: Uuid::new_v4(),
            asset_id: None,
            name: style.label().to_string(),
            kind: ClipKind::Title,
            lane,
            parent_id,
            start,
            duration: 4.0,
            source_in: 0.0,
            speed: 1.0,
            reversed: false,
            enabled: true,
            audio_detached: false,
            transform: TransformSettings::default(),
            color: ColorGrade::default(),
            keyer: KeyerSettings::default(),
            audio: AudioSettings::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            title: Some(title),
            keyframes: Vec::new(),
        }
    }

    pub fn new_gap(start: f64, duration: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            asset_id: None,
            name: "Gap".to_string(),
            kind: ClipKind::Gap,
            lane: 0,
            parent_id: None,
            start,
            duration: duration.max(0.2),
            source_in: 0.0,
            speed: 1.0,
            reversed: false,
            enabled: true,
            audio_detached: false,
            transform: TransformSettings::default(),
            color: ColorGrade::default(),
            keyer: KeyerSettings::default(),
            audio: AudioSettings::default(),
            effects: Vec::new(),
            transition_in: None,
            transition_out: None,
            title: None,
            keyframes: Vec::new(),
        }
    }

    pub fn interpolated_opacity(&self, time_in_clip: f64) -> f32 {
        let kfs: Vec<&Keyframe> = self
            .keyframes
            .iter()
            .filter(|k| k.property == KeyframeProperty::Opacity)
            .collect();
        if kfs.is_empty() {
            return self.transform.opacity;
        }
        interpolate_keyframes(&kfs, time_in_clip, self.transform.opacity)
    }
}

fn interpolate_keyframes(kfs: &[&Keyframe], t: f64, default_val: f32) -> f32 {
    if kfs.is_empty() {
        return default_val;
    }
    let mut sorted = kfs.to_vec();
    sorted.sort_by(|a, b| a.time_offset.partial_cmp(&b.time_offset).unwrap());
    if t <= sorted[0].time_offset {
        return sorted[0].value;
    }
    if t >= sorted[sorted.len() - 1].time_offset {
        return sorted[sorted.len() - 1].value;
    }
    for w in sorted.windows(2) {
        if t >= w[0].time_offset && t <= w[1].time_offset {
            let span = (w[1].time_offset - w[0].time_offset).max(1e-6);
            let frac = ((t - w[0].time_offset) / span) as f32;
            return w[0].value + (w[1].value - w[0].value) * frac;
        }
    }
    default_val
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkerKind {
    Standard,
    ToDo,
    Chapter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Marker {
    pub id: Uuid,
    pub time: f64,
    pub name: String,
    pub kind: MarkerKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Timeline {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub clips: Vec<TimelineClip>,
    pub markers: Vec<Marker>,
    pub range_in: Option<f64>,
    pub range_out: Option<f64>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            name: "Project 1".to_string(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            clips: Vec::new(),
            markers: Vec::new(),
            range_in: None,
            range_out: None,
        }
    }
}

impl Timeline {
    pub fn total_duration(&self) -> f64 {
        self.clips
            .iter()
            .map(|c| c.end())
            .fold(0.0_f64, f64::max)
    }

    pub fn primary_end(&self) -> f64 {
        self.clips
            .iter()
            .filter(|c| c.lane == 0)
            .map(|c| c.end())
            .fold(0.0_f64, f64::max)
    }

    /// Packs Primary Storyline (lane 0) clips magnetically from t=0 with zero gaps,
    /// and shifts connected clips by the exact delta their parent primary clip moved.
    pub fn ripple_repack(&mut self) {
        let mut primary_indices: Vec<usize> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.lane == 0)
            .map(|(i, _)| i)
            .collect();

        primary_indices.sort_by(|&a, &b| {
            self.clips[a]
                .start
                .partial_cmp(&self.clips[b].start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut deltas: HashMap<Uuid, f64> = HashMap::new();
        let mut cursor = 0.0_f64;

        for idx in primary_indices {
            let old_start = self.clips[idx].start;
            let delta = cursor - old_start;
            self.clips[idx].start = cursor;
            deltas.insert(self.clips[idx].id, delta);
            cursor += self.clips[idx].duration;
        }

        // Shift connected clips with their parent
        for clip in &mut self.clips {
            if clip.lane != 0 {
                if let Some(pid) = clip.parent_id {
                    if let Some(&delta) = deltas.get(&pid) {
                        clip.start = (clip.start + delta).max(0.0);
                    }
                }
            }
        }
    }

    pub fn find_primary_at(&self, time: f64) -> Option<Uuid> {
        self.clips
            .iter()
            .find(|c| c.lane == 0 && time >= c.start && time <= c.end())
            .map(|c| c.id)
    }

    pub fn next_available_lane(&self, start: f64, end: f64, prefer_positive: bool) -> i32 {
        let step = if prefer_positive { 1 } else { -1 };
        let mut lane = step;
        loop {
            let overlaps = self.clips.iter().any(|c| {
                c.lane == lane && c.start < end - 0.001 && c.end() > start + 0.001
            });
            if !overlaps {
                return lane;
            }
            lane += step;
            if lane.abs() > 16 {
                return lane;
            }
        }
    }

    /// E: Append clip to end of Primary Storyline
    pub fn append_clip(&mut self, asset: &MediaAsset) -> Uuid {
        let start = self.primary_end();
        let clip = TimelineClip::from_asset(asset, start, 0, None);
        let id = clip.id;
        self.clips.push(clip);
        self.ripple_repack();
        id
    }

    /// W: Insert clip into Primary Storyline at playhead (splitting if inside a clip, rippling downstream)
    pub fn insert_at(&mut self, asset: &MediaAsset, playhead: f64) -> Uuid {
        // If playhead falls strictly inside a primary clip, split it first
        if let Some(idx) = self
            .clips
            .iter()
            .position(|c| c.lane == 0 && playhead > c.start + 0.02 && playhead < c.end() - 0.02)
        {
            self.blade_clip(idx, playhead);
        }
        let insert_t = playhead.min(self.primary_end());
        let mut new_clip = TimelineClip::from_asset(asset, insert_t, 0, None);
        let dur = new_clip.duration;
        // Shift primary clips at or after insert_t
        let mut shifted_ids = HashSet::new();
        for c in &mut self.clips {
            if c.lane == 0 && c.start >= insert_t - 0.001 {
                c.start += dur;
                shifted_ids.insert(c.id);
            }
        }
        for c in &mut self.clips {
            if c.lane != 0 {
                if let Some(pid) = c.parent_id {
                    if shifted_ids.contains(&pid) {
                        c.start += dur;
                    }
                }
            }
        }
        new_clip.start = insert_t;
        let id = new_clip.id;
        self.clips.push(new_clip);
        self.ripple_repack();
        id
    }

    /// Q: Connect clip above or below Primary Storyline at playhead
    pub fn connect_at(&mut self, asset: &MediaAsset, playhead: f64) -> Uuid {
        let prefer_positive = asset.kind != MediaKind::Audio;
        let src_in = asset.in_point.unwrap_or(0.0);
        let src_out = asset.out_point.unwrap_or(asset.duration);
        let dur = (src_out - src_in).max(0.2);
        let lane = self.next_available_lane(playhead, playhead + dur, prefer_positive);
        let parent_id = self.find_primary_at(playhead);
        let clip = TimelineClip::from_asset(asset, playhead, lane, parent_id);
        let id = clip.id;
        self.clips.push(clip);
        id
    }

    /// D: Overwrite primary storyline at playhead
    pub fn overwrite_at(&mut self, asset: &MediaAsset, playhead: f64) -> Uuid {
        let new_clip = TimelineClip::from_asset(asset, playhead, 0, None);
        let new_end = new_clip.end();
        let id = new_clip.id;

        // Trim or remove overlapping primary clips
        let mut to_add = Vec::new();
        let mut to_remove = Vec::new();
        for (i, c) in self.clips.iter_mut().enumerate() {
            if c.lane != 0 {
                continue;
            }
            if c.end() <= playhead || c.start >= new_end {
                continue;
            }
            if c.start < playhead && c.end() > new_end {
                // Split into left and right pieces
                let mut right = c.clone();
                right.id = Uuid::new_v4();
                let cut_offset = new_end - c.start;
                right.source_in += cut_offset * c.speed as f64;
                right.start = new_end;
                right.duration = c.end() - new_end;
                c.duration = playhead - c.start;
                to_add.push(right);
            } else if c.start < playhead {
                c.duration = playhead - c.start;
            } else if c.end() > new_end {
                let trim = new_end - c.start;
                c.source_in += trim * c.speed as f64;
                c.start = new_end;
                c.duration -= trim;
            } else {
                to_remove.push(i);
            }
        }
        for i in to_remove.into_iter().rev() {
            self.clips.remove(i);
        }
        self.clips.extend(to_add);
        self.clips.push(new_clip);
        self.ripple_repack();
        id
    }

    pub fn blade_clip(&mut self, idx: usize, cut_time: f64) -> Option<Uuid> {
        if idx >= self.clips.len() {
            return None;
        }
        let orig = &self.clips[idx];
        if cut_time <= orig.start + 0.04 || cut_time >= orig.end() - 0.04 {
            return None;
        }
        let left_dur = cut_time - orig.start;
        let right_dur = orig.end() - cut_time;
        let mut right = orig.clone();
        right.id = Uuid::new_v4();
        right.start = cut_time;
        right.duration = right_dur;
        right.source_in += left_dur * right.speed as f64;
        right.transition_in = None;
        right.keyframes = right
            .keyframes
            .into_iter()
            .filter(|k| k.time_offset >= left_dur)
            .map(|mut k| {
                k.time_offset -= left_dur;
                k
            })
            .collect();

        let left = &mut self.clips[idx];
        left.duration = left_dur;
        left.transition_out = None;
        left.keyframes.retain(|k| k.time_offset <= left_dur);

        let right_id = right.id;
        self.clips.push(right);
        Some(right_id)
    }

    pub fn blade_at_playhead(&mut self, playhead: f64, selected: Option<Uuid>) -> bool {
        let mut targets: Vec<usize> = if let Some(sel_id) = selected {
            self.clips
                .iter()
                .enumerate()
                .filter(|(_, c)| c.id == sel_id && playhead > c.start + 0.04 && playhead < c.end() - 0.04)
                .map(|(i, _)| i)
                .collect()
        } else {
            Vec::new()
        };
        // If selected clip isn't under the playhead, cut the Main lane clip under the playhead
        if targets.is_empty() {
            targets = self
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| c.lane == 0 && playhead > c.start + 0.04 && playhead < c.end() - 0.04)
                .map(|(i, _)| i)
                .collect();
        }
        // Final fallback: cut any clip under the playhead
        if targets.is_empty() {
            targets = self
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| playhead > c.start + 0.04 && playhead < c.end() - 0.04)
                .map(|(i, _)| i)
                .collect();
        }
        let mut did = false;
        for idx in targets.into_iter().rev() {
            if self.blade_clip(idx, playhead).is_some() {
                did = true;
            }
        }
        did
    }

    /// Cmd+Shift+B: Blade all clips across all lanes at playhead
    pub fn blade_all_at_playhead(&mut self, playhead: f64) -> bool {
        let targets: Vec<usize> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| playhead > c.start + 0.04 && playhead < c.end() - 0.04)
            .map(|(i, _)| i)
            .collect();
        let mut did = false;
        for idx in targets.into_iter().rev() {
            if self.blade_clip(idx, playhead).is_some() {
                did = true;
            }
        }
        did
    }

    /// Option+[: Trim Start of selected clip to playhead
    pub fn trim_start_to(&mut self, clip_id: Uuid, playhead: f64, magnetic: bool) -> bool {
        let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) else {
            return false;
        };
        if playhead <= c.start + 0.02 || playhead >= c.end() - 0.1 {
            return false;
        }
        let dt = playhead - c.start;
        c.source_in += dt * c.speed as f64;
        c.start = playhead;
        c.duration = (c.duration - dt).max(0.1);
        let is_primary = c.lane == 0;
        if magnetic && is_primary {
            self.ripple_repack();
        }
        true
    }

    /// Option+]: Trim End of selected clip to playhead
    pub fn trim_end_to(&mut self, clip_id: Uuid, playhead: f64, magnetic: bool) -> bool {
        let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) else {
            return false;
        };
        if playhead <= c.start + 0.1 || playhead >= c.end() - 0.02 {
            return false;
        }
        c.duration = (playhead - c.start).max(0.1);
        let is_primary = c.lane == 0;
        if magnetic && is_primary {
            self.ripple_repack();
        }
        true
    }

    /// , / .: Nudge clip left or right by delta_sec (allows overlap in Position mode or connected lanes)
    pub fn nudge_clip(&mut self, clip_id: Uuid, delta_sec: f64, magnetic: bool) -> bool {
        let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) else {
            return false;
        };
        c.start = (c.start + delta_sec).max(0.0);
        let is_primary = c.lane == 0;
        if magnetic && is_primary {
            self.ripple_repack();
        }
        true
    }

    /// Cmd+V: Paste clip at playhead (overlapping onto connected lane if primary is occupied or clip was connected)
    pub fn paste_clip_at(
        &mut self,
        template: &TimelineClip,
        playhead: f64,
        allow_overlap_lane: bool,
    ) -> Uuid {
        let mut pasted = template.clone();
        pasted.id = Uuid::new_v4();
        pasted.start = playhead.max(0.0);
        let end_t = pasted.end();
        let primary_occupied = self
            .clips
            .iter()
            .any(|c| c.lane == 0 && c.start < end_t - 0.01 && c.end() > playhead + 0.01);
        if pasted.lane != 0 || (allow_overlap_lane && primary_occupied) {
            let prefer_pos = pasted.kind != ClipKind::Audio;
            pasted.lane = self.next_available_lane(playhead, end_t, prefer_pos);
            pasted.parent_id = self.find_primary_at(playhead);
        } else {
            pasted.lane = 0;
            pasted.parent_id = None;
        }
        let id = pasted.id;
        let pasted_lane = pasted.lane;
        self.clips.push(pasted);
        if !allow_overlap_lane && pasted_lane == 0 {
            self.ripple_repack();
        }
        id
    }

    pub fn delete_clip(&mut self, clip_id: Uuid, replace_with_gap: bool) {
        if let Some(idx) = self.clips.iter().position(|c| c.id == clip_id) {
            let clip = self.clips[idx].clone();
            if clip.lane == 0 {
                if replace_with_gap && clip.kind != ClipKind::Gap {
                    self.clips[idx] = TimelineClip::new_gap(clip.start, clip.duration);
                } else {
                    self.clips.remove(idx);
                    // Also remove or unparent connected clips attached to this primary clip
                    self.clips.retain(|c| c.parent_id != Some(clip_id));
                    self.ripple_repack();
                }
            } else {
                self.clips.remove(idx);
            }
        }
    }

    pub fn detach_audio(&mut self, clip_id: Uuid, assets: &HashMap<Uuid, MediaAsset>) -> Option<Uuid> {
        let idx = self.clips.iter().position(|c| c.id == clip_id)?;
        let clip = &self.clips[idx];
        if clip.kind != ClipKind::Video || clip.audio_detached {
            return None;
        }
        let asset_id = clip.asset_id?;
        let has_audio = assets.get(&asset_id).map(|a| a.has_audio).unwrap_or(false);
        if !has_audio {
            return None;
        }
        let mut audio_clip = clip.clone();
        audio_clip.id = Uuid::new_v4();
        audio_clip.kind = ClipKind::Audio;
        audio_clip.name = format!("{} (Audio)", clip.name);
        audio_clip.lane = self.next_available_lane(clip.start, clip.end(), false);
        audio_clip.parent_id = if clip.lane == 0 { Some(clip.id) } else { clip.parent_id };
        audio_clip.transition_in = None;
        audio_clip.transition_out = None;

        self.clips[idx].audio_detached = true;
        self.clips[idx].audio.muted = true;
        let aid = audio_clip.id;
        self.clips.push(audio_clip);
        Some(aid)
    }

    pub fn active_video_clips_at(&self, time: f64) -> Vec<&TimelineClip> {
        let mut active: Vec<&TimelineClip> = self
            .clips
            .iter()
            .filter(|c| {
                c.enabled
                    && c.kind != ClipKind::Audio
                    && c.kind != ClipKind::Gap
                    && time >= c.start
                    && time < c.end()
            })
            .collect();
        active.sort_by_key(|c| c.lane);
        active
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventFolder {
    pub id: Uuid,
    pub name: String,
    pub asset_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub library_name: String,
    pub events: Vec<EventFolder>,
    pub assets: HashMap<Uuid, MediaAsset>,
    pub timeline: Timeline,
}

impl Default for Project {
    fn default() -> Self {
        let event = EventFolder {
            id: Uuid::new_v4(),
            name: "Event 1 (All Media)".to_string(),
            asset_ids: Vec::new(),
        };
        Self {
            name: "My Movie".to_string(),
            library_name: "Untitled Library".to_string(),
            events: vec![event],
            assets: HashMap::new(),
            timeline: Timeline::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolMode {
    Select,
    Trim,
    Position,
    RangeSelect,
    Blade,
    Zoom,
    Hand,
}

impl ToolMode {
    pub fn shortcut(&self) -> &'static str {
        match self {
            ToolMode::Select => "A",
            ToolMode::Trim => "T",
            ToolMode::Position => "P",
            ToolMode::RangeSelect => "R",
            ToolMode::Blade => "B",
            ToolMode::Zoom => "Z",
            ToolMode::Hand => "H",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ToolMode::Select => "Select",
            ToolMode::Trim => "Trim",
            ToolMode::Position => "Position",
            ToolMode::RangeSelect => "Range Selection",
            ToolMode::Blade => "Blade",
            ToolMode::Zoom => "Zoom",
            ToolMode::Hand => "Hand",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Video,
    Color,
    Audio,
    Title,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeMode {
    Off,
    LumaWaveform,
    RgbParade,
    Vectorscope,
    Histogram,
}

impl ScopeMode {
    pub fn label(&self) -> &'static str {
        match self {
            ScopeMode::Off => "Off",
            ScopeMode::LumaWaveform => "Luma Waveform",
            ScopeMode::RgbParade => "RGB Parade",
            ScopeMode::Vectorscope => "Vectorscope",
            ScopeMode::Histogram => "Histogram",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserTab {
    Libraries,
    Titles,
    Effects,
    Transitions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelId {
    Browser,
    Viewer,
    Inspector,
    Timeline,
}

impl PanelId {
    pub fn label(&self) -> &'static str {
        match self {
            PanelId::Browser => "Browser (Media, Titles & Effects)",
            PanelId::Viewer => "Viewer (Video Preview)",
            PanelId::Inspector => "Inspector (Video, Color & Audio)",
            PanelId::Timeline => "Timeline (Magnetic Storyline)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockSlot {
    Top,
    Bottom,
    Left,
    Right,
    Center,
}

impl DockSlot {
    pub fn all() -> &'static [DockSlot] {
        &[
            DockSlot::Top,
            DockSlot::Left,
            DockSlot::Center,
            DockSlot::Right,
            DockSlot::Bottom,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            DockSlot::Top => "Top",
            DockSlot::Bottom => "Bottom",
            DockSlot::Left => "Left",
            DockSlot::Right => "Right",
            DockSlot::Center => "Center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    ProRes4444Mov,
    ProRes422HQMov,
    ProRes422Mov,
    HevcMp4,
    Av1Mp4,
    Vp9Webm,
    H264Mp4,
    H264CompactMp4,
    AnimatedGif,
    AudioWav,
    AudioMp3,
}

impl ExportFormat {
    pub fn all() -> &'static [ExportFormat] {
        &[
            // Best of the Best -> Lowest
            ExportFormat::ProRes4444Mov,
            ExportFormat::ProRes422HQMov,
            ExportFormat::ProRes422Mov,
            ExportFormat::HevcMp4,
            ExportFormat::Av1Mp4,
            ExportFormat::Vp9Webm,
            ExportFormat::H264Mp4,
            ExportFormat::H264CompactMp4,
            ExportFormat::AnimatedGif,
            // Audio Only (Best -> Compact)
            ExportFormat::AudioWav,
            ExportFormat::AudioMp3,
        ]
    }

    pub fn tier_badge(&self) -> &'static str {
        match self {
            ExportFormat::ProRes4444Mov | ExportFormat::ProRes422HQMov | ExportFormat::ProRes422Mov => "BEST / MASTER",
            ExportFormat::HevcMp4 | ExportFormat::Av1Mp4 | ExportFormat::Vp9Webm => "HIGH QUALITY",
            ExportFormat::H264Mp4 => "STANDARD",
            ExportFormat::H264CompactMp4 | ExportFormat::AnimatedGif => "LIGHT / COMPACT",
            ExportFormat::AudioWav | ExportFormat::AudioMp3 => "AUDIO ONLY",
        }
    }

    pub fn category_name(&self) -> &'static str {
        match self {
            ExportFormat::ProRes4444Mov | ExportFormat::ProRes422HQMov | ExportFormat::ProRes422Mov => {
                "Best of the Best — Studio Masters"
            }
            ExportFormat::HevcMp4 | ExportFormat::Av1Mp4 | ExportFormat::Vp9Webm => {
                "High Quality — Modern 4K/8K & Web"
            }
            ExportFormat::H264Mp4 => "Standard — Plays Everywhere",
            ExportFormat::H264CompactMp4 | ExportFormat::AnimatedGif => {
                "Lightweight / Lowest — Smallest Files"
            }
            ExportFormat::AudioWav | ExportFormat::AudioMp3 => "Audio Only",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ExportFormat::ProRes4444Mov => "1. Best of the Best • ProRes 4444 Alpha (.mov)",
            ExportFormat::ProRes422HQMov => "2. Broadcast Master • ProRes 422 HQ (.mov)",
            ExportFormat::ProRes422Mov => "3. Pro Editing Master • ProRes 422 (.mov)",
            ExportFormat::HevcMp4 => "4. High Quality • HEVC / H.265 (.mp4)",
            ExportFormat::Av1Mp4 => "5. High Efficiency • AV1 (.mp4)",
            ExportFormat::Vp9Webm => "6. Web High Quality • VP9 (.webm)",
            ExportFormat::H264Mp4 => "7. Standard Universal • H.264 (.mp4)",
            ExportFormat::H264CompactMp4 => "8. Lightweight / Fast • H.264 Compact (.mp4)",
            ExportFormat::AnimatedGif => "9. Lowest / Looping Clip • Animated GIF (.gif)",
            ExportFormat::AudioWav => "Audio (Best) • Lossless PCM (.wav)",
            ExportFormat::AudioMp3 => "Audio (Compact) • MP3 (.mp3)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            ExportFormat::ProRes4444Mov => "Best of the best: uncompressed look with transparency (huge files, zero quality loss)",
            ExportFormat::ProRes422HQMov => "Hollywood / broadcast master quality for heavy color grading",
            ExportFormat::ProRes422Mov => "Smooth pro editing master, fast to scrub and re-edit",
            ExportFormat::HevcMp4 => "Half the file size of H.264 with crisp 4K/8K detail (GPU accelerated)",
            ExportFormat::Av1Mp4 => "Smallest file size at high quality; great for YouTube & web",
            ExportFormat::Vp9Webm => "Open-source web format for browsers, Discord & HTML5",
            ExportFormat::H264Mp4 => "Plays everywhere: YouTube, TikTok, Windows, Mac, phones & TVs",
            ExportFormat::H264CompactMp4 => "Fastest export and tiny file size for quick chats & previews",
            ExportFormat::AnimatedGif => "Lowest / silent looping image animation for memes & short web clips",
            ExportFormat::AudioWav => "Uncompressed studio-grade stereo audio (no video)",
            ExportFormat::AudioMp3 => "Lightweight universal audio file (no video)",
        }
    }

    pub fn is_audio_only(&self) -> bool {
        matches!(self, ExportFormat::AudioWav | ExportFormat::AudioMp3)
    }

    pub fn has_audio(&self) -> bool {
        !matches!(self, ExportFormat::AnimatedGif)
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::H264Mp4 | ExportFormat::HevcMp4 | ExportFormat::Av1Mp4 | ExportFormat::H264CompactMp4 => "mp4",
            ExportFormat::Vp9Webm => "webm",
            ExportFormat::ProRes422Mov
            | ExportFormat::ProRes422HQMov
            | ExportFormat::ProRes4444Mov => "mov",
            ExportFormat::AnimatedGif => "gif",
            ExportFormat::AudioWav => "wav",
            ExportFormat::AudioMp3 => "mp3",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportResolution {
    Uhd8K,
    Cinema6K,
    Studio5K,
    Uhd4K,
    Qhd2K,
    FullHd1080p,
    Hd720p,
    Sd480p,
    Crt800x600,
    Crt640x480,
    Low360p,
}

impl ExportResolution {
    pub fn all() -> &'static [ExportResolution] {
        &[
            ExportResolution::Uhd8K,
            ExportResolution::Cinema6K,
            ExportResolution::Studio5K,
            ExportResolution::Uhd4K,
            ExportResolution::Qhd2K,
            ExportResolution::FullHd1080p,
            ExportResolution::Hd720p,
            ExportResolution::Sd480p,
            ExportResolution::Crt800x600,
            ExportResolution::Crt640x480,
            ExportResolution::Low360p,
        ]
    }

    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            ExportResolution::Uhd8K => (7680, 4320),
            ExportResolution::Cinema6K => (6144, 3160),
            ExportResolution::Studio5K => (5120, 2880),
            ExportResolution::Uhd4K => (3840, 2160),
            ExportResolution::Qhd2K => (2560, 1440),
            ExportResolution::FullHd1080p => (1920, 1080),
            ExportResolution::Hd720p => (1280, 720),
            ExportResolution::Sd480p => (854, 480),
            ExportResolution::Crt800x600 => (800, 600),
            ExportResolution::Crt640x480 => (640, 480),
            ExportResolution::Low360p => (640, 360),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ExportResolution::Uhd8K => "Best • 8K UHD (7680 × 4320) — Ultra Master",
            ExportResolution::Cinema6K => "Cinema • 6K (6144 × 3160) — Cinema Master",
            ExportResolution::Studio5K => "Studio • 5K Retina (5120 × 2880) — Studio Display",
            ExportResolution::Uhd4K => "High • 4K UHD (3840 × 2160) — Standard 4K",
            ExportResolution::Qhd2K => "High • 2K QHD (2560 × 1440) — Crisp Desktop / YouTube",
            ExportResolution::FullHd1080p => "Standard • 1080p Full HD (1920 × 1080) — Universal HD",
            ExportResolution::Hd720p => "Standard • 720p HD (1280 × 720) — Fast & Compact",
            ExportResolution::Sd480p => "Light • 480p SD (854 × 480) — Small File",
            ExportResolution::Crt800x600 => "Retro CRT • 800 × 600 (4:3) — Classic CRT",
            ExportResolution::Crt640x480 => "Retro CRT • 640 × 480 (4:3) — Vintage TV",
            ExportResolution::Low360p => "Lowest • 360p (640 × 360) — Tiny File",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceTier {
    Auto,
    LowEnd,
    Balanced,
    Beefy,
    Custom,
}

impl PerformanceTier {
    pub fn label(&self) -> &'static str {
        match self {
            PerformanceTier::Auto => "Auto (Adaptive)",
            PerformanceTier::LowEnd => "Low-Spec / Battery (Smooth Proxy)",
            PerformanceTier::Balanced => "Mid-Range / Standard",
            PerformanceTier::Beefy => "High-Performance / Workstation",
            PerformanceTier::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PreviewQuality {
    Low270p,
    Draft360p,
    Standard540p,
    High720p,
    Full1080p,
}

impl PreviewQuality {
    pub fn all() -> &'static [PreviewQuality] {
        &[
            PreviewQuality::Low270p,
            PreviewQuality::Draft360p,
            PreviewQuality::Standard540p,
            PreviewQuality::High720p,
            PreviewQuality::Full1080p,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            PreviewQuality::Low270p => "Low (480×270 — Best for Low-End PCs)",
            PreviewQuality::Draft360p => "Draft (640×360 — Fast Playback)",
            PreviewQuality::Standard540p => "Standard (960×540 — Balanced)",
            PreviewQuality::High720p => "High (1280×720 — Crisp HD)",
            PreviewQuality::Full1080p => "Ultra (1920×1080 — Full HD)",
        }
    }

    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            PreviewQuality::Low270p => (480, 270),
            PreviewQuality::Draft360p => (640, 360),
            PreviewQuality::Standard540p => (960, 540),
            PreviewQuality::High720p => (1280, 720),
            PreviewQuality::Full1080p => (1920, 1080),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderEngine {
    AutoGpu,
    AppleVideoToolbox,
    NvidiaNvenc,
    AmdAmf,
    IntelQsv,
    CpuSoftware,
}

impl RenderEngine {
    pub fn all() -> &'static [RenderEngine] {
        &[
            RenderEngine::AutoGpu,
            RenderEngine::AppleVideoToolbox,
            RenderEngine::NvidiaNvenc,
            RenderEngine::AmdAmf,
            RenderEngine::IntelQsv,
            RenderEngine::CpuSoftware,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            RenderEngine::AutoGpu => "Auto (Best Available GPU)",
            RenderEngine::AppleVideoToolbox => "Apple VideoToolbox (Mac GPU)",
            RenderEngine::NvidiaNvenc => "NVIDIA NVENC (GeForce / RTX GPU)",
            RenderEngine::AmdAmf => "AMD AMF (Radeon GPU)",
            RenderEngine::IntelQsv => "Intel QuickSync (QSV GPU)",
            RenderEngine::CpuSoftware => "CPU Software (libx264 / libx265)",
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_still_dur() -> f64 {
    5.0
}
fn default_trans_dur() -> f64 {
    0.75
}
fn default_snap_px() -> f32 {
    8.0
}
fn default_crf() -> u8 {
    18
}
fn default_export_format() -> ExportFormat {
    ExportFormat::H264Mp4
}
fn default_export_resolution() -> ExportResolution {
    ExportResolution::FullHd1080p
}
fn default_audio_bitrate() -> u32 {
    320
}
fn default_audio_sample_rate() -> u32 {
    48000
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    Rusty,
    OledBlack,
    Custom,
}

impl ThemePreset {
    pub fn label(&self) -> &'static str {
        match self {
            ThemePreset::Rusty => "Rusty (Default)",
            ThemePreset::OledBlack => "OLED Black",
            ThemePreset::Custom => "Custom",
        }
    }
}

fn default_theme_preset() -> ThemePreset {
    ThemePreset::Rusty
}
fn default_theme_accent() -> [u8; 3] {
    [229, 107, 56]
}
fn default_theme_bg() -> [u8; 3] {
    [26, 23, 24]
}
fn default_bg_opacity() -> f32 {
    0.08
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub tier: PerformanceTier,
    pub preview_quality: PreviewQuality,
    pub frame_cache_limit: usize,
    pub render_engine: RenderEngine,
    pub worker_threads: usize,
    pub autosave_secs: u64,
    pub fast_scrub_proxy: bool,
    #[serde(default = "default_true")]
    pub hw_decode_accel: bool,
    #[serde(default = "default_true")]
    pub gpu_color_pipeline: bool,
    #[serde(default)]
    pub background_proxy_transcode: bool,
    #[serde(default = "default_still_dur")]
    pub default_still_duration_secs: f64,
    #[serde(default = "default_trans_dur")]
    pub default_transition_secs: f64,
    #[serde(default = "default_snap_px")]
    pub timeline_snap_px: f32,
    #[serde(default = "default_crf")]
    pub export_crf_default: u8,
    #[serde(default = "default_export_format")]
    pub default_export_format: ExportFormat,
    #[serde(default = "default_export_resolution")]
    pub default_export_resolution: ExportResolution,
    #[serde(default)]
    pub default_export_fps_idx: usize,
    #[serde(default = "default_audio_bitrate")]
    pub default_audio_bitrate_kbps: u32,
    #[serde(default = "default_audio_sample_rate")]
    pub default_audio_sample_rate: u32,
    #[serde(default)]
    pub custom_ffmpeg_flags: String,
    #[serde(default = "default_theme_preset")]
    pub theme_preset: ThemePreset,
    #[serde(default = "default_theme_accent")]
    pub theme_accent_rgb: [u8; 3],
    #[serde(default = "default_theme_bg")]
    pub theme_bg_rgb: [u8; 3],
    #[serde(default)]
    pub bg_image_path: Option<PathBuf>,
    #[serde(default = "default_bg_opacity")]
    pub bg_image_opacity: f32,
    #[serde(default)]
    pub editor_gpu_idx: Option<usize>,
    #[serde(default)]
    pub agent_gpu_idx: Option<usize>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            tier: PerformanceTier::Auto,
            preview_quality: PreviewQuality::Standard540p,
            frame_cache_limit: 240,
            render_engine: RenderEngine::AutoGpu,
            worker_threads: 4,
            autosave_secs: 10,
            fast_scrub_proxy: false,
            hw_decode_accel: true,
            gpu_color_pipeline: true,
            background_proxy_transcode: false,
            default_still_duration_secs: 5.0,
            default_transition_secs: 0.75,
            timeline_snap_px: 8.0,
            export_crf_default: 18,
            default_export_format: ExportFormat::H264Mp4,
            default_export_resolution: ExportResolution::FullHd1080p,
            default_export_fps_idx: 0,
            default_audio_bitrate_kbps: 320,
            default_audio_sample_rate: 48000,
            custom_ffmpeg_flags: String::new(),
            theme_preset: ThemePreset::Rusty,
            theme_accent_rgb: [229, 107, 56],
            theme_bg_rgb: [26, 23, 24],
            bg_image_path: None,
            bg_image_opacity: 0.08,
            editor_gpu_idx: None,
            agent_gpu_idx: None,
        }
    }
}

impl AppSettings {
    pub fn apply_preset(&mut self, tier: PerformanceTier, cpu_cores: usize) {
        self.tier = tier;
        match tier {
            PerformanceTier::Auto => {
                self.render_engine = RenderEngine::AutoGpu;
                self.hw_decode_accel = true;
                self.gpu_color_pipeline = true;
                self.worker_threads = cpu_cores.clamp(2, 16);
                self.autosave_secs = 10;
            }
            PerformanceTier::LowEnd => {
                self.preview_quality = PreviewQuality::Low270p;
                self.frame_cache_limit = 75;
                self.worker_threads = (cpu_cores / 2).clamp(1, 2);
                self.autosave_secs = 30;
                self.fast_scrub_proxy = true;
                self.background_proxy_transcode = true;
                self.export_crf_default = 22;
                self.default_export_format = ExportFormat::H264Mp4;
                self.default_export_resolution = ExportResolution::FullHd1080p;
            }
            PerformanceTier::Balanced => {
                self.preview_quality = PreviewQuality::Draft360p;
                self.frame_cache_limit = 180;
                self.worker_threads = (cpu_cores / 2).max(2).min(8);
                self.autosave_secs = 10;
                self.fast_scrub_proxy = false;
                self.background_proxy_transcode = false;
                self.export_crf_default = 18;
                self.default_export_format = ExportFormat::H264Mp4;
                self.default_export_resolution = ExportResolution::FullHd1080p;
            }
            PerformanceTier::Beefy => {
                self.preview_quality = PreviewQuality::High720p;
                self.frame_cache_limit = 480;
                self.worker_threads = cpu_cores.clamp(2, 16);
                self.render_engine = RenderEngine::AutoGpu;
                self.autosave_secs = 10;
                self.fast_scrub_proxy = false;
                self.hw_decode_accel = true;
                self.gpu_color_pipeline = true;
                self.export_crf_default = 16;
                self.default_export_format = ExportFormat::HevcMp4;
                self.default_export_resolution = ExportResolution::Uhd4K;
            }
            PerformanceTier::Custom => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub crf: u8,
    pub audio_bitrate_kbps: u32,
    pub audio_sample_rate: u32,
    pub output_path: PathBuf,
    pub render_engine: RenderEngine,
    pub worker_threads: usize,
    pub custom_ffmpeg_flags: String,
}

pub fn format_timecode(seconds: f64, fps: f64) -> String {
    let s = seconds.max(0.0);
    let total_frames = (s * fps).round() as u64;
    let fps_int = fps.round().max(1.0) as u64;
    let ff = total_frames % fps_int;
    let total_secs = total_frames / fps_int;
    let ss = total_secs % 60;
    let mm = (total_secs / 60) % 60;
    let hh = total_secs / 3600;
    format!("{:02}:{:02}:{:02}:{:02}", hh, mm, ss, ff)
}
