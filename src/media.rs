use crate::audio::DecodedAudio;
use crate::color::{
    apply_color_grade_in_place, apply_effects_in_place, apply_keyer_in_place, composite_layer,
    draw_title_onto_rgba,
};
use crate::model::{
    ClipKind, ExportFormat, ExportSettings, MediaAsset, MediaKind, Project, RenderEngine,
    TransitionType,
};
use crossbeam_channel::Sender;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn find_binary(name: &str) -> PathBuf {
    let exe_name = if cfg!(target_os = "windows") {
        format!("{}.exe", name)
    } else {
        name.to_string()
    };

    // 1. Check alongside the running executable (portable Windows .exe / Linux AppImage)
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            let local = dir.join(&exe_name);
            if local.exists() {
                return local;
            }
            let local_bin = dir.join("bin").join(&exe_name);
            if local_bin.exists() {
                return local_bin;
            }
        }
    }

    // 2. Check common macOS, Linux, Flatpak, and Windows paths
    let candidates = [
        format!("/opt/homebrew/bin/{}", exe_name),
        format!("/usr/local/bin/{}", exe_name),
        format!("/usr/bin/{}", exe_name),
        format!("/app/bin/{}", exe_name),
        format!("C:\\ffmpeg\\bin\\{}", exe_name),
        format!("C:\\Program Files\\ffmpeg\\bin\\{}", exe_name),
    ];
    for c in &candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(exe_name)
}

pub fn media_cache_dir() -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push("rusty_cut_pro_cache");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn probe_media(asset: &mut MediaAsset) {
    if asset.kind == MediaKind::Image {
        if let Ok(img) = image::open(&asset.path) {
            asset.width = img.width();
            asset.height = img.height();
            asset.duration = 5.0;
            asset.fps = 30.0;
            asset.has_audio = false;
            asset.codec = "Still Image".to_string();
            asset.metadata_loaded = true;
            return;
        }
    }

    let ffprobe = find_binary("ffprobe");
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(&asset.path)
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(dur_str) = json["format"]["duration"].as_str() {
                    if let Ok(d) = dur_str.parse::<f64>() {
                        asset.duration = d.max(0.2);
                    }
                }
                if let Some(streams) = json["streams"].as_array() {
                    let mut found_video = false;
                    let mut found_audio = false;
                    for s in streams {
                        let codec_type = s["codec_type"].as_str().unwrap_or("");
                        if codec_type == "video" && !found_video {
                            found_video = true;
                            asset.width = s["width"].as_u64().unwrap_or(1920) as u32;
                            asset.height = s["height"].as_u64().unwrap_or(1080) as u32;
                            asset.codec = s["codec_name"].as_str().unwrap_or("h264").to_string();
                            if let Some(rate) = s["r_frame_rate"].as_str() {
                                if let Some((num, den)) = rate.split_once('/') {
                                    let n: f64 = num.parse().unwrap_or(30.0);
                                    let d: f64 = den.parse().unwrap_or(1.0);
                                    if d > 0.0 {
                                        asset.fps = (n / d).clamp(1.0, 240.0);
                                    }
                                }
                            }
                        } else if codec_type == "audio" && !found_audio {
                            found_audio = true;
                            asset.has_audio = true;
                            asset.audio_channels = s["channels"].as_u64().unwrap_or(2) as u32;
                            asset.sample_rate = s["sample_rate"]
                                .as_str()
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(48000);
                            if asset.codec.is_empty() {
                                asset.codec = s["codec_name"].as_str().unwrap_or("aac").to_string();
                            }
                        }
                    }
                    asset.has_audio = found_audio;
                }
            }
        }
    }
    asset.metadata_loaded = true;
}

pub fn generate_filmstrip(asset: &MediaAsset) -> Vec<PathBuf> {
    if asset.kind == MediaKind::Audio {
        return Vec::new();
    }
    let dir = media_cache_dir().join(asset.id.to_string());
    let _ = std::fs::create_dir_all(&dir);

    if asset.kind == MediaKind::Image {
        return vec![asset.path.clone()];
    }

    let count = 8usize;
    let mut paths = Vec::new();
    let ffmpeg = find_binary("ffmpeg");

    for i in 0..count {
        let t = (i as f64 + 0.5) * (asset.duration / count as f64);
        let out_path = dir.join(format!("thumb_{:02}.jpg", i));
        if !out_path.exists() {
            let _ = Command::new(&ffmpeg)
                .args([
                    "-y",
                    "-ss",
                    &format!("{:.3}", t),
                    "-i",
                ])
                .arg(&asset.path)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=160:90:force_original_aspect_ratio=decrease,pad=160:90:(ow-iw)/2:(oh-ih)/2",
                    "-q:v",
                    "5",
                ])
                .arg(&out_path)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if out_path.exists() {
            paths.push(out_path);
        }
    }
    paths
}

pub fn extract_audio_and_peaks(asset: &MediaAsset) -> (Option<Arc<DecodedAudio>>, Vec<f32>) {
    if !asset.has_audio || asset.kind == MediaKind::Image {
        return (None, Vec::new());
    }
    let ffmpeg = find_binary("ffmpeg");
    let out = Command::new(ffmpeg)
        .args(["-v", "quiet", "-i"])
        .arg(&asset.path)
        .args([
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
            "-ac",
            "2",
            "-ar",
            "48000",
            "pipe:1",
        ])
        .output();

    let Ok(output) = out else {
        return (None, Vec::new());
    };
    if !output.status.success() || output.stdout.len() < 8 {
        return (None, Vec::new());
    }

    let mut samples = Vec::with_capacity(output.stdout.len() / 4);
    for chunk in output.stdout.chunks_exact(4) {
        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }

    let bins = 240usize;
    let mut peaks = vec![0.0_f32; bins];
    let total_frames = samples.len() / 2;
    if total_frames > 0 {
        let step = (total_frames / bins).max(1);
        for (b, peak) in peaks.iter_mut().enumerate() {
            let start = b * step;
            let end = ((b + 1) * step).min(total_frames);
            let mut max_v = 0.0_f32;
            for f in start..end {
                let v = samples[f * 2].abs().max(samples[f * 2 + 1].abs());
                if v > max_v {
                    max_v = v;
                }
            }
            *peak = max_v.clamp(0.0, 1.0);
        }
    }

    let decoded = Arc::new(DecodedAudio {
        sample_rate: 48000,
        channels: 2,
        samples,
    });
    (Some(decoded), peaks)
}

pub fn decode_frame_rgba(
    path: &Path,
    kind: MediaKind,
    time_secs: f64,
    target_w: u32,
    target_h: u32,
) -> Option<DecodedFrame> {
    if kind == MediaKind::Audio {
        return None;
    }
    if kind == MediaKind::Image {
        if let Ok(img) = image::open(path) {
            let resized = img.resize(target_w, target_h, image::imageops::FilterType::Triangle);
            let rgba = resized.to_rgba8();
            return Some(DecodedFrame {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw(),
            });
        }
        // Fallback to ffmpeg for HEIC/TIFF/RAW still images
    }

    let ffmpeg = find_binary("ffmpeg");
    let vf_pad = format!(
        "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black",
        target_w, target_h, target_w, target_h
    );
    let out = Command::new(ffmpeg)
        .args([
            "-v",
            "quiet",
            "-ss",
            &format!("{:.3}", time_secs.max(0.0)),
            "-i",
        ])
        .arg(path)
        .args([
            "-an",
            "-sn",
            "-dn",
            "-threads",
            "1",
            "-frames:v",
            "1",
            "-vf",
            &vf_pad,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .output()
        .ok()?;

    let expected = (target_w * target_h * 4) as usize;
    if out.status.success() && out.stdout.len() == expected {
        Some(DecodedFrame {
            width: target_w,
            height: target_h,
            rgba: out.stdout,
        })
    } else {
        None
    }
}

/// Burst-decodes up to 15 consecutive 100ms scrub frames (1.5s window) in ONE ffmpeg launch.
pub fn decode_chunk_rgba(
    path: &Path,
    center_bucket_ms: i64,
    target_w: u32,
    target_h: u32,
) -> Vec<(i64, Arc<DecodedFrame>)> {
    let start_bucket_ms = (center_bucket_ms - 200).max(0);
    let start_secs = start_bucket_ms as f64 / 1000.0;
    let ffmpeg = find_binary("ffmpeg");
    let vf_pad = format!(
        "fps=10,scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black",
        target_w, target_h, target_w, target_h
    );
    let Ok(out) = Command::new(ffmpeg)
        .args([
            "-v",
            "quiet",
            "-hwaccel",
            "auto",
            "-ss",
            &format!("{:.3}", start_secs),
            "-t",
            "1.5",
            "-i",
        ])
        .arg(path)
        .args([
            "-an",
            "-sn",
            "-dn",
            "-threads",
            "2",
            "-vf",
            &vf_pad,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .output()
    else {
        return Vec::new();
    };

    let frame_bytes = (target_w * target_h * 4) as usize;
    if !out.status.success() || frame_bytes == 0 || out.stdout.len() < frame_bytes {
        return Vec::new();
    }

    let mut result = Vec::with_capacity(out.stdout.len() / frame_bytes);
    for (i, chunk) in out.stdout.chunks_exact(frame_bytes).enumerate() {
        let b_ms = start_bucket_ms + (i as i64) * 100;
        result.push((
            b_ms,
            Arc::new(DecodedFrame {
                width: target_w,
                height: target_h,
                rgba: chunk.to_vec(),
            }),
        ));
    }
    result
}

struct DecodeJob {
    asset_id: Uuid,
    bucket_ms: i64,
    path: PathBuf,
    kind: MediaKind,
    time_secs: f64,
    target_w: u32,
    target_h: u32,
    tx: Sender<BackgroundEvent>,
}

struct DecodePool {
    queue: std::sync::Mutex<VecDeque<DecodeJob>>,
    cvar: std::sync::Condvar,
}

static DECODE_POOL: std::sync::OnceLock<Arc<DecodePool>> = std::sync::OnceLock::new();

fn global_decode_pool() -> &'static Arc<DecodePool> {
    DECODE_POOL.get_or_init(|| {
        let pool = Arc::new(DecodePool {
            queue: std::sync::Mutex::new(VecDeque::with_capacity(8)),
            cvar: std::sync::Condvar::new(),
        });
        for _ in 0..2 {
            let p = pool.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let mut guard = p.queue.lock().unwrap();
                    while guard.is_empty() {
                        guard = p.cvar.wait(guard).unwrap();
                    }
                    // LIFO: always decode the latest scrub/playhead position first
                    guard.pop_back()
                };
                if let Some(j) = job {
                    if j.kind == MediaKind::Video {
                        let batch = decode_chunk_rgba(&j.path, j.bucket_ms, j.target_w, j.target_h);
                        if !batch.is_empty() {
                            let _ = j.tx.send(BackgroundEvent::FrameBatch {
                                asset_id: j.asset_id,
                                requested_bucket_ms: j.bucket_ms,
                                frames: batch,
                            });
                            continue;
                        }
                    }
                    if let Some(f) = decode_frame_rgba(
                        &j.path,
                        j.kind,
                        j.time_secs,
                        j.target_w,
                        j.target_h,
                    ) {
                        let _ = j.tx.send(BackgroundEvent::FrameReady {
                            asset_id: j.asset_id,
                            bucket_ms: j.bucket_ms,
                            frame: Arc::new(f),
                        });
                    } else {
                        let _ = j.tx.send(BackgroundEvent::FrameFailed {
                            asset_id: j.asset_id,
                            bucket_ms: j.bucket_ms,
                        });
                    }
                }
            });
        }
        pool
    })
}

pub fn enqueue_frame_decode(
    asset_id: Uuid,
    bucket_ms: i64,
    path: PathBuf,
    kind: MediaKind,
    time_secs: f64,
    target_w: u32,
    target_h: u32,
    tx: Sender<BackgroundEvent>,
) {
    let pool = global_decode_pool();
    let mut guard = pool.queue.lock().unwrap();
    if guard
        .iter()
        .any(|j| j.asset_id == asset_id && j.bucket_ms == bucket_ms && j.target_w == target_w)
    {
        return;
    }
    while guard.len() >= 6 {
        if let Some(dropped) = guard.pop_front() {
            let _ = dropped.tx.send(BackgroundEvent::FrameFailed {
                asset_id: dropped.asset_id,
                bucket_ms: dropped.bucket_ms,
            });
        }
    }
    guard.push_back(DecodeJob {
        asset_id,
        bucket_ms,
        path,
        kind,
        time_secs,
        target_w,
        target_h,
        tx,
    });
    pool.cvar.notify_one();
}

pub struct FrameCache {
    map: HashMap<(Uuid, i64), Arc<DecodedFrame>>,
    order: VecDeque<(Uuid, i64)>,
    capacity: usize,
}

impl FrameCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            capacity,
        }
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(20);
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }

    pub fn get(&self, asset_id: Uuid, bucket_ms: i64) -> Option<Arc<DecodedFrame>> {
        self.map.get(&(asset_id, bucket_ms)).cloned()
    }

    pub fn get_nearest(&self, asset_id: Uuid, bucket_ms: i64) -> Option<Arc<DecodedFrame>> {
        if let Some(exact) = self.map.get(&(asset_id, bucket_ms)) {
            return Some(exact.clone());
        }
        self.map
            .iter()
            .filter(|((aid, _), _)| *aid == asset_id)
            .min_by_key(|((_, b), _)| (*b - bucket_ms).abs())
            .map(|(_, f)| f.clone())
    }

    pub fn insert(&mut self, asset_id: Uuid, bucket_ms: i64, frame: Arc<DecodedFrame>) {
        let key = (asset_id, bucket_ms);
        if self.map.contains_key(&key) {
            return;
        }
        if self.order.len() >= self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key);
        self.map.insert(key, frame);
    }
}

#[derive(Debug, Clone)]
pub enum BackgroundEvent {
    AssetReady {
        asset_id: Uuid,
        probe: MediaAsset,
        filmstrip: Vec<PathBuf>,
        audio: Option<Arc<DecodedAudio>>,
        peaks: Vec<f32>,
    },
    FrameReady {
        asset_id: Uuid,
        bucket_ms: i64,
        frame: Arc<DecodedFrame>,
    },
    FrameBatch {
        asset_id: Uuid,
        requested_bucket_ms: i64,
        frames: Vec<(i64, Arc<DecodedFrame>)>,
    },
    FrameFailed {
        asset_id: Uuid,
        bucket_ms: i64,
    },
    ExportProgress(f32, String),
    ExportFinished(Result<PathBuf, String>),
}

/// Renders the full Magnetic Timeline at `time_secs` into a composited RGBA frame of size `(w, h)`.
pub fn render_timeline_frame(
    project: &Project,
    time_secs: f64,
    w: u32,
    h: u32,
    frame_cache: &mut FrameCache,
    pending_frames: &mut std::collections::HashSet<(Uuid, i64)>,
    bg_tx: &Sender<BackgroundEvent>,
    sync_decode: bool,
) -> Vec<u8> {
    let mut canvas = vec![0u8; (w * h * 4) as usize];
    for px in canvas.chunks_exact_mut(4) {
        px[3] = 255;
    }

    let active_clips = project.timeline.active_video_clips_at(time_secs);
    for clip in active_clips {
        if clip.kind == ClipKind::Title {
            if sync_decode {
                if let Some(title) = &clip.title {
                    draw_title_onto_rgba(&mut canvas, w, h, title);
                }
            }
            continue;
        }
        let Some(asset_id) = clip.asset_id else {
            continue;
        };
        let Some(asset) = project.assets.get(&asset_id) else {
            continue;
        };
        let t_in_clip = time_secs - clip.start;
        let src_t = if clip.reversed {
            (clip.source_in + (clip.duration - t_in_clip) * clip.speed as f64).max(0.0)
        } else {
            clip.source_in + t_in_clip * clip.speed as f64
        };
        let bucket_ms = if asset.kind == MediaKind::Image {
            0
        } else if sync_decode {
            (src_t * 1000.0).round() as i64
        } else {
            ((src_t * 10.0).round() as i64) * 100
        };

        let decoded = if let Some(cached) = frame_cache.get(asset_id, bucket_ms) {
            Some(cached)
        } else if sync_decode {
            if let Some(f) = decode_frame_rgba(&asset.path, asset.kind, src_t, w, h) {
                let arc = Arc::new(f);
                frame_cache.insert(asset_id, bucket_ms, arc.clone());
                Some(arc)
            } else {
                None
            }
        } else {
            if !pending_frames.contains(&(asset_id, bucket_ms)) {
                pending_frames.insert((asset_id, bucket_ms));
                enqueue_frame_decode(
                    asset_id,
                    bucket_ms,
                    asset.path.clone(),
                    asset.kind,
                    src_t,
                    w,
                    h,
                    bg_tx.clone(),
                );
            }
            frame_cache.get_nearest(asset_id, bucket_ms)
        };

        if let Some(frame) = decoded {
            let mut op = clip.interpolated_opacity(t_in_clip);
            let mut fade_white = 0.0_f32;
            if let Some(tr) = &clip.transition_in {
                if t_in_clip < tr.duration && tr.duration > 0.001 {
                    let frac = (t_in_clip / tr.duration) as f32;
                    match tr.kind {
                        TransitionType::CrossDissolve | TransitionType::FadeToBlack => op *= frac,
                        TransitionType::FadeToWhite => fade_white = fade_white.max(1.0 - frac),
                        TransitionType::WipeLeft | TransitionType::WipeRight => {}
                    }
                }
            }
            if let Some(tr) = &clip.transition_out {
                let rem = clip.duration - t_in_clip;
                if rem < tr.duration && tr.duration > 0.001 {
                    let frac = (rem / tr.duration) as f32;
                    match tr.kind {
                        TransitionType::CrossDissolve | TransitionType::FadeToBlack => op *= frac,
                        TransitionType::FadeToWhite => fade_white = fade_white.max(1.0 - frac),
                        TransitionType::WipeLeft | TransitionType::WipeRight => {}
                    }
                }
            }

            let needs_pixel_pass = clip.keyer.enabled
                || clip.color.enabled
                || clip.effects.iter().any(|e| e.enabled && e.amount > 0.001)
                || fade_white > 0.001;

            if needs_pixel_pass {
                let mut rgba = frame.rgba.clone();
                apply_keyer_in_place(&mut rgba, frame.width, frame.height, &clip.keyer);
                apply_color_grade_in_place(&mut rgba, frame.width, frame.height, &clip.color);
                apply_effects_in_place(&mut rgba, frame.width, frame.height, &clip.effects);
                if fade_white > 0.001 {
                    for px in rgba.chunks_exact_mut(4) {
                        px[0] = (px[0] as f32 + (255.0 - px[0] as f32) * fade_white) as u8;
                        px[1] = (px[1] as f32 + (255.0 - px[1] as f32) * fade_white) as u8;
                        px[2] = (px[2] as f32 + (255.0 - px[2] as f32) * fade_white) as u8;
                    }
                }
                composite_layer(
                    &mut canvas,
                    w,
                    h,
                    &rgba,
                    frame.width,
                    frame.height,
                    &clip.transform,
                    Some(op),
                );
            } else {
                composite_layer(
                    &mut canvas,
                    w,
                    h,
                    &frame.rgba,
                    frame.width,
                    frame.height,
                    &clip.transform,
                    Some(op),
                );
            }
        }
    }

    canvas
}

struct ClipStreamDecoder {
    child: std::process::Child,
    reader: std::io::BufReader<std::process::ChildStdout>,
    frame_bytes: usize,
    next_frame_idx: usize,
    width: u32,
    height: u32,
}

impl ClipStreamDecoder {
    fn spawn(path: &Path, source_in: f64, duration: f64, fps: f64, w: u32, h: u32) -> Option<Self> {
        let ffmpeg = find_binary("ffmpeg");
        let vf_pad = format!(
            "fps={:.6},scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black",
            fps, w, h, w, h
        );
        let mut child = Command::new(ffmpeg)
            .args([
                "-v",
                "quiet",
                "-hwaccel",
                "auto",
                "-ss",
                &format!("{:.3}", source_in.max(0.0)),
                "-t",
                &format!("{:.3}", (duration + 0.5).max(0.5)),
                "-i",
            ])
            .arg(path)
            .args([
                "-an",
                "-sn",
                "-dn",
                "-threads",
                "0",
                "-vf",
                &vf_pad,
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let frame_bytes = (w as usize) * (h as usize) * 4;
        Some(Self {
            child,
            reader: std::io::BufReader::with_capacity(frame_bytes * 2, stdout),
            frame_bytes,
            next_frame_idx: 0,
            width: w,
            height: h,
        })
    }

    fn read_frame_at(&mut self, expected_idx: usize) -> Option<Arc<DecodedFrame>> {
        use std::io::Read;
        if expected_idx < self.next_frame_idx || self.frame_bytes == 0 {
            return None;
        }
        let mut buf = vec![0u8; self.frame_bytes];
        while self.next_frame_idx <= expected_idx {
            if self.reader.read_exact(&mut buf).is_err() {
                return None;
            }
            let is_target = self.next_frame_idx == expected_idx;
            self.next_frame_idx += 1;
            if is_target {
                return Some(Arc::new(DecodedFrame {
                    width: self.width,
                    height: self.height,
                    rgba: buf,
                }));
            }
        }
        None
    }
}

impl Drop for ClipStreamDecoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn run_export(
    project: Project,
    audio_cache: HashMap<Uuid, Arc<DecodedAudio>>,
    settings: ExportSettings,
    tx: Sender<BackgroundEvent>,
) {
    let total_dur = project.timeline.total_duration();
    if total_dur <= 0.05 {
        let _ = tx.send(BackgroundEvent::ExportFinished(Err(
            "Timeline is empty — add clips before exporting.".to_string(),
        )));
        return;
    }

    let _ = tx.send(BackgroundEvent::ExportProgress(0.05, "Mixing timeline audio...".to_string()));

    // 1. Mix full timeline audio to a temporary WAV file
    let temp_wav = media_cache_dir().join(format!("export_mix_{}.wav", Uuid::new_v4()));
    let sample_rate = settings.audio_sample_rate.max(8000);
    let total_audio_frames = (total_dur * sample_rate as f64).ceil() as usize;
    let mut mix = vec![0.0_f32; total_audio_frames * 2];

    for clip in &project.timeline.clips {
        if !clip.enabled || clip.audio.muted || clip.kind == ClipKind::Gap || clip.kind == ClipKind::Title {
            continue;
        }
        let Some(aid) = clip.asset_id else { continue; };
        let Some(audio) = audio_cache.get(&aid) else { continue; };
        let gain = clip.audio.linear_gain();
        if gain <= 0.0001 {
            continue;
        }
        let pan = clip.audio.pan.clamp(-1.0, 1.0);
        let gain_l = gain * ((1.0 - pan) * 0.5).sqrt() * 1.414;
        let gain_r = gain * ((1.0 + pan) * 0.5).sqrt() * 1.414;
        let src_ch = audio.channels as usize;
        let total_src = audio.samples.len() / src_ch.max(1);

        let start_f = (clip.start * sample_rate as f64) as usize;
        let end_f = ((clip.end() * sample_rate as f64) as usize).min(total_audio_frames);
        for f in start_f..end_f {
            let t_in = (f as f64 / sample_rate as f64) - clip.start;
            let mut env = 1.0_f32;
            if clip.audio.fade_in > 0.001 && t_in < clip.audio.fade_in {
                env *= (t_in / clip.audio.fade_in) as f32;
            }
            let rem = clip.duration - t_in;
            if clip.audio.fade_out > 0.001 && rem < clip.audio.fade_out {
                env *= (rem / clip.audio.fade_out) as f32;
            }
            let src_t = clip.source_in + t_in * clip.speed as f64;
            let sf = (src_t * audio.sample_rate as f64) as usize;
            if sf >= total_src {
                continue;
            }
            let sl = audio.samples[sf * src_ch];
            let sr = if src_ch > 1 { audio.samples[sf * src_ch + 1] } else { sl };
            mix[f * 2] += sl * gain_l * env;
            mix[f * 2 + 1] += sr * gain_r * env;
        }
    }

    if let Err(e) = write_wav_file(&temp_wav, sample_rate, &mix) {
        let _ = tx.send(BackgroundEvent::ExportFinished(Err(format!("Audio mix error: {}", e))));
        return;
    }

    if settings.format == ExportFormat::AudioWav {
        let _ = std::fs::copy(&temp_wav, &settings.output_path);
        let _ = std::fs::remove_file(&temp_wav);
        let _ = tx.send(BackgroundEvent::ExportFinished(Ok(settings.output_path)));
        return;
    }
    if settings.format == ExportFormat::AudioMp3 {
        let ffmpeg = find_binary("ffmpeg");
        let ab = format!("{}k", settings.audio_bitrate_kbps.clamp(64, 320));
        let out = Command::new(ffmpeg)
            .args(["-y", "-i"])
            .arg(&temp_wav)
            .args(["-c:a", "libmp3lame", "-b:a", &ab])
            .arg(&settings.output_path)
            .output();
        let _ = std::fs::remove_file(&temp_wav);
        match out {
            Ok(o) if o.status.success() => {
                let _ = tx.send(BackgroundEvent::ExportFinished(Ok(settings.output_path)));
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).to_string();
                let _ = tx.send(BackgroundEvent::ExportFinished(Err(format!(
                    "MP3 export failed: {}",
                    err.lines().last().unwrap_or("Unknown error")
                ))));
            }
            Err(e) => {
                let _ = tx.send(BackgroundEvent::ExportFinished(Err(e.to_string())));
            }
        }
        return;
    }

    // 2. Render video frames and pipe to ffmpeg
    let ffmpeg = find_binary("ffmpeg");
    let w = settings.width;
    let h = settings.height;
    let fps = settings.fps;
    let thread_arg = if settings.render_engine == RenderEngine::AutoGpu {
        "0".to_string()
    } else {
        settings.worker_threads.max(1).to_string()
    };

    let mut cmd = Command::new(&ffmpeg);
    cmd.args(["-y", "-threads", &thread_arg])
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", w, h),
            "-r",
            &format!("{:.3}", fps),
            "-i",
            "pipe:0",
            "-i",
        ])
        .arg(&temp_wav);

    let specs_opt = if settings.render_engine == RenderEngine::AutoGpu || cfg!(target_os = "macos") {
        Some(crate::sysinfo::SystemSpecs::detect())
    } else {
        None
    };

    let resolved_engine = match settings.render_engine {
        RenderEngine::AutoGpu => {
            if cfg!(target_os = "macos") {
                RenderEngine::AppleVideoToolbox
            } else if let Some(specs) = &specs_opt {
                if specs.encoders.iter().any(|e| e.ffmpeg_codec == "h264_nvenc") {
                    RenderEngine::NvidiaNvenc
                } else if specs.encoders.iter().any(|e| e.ffmpeg_codec == "h264_amf") {
                    RenderEngine::AmdAmf
                } else if specs.encoders.iter().any(|e| e.ffmpeg_codec == "h264_qsv") {
                    RenderEngine::IntelQsv
                } else {
                    RenderEngine::CpuSoftware
                }
            } else {
                RenderEngine::CpuSoftware
            }
        }
        other => other,
    };
    let has_prores_vt = specs_opt
        .as_ref()
        .map(|s| s.encoders.iter().any(|e| e.ffmpeg_codec == "prores_videotoolbox"))
        .unwrap_or(false);

    let vt_q = ((34_i32 - settings.crf.clamp(10, 34) as i32) * 3 + 22).clamp(15, 95).to_string();
    let ab = format!("{}k", settings.audio_bitrate_kbps.clamp(64, 320));
    match settings.format {
        ExportFormat::H264Mp4 => match resolved_engine {
            RenderEngine::AppleVideoToolbox => {
                cmd.args(["-c:v", "h264_videotoolbox", "-q:v", &vt_q, "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::NvidiaNvenc => {
                cmd.args(["-c:v", "h264_nvenc", "-preset", "p4", "-cq", &settings.crf.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::AmdAmf => {
                cmd.args(["-c:v", "h264_amf", "-quality", "balanced", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::IntelQsv => {
                cmd.args(["-c:v", "h264_qsv", "-global_quality", &settings.crf.to_string(), "-pix_fmt", "nv12", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            _ => {
                cmd.args(["-c:v", "libx264", "-preset", "fast", "-crf", &settings.crf.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
        },
        ExportFormat::H264CompactMp4 => {
            let compact_crf = settings.crf.max(24).to_string();
            cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", &compact_crf, "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
        }
        ExportFormat::HevcMp4 => match resolved_engine {
            RenderEngine::AppleVideoToolbox => {
                cmd.args(["-c:v", "hevc_videotoolbox", "-q:v", &vt_q, "-pix_fmt", "yuv420p", "-tag:v", "hvc1", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::NvidiaNvenc => {
                cmd.args(["-c:v", "hevc_nvenc", "-preset", "p4", "-cq", &settings.crf.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::AmdAmf => {
                cmd.args(["-c:v", "hevc_amf", "-quality", "balanced", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            RenderEngine::IntelQsv => {
                cmd.args(["-c:v", "hevc_qsv", "-global_quality", &settings.crf.to_string(), "-pix_fmt", "nv12", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
            _ => {
                cmd.args(["-c:v", "libx265", "-preset", "fast", "-crf", &settings.crf.to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
            }
        },
        ExportFormat::Av1Mp4 => {
            cmd.args(["-c:v", "libsvtav1", "-preset", "6", "-crf", &settings.crf.clamp(16, 42).to_string(), "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "aac", "-b:a", &ab]);
        }
        ExportFormat::Vp9Webm => {
            cmd.args(["-c:v", "libvpx-vp9", "-crf", &settings.crf.clamp(16, 40).to_string(), "-b:v", "0", "-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", &ab]);
        }
        ExportFormat::AnimatedGif => {
            cmd.args(["-an", "-vf", "fps=15,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"]);
        }
        ExportFormat::ProRes422Mov => {
            if resolved_engine == RenderEngine::AppleVideoToolbox && has_prores_vt {
                cmd.args(["-c:v", "prores_videotoolbox", "-profile:v", "2", "-c:a", "pcm_s16le"]);
            } else {
                cmd.args(["-c:v", "prores_ks", "-profile:v", "2", "-pix_fmt", "yuv422p10le", "-c:a", "pcm_s16le"]);
            }
        }
        ExportFormat::ProRes422HQMov => {
            if resolved_engine == RenderEngine::AppleVideoToolbox && has_prores_vt {
                cmd.args(["-c:v", "prores_videotoolbox", "-profile:v", "3", "-c:a", "pcm_s16le"]);
            } else {
                cmd.args(["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le", "-c:a", "pcm_s16le"]);
            }
        }
        ExportFormat::ProRes4444Mov => {
            cmd.args(["-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", "yuva444p10le", "-c:a", "pcm_s16le"]);
        }
        ExportFormat::AudioWav | ExportFormat::AudioMp3 => {}
    }

    if !settings.custom_ffmpeg_flags.trim().is_empty() {
        for flag in settings.custom_ffmpeg_flags.split_whitespace() {
            cmd.arg(flag);
        }
    }
    cmd.arg("-shortest")
        .arg(&settings.output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&temp_wav);
            let _ = tx.send(BackgroundEvent::ExportFinished(Err(format!(
                "Failed to launch ffmpeg: {}",
                e
            ))));
            return;
        }
    };

    use std::io::Write;
    let mut cache = FrameCache::new(64);
    let mut dummy_pending = std::collections::HashSet::new();
    let mut stream_decoders: HashMap<Uuid, Option<ClipStreamDecoder>> = HashMap::new();
    let total_frames = (total_dur * fps).ceil() as usize;

    if let Some(mut stdin) = child.stdin.take() {
        for f in 0..total_frames {
            let t = f as f64 / fps;
            // Pre-fetch sequential frames from persistent ffmpeg stream decoders for 1.0x forward video clips
            let active = project.timeline.active_video_clips_at(t);
            for clip in active {
                if clip.kind == ClipKind::Video && !clip.reversed && (clip.speed - 1.0).abs() < 0.001 {
                    if let Some(aid) = clip.asset_id {
                        if let Some(asset) = project.assets.get(&aid) {
                            let t_in_clip = t - clip.start;
                            let src_t = clip.source_in + t_in_clip;
                            let bucket_ms = (src_t * 1000.0).round() as i64;
                            if cache.get(aid, bucket_ms).is_none() {
                                let entry = stream_decoders.entry(clip.id).or_insert_with(|| {
                                    ClipStreamDecoder::spawn(
                                        &asset.path,
                                        clip.source_in,
                                        clip.duration,
                                        fps,
                                        w,
                                        h,
                                    )
                                });
                                if let Some(dec) = entry.as_mut() {
                                    let clip_frame_idx = (t_in_clip * fps).round() as usize;
                                    if let Some(frame) = dec.read_frame_at(clip_frame_idx) {
                                        cache.insert(aid, bucket_ms, frame);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            stream_decoders.retain(|cid, _| {
                project
                    .timeline
                    .clips
                    .iter()
                    .any(|c| c.id == *cid && t <= c.end() + 0.1)
            });

            let rgba = render_timeline_frame(
                &project,
                t,
                w,
                h,
                &mut cache,
                &mut dummy_pending,
                &tx,
                true,
            );
            if stdin.write_all(&rgba).is_err() {
                break;
            }
            if f % 10 == 0 {
                let p = 0.08 + 0.90 * (f as f32 / total_frames.max(1) as f32);
                let _ = tx.send(BackgroundEvent::ExportProgress(
                    p,
                    format!("Rendering frame {}/{}...", f + 1, total_frames),
                ));
            }
        }
    }
    stream_decoders.clear();

    let status = child.wait_with_output();
    let _ = std::fs::remove_file(&temp_wav);

    match status {
        Ok(out) if out.status.success() => {
            let _ = tx.send(BackgroundEvent::ExportFinished(Ok(settings.output_path)));
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let _ = tx.send(BackgroundEvent::ExportFinished(Err(format!(
                "FFmpeg export failed: {}",
                err.lines().last().unwrap_or("Unknown error")
            ))));
        }
        Err(e) => {
            let _ = tx.send(BackgroundEvent::ExportFinished(Err(e.to_string())));
        }
    }
}

fn write_wav_file(path: &Path, sample_rate: u32, interleaved: &[f32]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    let num_samples = interleaved.len() as u32;
    let data_bytes = num_samples * 2;
    let riff_size = 36 + data_bytes;

    file.write_all(b"RIFF")?;
    file.write_all(&riff_size.to_le_bytes())?;
    file.write_all(b"WAVE")?;
    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?; // PCM
    file.write_all(&2u16.to_le_bytes())?; // Stereo
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&(sample_rate * 4).to_le_bytes())?;
    file.write_all(&4u16.to_le_bytes())?;
    file.write_all(&16u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_bytes.to_le_bytes())?;

    for &s in interleaved {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        file.write_all(&clamped.to_le_bytes())?;
    }
    Ok(())
}
