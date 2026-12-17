use crate::model::{EffectType, Project, TransitionType};
use crate::sysinfo::SystemSpecs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

pub fn recommended_model_params(
    ram_total_gb: f64,
    ram_free_gb: f64,
    cpu_pct: f32,
    has_gpu: bool,
) -> (&'static str, &'static str) {
    let eff_free = ram_free_gb.max(1.0).min(ram_total_gb);
    let busy_cpu = cpu_pct >= 80.0;
    if eff_free < 4.5 || ram_total_gb <= 6.5 {
        ("1B–3B", "Low free RAM — spill buffer recommended")
    } else if eff_free < 8.0 {
        ("4B–7B", if busy_cpu { "RAM/CPU busy — lighter model keeps timeline smooth" } else { "Fits your free RAM right now" })
    } else if eff_free < 13.0 {
        if has_gpu && !busy_cpu {
            ("7B–8B", "Smooth fit for available RAM + GPU")
        } else {
            ("4B–7B", "Balanced for current system load")
        }
    } else if eff_free < 22.0 {
        if has_gpu && !busy_cpu {
            ("14B", "Fits available unified/GPU RAM")
        } else {
            ("8B", "Best speed under current CPU load")
        }
    } else if eff_free < 36.0 {
        ("27B–32B", "Fits 24–32 GB free RAM")
    } else {
        ("70B", "Fits workstation free RAM")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AiEditOp {
    AppendAsset { asset_name: String },
    BladeAt { time: f64 },
    DetachAudio { clip_name: String },
    EnableGreenScreen { clip_name: String },
    ApplyEffect { clip_name: String, effect: String },
    AddTransition {
        clip_name: String,
        transition: String,
        duration: Option<f64>,
    },
    MoveClipToLane { clip_name: String, lane: i32 },
    SetClipMute { clip_name: String, muted: bool },
    Seek { time: f64 },
    DeleteClip { clip_name: String },
    SetColorGrade {
        clip_name: String,
        exposure: Option<f32>,
        contrast: Option<f32>,
        saturation: Option<f32>,
        temperature: Option<f32>,
        tint: Option<f32>,
    },
    SetVolume { clip_name: String, volume_db: f32 },
    Undo,
    Redo,
}

impl AiEditOp {
    pub fn describe(&self) -> String {
        match self {
            AiEditOp::AppendAsset { asset_name } => format!("Append \"{}\"", asset_name),
            AiEditOp::BladeAt { time } => format!("Cut at {:.2}s", time),
            AiEditOp::DetachAudio { clip_name } => format!("Split audio from \"{}\"", clip_name),
            AiEditOp::EnableGreenScreen { clip_name } => format!("Green Screen on \"{}\"", clip_name),
            AiEditOp::ApplyEffect { clip_name, effect } => format!("{} on \"{}\"", effect, clip_name),
            AiEditOp::AddTransition {
                clip_name,
                transition,
                duration,
            } => format!("{} ({:.1}s) on \"{}\"", transition, duration.unwrap_or(0.5), clip_name),
            AiEditOp::MoveClipToLane { clip_name, lane } => {
                let lbl = if *lane == 0 {
                    "Main".to_string()
                } else if *lane > 0 {
                    format!("V{}", lane)
                } else {
                    format!("A{}", -lane)
                };
                format!("Move \"{}\" to {}", clip_name, lbl)
            }
            AiEditOp::SetClipMute { clip_name, muted } => {
                format!("{} \"{}\"", if *muted { "Mute" } else { "Unmute" }, clip_name)
            }
            AiEditOp::Seek { time } => format!("Seek to {:.2}s", time),
            AiEditOp::DeleteClip { clip_name } => format!("Delete \"{}\"", clip_name),
            AiEditOp::SetColorGrade { clip_name, .. } => format!("Adjust color on \"{}\"", clip_name),
            AiEditOp::SetVolume { clip_name, volume_db } => {
                format!("Volume {:+.1} dB on \"{}\"", volume_db, clip_name)
            }
            AiEditOp::Undo => "Undo last edit".to_string(),
            AiEditOp::Redo => "Redo last edit".to_string(),
        }
    }
}

pub fn parse_effect_name(s: &str) -> EffectType {
    let low = s.to_lowercase();
    if low.contains("key") || low.contains("green") || low.contains("chroma") {
        EffectType::Keyer
    } else if low.contains("blur") {
        EffectType::GaussianBlur
    } else if low.contains("vignette") {
        EffectType::Vignette
    } else if low.contains("sharp") {
        EffectType::Sharpen
    } else if low.contains("sepia") {
        EffectType::Sepia
    } else if low.contains("mono") || low.contains("b&w") || low.contains("black") {
        EffectType::Monochrome
    } else if low.contains("invert") {
        EffectType::Invert
    } else if low.contains("grain") {
        EffectType::FilmGrain
    } else {
        EffectType::Sharpen
    }
}

pub fn parse_transition_name(s: &str) -> TransitionType {
    let low = s.to_lowercase();
    if low.contains("black") {
        TransitionType::FadeToBlack
    } else if low.contains("white") {
        TransitionType::FadeToWhite
    } else if low.contains("left") {
        TransitionType::WipeLeft
    } else if low.contains("right") {
        TransitionType::WipeRight
    } else {
        TransitionType::CrossDissolve
    }
}

#[derive(Clone, Debug)]
pub struct PendingAiProposal {
    pub ops: Vec<AiEditOp>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiChatMessage {
    pub is_user: bool,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct SavedAgentMemory {
    endpoint_url: String,
    selected_model: String,
    custom_models: Vec<String>,
    preferences: Vec<String>,
    messages: Vec<AiChatMessage>,
    max_context_tokens: usize,
    low_ram_mode: bool,
}

pub struct AiResponse {
    pub reply_text: String,
    pub ops: Vec<AiEditOp>,
    pub used_offline_fallback: bool,
}

pub fn agent_memory_path() -> PathBuf {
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
    base.join("agent_memory.json")
}

pub struct AiChatState {
    pub endpoint_url: String,
    pub selected_model: String,
    pub custom_model_input: String,
    pub custom_models: Vec<String>,
    pub local_models: Vec<String>,
    pub api_key: String,
    pub input: String,
    pub messages: Vec<AiChatMessage>,
    pub preferences: Vec<String>,
    pub pending_proposal: Option<PendingAiProposal>,
    pub is_thinking: bool,
    pub show_settings: bool,
    pub scan_status: String,
    pub max_context_tokens: usize,
    pub low_ram_mode: bool,
    pub dirty_memory: bool,
    rx: Option<Receiver<AiResponse>>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
}

impl Default for AiChatState {
    fn default() -> Self {
        let mut s = Self {
            endpoint_url: "http://localhost:11434/api/chat".to_string(),
            selected_model: String::new(),
            custom_model_input: String::new(),
            custom_models: Vec::new(),
            local_models: Vec::new(),
            api_key: String::new(),
            input: String::new(),
            messages: vec![AiChatMessage {
                is_user: false,
                text: "Add or scan a model in Setup, or chat right away for offline cuts & pacing tips. I always ask before editing.".to_string(),
            }],
            preferences: Vec::new(),
            pending_proposal: None,
            is_thinking: false,
            show_settings: false,
            scan_status: String::new(),
            max_context_tokens: 4096,
            low_ram_mode: false,
            dirty_memory: false,
            rx: None,
            models_rx: None,
        };
        s.load_memory();
        s
    }
}

impl AiChatState {
    pub fn load_memory(&mut self) {
        let path = agent_memory_path();
        let Some(raw) = crate::safe_io::read_with_backup(&path) else {
            return;
        };
        let Ok(mem) = serde_json::from_str::<SavedAgentMemory>(&raw) else {
            return;
        };
        if !mem.endpoint_url.trim().is_empty() {
            self.endpoint_url = mem.endpoint_url;
        }
        self.selected_model = mem.selected_model;
        self.custom_models = mem.custom_models;
        self.preferences = mem.preferences;
        if !mem.messages.is_empty() {
            self.messages = mem.messages;
        }
        if mem.max_context_tokens >= 1024 {
            self.max_context_tokens = mem.max_context_tokens;
        }
        self.low_ram_mode = mem.low_ram_mode;
    }

    pub fn save_memory(&mut self) {
        let path = agent_memory_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let kept_msgs = if self.messages.len() > 40 {
            self.messages[self.messages.len() - 40..].to_vec()
        } else {
            self.messages.clone()
        };
        let mem = SavedAgentMemory {
            endpoint_url: self.endpoint_url.clone(),
            selected_model: self.selected_model.clone(),
            custom_models: self.custom_models.clone(),
            preferences: self.preferences.clone(),
            messages: kept_msgs,
            max_context_tokens: self.max_context_tokens,
            low_ram_mode: self.low_ram_mode,
        };
        if let Ok(json) = serde_json::to_string_pretty(&mem) {
            let _ = crate::safe_io::write_atomic(&path, &json);
        }
        self.dirty_memory = false;
    }

    pub fn spill_buffer_path() -> PathBuf {
        agent_memory_path().with_file_name("agent_spill_buffer.json")
    }

    pub fn spill_old_context_if_needed(&mut self, ram_pressure_pct: f32) -> bool {
        if (ram_pressure_pct >= 80.0 || self.low_ram_mode) && self.messages.len() > 8 {
            let split_at = self.messages.len() - 6;
            let spilled: Vec<AiChatMessage> = self.messages.drain(..split_at).collect();
            let path = Self::spill_buffer_path();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(&spilled) {
                let _ = crate::safe_io::write_atomic(&path, &json);
            }
            self.dirty_memory = true;
            return true;
        }
        false
    }

    pub fn cleanup_spill_buffer() {
        let _ = std::fs::remove_file(Self::spill_buffer_path());
    }

    pub fn load_from_path(&mut self, path: &std::path::Path) {
        self.pending_proposal = None;
        let Some(raw) = crate::safe_io::read_with_backup(path) else {
            self.preferences.clear();
            self.messages = vec![AiChatMessage {
                is_user: false,
                text: "Fresh video memory ready. Ask for pacing tips or edits.".to_string(),
            }];
            return;
        };
        if let Ok(mem) = serde_json::from_str::<SavedAgentMemory>(&raw) {
            if !mem.endpoint_url.trim().is_empty() {
                self.endpoint_url = mem.endpoint_url;
            }
            self.selected_model = mem.selected_model;
            self.custom_models = mem.custom_models;
            self.preferences = mem.preferences;
            self.messages = if mem.messages.is_empty() {
                vec![AiChatMessage {
                    is_user: false,
                    text: "Fresh video memory ready. Ask for pacing tips or edits.".to_string(),
                }]
            } else {
                mem.messages
            };
            if mem.max_context_tokens >= 1024 {
                self.max_context_tokens = mem.max_context_tokens;
            }
            self.low_ram_mode = mem.low_ram_mode;
        }
    }

    pub fn save_to_path(&self, path: &std::path::Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let kept_msgs = if self.messages.len() > 40 {
            self.messages[self.messages.len() - 40..].to_vec()
        } else {
            self.messages.clone()
        };
        let mem = SavedAgentMemory {
            endpoint_url: self.endpoint_url.clone(),
            selected_model: self.selected_model.clone(),
            custom_models: self.custom_models.clone(),
            preferences: self.preferences.clone(),
            messages: kept_msgs,
            max_context_tokens: self.max_context_tokens,
            low_ram_mode: self.low_ram_mode,
        };
        if let Ok(json) = serde_json::to_string_pretty(&mem) {
            let _ = crate::safe_io::write_atomic(&path, &json);
        }
    }

    pub fn clear_memory(&mut self) {
        let mp = agent_memory_path();
        let _ = std::fs::remove_file(&mp);
        let _ = std::fs::remove_file(mp.with_file_name("agent_memory.json.bak"));
        Self::cleanup_spill_buffer();
        self.preferences.clear();
        self.pending_proposal = None;
        self.messages = vec![AiChatMessage {
            is_user: false,
            text: "Memory & spill buffer cleared.".to_string(),
        }];
        self.dirty_memory = false;
    }

    pub fn all_user_models(&self) -> Vec<String> {
        let mut out = Vec::new();
        for m in self.local_models.iter().chain(self.custom_models.iter()) {
            let trimmed = m.trim();
            if !trimmed.is_empty() && !out.iter().any(|x: &String| x == trimmed) {
                out.push(trimmed.to_string());
            }
        }
        out
    }

    pub fn add_custom_model(&mut self, name: String) {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if !self.custom_models.iter().any(|m| m == &trimmed) {
            self.custom_models.push(trimmed.clone());
        }
        self.selected_model = trimmed;
        self.dirty_memory = true;
    }

    pub fn estimated_tokens(&self) -> usize {
        let chars: usize = self.messages.iter().map(|m| m.text.len()).sum::<usize>()
            + self.preferences.iter().map(|p| p.len()).sum::<usize>()
            + 260;
        (chars / 4).max(1)
    }

    fn learn_preference(&mut self, prompt: &str) {
        let low = prompt.to_lowercase();
        let candidates = [
            ("warm", "Prefers warm color grading"),
            ("fast cut", "Prefers fast-paced cuts"),
            ("short", "Likes snappy short-form pacing"),
            ("dissolve", "Likes Cross Dissolve transitions"),
            ("detach audio", "Often splits audio onto separate lanes"),
            ("green screen", "Uses Green Screen keying"),
        ];
        for (needle, pref) in candidates {
            if low.contains(needle) && !self.preferences.iter().any(|p| p == pref) {
                self.preferences.push(pref.to_string());
                if self.preferences.len() > 8 {
                    self.preferences.remove(0);
                }
                self.dirty_memory = true;
            }
        }
    }

    pub fn scan_local_models(&mut self) {
        if self.models_rx.is_some() {
            return;
        }
        self.scan_status = "Scanning…".to_string();
        let endpoint = self.endpoint_url.trim().to_string();
        let api_key = self.api_key.trim().to_string();
        let (tx, rx) = mpsc::channel();
        self.models_rx = Some(rx);
        std::thread::spawn(move || {
            let res = fetch_available_models(&endpoint, &api_key);
            let _ = tx.send(res);
        });
    }

    pub fn poll(&mut self) {
        if let Some(mrx) = &self.models_rx {
            if let Ok(res) = mrx.try_recv() {
                self.models_rx = None;
                match res {
                    Ok(models) => {
                        if models.is_empty() {
                            self.scan_status = "No local models found.".to_string();
                        } else {
                            self.scan_status = format!("Found {} model(s).", models.len());
                            if self.selected_model.is_empty()
                                || !models.iter().any(|m| m == &self.selected_model)
                            {
                                self.selected_model = models[0].clone();
                            }
                            self.local_models = models;
                            self.dirty_memory = true;
                        }
                    }
                    Err(e) => {
                        self.scan_status = e;
                    }
                }
            }
        }

        let done = if let Some(rx) = &self.rx {
            rx.try_recv().ok()
        } else {
            None
        };
        if let Some(resp) = done {
            self.is_thinking = false;
            self.rx = None;
            let mut display = resp.reply_text;
            if resp.used_offline_fallback {
                display.push_str("\n(Offline planner used — start Ollama/LM Studio or set server IP in Setup.)");
            }
            self.messages.push(AiChatMessage {
                is_user: false,
                text: display,
            });
            if !resp.ops.is_empty() {
                self.pending_proposal = Some(PendingAiProposal { ops: resp.ops });
            }
            self.dirty_memory = true;
        }
        if self.dirty_memory {
            self.save_memory();
        }
    }

    pub fn send_prompt(&mut self, prompt: String, project: &Project, playhead: f64, specs: &SystemSpecs) {
        let trimmed = prompt.trim().to_string();
        if trimmed.is_empty() || self.is_thinking {
            return;
        }
        self.learn_preference(&trimmed);
        self.messages.push(AiChatMessage {
            is_user: true,
            text: trimmed.clone(),
        });
        self.dirty_memory = true;
        self.is_thinking = true;
        self.pending_proposal = None;

        let context_snapshot = build_context_snapshot(project, playhead, specs, &self.preferences);
        let endpoint = self.endpoint_url.trim().to_string();
        let model = self.selected_model.trim().to_string();
        let api_key = self.api_key.trim().to_string();
        let project_clone = project.clone();
        let keep_turns = if self.low_ram_mode { 4 } else { 12 };
        let start_idx = self.messages.len().saturating_sub(keep_turns);
        let history_snapshot: Vec<AiChatMessage> = self.messages[start_idx..].to_vec();
        let max_ctx = if self.low_ram_mode {
            self.max_context_tokens.min(2048)
        } else {
            self.max_context_tokens
        };
        let low_ram = self.low_ram_mode;

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let system_prompt = format!(
                "You are the Rusty Cut Pro Editing Agent. Keep replies concise.\n\
                 {}\n\n\
                 If the user wants timeline edits, include a JSON array in <ACTIONS_JSON>...</ACTIONS_JSON> using ONLY:\n\
                 append_asset, blade_at, detach_audio, enable_green_screen, apply_effect, add_transition, move_clip_to_lane, set_clip_mute, seek, delete_clip, set_color_grade, set_volume, undo, redo.\n\
                 For YouTube/pacing reviews, give direct practical notes. Always wait for permission before claiming edits are applied.",
                context_snapshot
            );

            let result = if model.is_empty() {
                Err("no model".to_string())
            } else {
                call_llm_via_curl(&endpoint, &model, &api_key, &system_prompt, &history_snapshot, max_ctx, low_ram)
            };
            let resp = match result {
                Ok(raw) => {
                    let (clean, ops) = extract_actions_json(&raw);
                    AiResponse {
                        reply_text: clean,
                        ops,
                        used_offline_fallback: false,
                    }
                }
                Err(_) => offline_command_parser(&trimmed, &project_clone, playhead),
            };
            let _ = tx.send(resp);
        });
    }
}

fn build_context_snapshot(
    project: &Project,
    playhead: f64,
    specs: &SystemSpecs,
    prefs: &[String],
) -> String {
    let mut s = format!(
        "RAM: {:.1}GB | Playhead: {:.2}s | Total: {:.2}s\n",
        specs.ram_gb,
        playhead,
        project.timeline.total_duration()
    );
    if !prefs.is_empty() {
        s.push_str(&format!("User preferences: {}\n", prefs.join("; ")));
    }
    s.push_str("Clips:\n");
    for c in project.timeline.clips.iter().take(24) {
        s.push_str(&format!(
            "- \"{}\" ({:?}, lane {}, {:.1}s..{:.1}s, muted={})\n",
            c.name, c.kind, c.lane, c.start, c.end(), c.audio.muted
        ));
    }
    s
}

fn call_llm_via_curl(
    endpoint: &str,
    model: &str,
    api_key: &str,
    system_prompt: &str,
    history: &[AiChatMessage],
    max_ctx: usize,
    low_ram: bool,
) -> Result<String, String> {
    let mut msgs = Vec::with_capacity(history.len() + 1);
    msgs.push(serde_json::json!({"role": "system", "content": system_prompt}));
    for m in history {
        msgs.push(serde_json::json!({
            "role": if m.is_user { "user" } else { "assistant" },
            "content": m.text
        }));
    }
    let is_ollama = endpoint.contains("11434") || endpoint.ends_with("/api/chat");
    let body = if is_ollama {
        serde_json::json!({
            "model": model,
            "stream": false,
            "messages": msgs,
            "options": {
                "num_ctx": max_ctx,
                "low_vram": low_ram
            }
        })
    } else {
        serde_json::json!({
            "model": model,
            "messages": msgs,
            "max_tokens": (max_ctx / 2).clamp(256, 2048)
        })
    };

    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("-m")
        .arg("45")
        .arg("-H")
        .arg("Content-Type: application/json");
    if !api_key.is_empty() {
        cmd.arg("-H").arg(format!("Authorization: Bearer {}", api_key));
    }
    cmd.arg("-d").arg(body.to_string()).arg(endpoint);

    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("curl failed".to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let Some(content) = v.pointer("/message/content").and_then(|x| x.as_str()) {
        return Ok(content.to_string());
    }
    if let Some(content) = v
        .pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
    {
        return Ok(content.to_string());
    }
    Err("Unexpected response".to_string())
}

fn extract_actions_json(raw: &str) -> (String, Vec<AiEditOp>) {
    if let Some(start) = raw.find("<ACTIONS_JSON>") {
        if let Some(end) = raw[start..].find("</ACTIONS_JSON>") {
            let json_str = raw[start + 14..start + end].trim();
            let ops = serde_json::from_str::<Vec<AiEditOp>>(json_str).unwrap_or_default();
            let clean = format!("{}{}", &raw[..start], &raw[start + end + 15..])
                .trim()
                .to_string();
            return (clean, ops);
        }
    }
    (raw.trim().to_string(), Vec::new())
}

fn offline_command_parser(prompt: &str, project: &Project, playhead: f64) -> AiResponse {
    let low = prompt.to_lowercase();
    let first_clip = project
        .timeline
        .clips
        .first()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "Clip".to_string());
    let target_clip = project
        .timeline
        .clips
        .iter()
        .find(|c| low.contains(&c.name.to_lowercase()))
        .map(|c| c.name.clone())
        .unwrap_or(first_clip);

    let mut ops = Vec::new();
    let mut notes = Vec::new();

    if low.contains("cut") || low.contains("blade") || low.contains("split clip") {
        ops.push(AiEditOp::BladeAt { time: playhead });
        notes.push(format!("cut at {:.2}s", playhead));
    }
    if low.contains("detach") || low.contains("split audio") || low.contains("separate audio") {
        ops.push(AiEditOp::DetachAudio {
            clip_name: target_clip.clone(),
        });
        notes.push("split audio".to_string());
    }
    if low.contains("green screen") || low.contains("chroma") || low.contains("keyer") {
        ops.push(AiEditOp::EnableGreenScreen {
            clip_name: target_clip.clone(),
        });
        notes.push("green screen".to_string());
    }
    if low.contains("blur") || low.contains("vignette") || low.contains("sharpen") || low.contains("sepia") || low.contains("grain") {
        let eff = if low.contains("blur") {
            "GaussianBlur"
        } else if low.contains("vignette") {
            "Vignette"
        } else if low.contains("sepia") {
            "Sepia"
        } else if low.contains("grain") {
            "FilmGrain"
        } else {
            "Sharpen"
        };
        ops.push(AiEditOp::ApplyEffect {
            clip_name: target_clip.clone(),
            effect: eff.to_string(),
        });
        notes.push(eff.to_string());
    }
    if low.contains("dissolve") || low.contains("fade") || low.contains("transition") {
        let tr = if low.contains("black") {
            "FadeToBlack"
        } else if low.contains("white") {
            "FadeToWhite"
        } else {
            "CrossDissolve"
        };
        ops.push(AiEditOp::AddTransition {
            clip_name: target_clip.clone(),
            transition: tr.to_string(),
            duration: Some(0.5),
        });
        notes.push(tr.to_string());
    }
    if low.contains("undo") || low.contains("rewind") || low.contains("go back") {
        ops.push(AiEditOp::Undo);
        notes.push("undo".to_string());
    }
    if low.contains("redo") {
        ops.push(AiEditOp::Redo);
        notes.push("redo".to_string());
    }
    if low.contains("brighter") || low.contains("darker") || low.contains("warmer") || low.contains("cooler") || low.contains("saturat") {
        ops.push(AiEditOp::SetColorGrade {
            clip_name: target_clip.clone(),
            exposure: if low.contains("brighter") { Some(0.35) } else if low.contains("darker") { Some(-0.35) } else { None },
            contrast: None,
            saturation: if low.contains("saturat") { Some(1.3) } else { None },
            temperature: if low.contains("warmer") { Some(0.25) } else if low.contains("cooler") { Some(-0.25) } else { None },
            tint: None,
        });
        notes.push("color adjust".to_string());
    }
    if low.contains("louder") || low.contains("quieter") || low.contains("softer") {
        let db = if low.contains("louder") { 4.0 } else { -6.0 };
        ops.push(AiEditOp::SetVolume {
            clip_name: target_clip.clone(),
            volume_db: db,
        });
        notes.push(format!("volume {:+.0} dB", db));
    }
    if low.contains("mute") {
        let muted = !low.contains("unmute");
        ops.push(AiEditOp::SetClipMute {
            clip_name: target_clip.clone(),
            muted,
        });
        notes.push(if muted { "mute" } else { "unmute" }.to_string());
    }
    if low.contains("append") || low.contains("add clip") {
        if let Some(a) = project
            .assets
            .values()
            .find(|a| low.contains(&a.name.to_lowercase()))
            .or_else(|| project.assets.values().next())
        {
            ops.push(AiEditOp::AppendAsset {
                asset_name: a.name.clone(),
            });
            notes.push(format!("append \"{}\"", a.name));
        }
    }

    let wants_review = low.contains("youtube")
        || low.contains("boring")
        || low.contains("review")
        || low.contains("pacing")
        || low.contains("feedback")
        || low.contains("watch")
        || low.contains("spice")
        || low.contains("better");

    if ops.is_empty() && wants_review {
        let count = project.timeline.clips.len();
        let total = project.timeline.total_duration();
        let avg = if count > 0 { total / count as f64 } else { 0.0 };
        let transitions = project
            .timeline
            .clips
            .iter()
            .filter(|c| c.transition_in.is_some() || c.transition_out.is_some())
            .count();
        let mut lines = Vec::new();
        if count == 0 {
            lines.push("Timeline is empty — add a clip first.".to_string());
        } else {
            lines.push(format!("{} clip(s) | {:.1}s total | {:.1}s avg cut", count, total, avg));
            if avg > 10.0 {
                lines.push("• Pacing is slow (>10s/clip). Trim dead air for better YouTube retention.".to_string());
            } else if avg < 1.5 && count > 2 {
                lines.push("• Fast cuts (<1.5s) — high energy, great for Shorts.".to_string());
            } else {
                lines.push("• Solid pacing rhythm.".to_string());
            }
            if transitions == 0 && count >= 2 {
                lines.push("• No transitions yet — try a Cross Dissolve.".to_string());
            }
            lines.push("Want me to cut here or warm up the grade?".to_string());
        }
        return AiResponse {
            reply_text: lines.join("\n"),
            ops,
            used_offline_fallback: true,
        };
    }

    let reply_text = if ops.is_empty() {
        "Try: Review, Cut, Split Audio, Green Screen, Cross Dissolve, Warm Grade, or Undo.".to_string()
    } else {
        format!("Ready: {}. Approve below?", notes.join(", "))
    };

    AiResponse {
        reply_text,
        ops,
        used_offline_fallback: true,
    }
}

fn fetch_available_models(endpoint: &str, api_key: &str) -> Result<Vec<String>, String> {
    let base = endpoint
        .trim_end_matches('/')
        .trim_end_matches("/api/chat")
        .trim_end_matches("/v1/chat/completions")
        .trim_end_matches("/chat/completions")
        .to_string();

    let mut found = Vec::new();

    // 1) Ollama /api/tags
    let ollama_tags_url = format!("{}/api/tags", base);
    if let Ok(out) = Command::new("curl")
        .args(["-sS", "--max-time", "2", &ollama_tags_url])
        .output()
    {
        if out.status.success() {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                    for m in arr {
                        if let Some(name) = m.get("name").and_then(|v| v.as_str()) {
                            if !found.iter().any(|x| x == name) {
                                found.push(name.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    // 2) OpenAI-compatible /v1/models (LM Studio / llama.cpp / remote IP server)
    if found.is_empty() {
        let oai_models_url = if base.ends_with("/v1") {
            format!("{}/models", base)
        } else {
            format!("{}/v1/models", base)
        };
        let mut args = vec!["-sS", "--max-time", "2"];
        let auth_header;
        if !api_key.is_empty() {
            auth_header = format!("Authorization: Bearer {}", api_key);
            args.push("-H");
            args.push(&auth_header);
        }
        args.push(&oai_models_url);
        if let Ok(out) = Command::new("curl").args(&args).output() {
            if out.status.success() {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                        for m in arr {
                            if let Some(id) = m.get("id").and_then(|v| v.as_str()) {
                                if !found.iter().any(|x| x == id) {
                                    found.push(id.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if found.is_empty() {
        Err("No server found. Check IP or start Ollama/LM Studio.".to_string())
    } else {
        Ok(found)
    }
}
