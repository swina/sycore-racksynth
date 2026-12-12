use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

pub const NUM_PARTS: usize = 4;
pub const MAX_VOICES: usize = 16;
pub const WAVEFORM_SAMPLES: usize = 256;

/// Flush NaN, Infinity, and IEEE-754 subnormal (denormal) floats to 0.0
/// so IIR filters and reverb feedback loops never poison the audio bus or stall the CPU.
#[inline]
fn sanitize(x: f32) -> f32 {
    if x.is_finite() && x.abs() >= 1e-20 {
        x
    } else {
        0.0
    }
}

#[inline]
fn finite_or(x: f32, fallback: f32) -> f32 {
    if x.is_finite() { x } else { fallback }
}

fn default_osc_mix() -> f32 { 50.0 }
fn default_sub_level() -> f32 { 45.0 }
fn default_noise_level() -> f32 { 14.0 }
fn default_osc2_interval() -> f32 { 7.0 }
fn default_drift() -> f32 { 40.0 }
fn default_lfo_depth() -> f32 { 42.0 }
fn default_shimmer() -> f32 { 35.0 }
fn default_space_decay() -> f32 { 78.0 }
fn default_osc1_wave() -> String { "saw".to_string() }
fn default_osc2_wave() -> String { "tri".to_string() }
fn default_filter_type() -> String { "lowpass".to_string() }
fn default_lfo_target() -> String { "cutoff".to_string() }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModSlot {
    pub dest: String,
    pub amount: f32, // -100.0 .. +100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModMatrix {
    pub pitch_wheel: ModSlot,
    pub mod_wheel: ModSlot,
    pub lfo: ModSlot,
    pub adsr: ModSlot,
}

impl Default for ModMatrix {
    fn default() -> Self {
        Self {
            pitch_wheel: ModSlot { dest: "pitch".to_string(), amount: 100.0 },
            mod_wheel: ModSlot { dest: "cutoff".to_string(), amount: 48.0 },
            lfo: ModSlot { dest: "cutoff".to_string(), amount: 46.0 },
            adsr: ModSlot { dest: "cutoff".to_string(), amount: 28.0 },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartMix {
    pub midi_channel: i8, // -1 = OFF, 0 = OMNI, 1..16 = MIDI CH
    pub volume: f32,      // 0..100
    pub pan: f32,         // -100..+100
    pub space_send: f32,  // 0..100
    pub mute: bool,
    pub solo: bool,
}

impl PartMix {
    pub fn default_for_part(part: usize) -> Self {
        Self {
            midi_channel: (part as i8) + 1,
            volume: 85.0,
            pan: 0.0,
            space_send: 100.0,
            mute: false,
            solo: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthParams {
    // Page A — Core & Envelope
    pub detune: f32,     // 0..100 -> 0..50 cents
    pub cutoff: f32,     // 40..16000 Hz
    pub resonance: f32,  // 0.5..14.0 Q
    pub attack: f32,     // 0.01..8.0 s
    pub decay: f32,      // 0.1..12.0 s (Release / Decay tail)
    pub drive: f32,      // 0..100 %
    pub lfo_rate: f32,   // 0.04..12.0 Hz
    pub reverb_mix: f32, // 0..100 %

    // Page B — Texture, Harmonics & Space
    #[serde(default = "default_osc_mix")]
    pub osc_mix: f32,
    #[serde(default = "default_sub_level")]
    pub sub_level: f32,
    #[serde(default = "default_noise_level")]
    pub noise_level: f32,
    #[serde(default = "default_osc2_interval")]
    pub osc2_interval: f32,
    #[serde(default = "default_drift")]
    pub drift: f32,
    #[serde(default = "default_lfo_depth")]
    pub lfo_depth: f32,
    #[serde(default = "default_shimmer")]
    pub shimmer: f32,
    #[serde(default = "default_space_decay")]
    pub space_decay: f32,

    // Discrete Voice Architecture Selectors
    #[serde(default = "default_osc1_wave")]
    pub osc1_wave: String,
    #[serde(default = "default_osc2_wave")]
    pub osc2_wave: String,
    #[serde(default = "default_filter_type")]
    pub filter_type: String,
    #[serde(default = "default_lfo_target")]
    pub lfo_target: String,

    // Hardware Switches
    pub switch1: bool,   // false = 24dB Ladder/Cascaded, true = 12dB State-Variable
    pub switch2: bool,   // false = POLY PAD, true = DRONE LATCH

    // 4-Slot Modulation Matrix
    #[serde(default)]
    pub mod_matrix: ModMatrix,
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            detune: 44.0,
            cutoff: 1420.0,
            resonance: 3.1,
            attack: 2.2,
            decay: 6.5,
            drive: 24.0,
            lfo_rate: 0.14,
            reverb_mix: 72.0,
            osc_mix: 52.0,
            sub_level: 65.0,
            noise_level: 14.0,
            osc2_interval: 7.0,
            drift: 48.0,
            lfo_depth: 46.0,
            shimmer: 38.0,
            space_decay: 82.0,
            osc1_wave: "saw".to_string(),
            osc2_wave: "tri".to_string(),
            filter_type: "lowpass".to_string(),
            lfo_target: "cutoff".to_string(),
            switch1: false,
            switch2: false,
            mod_matrix: ModMatrix::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WaveShape {
    Saw,
    Tri,
    Sine,
    Pulse,
}

impl WaveShape {
    fn from_str(s: &str) -> Self {
        match s {
            "tri" => Self::Tri,
            "sine" => Self::Sine,
            "pulse" => Self::Pulse,
            _ => Self::Saw,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterMode {
    Lowpass,
    Bandpass,
    Highpass,
}

impl FilterMode {
    fn from_str(s: &str) -> Self {
        match s {
            "bandpass" => Self::Bandpass,
            "highpass" => Self::Highpass,
            _ => Self::Lowpass,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModDest {
    None,
    Pitch,
    Cutoff,
    Resonance,
    Detune,
    OscMix,
    NoiseLevel,
    Drive,
    LfoRate,
    LfoDepth,
    Shimmer,
    ReverbMix,
    Amp,
}

impl ModDest {
    fn from_str(s: &str) -> Self {
        match s {
            "pitch" => Self::Pitch,
            "cutoff" => Self::Cutoff,
            "resonance" => Self::Resonance,
            "detune" => Self::Detune,
            "oscMix" | "mix" => Self::OscMix,
            "noiseLevel" => Self::NoiseLevel,
            "drive" => Self::Drive,
            "lfoRate" => Self::LfoRate,
            "lfoDepth" => Self::LfoDepth,
            "shimmer" => Self::Shimmer,
            "reverbMix" => Self::ReverbMix,
            "amp" => Self::Amp,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DspCommand {
    NoteOn { part: usize, note: u8, velocity: f32 },
    NoteOff { part: usize, note: u8 },
    AllNotesOff { part: Option<usize> },
    SilenceNonHeld { part: usize },
    UpdateParams { part: usize, params: SynthParams },
    UpdatePartMix { part: usize, mix: PartMix },
    SetPitchBend { part: usize, semitones: f32 },
    SetModWheel { part: usize, value: f32 },
    SetSustain { part: usize, is_down: bool },
    SetMasterVolume(f32),
    PlaySwitchClick,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub waveform: Vec<f32>,
    pub vu_level: f32,
    pub active_voices: usize,
    pub part_voices: [usize; NUM_PARTS],
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            waveform: vec![0.0; WAVEFORM_SAMPLES],
            vu_level: 0.0,
            active_voices: 0,
            part_voices: [0; NUM_PARTS],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
    FastKill,
}

#[derive(Clone)]
struct Voice {
    active: bool,
    part: usize,
    note: u8,
    age: u64,
    base_freq: f32,
    velocity: f32,
    phase1: f32,
    phase2: f32,
    phase_sub: f32,
    drift_phase: f32,
    drift_rate: f32,
    env_stage: EnvStage,
    env_value: f32,
    mod_env: f32,
    ladder: [f32; 4],
    svf1_ic1: f32,
    svf1_ic2: f32,
    svf2_ic1: f32,
    svf2_ic2: f32,
}

impl Voice {
    fn new(slot_idx: usize) -> Self {
        let drift_rate = 0.073 + (slot_idx as f32) * 0.0173;
        Self {
            active: false,
            part: 0,
            note: 0,
            age: 0,
            base_freq: 440.0,
            velocity: 0.0,
            phase1: 0.0,
            phase2: 0.25,
            phase_sub: 0.0,
            drift_phase: (slot_idx as f32) * 0.137,
            drift_rate,
            env_stage: EnvStage::Idle,
            env_value: 0.0,
            mod_env: 0.0,
            ladder: [0.0; 4],
            svf1_ic1: 0.0,
            svf1_ic2: 0.0,
            svf2_ic1: 0.0,
            svf2_ic2: 0.0,
        }
    }

    fn trigger(&mut self, part: usize, note: u8, velocity: f32, age: u64) {
        let reset_state = !self.active || self.part != part || self.env_value < 0.0001;
        self.active = true;
        self.part = part;
        self.note = note;
        self.age = age;
        self.base_freq = midi_to_freq(note);
        self.velocity = velocity.clamp(0.05, 1.0);
        self.env_stage = EnvStage::Attack;
        if reset_state {
            self.mod_env = 0.0;
            self.phase1 = 0.0;
            self.phase2 = 0.25;
            self.phase_sub = 0.0;
            self.ladder = [0.0; 4];
            self.svf1_ic1 = 0.0;
            self.svf1_ic2 = 0.0;
            self.svf2_ic1 = 0.0;
            self.svf2_ic2 = 0.0;
        }
    }

    fn release(&mut self) {
        if self.active && self.env_stage != EnvStage::Idle {
            self.env_stage = EnvStage::Release;
        }
    }
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[inline]
fn render_wave(shape: WaveShape, phase: f32, dt: f32) -> f32 {
    match shape {
        WaveShape::Saw => {
            let mut s = 2.0 * phase - 1.0;
            s -= poly_blep(phase, dt);
            s
        }
        WaveShape::Pulse => {
            let pw = 0.5;
            let mut s = if phase < pw { 1.0 } else { -1.0 };
            s += poly_blep(phase, dt);
            let shifted = if phase + (1.0 - pw) >= 1.0 {
                phase - pw
            } else {
                phase + (1.0 - pw)
            };
            s -= poly_blep(shifted, dt);
            s * 0.78
        }
        WaveShape::Tri => 4.0 * (phase - 0.5).abs() - 1.0,
        WaveShape::Sine => (phase * 2.0 * PI).sin(),
    }
}

#[inline]
fn midi_to_freq(note: u8) -> f32 {
    440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0)
}

struct PinkNoiseGen {
    seed: u32,
    b0: f32,
    b1: f32,
    b2: f32,
    b3: f32,
    b4: f32,
    b5: f32,
    b6: f32,
}

impl PinkNoiseGen {
    fn new() -> Self {
        Self {
            seed: 0x6A09_E667,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            b3: 0.0,
            b4: 0.0,
            b5: 0.0,
            b6: 0.0,
        }
    }

    #[inline]
    fn next_sample(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        let white = (x as f32 / u32::MAX as f32) * 2.0 - 1.0;

        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.1538520;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let pink = (self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362) * 0.11;
        self.b6 = white * 0.115926;
        pink
    }
}

struct OctaveShimmer {
    buf: Vec<f32>,
    write_pos: usize,
    grain_phase: f32,
    window_samples: f32,
}

impl OctaveShimmer {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let size = ((sr * 0.12) as usize).max(2048);
        Self {
            buf: vec![0.0; size],
            write_pos: 0,
            grain_phase: 0.0,
            window_samples: ((size as f32) * 0.5).max(64.0),
        }
    }

    #[inline]
    fn read_interp(&self, pos: f32) -> f32 {
        let buf_len = self.buf.len();
        if buf_len == 0 {
            return 0.0;
        }
        let len = buf_len as f32;
        let p = if pos.is_finite() {
            pos.rem_euclid(len)
        } else {
            0.0
        };
        // Modulo guarantees i0 is strictly < buf_len even when IEEE-754 rounding
        // turns `-eps + len` into `len`.
        let i0 = (p as usize) % buf_len;
        let i1 = (i0 + 1) % buf_len;
        let frac = (p - (i0 as f32)).clamp(0.0, 1.0);
        sanitize(self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac)
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_len = self.buf.len();
        if buf_len == 0 {
            return 0.0;
        }
        let wp = self.write_pos % buf_len;
        self.buf[wp] = sanitize(input).clamp(-2.0, 2.0);
        let w = wp as f32;

        let p1 = self.grain_phase;
        let p2 = (self.grain_phase + 0.5).rem_euclid(1.0);

        let win1 = 0.5 - 0.5 * (2.0 * PI * p1).cos();
        let win2 = 0.5 - 0.5 * (2.0 * PI * p2).cos();

        let delay1 = (1.0 - p1) * self.window_samples;
        let delay2 = (1.0 - p2) * self.window_samples;

        let s1 = self.read_interp(w - delay1);
        let s2 = self.read_interp(w - delay2);

        self.write_pos = (wp + 1) % buf_len;
        self.grain_phase += 1.0 / self.window_samples;
        if !self.grain_phase.is_finite() {
            self.grain_phase = 0.0;
        } else if self.grain_phase >= 1.0 {
            self.grain_phase = self.grain_phase.rem_euclid(1.0);
        }

        sanitize((s1 * win1 + s2 * win2) * 0.72)
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(16)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let output = sanitize(self.buf[self.idx]);
        self.filter_store = sanitize(output * (1.0 - damp) + self.filter_store * damp);
        let next = sanitize(input + self.filter_store * feedback).clamp(-2.5, 2.5);
        self.buf[self.idx] = next;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(16)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = sanitize(self.buf[self.idx]);
        let clean_in = sanitize(input).clamp(-2.5, 2.5);
        let output = sanitize(-clean_in + buf_out);
        self.buf[self.idx] = sanitize(clean_in + buf_out * 0.5).clamp(-2.5, 2.5);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct StereoSpaceFx {
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_idx_l: usize,
    delay_idx_r: usize,
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    shimmer_l: OctaveShimmer,
    shimmer_r: OctaveShimmer,
    shimmer_fb_l: f32,
    shimmer_fb_r: f32,
    dc_x_l: f32,
    dc_y_l: f32,
    dc_x_r: f32,
    dc_y_r: f32,
}

impl StereoSpaceFx {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let scale = sr / 44100.0;
        let delay_samples_l = ((0.41 * sr) as usize).max(64);
        let delay_samples_r = (((delay_samples_l as f32) * 1.19) as usize).max(64);
        Self {
            delay_l: vec![0.0; delay_samples_l],
            delay_r: vec![0.0; delay_samples_r],
            delay_idx_l: 0,
            delay_idx_r: 0,
            combs_l: [
                CombFilter::new((1557.0 * scale) as usize),
                CombFilter::new((1617.0 * scale) as usize),
                CombFilter::new((1491.0 * scale) as usize),
                CombFilter::new((1422.0 * scale) as usize),
            ],
            combs_r: [
                CombFilter::new((1580.0 * scale) as usize),
                CombFilter::new((1640.0 * scale) as usize),
                CombFilter::new((1514.0 * scale) as usize),
                CombFilter::new((1445.0 * scale) as usize),
            ],
            allpass_l: [
                AllpassFilter::new((556.0 * scale) as usize),
                AllpassFilter::new((441.0 * scale) as usize),
            ],
            allpass_r: [
                AllpassFilter::new((579.0 * scale) as usize),
                AllpassFilter::new((464.0 * scale) as usize),
            ],
            shimmer_l: OctaveShimmer::new(sr),
            shimmer_r: OctaveShimmer::new(sr),
            shimmer_fb_l: 0.0,
            shimmer_fb_r: 0.0,
            dc_x_l: 0.0,
            dc_y_l: 0.0,
            dc_x_r: 0.0,
            dc_y_r: 0.0,
        }
    }

    #[inline]
    fn process_bus(
        &mut self,
        space_in_l: f32,
        space_in_r: f32,
        shimmer_in_l: f32,
        shimmer_in_r: f32,
        decay_percent: f32,
    ) -> (f32, f32) {
        let decay = (finite_or(decay_percent, 70.0) / 100.0).clamp(0.0, 1.0);
        let sp_l = sanitize(space_in_l).clamp(-2.0, 2.0);
        let sp_r = sanitize(space_in_r).clamp(-2.0, 2.0);
        let sh_l = sanitize(shimmer_in_l).clamp(-2.0, 2.0);
        let sh_r = sanitize(shimmer_in_r).clamp(-2.0, 2.0);

        let delay_fb = 0.20 + decay * 0.48;
        let delayed_l = sanitize(self.delay_l[self.delay_idx_l]);
        let delayed_r = sanitize(self.delay_r[self.delay_idx_r]);
        self.delay_l[self.delay_idx_l] = sanitize((sp_l + delayed_r * delay_fb).tanh() * 1.15);
        self.delay_r[self.delay_idx_r] = sanitize((sp_r + delayed_l * delay_fb).tanh() * 1.15);
        self.delay_idx_l += 1;
        if self.delay_idx_l >= self.delay_l.len() {
            self.delay_idx_l = 0;
        }
        self.delay_idx_r += 1;
        if self.delay_idx_r >= self.delay_r.len() {
            self.delay_idx_r = 0;
        }

        let shim_l = self.shimmer_l.process(sh_l * 0.48 + self.shimmer_fb_l * 0.30);
        let shim_r = self.shimmer_r.process(sh_r * 0.48 + self.shimmer_fb_r * 0.30);

        let rev_in_l = sp_l * 0.40 + shim_l * 0.34;
        let rev_in_r = sp_r * 0.40 + shim_r * 0.34;

        let comb_fb = 0.70 + decay * 0.235;
        let damp = 0.30;

        let mut rev_l = 0.0;
        let mut rev_r = 0.0;
        for c in &mut self.combs_l {
            rev_l += c.process(rev_in_l, comb_fb, damp);
        }
        for c in &mut self.combs_r {
            rev_r += c.process(rev_in_r, comb_fb, damp);
        }
        // Normalize 4 parallel comb outputs so tank feedback stays strictly bounded
        rev_l *= 0.32;
        rev_r *= 0.32;

        for ap in &mut self.allpass_l {
            rev_l = ap.process(rev_l);
        }
        for ap in &mut self.allpass_r {
            rev_r = ap.process(rev_r);
        }

        // DC-block the wet return before feeding shimmer feedback
        let hp_l = sanitize(rev_l - self.dc_x_l + 0.995 * self.dc_y_l);
        self.dc_x_l = rev_l;
        self.dc_y_l = hp_l;

        let hp_r = sanitize(rev_r - self.dc_x_r + 0.995 * self.dc_y_r);
        self.dc_x_r = rev_r;
        self.dc_y_r = hp_r;

        self.shimmer_fb_l = sanitize((hp_l * 0.32).tanh());
        self.shimmer_fb_r = sanitize((hp_r * 0.32).tanh());

        let wet_l = sanitize(hp_l * 0.95 + delayed_l * 0.38);
        let wet_r = sanitize(hp_r * 0.95 + delayed_r * 0.38);
        (wet_l * 0.95, wet_r * 0.95)
    }
}

struct PartState {
    params: SynthParams,
    mix: PartMix,
    osc1_wave: WaveShape,
    osc2_wave: WaveShape,
    filter_mode: FilterMode,
    mod_pw_dest: ModDest,
    mod_pw_amt: f32,
    mod_mw_dest: ModDest,
    mod_mw_amt: f32,
    mod_lfo_dest: ModDest,
    mod_lfo_amt: f32,
    mod_adsr_dest: ModDest,
    mod_adsr_amt: f32,
    lfo_phase: f32,
    pitch_wheel_target: f32,
    pitch_wheel_smooth: f32,
    mod_wheel_target: f32,
    mod_wheel_smooth: f32,
    last_max_env: f32,
    sustain_down: bool,
    held_notes: Vec<u8>,
    latched_notes: Vec<u8>,
    sustained_notes: Vec<u8>,
}

impl PartState {
    fn new(index: usize) -> Self {
        let params = SynthParams::default();
        let mut state = Self {
            osc1_wave: WaveShape::Saw,
            osc2_wave: WaveShape::Tri,
            filter_mode: FilterMode::Lowpass,
            mod_pw_dest: ModDest::Pitch,
            mod_pw_amt: 1.0,
            mod_mw_dest: ModDest::Cutoff,
            mod_mw_amt: 0.48,
            mod_lfo_dest: ModDest::Cutoff,
            mod_lfo_amt: 0.46,
            mod_adsr_dest: ModDest::Cutoff,
            mod_adsr_amt: 0.28,
            params: params.clone(),
            mix: PartMix::default_for_part(index),
            lfo_phase: (index as f32) * 0.23,
            pitch_wheel_target: 0.0,
            pitch_wheel_smooth: 0.0,
            mod_wheel_target: 0.0,
            mod_wheel_smooth: 0.0,
            last_max_env: 0.0,
            sustain_down: false,
            held_notes: Vec::with_capacity(16),
            latched_notes: Vec::with_capacity(16),
            sustained_notes: Vec::with_capacity(16),
        };
        state.apply_cached_params(&params);
        state
    }

    fn apply_cached_params(&mut self, p: &SynthParams) {
        self.osc1_wave = WaveShape::from_str(&p.osc1_wave);
        self.osc2_wave = WaveShape::from_str(&p.osc2_wave);
        self.filter_mode = FilterMode::from_str(&p.filter_type);
        self.mod_pw_dest = ModDest::from_str(&p.mod_matrix.pitch_wheel.dest);
        self.mod_pw_amt = (p.mod_matrix.pitch_wheel.amount / 100.0).clamp(-1.0, 1.0);
        self.mod_mw_dest = ModDest::from_str(&p.mod_matrix.mod_wheel.dest);
        self.mod_mw_amt = (p.mod_matrix.mod_wheel.amount / 100.0).clamp(-1.0, 1.0);
        self.mod_lfo_dest = ModDest::from_str(&p.mod_matrix.lfo.dest);
        self.mod_lfo_amt = (p.mod_matrix.lfo.amount / 100.0).clamp(-1.0, 1.0);
        self.mod_adsr_dest = ModDest::from_str(&p.mod_matrix.adsr.dest);
        self.mod_adsr_amt = (p.mod_matrix.adsr.amount / 100.0).clamp(-1.0, 1.0);
    }
}

struct PartFrameParams {
    base_mod_cutoff: f32,
    base_mod_res: f32,
    base_mod_detune: f32,
    base_mod_mix: f32,
    base_mod_noise: f32,
    global_pitch_ratio: f32,
    global_amp_mod: f32,
    base_detune_up: f32,
    base_detune_down: f32,
    interval_ratio: f32,
    drift_depth_cents: f32,
    sub_gain: f32,
    attack_step: f32,
    decay_coeff: f32,
    release_coeff: f32,
    mod_sustain: f32,
    is_12db: bool,
    adsr_modulates_filter: bool,
    adsr_modulates_noise: bool,
    base_ladder_g: f32,
    base_ladder_k: f32,
    base_svf_k: f32,
    base_svf_a1: f32,
    base_svf_a2: f32,
    base_svf_a3: f32,
    drive_add: f32,
    shimmer_add: f32,
    reverb_add: f32,
}

pub struct SynthDsp {
    sample_rate: f32,
    parts: [PartState; NUM_PARTS],
    voices: Vec<Voice>,
    age_counter: u64,
    master_volume: f32,
    pink_noise: PinkNoiseGen,
    click_phase: f32,
    click_env: f32,
    space_fx: StereoSpaceFx,
    scope_buf: [f32; WAVEFORM_SAMPLES],
    scope_pos: usize,
    rms_accum: f32,
    rms_count: usize,
    last_vu: f32,
}

impl SynthDsp {
    pub fn new(sample_rate: f32) -> Self {
        let mut voices = Vec::with_capacity(MAX_VOICES);
        for idx in 0..MAX_VOICES {
            voices.push(Voice::new(idx));
        }

        Self {
            sample_rate,
            parts: [
                PartState::new(0),
                PartState::new(1),
                PartState::new(2),
                PartState::new(3),
            ],
            voices,
            age_counter: 0,
            master_volume: 0.85,
            pink_noise: PinkNoiseGen::new(),
            click_phase: 0.0,
            click_env: 0.0,
            space_fx: StereoSpaceFx::new(sample_rate),
            scope_buf: [0.0; WAVEFORM_SAMPLES],
            scope_pos: 0,
            rms_accum: 0.0,
            rms_count: 0,
            last_vu: 0.0,
        }
    }

    pub fn handle_command(&mut self, cmd: DspCommand) {
        match cmd {
            DspCommand::NoteOn { part, note, velocity } => {
                let p = part.min(NUM_PARTS - 1);
                if self.parts[p].params.switch2 {
                    if let Some(pos) = self.parts[p].latched_notes.iter().position(|&n| n == note) {
                        self.parts[p].latched_notes.remove(pos);
                        self.parts[p].held_notes.retain(|&n| n != note);
                        self.release_note(p, note);
                    } else {
                        if !self.parts[p].held_notes.contains(&note) {
                            self.parts[p].held_notes.push(note);
                            self.parts[p].held_notes.sort_unstable();
                        }
                        self.parts[p].latched_notes.push(note);
                        self.trigger_voice(p, note, velocity);
                    }
                } else {
                    if !self.parts[p].held_notes.contains(&note) {
                        self.parts[p].held_notes.push(note);
                        self.parts[p].held_notes.sort_unstable();
                    }
                    self.trigger_voice(p, note, velocity);
                }
            }
            DspCommand::NoteOff { part, note } => {
                let p = part.min(NUM_PARTS - 1);
                self.parts[p].held_notes.retain(|&n| n != note);
                if self.parts[p].params.switch2 && self.parts[p].latched_notes.contains(&note) {
                    return;
                }
                if self.parts[p].sustain_down {
                    if !self.parts[p].sustained_notes.contains(&note) {
                        self.parts[p].sustained_notes.push(note);
                    }
                } else {
                    self.release_note(p, note);
                }
            }
            DspCommand::AllNotesOff { part } => {
                if let Some(p_raw) = part {
                    let p = p_raw.min(NUM_PARTS - 1);
                    self.parts[p].held_notes.clear();
                    self.parts[p].latched_notes.clear();
                    self.parts[p].sustained_notes.clear();
                    for v in &mut self.voices {
                        if v.part == p {
                            v.release();
                        }
                    }
                } else {
                    for p in &mut self.parts {
                        p.held_notes.clear();
                        p.latched_notes.clear();
                        p.sustained_notes.clear();
                    }
                    for v in &mut self.voices {
                        v.release();
                    }
                }
            }
            DspCommand::SilenceNonHeld { part } => {
                let p = part.min(NUM_PARTS - 1);
                let held = self.parts[p].held_notes.clone();
                self.parts[p].latched_notes.retain(|n| held.contains(n));
                self.parts[p].sustained_notes.retain(|n| held.contains(n));
                for v in &mut self.voices {
                    if v.active && v.part == p {
                        let is_held = held.contains(&v.note);
                        if !is_held || v.env_stage == EnvStage::Release {
                            v.env_stage = EnvStage::FastKill;
                        }
                    }
                }
            }
            DspCommand::UpdateParams { part, params: new_params } => {
                let p = part.min(NUM_PARTS - 1);
                let was_latch = self.parts[p].params.switch2;
                let now_latch = new_params.switch2;
                self.parts[p].apply_cached_params(&new_params);
                self.parts[p].params = new_params;

                if was_latch && !now_latch {
                    let to_release: Vec<u8> = self.parts[p].latched_notes.drain(..).collect();
                    for note in to_release {
                        if !self.parts[p].held_notes.contains(&note) {
                            self.release_note(p, note);
                        }
                    }
                }
            }
            DspCommand::UpdatePartMix { part, mix } => {
                let p = part.min(NUM_PARTS - 1);
                self.parts[p].mix = mix;
            }
            DspCommand::SetPitchBend { part, semitones } => {
                let p = part.min(NUM_PARTS - 1);
                self.parts[p].pitch_wheel_target = (semitones / 2.0).clamp(-1.0, 1.0);
            }
            DspCommand::SetModWheel { part, value } => {
                let p = part.min(NUM_PARTS - 1);
                self.parts[p].mod_wheel_target = value.clamp(0.0, 1.0);
            }
            DspCommand::SetSustain { part, is_down } => {
                let p = part.min(NUM_PARTS - 1);
                self.parts[p].sustain_down = is_down;
                if !is_down {
                    let to_release: Vec<u8> = self.parts[p].sustained_notes.drain(..).collect();
                    for note in to_release {
                        if !self.parts[p].held_notes.contains(&note)
                            && !self.parts[p].latched_notes.contains(&note)
                        {
                            self.release_note(p, note);
                        }
                    }
                }
            }
            DspCommand::SetMasterVolume(vol) => {
                self.master_volume = vol.clamp(0.0, 1.0);
            }
            DspCommand::PlaySwitchClick => {
                self.click_phase = 0.0;
                self.click_env = 1.0;
            }
        }
    }

    fn trigger_voice(&mut self, part: usize, note: u8, velocity: f32) {
        self.age_counter = self.age_counter.wrapping_add(1);
        let age = self.age_counter;

        if let Some(v) = self
            .voices
            .iter_mut()
            .find(|v| v.active && v.part == part && v.note == note)
        {
            v.trigger(part, note, velocity, age);
            return;
        }
        if let Some(v) = self.voices.iter_mut().find(|v| !v.active) {
            v.trigger(part, note, velocity, age);
            return;
        }
        if let Some(v) = self.voices.iter_mut().min_by_key(|v| v.age) {
            v.trigger(part, note, velocity, age);
        }
    }

    fn release_note(&mut self, part: usize, note: u8) {
        for v in &mut self.voices {
            if v.active && v.part == part && v.note == note {
                v.release();
            }
        }
    }

    pub fn copy_telemetry(&self, out: &mut TelemetrySnapshot) {
        if out.waveform.len() != WAVEFORM_SAMPLES {
            out.waveform.resize(WAVEFORM_SAMPLES, 0.0);
        }
        let head = self.scope_pos;
        let first_len = WAVEFORM_SAMPLES - head;
        out.waveform[..first_len].copy_from_slice(&self.scope_buf[head..]);
        out.waveform[first_len..].copy_from_slice(&self.scope_buf[..head]);
        out.vu_level = self.last_vu;
        let mut counts = [0usize; NUM_PARTS];
        let mut total = 0usize;
        for v in &self.voices {
            if v.active && v.part < NUM_PARTS {
                counts[v.part] += 1;
                total += 1;
            }
        }
        out.active_voices = total;
        out.part_voices = counts;
    }

    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        let sr = self.sample_rate.max(8000.0);
        let raw_pink = sanitize(self.pink_noise.next_sample());

        // Advance per-part LFOs & precompute per-part modulation targets
        let mut part_frame: [PartFrameParams; NUM_PARTS] = std::array::from_fn(|p_idx| {
            let part = &mut self.parts[p_idx];
            part.pitch_wheel_smooth = sanitize(
                part.pitch_wheel_smooth + (part.pitch_wheel_target - part.pitch_wheel_smooth) * 0.005,
            );
            part.mod_wheel_smooth = sanitize(
                part.mod_wheel_smooth + (part.mod_wheel_target - part.mod_wheel_smooth) * 0.005,
            );

            let pw_mod = part.pitch_wheel_smooth * part.mod_pw_amt;
            let mw_mod = part.mod_wheel_smooth * part.mod_mw_amt;
            let global_env_mod = part.last_max_env * part.mod_adsr_amt;

            let mut lfo_rate_oct = 0.0_f32;
            let mut lfo_depth_add = 0.0_f32;
            if part.mod_pw_dest == ModDest::LfoRate { lfo_rate_oct += pw_mod * 2.5; }
            if part.mod_mw_dest == ModDest::LfoRate { lfo_rate_oct += mw_mod * 2.5; }
            if part.mod_adsr_dest == ModDest::LfoRate { lfo_rate_oct += global_env_mod * 2.5; }
            if part.mod_pw_dest == ModDest::LfoDepth { lfo_depth_add += pw_mod * 0.75; }
            if part.mod_mw_dest == ModDest::LfoDepth { lfo_depth_add += mw_mod * 0.75; }
            if part.mod_adsr_dest == ModDest::LfoDepth { lfo_depth_add += global_env_mod * 0.75; }

            let eff_lfo_rate = (finite_or(part.params.lfo_rate, 0.2) * 2.0_f32.powf(lfo_rate_oct)).clamp(0.04, 24.0);
            part.lfo_phase += eff_lfo_rate / sr;
            if !part.lfo_phase.is_finite() {
                part.lfo_phase = 0.0;
            } else if part.lfo_phase >= 1.0 {
                part.lfo_phase = part.lfo_phase.rem_euclid(1.0);
            }
            let lfo_val = (part.lfo_phase * 2.0 * PI).sin();
            let eff_lfo_amt = (part.mod_lfo_amt + lfo_depth_add).clamp(-1.0, 1.0);
            let lfo_mod = lfo_val * eff_lfo_amt;

            let mut pitch_st = 0.0_f32;
            let mut cutoff_oct = 0.0_f32;
            let mut res_add = 0.0_f32;
            let mut detune_add = 0.0_f32;
            let mut mix_add = 0.0_f32;
            let mut noise_add = 0.0_f32;
            let mut drive_add = 0.0_f32;
            let mut shimmer_add = 0.0_f32;
            let mut reverb_add = 0.0_f32;
            let mut amp_add = 0.0_f32;

            let sources = [
                (part.mod_pw_dest, pw_mod),
                (part.mod_mw_dest, mw_mod),
                (part.mod_lfo_dest, lfo_mod),
            ];
            for (dest, val) in sources {
                match dest {
                    ModDest::Pitch => pitch_st += val * 2.0,
                    ModDest::Cutoff => cutoff_oct += val * 2.5,
                    ModDest::Resonance => res_add += val * 8.0,
                    ModDest::Detune => detune_add += val * 50.0,
                    ModDest::OscMix => mix_add += val * 50.0,
                    ModDest::NoiseLevel => noise_add += val * 60.0,
                    ModDest::Drive => drive_add += val * 60.0,
                    ModDest::Shimmer => shimmer_add += val * 70.0,
                    ModDest::ReverbMix => reverb_add += val * 60.0,
                    ModDest::Amp => amp_add += val * 0.55,
                    _ => {}
                }
            }

            let base_mod_cutoff = (finite_or(part.params.cutoff, 1400.0) * 2.0_f32.powf(cutoff_oct))
                .clamp(35.0, (sr * 0.42).min(18000.0));
            let base_mod_res = (finite_or(part.params.resonance, 1.5) + res_add).clamp(0.5, 14.0);
            let base_mod_detune = (finite_or(part.params.detune, 20.0) + detune_add).clamp(0.0, 100.0);
            let base_mod_mix = (finite_or(part.params.osc_mix, 50.0) + mix_add).clamp(0.0, 100.0);
            let base_mod_noise = (finite_or(part.params.noise_level, 0.0) + noise_add).clamp(0.0, 100.0);
            let base_fc = (base_mod_cutoff / sr).clamp(0.0005, 0.42);
            let base_ladder_f = (PI * base_fc).tan().min(1.5);
            let base_ladder_g = base_ladder_f / (1.0 + base_ladder_f);
            let base_ladder_k = ((base_mod_res - 0.5) / 13.5 * 3.5).clamp(0.0, 3.5);
            let base_svf_g = (PI * base_fc).tan().min(4.0);
            let base_svf_k = 1.0 / base_mod_res;
            let base_svf_a1 = 1.0 / (1.0 + base_svf_g * (base_svf_g + base_svf_k));
            let base_svf_a2 = base_svf_g * base_svf_a1;
            let base_svf_a3 = base_svf_g * base_svf_a2;

            PartFrameParams {
                base_mod_cutoff,
                base_mod_res,
                base_mod_detune,
                base_mod_mix,
                base_mod_noise,
                global_pitch_ratio: 2.0_f32.powf(pitch_st / 12.0),
                global_amp_mod: (1.0 + amp_add).clamp(0.08, 1.6),
                base_detune_up: 2.0_f32.powf((base_mod_detune * 0.5) / 1200.0),
                base_detune_down: 2.0_f32.powf((-base_mod_detune * 0.25) / 1200.0),
                interval_ratio: 2.0_f32.powf(finite_or(part.params.osc2_interval, 0.0).clamp(-24.0, 24.0) / 12.0),
                drift_depth_cents: (finite_or(part.params.drift, 20.0).clamp(0.0, 100.0) / 100.0) * 24.0,
                sub_gain: (finite_or(part.params.sub_level, 0.0).clamp(0.0, 100.0) / 100.0) * 0.62,
                attack_step: 1.0 / (finite_or(part.params.attack, 0.5).max(0.003) * sr),
                decay_coeff: (-1.0 / (finite_or(part.params.decay, 2.0).max(0.04) * 0.45 * sr)).exp(),
                release_coeff: (-1.0 / (finite_or(part.params.decay, 2.0).max(0.04) * sr)).exp(),
                mod_sustain: (((finite_or(part.params.decay, 2.0).max(0.04) - 0.15) / 1.35)
                    .clamp(0.0, 1.0)
                    * 0.63
                    + 0.15)
                    .clamp(0.15, 0.78),
                is_12db: part.params.switch1,
                adsr_modulates_filter: (part.mod_adsr_dest == ModDest::Cutoff
                    || part.mod_adsr_dest == ModDest::Resonance)
                    && part.mod_adsr_amt.abs() > 0.001,
                adsr_modulates_noise: part.mod_adsr_dest == ModDest::NoiseLevel
                    && part.mod_adsr_amt.abs() > 0.001,
                base_ladder_g,
                base_ladder_k,
                base_svf_k,
                base_svf_a1,
                base_svf_a2,
                base_svf_a3,
                drive_add,
                shimmer_add,
                reverb_add,
            }
        });

        let sustain_level = 0.78_f32;
        let fast_kill_coeff = (-1.0 / (0.0018 * sr)).exp();
        let mut part_mix_bus = [0.0_f32; NUM_PARTS];
        let mut part_max_env = [0.0_f32; NUM_PARTS];

        for v in &mut self.voices {
            if !v.active || v.part >= NUM_PARTS {
                continue;
            }
            let p_idx = v.part;
            let part = &self.parts[p_idx];
            let pf = &part_frame[p_idx];

            match v.env_stage {
                EnvStage::Attack => {
                    v.env_value += pf.attack_step;
                    if v.env_value >= 1.0 {
                        v.env_value = 1.0;
                        v.env_stage = EnvStage::Decay;
                    }
                    v.mod_env = v.env_value;
                }
                EnvStage::Decay => {
                    v.env_value = sustain_level + (v.env_value - sustain_level) * pf.decay_coeff;
                    v.mod_env = pf.mod_sustain + (v.mod_env - pf.mod_sustain) * pf.decay_coeff;
                    if (v.env_value - sustain_level).abs() < 0.001 {
                        v.env_value = sustain_level;
                        v.env_stage = EnvStage::Sustain;
                    }
                }
                EnvStage::Sustain => {
                    v.mod_env = pf.mod_sustain + (v.mod_env - pf.mod_sustain) * pf.decay_coeff;
                }
                EnvStage::Release => {
                    v.env_value *= pf.release_coeff;
                    v.mod_env *= pf.release_coeff;
                    if v.env_value < 0.00025 {
                        v.env_value = 0.0;
                        v.mod_env = 0.0;
                        v.env_stage = EnvStage::Idle;
                        v.active = false;
                        continue;
                    }
                }
                EnvStage::FastKill => {
                    v.env_value *= fast_kill_coeff;
                    v.mod_env *= fast_kill_coeff;
                    if v.env_value < 0.00025 {
                        v.env_value = 0.0;
                        v.mod_env = 0.0;
                        v.env_stage = EnvStage::Idle;
                        v.active = false;
                        continue;
                    }
                }
                EnvStage::Idle => {
                    v.mod_env = 0.0;
                    v.active = false;
                    continue;
                }
            }

            if v.mod_env > part_max_env[p_idx] {
                part_max_env[p_idx] = v.mod_env;
            }

            let v_adsr = v.mod_env * part.mod_adsr_amt;

            v.drift_phase += v.drift_rate / sr;
            if v.drift_phase >= 1.0 {
                v.drift_phase -= 1.0;
            }
            let drift_ratio = if pf.drift_depth_cents > 0.05 {
                let d_sin = (v.drift_phase * 2.0 * PI).sin();
                2.0_f32.powf((d_sin * pf.drift_depth_cents) / 1200.0)
            } else {
                1.0
            };

            let v_pitch_ratio = if part.mod_adsr_dest == ModDest::Pitch {
                2.0_f32.powf((v_adsr * 2.0) / 12.0)
            } else {
                1.0
            };

            let (detune_up, detune_down) = if part.mod_adsr_dest == ModDest::Detune {
                let d = (pf.base_mod_detune + v_adsr * 50.0).clamp(0.0, 100.0);
                (2.0_f32.powf((d * 0.5) / 1200.0), 2.0_f32.powf((-d * 0.25) / 1200.0))
            } else {
                (pf.base_detune_up, pf.base_detune_down)
            };

            let freq = v.base_freq * pf.global_pitch_ratio * v_pitch_ratio * drift_ratio;
            let dt1 = ((freq * detune_down) / sr).clamp(0.00001, 0.49);
            let dt2 = ((freq * pf.interval_ratio * detune_up) / sr).clamp(0.00001, 0.49);
            let dt_sub = ((freq * 0.5) / sr).clamp(0.00001, 0.49);

            let osc1 = render_wave(part.osc1_wave, v.phase1, dt1);
            v.phase1 += dt1;
            if v.phase1 >= 1.0 { v.phase1 -= 1.0; }

            let osc2 = render_wave(part.osc2_wave, v.phase2, dt2);
            v.phase2 += dt2;
            if v.phase2 >= 1.0 { v.phase2 -= 1.0; }

            let sub = (v.phase_sub * 2.0 * PI).sin();
            v.phase_sub += dt_sub;
            if v.phase_sub >= 1.0 { v.phase_sub -= 1.0; }

            let v_mix2 = if part.mod_adsr_dest == ModDest::OscMix {
                ((pf.base_mod_mix + v_adsr * 50.0) / 100.0).clamp(0.0, 1.0)
            } else {
                pf.base_mod_mix / 100.0
            };
            let v_mix1 = 1.0 - v_mix2;
            let v_noise_gain = if pf.adsr_modulates_noise {
                ((pf.base_mod_noise + v_adsr * 60.0).clamp(0.0, 100.0) / 100.0) * 0.45
            } else {
                (pf.base_mod_noise / 100.0) * 0.45
            };

            let osc_sum = (osc1 * v_mix1 * 0.85
                + osc2 * v_mix2 * 0.85
                + sub * pf.sub_gain
                + raw_pink * v_noise_gain)
                * 0.80;

            let (ladder_g, ladder_k, svf_k, svf_a1, svf_a2, svf_a3) = if pf.adsr_modulates_filter {
                let v_cut = if part.mod_adsr_dest == ModDest::Cutoff {
                    (pf.base_mod_cutoff * 2.0_f32.powf(v_adsr * 2.5))
                        .clamp(35.0, (sr * 0.42).min(18000.0))
                } else {
                    pf.base_mod_cutoff
                };
                let v_res = if part.mod_adsr_dest == ModDest::Resonance {
                    (pf.base_mod_res + v_adsr * 8.0).clamp(0.5, 14.0)
                } else {
                    pf.base_mod_res
                };
                let fc = (v_cut / sr).clamp(0.0005, 0.42);
                let lf = (PI * fc).tan().min(1.5);
                let lg = lf / (1.0 + lf);
                let lk = ((v_res - 0.5) / 13.5 * 3.5).clamp(0.0, 3.5);
                let sg = (PI * fc).tan().min(4.0);
                let sk = 1.0 / v_res;
                let sa1 = 1.0 / (1.0 + sg * (sg + sk));
                let sa2 = sg * sa1;
                let sa3 = sg * sa2;
                (lg, lk, sk, sa1, sa2, sa3)
            } else {
                (
                    pf.base_ladder_g,
                    pf.base_ladder_k,
                    pf.base_svf_k,
                    pf.base_svf_a1,
                    pf.base_svf_a2,
                    pf.base_svf_a3,
                )
            };

            let filtered = if !pf.is_12db && part.filter_mode == FilterMode::Lowpass {
                let fb = ladder_k * sanitize(v.ladder[3]);
                let mut x = (osc_sum - fb).tanh();
                for stage in &mut v.ladder {
                    let s = sanitize(*stage);
                    let v_diff = (x - s) * ladder_g;
                    let y = v_diff + s;
                    *stage = sanitize(y + v_diff).clamp(-4.0, 4.0);
                    x = y;
                }
                // Passband gain makeup to compensate 4-pole ladder feedback drop (1 / (1 + k))
                sanitize(x * (1.0 + ladder_k * 0.50))
            } else {
                let svf_in = osc_sum.tanh();
                let v3 = svf_in - sanitize(v.svf1_ic2);
                let v1 = svf_a1 * sanitize(v.svf1_ic1) + svf_a2 * v3;
                let v2 = sanitize(v.svf1_ic2) + svf_a2 * sanitize(v.svf1_ic1) + svf_a3 * v3;
                v.svf1_ic1 = sanitize(2.0 * v1 - v.svf1_ic1).clamp(-4.0, 4.0);
                v.svf1_ic2 = sanitize(2.0 * v2 - v.svf1_ic2).clamp(-4.0, 4.0);

                let stage1_out = match part.filter_mode {
                    FilterMode::Lowpass => v2,
                    FilterMode::Bandpass => v1,
                    FilterMode::Highpass => svf_in - svf_k * v1 - v2,
                };

                if pf.is_12db {
                    sanitize(stage1_out)
                } else {
                    let s2_in = stage1_out.tanh();
                    let s2_v3 = s2_in - sanitize(v.svf2_ic2);
                    let s2_v1 = svf_a1 * sanitize(v.svf2_ic1) + svf_a2 * s2_v3;
                    let s2_v2 = sanitize(v.svf2_ic2) + svf_a2 * sanitize(v.svf2_ic1) + svf_a3 * s2_v3;
                    v.svf2_ic1 = sanitize(2.0 * s2_v1 - v.svf2_ic1).clamp(-4.0, 4.0);
                    v.svf2_ic2 = sanitize(2.0 * s2_v2 - v.svf2_ic2).clamp(-4.0, 4.0);
                    let out2 = match part.filter_mode {
                        FilterMode::Lowpass => s2_v2,
                        FilterMode::Bandpass => s2_v1,
                        FilterMode::Highpass => s2_in - svf_k * s2_v1 - s2_v2,
                    };
                    sanitize(out2 * 1.18)
                }
            };

            let v_amp_mod = if part.mod_adsr_dest == ModDest::Amp {
                (pf.global_amp_mod + v_adsr * 0.55).clamp(0.08, 1.8)
            } else {
                pf.global_amp_mod
            };

            let vel_gain = 0.45 + 0.55 * v.velocity;
            part_mix_bus[p_idx] += filtered * v.env_value * vel_gain * v_amp_mod * 0.68;
        }

        let any_solo = self.parts.iter().any(|p| p.mix.solo);
        let mut dry_sum_l = 0.0_f32;
        let mut dry_sum_r = 0.0_f32;
        let mut space_in_l = 0.0_f32;
        let mut space_in_r = 0.0_f32;
        let mut shimmer_in_l = 0.0_f32;
        let mut shimmer_in_r = 0.0_f32;
        let mut max_space_decay = 60.0_f32;

        for p_idx in 0..NUM_PARTS {
            let part = &mut self.parts[p_idx];
            part.last_max_env = part_max_env[p_idx];
            let pf = &mut part_frame[p_idx];

            let audible = if any_solo { part.mix.solo } else { !part.mix.mute };
            if !audible {
                continue;
            }
            if part.params.space_decay > max_space_decay {
                max_space_decay = part.params.space_decay;
            }

            let adsr_fx_mod = part_max_env[p_idx] * part.mod_adsr_amt;
            let eff_drive = (part.params.drive
                + pf.drive_add
                + if part.mod_adsr_dest == ModDest::Drive { adsr_fx_mod * 60.0 } else { 0.0 })
            .clamp(0.0, 100.0);
            let eff_shimmer = (part.params.shimmer
                + pf.shimmer_add
                + if part.mod_adsr_dest == ModDest::Shimmer { adsr_fx_mod * 70.0 } else { 0.0 })
            .clamp(0.0, 100.0);
            let eff_reverb = (part.params.reverb_mix
                + pf.reverb_add
                + if part.mod_adsr_dest == ModDest::ReverbMix { adsr_fx_mod * 60.0 } else { 0.0 })
            .clamp(0.0, 100.0);

            let drive_norm = eff_drive / 100.0;
            let drive_gain = 1.35 + drive_norm * 5.0;
            let driven = (part_mix_bus[p_idx] * drive_gain).tanh()
                / (1.0 + drive_norm * 0.50);

            let vol = (part.mix.volume / 100.0).clamp(0.0, 1.0);
            let pan_norm = (part.mix.pan / 100.0).clamp(-1.0, 1.0);
            let pan_angle = (pan_norm + 1.0) * 0.25 * PI;
            let gain_l = vol * pan_angle.cos() * 1.4142;
            let gain_r = vol * pan_angle.sin() * 1.4142;

            let sig_l = driven * gain_l;
            let sig_r = driven * gain_r;

            let send_scale = (part.mix.space_send / 100.0).clamp(0.0, 1.0);
            let wet = (eff_reverb / 100.0) * send_scale;
            let dry = 1.0 - wet * 0.38;
            let shim = (eff_shimmer / 100.0) * send_scale;

            dry_sum_l += sig_l * dry;
            dry_sum_r += sig_r * dry;
            space_in_l += sig_l * wet;
            space_in_r += sig_r * wet;
            shimmer_in_l += sig_l * shim;
            shimmer_in_r += sig_r * shim;
        }

        let (wet_l, wet_r) = self.space_fx.process_bus(
            space_in_l,
            space_in_r,
            shimmer_in_l,
            shimmer_in_r,
            max_space_decay,
        );

        let mut out_l = dry_sum_l + wet_l;
        let mut out_r = dry_sum_r + wet_r;

        if self.click_env > 0.001 {
            let freq = 60.0 + 260.0 * self.click_env;
            self.click_phase += freq / sr;
            if self.click_phase >= 1.0 {
                self.click_phase -= 1.0;
            }
            let click_sample = (self.click_phase * 2.0 * PI).sin() * self.click_env * 0.10;
            self.click_env *= (-1.0 / (0.012 * sr)).exp();
            out_l += click_sample;
            out_r += click_sample;
        }

        let master = finite_or(self.master_volume, 0.85).clamp(0.0, 1.0) * 1.65;
        out_l = sanitize((out_l * master).tanh() * 0.96);
        out_r = sanitize((out_r * master).tanh() * 0.96);

        let mono = (out_l + out_r) * 0.5;
        self.scope_buf[self.scope_pos % WAVEFORM_SAMPLES] = mono;
        self.scope_pos += 1;
        if self.scope_pos >= WAVEFORM_SAMPLES {
            self.scope_pos = 0;
        }
        self.rms_accum = sanitize(self.rms_accum + mono * mono);
        self.rms_count += 1;
        if self.rms_count >= 256 {
            let rms = (self.rms_accum / self.rms_count as f32).max(0.0).sqrt();
            self.last_vu = sanitize(rms * 2.2).clamp(0.0, 1.0);
            self.rms_accum = 0.0;
            self.rms_count = 0;
        }

        (out_l, out_r)
    }
}
