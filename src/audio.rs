use crate::model::{ClipKind, Timeline};
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamHandle, Sink};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved f32 samples in -1.0..1.0
    pub samples: Vec<f32>,
}

pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    pub cache: HashMap<Uuid, Arc<DecodedAudio>>,
    pub master_volume: f32,
    pub last_peak_l: f32,
    pub last_peak_r: f32,
}

impl AudioEngine {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                sink: None,
                cache: HashMap::new(),
                master_volume: 1.0,
                last_peak_l: 0.0,
                last_peak_r: 0.0,
            },
            Err(_) => Self {
                _stream: None,
                handle: None,
                sink: None,
                cache: HashMap::new(),
                master_volume: 1.0,
                last_peak_l: 0.0,
                last_peak_r: 0.0,
            },
        }
    }

    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.last_peak_l = 0.0;
        self.last_peak_r = 0.0;
    }

    pub fn start_playback(
        &mut self,
        timeline: &Timeline,
        from_time: f64,
        speed: f32,
        solo_clip_id: Option<Uuid>,
    ) {
        self.stop();
        let Some(handle) = &self.handle else {
            return;
        };
        let total = timeline.total_duration();
        if from_time >= total {
            return;
        }

        // Pre-render up to 30 seconds of mixed audio from `from_time` for zero-glitch playback
        let chunk_secs = (total - from_time).min(30.0).max(0.1);
        let sample_rate = 48000u32;
        let channels = 2u16;
        let num_frames = (chunk_secs * sample_rate as f64) as usize;
        let mut mix = vec![0.0_f32; num_frames * 2];

        for clip in &timeline.clips {
            if !clip.enabled
                || clip.audio.muted
                || clip.kind == ClipKind::Gap
                || clip.kind == ClipKind::Title
            {
                continue;
            }
            if let Some(solo_id) = solo_clip_id {
                if clip.id != solo_id {
                    continue;
                }
            }
            let Some(asset_id) = clip.asset_id else {
                continue;
            };
            let Some(audio) = self.cache.get(&asset_id) else {
                continue;
            };
            let clip_end = clip.end();
            if clip_end <= from_time || clip.start >= from_time + chunk_secs {
                continue;
            }

            let gain = clip.audio.linear_gain() * self.master_volume;
            if gain <= 0.0001 {
                continue;
            }
            let pan = clip.audio.pan.clamp(-1.0, 1.0);
            let gain_l = gain * ((1.0 - pan) * 0.5).sqrt() * 1.414;
            let gain_r = gain * ((1.0 + pan) * 0.5).sqrt() * 1.414;

            let overlap_start = from_time.max(clip.start);
            let overlap_end = (from_time + chunk_secs).min(clip_end);
            let start_frame = ((overlap_start - from_time) * sample_rate as f64) as usize;
            let end_frame = ((overlap_end - from_time) * sample_rate as f64) as usize;

            let src_ch = audio.channels as usize;
            let total_src_frames = audio.samples.len() / src_ch.max(1);
            let playback_rate = (clip.speed.abs().max(0.1) * speed.abs().max(0.25)) as f64;
            let voice_iso = clip.audio.voice_isolation;
            let mut hp_prev_in_l = 0.0_f32;
            let mut hp_prev_out_l = 0.0_f32;
            let mut hp_prev_in_r = 0.0_f32;
            let mut hp_prev_out_r = 0.0_f32;
            let hp_alpha = 0.982_f32; // ~140Hz high-pass at 48kHz for Voice Isolation

            for f in start_frame..end_frame.min(num_frames) {
                let t_tl = from_time + (f as f64 / sample_rate as f64);
                let t_in_clip = t_tl - clip.start;

                // Fade in/out envelope
                let mut env = 1.0_f32;
                if clip.audio.fade_in > 0.001 && t_in_clip < clip.audio.fade_in {
                    env *= (t_in_clip / clip.audio.fade_in) as f32;
                }
                let rem = clip.duration - t_in_clip;
                if clip.audio.fade_out > 0.001 && rem < clip.audio.fade_out {
                    env *= (rem / clip.audio.fade_out) as f32;
                }

                let src_t = if clip.reversed {
                    (clip.source_in + (clip.duration - t_in_clip) * playback_rate).max(0.0)
                } else {
                    clip.source_in + t_in_clip * playback_rate
                };
                let sf = (src_t * audio.sample_rate as f64) as usize;
                if sf >= total_src_frames {
                    continue;
                }

                let mut sl = audio.samples[sf * src_ch];
                let mut sr = if src_ch > 1 {
                    audio.samples[sf * src_ch + 1]
                } else {
                    sl
                };

                if voice_iso {
                    let out_l = hp_alpha * (hp_prev_out_l + sl - hp_prev_in_l);
                    hp_prev_in_l = sl;
                    hp_prev_out_l = out_l;
                    let out_r = hp_alpha * (hp_prev_out_r + sr - hp_prev_in_r);
                    hp_prev_in_r = sr;
                    hp_prev_out_r = out_r;
                    sl = out_l * 1.18;
                    sr = out_r * 1.18;
                }

                mix[f * 2] += sl * gain_l * env;
                mix[f * 2 + 1] += sr * gain_r * env;
            }
        }

        // Soft clip master mix
        for s in &mut mix {
            *s = s.clamp(-0.98, 0.98);
        }

        if let Ok(sink) = Sink::try_new(handle) {
            let source = SamplesBuffer::new(channels, sample_rate, mix);
            sink.append(source);
            sink.play();
            self.sink = Some(sink);
        }
    }

    pub fn update_meters(
        &mut self,
        timeline: &Timeline,
        playhead: f64,
        is_playing: bool,
        solo_clip_id: Option<Uuid>,
    ) {
        if !is_playing {
            self.last_peak_l *= 0.8;
            self.last_peak_r *= 0.8;
            return;
        }
        let mut l_acc = 0.0_f32;
        let mut r_acc = 0.0_f32;
        for clip in &timeline.clips {
            if !clip.enabled || clip.audio.muted || playhead < clip.start || playhead >= clip.end()
            {
                continue;
            }
            if let Some(solo_id) = solo_clip_id {
                if clip.id != solo_id {
                    continue;
                }
            }
            if let Some(aid) = clip.asset_id {
                if let Some(audio) = self.cache.get(&aid) {
                    let src_t = clip.source_in + (playhead - clip.start) * clip.speed as f64;
                    let sf = (src_t * audio.sample_rate as f64) as usize;
                    let ch = audio.channels as usize;
                    if sf * ch + 1 < audio.samples.len() {
                        let gain = clip.audio.linear_gain();
                        l_acc = l_acc.max(audio.samples[sf * ch].abs() * gain);
                        r_acc = r_acc.max(audio.samples[sf * ch + 1].abs() * gain);
                    }
                }
            }
        }
        self.last_peak_l = (self.last_peak_l * 0.5 + l_acc * 0.5).clamp(0.0, 1.0);
        self.last_peak_r = (self.last_peak_r * 0.5 + r_acc * 0.5).clamp(0.0, 1.0);
    }
}
