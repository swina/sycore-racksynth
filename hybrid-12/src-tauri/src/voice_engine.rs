use hound::{SampleFormat as WavFormat, WavReader};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;
use std::sync::Arc;

pub const TRACK_COUNT: usize = 12;
pub const WAVEFORM_PREVIEW_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum VoiceMode {
    Synth,
    Sample,
    Both,
}

impl Default for VoiceMode {
    fn default() -> Self {
        Self::Synth
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SynthAlgo {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    Tom,
    Rim,
    PercFm,
}

impl Default for SynthAlgo {
    fn default() -> Self {
        Self::Kick
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FilterType {
    Lp,
    Hp,
}

impl Default for FilterType {
    fn default() -> Self {
        Self::Lp
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDspParams {
    pub mode: VoiceMode,
    pub synth_algo: SynthAlgo,
    pub tune: f32,         // -24.0 .. +24.0 semitones
    pub start_trim: f32,   // 0.0 .. 0.90 normalized start offset into sample
    pub attack: f32,       // 0.0 .. 1.0 (0.1ms .. 80ms)
    pub decay: f32,        // 0.0 .. 1.0 (30ms .. 2400ms)
    pub cutoff: f32,       // 0.0 .. 1.0 (40Hz .. 18kHz log)
    pub resonance: f32,    // 0.0 .. 1.0 (Q 0.7 .. 12.0)
    pub filter_type: FilterType,
    pub drive: f32,        // 0.0 .. 1.0
    pub pan: f32,          // -1.0 .. +1.0
    pub level: f32,        // 0.0 .. 1.2
    #[serde(default)]
    pub reverb_send: f32,  // 0.0 .. 1.0
    #[serde(default)]
    pub delay_send: f32,   // 0.0 .. 1.0
    pub mute: bool,
    pub solo: bool,
    pub choke_group: u8,   // 0 = Off, 1..4 = Choke Group
    pub midi_note_in: u8,
    pub midi_note_out: u8,
}

impl Default for TrackDspParams {
    fn default() -> Self {
        Self {
            mode: VoiceMode::Synth,
            synth_algo: SynthAlgo::Kick,
            tune: 0.0,
            start_trim: 0.0,
            attack: 0.0,
            decay: 0.45,
            cutoff: 0.92,
            resonance: 0.12,
            filter_type: FilterType::Lp,
            drive: 0.15,
            pan: 0.0,
            level: 0.85,
            reverb_send: 0.0,
            delay_send: 0.0,
            mute: false,
            solo: false,
            choke_group: 0,
            midi_note_in: 36,
            midi_note_out: 36,
        }
    }
}

/// Decoded stereo PCM sample held in immutable Arc for lock-free audio thread playback.
#[derive(Debug)]
pub struct SampleBuffer {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: f32,
    pub file_name: String,
    pub preview: Vec<f32>,
}

/// Decodes any 8/16/24/32-bit PCM or 32-bit Float mono/stereo WAV file off the RT thread.
pub fn decode_wav_file(path: &Path) -> Result<Arc<SampleBuffer>, String> {
    let mut reader =
        WavReader::open(path).map_err(|e| format!("Failed to open WAV '{}': {}", path.display(), e))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let sample_rate = spec.sample_rate.max(8000) as f32;

    let interleaved: Vec<f32> = match spec.sample_format {
        WavFormat::Float => reader
            .samples::<f32>()
            .filter_map(|s| s.ok())
            .map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 })
            .collect(),
        WavFormat::Int => {
            let bits = spec.bits_per_sample.clamp(8, 32);
            let scale = if bits >= 32 {
                i32::MAX as f32
            } else {
                ((1_i64 << (bits - 1)) as f32).max(1.0)
            };
            reader
                .samples::<i32>()
                .filter_map(|s| s.ok())
                .map(|s| (s as f32 / scale).clamp(-1.0, 1.0))
                .collect()
        }
    };

    if interleaved.is_empty() {
        return Err(format!("WAV file '{}' contains no audio frames", path.display()));
    }

    let frame_count = interleaved.len() / channels;
    let mut left = Vec::with_capacity(frame_count);
    let mut right = Vec::with_capacity(frame_count);

    for frame in interleaved.chunks_exact(channels) {
        let l = frame[0];
        let r = if channels >= 2 { frame[1] } else { frame[0] };
        left.push(l);
        right.push(r);
    }

    // Build 128-point peak preview for UI waveform canvas
    let mut preview = vec![0.0_f32; WAVEFORM_PREVIEW_LEN];
    let stride = (frame_count as f32 / WAVEFORM_PREVIEW_LEN as f32).max(1.0);
    for (bin, slot) in preview.iter_mut().enumerate() {
        let start = (bin as f32 * stride) as usize;
        let end = (((bin + 1) as f32 * stride) as usize).min(frame_count).max(start + 1);
        let mut peak = 0.0_f32;
        for idx in start..end {
            let m = ((left[idx] + right[idx]) * 0.5).abs();
            if m > peak {
                peak = m;
            }
        }
        *slot = peak;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sample.wav")
        .to_string();

    Ok(Arc::new(SampleBuffer {
        left,
        right,
        sample_rate,
        file_name,
        preview,
    }))
}

// ============================================================================
// STEREO BIQUAD FILTER (LP / HP)
// ============================================================================
#[derive(Clone, Copy, Default)]
struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
    last_cutoff: f32,
    last_res: f32,
    last_type: u8,
}

impl StereoBiquad {
    fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    #[inline]
    fn update_if_needed(&mut self, cutoff_norm: f32, res_norm: f32, ftype: FilterType, sr: f32) {
        let ftype_u8 = match ftype {
            FilterType::Lp => 0,
            FilterType::Hp => 1,
        };
        if (cutoff_norm - self.last_cutoff).abs() < 0.0005
            && (res_norm - self.last_res).abs() < 0.0005
            && ftype_u8 == self.last_type
        {
            return;
        }
        self.last_cutoff = cutoff_norm;
        self.last_res = res_norm;
        self.last_type = ftype_u8;

        let freq = (40.0 * (450.0_f32).powf(cutoff_norm.clamp(0.0, 1.0))).clamp(35.0, (sr * 0.45).min(18500.0));
        let q = (0.707 + res_norm.clamp(0.0, 1.0) * 10.5).clamp(0.6, 12.0);
        let w0 = TAU * freq / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        match ftype {
            FilterType::Lp => {
                self.b0 = ((1.0 - cos_w0) * 0.5) * inv_a0;
                self.b1 = (1.0 - cos_w0) * inv_a0;
                self.b2 = self.b0;
            }
            FilterType::Hp => {
                self.b0 = ((1.0 + cos_w0) * 0.5) * inv_a0;
                self.b1 = -(1.0 + cos_w0) * inv_a0;
                self.b2 = self.b0;
            }
        }
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let out_l = self.b0 * l + self.z1_l;
        self.z1_l = self.b1 * l - self.a1 * out_l + self.z2_l;
        self.z2_l = self.b2 * l - self.a2 * out_l;

        let out_r = self.b0 * r + self.z1_r;
        self.z1_r = self.b1 * r - self.a1 * out_r + self.z2_r;
        self.z2_r = self.b2 * r - self.a2 * out_r;

        if self.z1_l.abs() < 1e-15 { self.z1_l = 0.0; }
        if self.z2_l.abs() < 1e-15 { self.z2_l = 0.0; }
        if self.z1_r.abs() < 1e-15 { self.z1_r = 0.0; }
        if self.z2_r.abs() < 1e-15 { self.z2_r = 0.0; }

        (out_l, out_r)
    }
}

// Lightweight SVF used internally by Snare/Clap/HiHat/Rim synth engines
#[derive(Clone, Copy, Default)]
struct VoiceSvf {
    ic1eq: f32,
    ic2eq: f32,
}

impl VoiceSvf {
    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, freq: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let f = freq.clamp(40.0, (sr * 0.44).min(18000.0));
        let g = (PI * f / sr).tan().min(3.8);
        let k = 1.0 / q.clamp(0.6, 20.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = input - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        if self.ic1eq.abs() < 1e-15 { self.ic1eq = 0.0; }
        if self.ic2eq.abs() < 1e-15 { self.ic2eq = 0.0; }
        (v2, k * v1, input - k * v1 - v2)
    }
}

// ============================================================================
// SINGLE TRACK HYBRID VOICE (SYNTH + SAMPLE + FILTER + DRIVE + ENVELOPE)
// ============================================================================
pub struct HybridTrackVoice {
    pub params: TrackDspParams,
    sample: Option<Arc<SampleBuffer>>,

    // Trigger & Amp Envelope State
    active: bool,
    choking: bool,
    choke_gain: f32,
    velocity: f32,
    attack_env: f32,
    decay_env: f32,
    elapsed_sec: f32,
    trigger_flash: f32,
    meter_peak: f32,

    // Sample Playback State
    sample_pos: f64,
    sample_playing: bool,

    // Internal Synth DSP State
    phase1: f32,
    phase2: f32,
    hat_phases: [f32; 6],
    pitch_env: f32,
    click_env: f32,
    wire_env: f32,
    last_mod: f32,
    svf_a: VoiceSvf,
    svf_b: VoiceSvf,
    rng_state: u32,

    // Per-Track Post Filter
    biquad: StereoBiquad,
}

impl HybridTrackVoice {
    pub fn new(track_idx: usize, params: TrackDspParams) -> Self {
        Self {
            params,
            sample: None,
            active: false,
            choking: false,
            choke_gain: 1.0,
            velocity: 0.0,
            attack_env: 0.0,
            decay_env: 0.0,
            elapsed_sec: 0.0,
            trigger_flash: 0.0,
            meter_peak: 0.0,
            sample_pos: 0.0,
            sample_playing: false,
            phase1: 0.0,
            phase2: 0.0,
            hat_phases: [0.0; 6],
            pitch_env: 0.0,
            click_env: 0.0,
            wire_env: 0.0,
            last_mod: 0.0,
            svf_a: VoiceSvf::default(),
            svf_b: VoiceSvf::default(),
            rng_state: 0x9E37_79B9_u32.wrapping_add((track_idx as u32 + 1) * 0x1021_A3B5),
            biquad: StereoBiquad::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn trigger_flash(&self) -> f32 {
        self.trigger_flash
    }

    pub fn meter_peak(&self) -> f32 {
        self.meter_peak
    }

    /// Swaps the sample buffer without dropping the old Arc on the audio thread.
    pub fn replace_sample(&mut self, new_sample: Option<Arc<SampleBuffer>>) -> Option<Arc<SampleBuffer>> {
        self.sample_playing = false;
        self.sample_pos = 0.0;
        std::mem::replace(&mut self.sample, new_sample)
    }

    pub fn trigger(&mut self, velocity: f32) {
        self.active = true;
        self.choking = false;
        self.choke_gain = 1.0;
        self.velocity = velocity.clamp(0.08, 1.0);
        self.attack_env = if self.params.attack <= 0.005 { 1.0 } else { 0.0 };
        self.decay_env = 1.0;
        self.elapsed_sec = 0.0;
        self.trigger_flash = 1.0;

        self.phase1 = 0.0;
        self.phase2 = 0.0;
        self.pitch_env = 1.0;
        self.click_env = 1.0;
        self.wire_env = 1.0;
        self.last_mod = 0.0;
        self.svf_a.reset();
        self.svf_b.reset();
        self.biquad.reset();

        if let Some(ref buf) = self.sample {
            let start_frame = (self.params.start_trim.clamp(0.0, 0.90) as f64) * (buf.left.len() as f64);
            self.sample_pos = start_frame;
            self.sample_playing = !buf.left.is_empty();
        } else {
            self.sample_playing = false;
        }
    }

    pub fn choke(&mut self) {
        if self.active {
            self.choking = true;
        }
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    }

    #[inline]
    fn render_synth(&mut self, sr: f32) -> f32 {
        let pitch_mult = 2.0_f32.powf(self.params.tune.clamp(-24.0, 24.0) / 12.0);
        let decay = self.params.decay.clamp(0.0, 1.0);
        let noise = self.next_noise();

        match self.params.synth_algo {
            SynthAlgo::Kick => {
                let base_hz = (46.0 * pitch_mult).clamp(24.0, 240.0);
                let sweep = 195.0 * pitch_mult * self.pitch_env;
                self.phase1 = (self.phase1 + (base_hz + sweep) / sr).fract();
                let body = (self.phase1 * TAU).sin();
                let click = (noise * 0.5 + (self.phase1 * TAU * 4.0).sin() * 0.5) * self.click_env * 0.65;
                self.pitch_env *= (-1.0 / (0.022 * sr)).exp();
                self.click_env *= (-1.0 / (0.0028 * sr)).exp();
                (body + click) * 0.95
            }
            SynthAlgo::Snare => {
                let f1 = (182.0 * pitch_mult + self.pitch_env * 90.0).clamp(60.0, 900.0);
                let f2 = f1 * 1.58;
                self.phase1 = (self.phase1 + f1 / sr).fract();
                self.phase2 = (self.phase2 + f2 / sr).fract();
                let body = ((self.phase1 * TAU).sin() * 0.65 + (self.phase2 * TAU).sin() * 0.35)
                    * (-self.elapsed_sec / (0.04 + decay * 0.14)).exp();
                let (_, bp, hp) = self.svf_a.process(noise, (2400.0 * pitch_mult).clamp(700.0, 9000.0), 1.4, sr);
                let wire = (bp * 0.8 + hp * 0.38) * self.wire_env;
                self.pitch_env *= (-1.0 / (0.012 * sr)).exp();
                self.wire_env *= (-1.0 / ((0.055 + decay * 0.36) * sr)).exp();
                (body * 0.85 + wire * 0.95) * 0.85
            }
            SynthAlgo::Clap => {
                // Classic 4-burst staggered multi-impulse analog clap + bandpass tail
                let t_ms = self.elapsed_sec * 1000.0;
                let burst = if t_ms < 10.0 {
                    (-t_ms / 2.2).exp()
                } else if t_ms < 21.0 {
                    (-(t_ms - 10.0) / 2.2).exp()
                } else if t_ms < 32.0 {
                    (-(t_ms - 21.0) / 2.4).exp()
                } else {
                    (-(t_ms - 32.0) / (45.0 + decay * 280.0)).exp() * 0.85
                };
                let (_, bp, _) = self.svf_a.process(noise, (1250.0 * pitch_mult).clamp(500.0, 4800.0), 2.1, sr);
                let (_, _, hp) = self.svf_b.process(bp, 680.0, 0.9, sr);
                hp * burst * 1.65
            }
            SynthAlgo::ClosedHat | SynthAlgo::OpenHat => {
                const RATIOS: [f32; 6] = [1.0, 1.342, 1.617, 1.926, 2.502, 2.663];
                let base = (310.0 * pitch_mult).clamp(120.0, 1400.0);
                let mut metal = 0.0_f32;
                for i in 0..6 {
                    self.hat_phases[i] = (self.hat_phases[i] + (base * RATIOS[i]) / sr).fract();
                    metal += if self.hat_phases[i] < 0.5 { 1.0 } else { -1.0 };
                }
                let src = metal * (1.0 / 6.0) + noise * 0.30;
                let (_, _, hp) = self.svf_a.process(src, (6800.0 * pitch_mult).clamp(2600.0, 14000.0), 1.1, sr);
                let (_, bp, _) = self.svf_b.process(hp, (9200.0 * pitch_mult).clamp(3200.0, 16000.0), 1.9, sr);
                (hp * 0.55 + bp * 0.85) * 0.75
            }
            SynthAlgo::Tom => {
                let f = (118.0 * pitch_mult + self.pitch_env * 72.0 * pitch_mult).clamp(40.0, 680.0);
                self.phase1 = (self.phase1 + f / sr).fract();
                self.pitch_env *= (-1.0 / (0.038 * sr)).exp();
                let stick = noise * self.click_env * 0.25;
                self.click_env *= (-1.0 / (0.004 * sr)).exp();
                ((self.phase1 * TAU).sin() + stick) * 0.90
            }
            SynthAlgo::Rim => {
                let f1 = (490.0 * pitch_mult).clamp(180.0, 2400.0);
                let f2 = f1 * 2.18;
                self.phase1 = (self.phase1 + f1 / sr).fract();
                self.phase2 = (self.phase2 + f2 / sr).fract();
                let tri1 = 1.0 - 4.0 * (self.phase1 - 0.5).abs();
                let sig = tri1 * 0.7 + (self.phase2 * TAU).sin() * 0.5 + noise * self.click_env * 0.45;
                self.click_env *= (-1.0 / (0.0035 * sr)).exp();
                let (_, bp, _) = self.svf_a.process(sig, f1 * 1.45, 4.2, sr);
                (sig * 0.35 + bp * 1.1) * 0.85
            }
            SynthAlgo::PercFm => {
                let fc = (240.0 * pitch_mult).clamp(60.0, 2400.0);
                let fm = fc * 2.414;
                self.phase2 = (self.phase2 + fm / sr).fract();
                let m = (self.phase2 * TAU + self.last_mod * 0.55).sin();
                self.last_mod = m;
                let idx = fc * 3.4 * self.pitch_env;
                let inst_f = (fc + m * idx).clamp(30.0, 16000.0);
                self.phase1 = (self.phase1 + inst_f / sr).fract();
                self.pitch_env *= (-1.0 / ((0.025 + decay * 0.18) * sr)).exp();
                (self.phase1 * TAU).sin() * 0.85
            }
        }
    }

    #[inline]
    fn render_sample(&mut self, sr: f32) -> (f32, f32) {
        if !self.sample_playing {
            return (0.0, 0.0);
        }
        let Some(ref buf) = self.sample else {
            self.sample_playing = false;
            return (0.0, 0.0);
        };
        let len = buf.left.len();
        if len < 2 || self.sample_pos >= (len - 1) as f64 {
            self.sample_playing = false;
            return (0.0, 0.0);
        }
        let idx = self.sample_pos as usize;
        let frac = (self.sample_pos - idx as f64) as f32;
        let l = buf.left[idx] + (buf.left[idx + 1] - buf.left[idx]) * frac;
        let r = buf.right[idx] + (buf.right[idx + 1] - buf.right[idx]) * frac;

        let pitch_mult = 2.0_f64.powf(self.params.tune.clamp(-24.0, 24.0) as f64 / 12.0);
        let step = (buf.sample_rate as f64 / sr as f64) * pitch_mult;
        self.sample_pos += step.max(0.05);
        if self.sample_pos >= (len - 1) as f64 {
            self.sample_playing = false;
        }
        (l, r)
    }

    #[inline]
    pub fn process(&mut self, sr: f32, audible: bool) -> (f32, f32) {
        self.trigger_flash *= (-12.0 / sr).exp();
        self.meter_peak *= (-9.0 / sr).exp();

        if !self.active {
            return (0.0, 0.0);
        }

        self.elapsed_sec += 1.0 / sr;

        // Fast click-free choke fade (~4 ms)
        if self.choking {
            self.choke_gain *= (-1.0 / (0.004 * sr)).exp();
            if self.choke_gain < 0.0005 {
                self.active = false;
                self.choking = false;
                return (0.0, 0.0);
            }
        }

        // Attack & Decay envelope
        let atk_sec = 0.0002 + self.params.attack.clamp(0.0, 1.0).powi(2) * 0.08;
        if self.attack_env < 1.0 {
            self.attack_env = (self.attack_env + 1.0 / (atk_sec * sr)).min(1.0);
        }
        let base_dec_scale = if self.params.mode == VoiceMode::Sample {
            1.0
        } else {
            match self.params.synth_algo {
                SynthAlgo::ClosedHat => 0.22,
                SynthAlgo::OpenHat => 1.35,
                SynthAlgo::Rim => 0.35,
                _ => 1.0,
            }
        };
        let dec_sec = (0.030 + self.params.decay.clamp(0.0, 1.0).powf(1.6) * 2.1) * base_dec_scale;
        self.decay_env *= (-1.0 / (dec_sec * sr)).exp();

        let (mut sig_l, mut sig_r) = match self.params.mode {
            VoiceMode::Synth => {
                let s = self.render_synth(sr);
                (s, s)
            }
            VoiceMode::Sample => self.render_sample(sr),
            VoiceMode::Both => {
                let s = self.render_synth(sr);
                let (sl, sr_samp) = self.render_sample(sr);
                (s * 0.65 + sl * 0.72, s * 0.65 + sr_samp * 0.72)
            }
        };

        // End voice once envelope fades out (or sample finishes in Sample-only mode)
        let sample_done = self.params.mode == VoiceMode::Sample && !self.sample_playing;
        if self.decay_env < 0.0004 || sample_done {
            self.active = false;
            return (0.0, 0.0);
        }

        let env = self.attack_env * self.decay_env * self.velocity * self.choke_gain;
        sig_l *= env;
        sig_r *= env;

        // Per-Track Drive / Saturation
        let drive = 1.0 + self.params.drive.clamp(0.0, 1.0) * 4.5;
        if drive > 1.02 {
            let norm = 1.0 / drive.tanh();
            sig_l = (sig_l * drive).tanh() * norm;
            sig_r = (sig_r * drive).tanh() * norm;
        }

        // Per-Track Switchable LP / HP Biquad Filter
        self.biquad.update_if_needed(
            self.params.cutoff,
            self.params.resonance,
            self.params.filter_type,
            sr,
        );
        let (fl, fr) = self.biquad.process(sig_l, sig_r);

        // Volume & Equal-Power Stereo Pan
        let lvl = self.params.level.clamp(0.0, 1.2);
        let pan_angle = (self.params.pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * FRAC_PI_2;
        let out_l = fl * lvl * pan_angle.cos() * 1.414;
        let out_r = fr * lvl * pan_angle.sin() * 1.414;

        let pk = out_l.abs().max(out_r.abs());
        if pk > self.meter_peak {
            self.meter_peak = pk;
        }

        if audible {
            (out_l, out_r)
        } else {
            (0.0, 0.0)
        }
    }
}

// ============================================================================
// MASTER BUS TRANSPARENT COMPRESSOR / BRICKWALL LIMITER
// ============================================================================
pub struct MasterBrickwallLimiter {
    env: f32,
}

impl MasterBrickwallLimiter {
    pub fn new() -> Self {
        Self { env: 0.0 }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32, sr: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        let atk = (-1.0 / (0.0008 * sr)).exp();
        let rel = (-1.0 / (0.065 * sr)).exp();
        if peak > self.env {
            self.env = atk * self.env + (1.0 - atk) * peak;
        } else {
            self.env = rel * self.env + (1.0 - rel) * peak;
        }

        // Gentle glue compression above 0.65 + transparent brickwall ceiling at 0.96
        let threshold = 0.68;
        let gain = if self.env > threshold {
            let over = self.env / threshold;
            let comp = over.powf(-0.55);
            comp.min(0.95 / self.env.max(0.001))
        } else {
            1.0
        };

        let out_l = (l * gain).tanh().clamp(-0.98, 0.98);
        let out_r = (r * gain).tanh().clamp(-0.98, 0.98);
        (out_l, out_r)
    }
}
