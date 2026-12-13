use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DelayDivision {
    Sixteenth,
    Eighth,
    DottedEighth,
    Quarter,
    ThreeEighths,
    Half,
}

impl Default for DelayDivision {
    fn default() -> Self {
        Self::DottedEighth
    }
}

impl DelayDivision {
    #[inline]
    pub fn beats(self) -> f32 {
        match self {
            Self::Sixteenth => 0.25,
            Self::Eighth => 0.5,
            Self::DottedEighth => 0.75,
            Self::Quarter => 1.0,
            Self::ThreeEighths => 1.5,
            Self::Half => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChorusParams {
    pub enabled: bool,
    pub rate_hz: f32, // 0.1 .. 6.0 Hz
    pub depth: f32,   // 0.0 .. 1.0
    pub mix: f32,     // 0.0 .. 1.0
}

impl Default for ChorusParams {
    fn default() -> Self {
        Self {
            enabled: false,
            rate_hz: 0.65,
            depth: 0.45,
            mix: 0.30,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelayParams {
    pub enabled: bool,
    #[serde(default)]
    pub send_only: bool, // false = BUS (full mix), true = AUX (per-track Dly Send)
    pub sync: bool,
    pub division: DelayDivision,
    pub time_ms: f32, // 40.0 .. 1200.0 ms when sync == false
    pub feedback: f32, // 0.0 .. 0.88
    pub tone: f32,     // 0.0 .. 1.0 (LP damping on feedback)
    pub ping_pong: bool,
    pub mix: f32, // 0.0 .. 1.0 wet return level
}

impl Default for DelayParams {
    fn default() -> Self {
        Self {
            enabled: false,
            send_only: false,
            sync: true,
            division: DelayDivision::DottedEighth,
            time_ms: 360.0,
            feedback: 0.45,
            tone: 0.68,
            ping_pong: true,
            mix: 0.42,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReverbParams {
    pub enabled: bool,
    #[serde(default)]
    pub send_only: bool, // false = BUS (full mix), true = AUX (per-track Rev Send)
    pub size: f32,    // 0.0 .. 1.0
    pub damping: f32, // 0.0 .. 1.0
    pub width: f32,   // 0.0 .. 1.0
    pub mix: f32,     // 0.0 .. 1.0 wet return level
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self {
            enabled: false,
            send_only: false,
            size: 0.68,
            damping: 0.38,
            width: 0.88,
            mix: 0.40,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressorParams {
    pub enabled: bool,
    pub threshold_db: f32, // -36.0 .. 0.0 dB
    pub ratio: f32,        // 1.5 .. 12.0
    pub attack_ms: f32,    // 0.5 .. 80.0 ms
    pub release_ms: f32,   // 20.0 .. 600.0 ms
    pub makeup_db: f32,    // 0.0 .. 18.0 dB
    pub mix: f32,          // 0.0 .. 1.0 (parallel NY compression)
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -14.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 120.0,
            makeup_db: 3.0,
            mix: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterFxParams {
    #[serde(default)]
    pub chorus: ChorusParams,
    #[serde(default)]
    pub delay: DelayParams,
    #[serde(default)]
    pub reverb: ReverbParams,
    #[serde(default)]
    pub compressor: CompressorParams,
}

impl Default for MasterFxParams {
    fn default() -> Self {
        Self {
            chorus: ChorusParams::default(),
            delay: DelayParams::default(),
            reverb: ReverbParams::default(),
            compressor: CompressorParams::default(),
        }
    }
}

// ============================================================================
// STEREO CHORUS (DUAL QUADRATURE LFO + FRACTIONAL DELAY)
// ============================================================================
struct StereoChorus {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_idx: usize,
    lfo_phase: f32,
}

impl StereoChorus {
    fn new(sample_rate: f32) -> Self {
        // Max 60 ms delay buffer pre-allocated once outside RT callback
        let len = ((sample_rate * 0.065) as usize).max(1024);
        Self {
            buf_l: vec![0.0; len],
            buf_r: vec![0.0; len],
            write_idx: 0,
            lfo_phase: 0.0,
        }
    }

    #[inline]
    fn read_interp(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
        let len = buf.len();
        let d = delay_samples.clamp(1.0, (len - 2) as f32);
        let read_pos = (write_idx as f32 - d).rem_euclid(len as f32);
        let i0 = read_pos as usize;
        let i1 = (i0 + 1) % len;
        let frac = read_pos - i0 as f32;
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, sr: f32, params: &ChorusParams) -> (f32, f32) {
        let len = self.buf_l.len();
        self.buf_l[self.write_idx] = l;
        self.buf_r[self.write_idx] = r;

        let rate = params.rate_hz.clamp(0.08, 6.0);
        self.lfo_phase = (self.lfo_phase + rate / sr).fract();

        if !params.enabled || params.mix <= 0.001 {
            self.write_idx = (self.write_idx + 1) % len;
            return (l, r);
        }

        let depth_ms = 1.5 + params.depth.clamp(0.0, 1.0) * 8.5;
        let base_ms = 12.5;
        let lfo_l1 = (self.lfo_phase * TAU).sin();
        let lfo_r1 = (self.lfo_phase * TAU + std::f32::consts::FRAC_PI_2).sin();
        let lfo_l2 = (self.lfo_phase * TAU + std::f32::consts::PI).sin();
        let lfo_r2 = (self.lfo_phase * TAU + 1.5 * std::f32::consts::PI).sin();

        let d_l1 = ((base_ms + lfo_l1 * depth_ms) * 0.001 * sr).max(4.0);
        let d_r1 = ((base_ms + lfo_r1 * depth_ms) * 0.001 * sr).max(4.0);
        let d_l2 = ((base_ms + 3.0 + lfo_l2 * depth_ms * 0.75) * 0.001 * sr).max(4.0);
        let d_r2 = ((base_ms + 3.0 + lfo_r2 * depth_ms * 0.75) * 0.001 * sr).max(4.0);

        let wet_l = (Self::read_interp(&self.buf_l, self.write_idx, d_l1)
            + Self::read_interp(&self.buf_r, self.write_idx, d_l2))
            * 0.58;
        let wet_r = (Self::read_interp(&self.buf_r, self.write_idx, d_r1)
            + Self::read_interp(&self.buf_l, self.write_idx, d_r2))
            * 0.58;

        self.write_idx = (self.write_idx + 1) % len;

        let mix = params.mix.clamp(0.0, 1.0);
        (
            l * (1.0 - mix * 0.5) + wet_l * mix * 1.15,
            r * (1.0 - mix * 0.5) + wet_r * mix * 1.15,
        )
    }
}

// ============================================================================
// STEREO TEMPO-SYNCED / PING-PONG DELAY
// ============================================================================
struct StereoDelay {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_idx: usize,
    smooth_delay: f32,
    lp_l: f32,
    lp_r: f32,
}

impl StereoDelay {
    fn new(sample_rate: f32) -> Self {
        // Pre-allocate up to 2.2 seconds of stereo delay
        let len = ((sample_rate * 2.2) as usize).max(4096);
        Self {
            buf_l: vec![0.0; len],
            buf_r: vec![0.0; len],
            write_idx: 0,
            smooth_delay: (sample_rate * 0.35).max(64.0),
            lp_l: 0.0,
            lp_r: 0.0,
        }
    }

    #[inline]
    fn read_interp(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
        let len = buf.len();
        let d = delay_samples.clamp(8.0, (len - 2) as f32);
        let read_pos = (write_idx as f32 - d).rem_euclid(len as f32);
        let i0 = read_pos as usize;
        let i1 = (i0 + 1) % len;
        let frac = read_pos - i0 as f32;
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32, sr: f32, bpm: f32, params: &DelayParams) -> (f32, f32) {
        let len = self.buf_l.len();
        let target_sec = if params.sync {
            (60.0 / bpm.clamp(40.0, 240.0)) * params.division.beats()
        } else {
            params.time_ms.clamp(40.0, 1200.0) * 0.001
        };
        let target_samples = (target_sec * sr).clamp(32.0, (len - 4) as f32);
        self.smooth_delay += (target_samples - self.smooth_delay) * 0.0008;

        let tap_l = Self::read_interp(&self.buf_l, self.write_idx, self.smooth_delay);
        let tap_r = Self::read_interp(&self.buf_r, self.write_idx, self.smooth_delay);

        // One-pole tone lowpass on delay return
        let tone = params.tone.clamp(0.05, 1.0);
        let lp_alpha = (0.04 + tone * tone * 0.90).clamp(0.04, 0.96);
        self.lp_l += (tap_l - self.lp_l) * lp_alpha;
        self.lp_r += (tap_r - self.lp_r) * lp_alpha;
        if self.lp_l.abs() < 1e-15 { self.lp_l = 0.0; }
        if self.lp_r.abs() < 1e-15 { self.lp_r = 0.0; }

        let fb = params.feedback.clamp(0.0, 0.88);
        let (next_l, next_r) = if params.enabled {
            if params.ping_pong {
                // Inject mono-summed ping into left, cross-feed L <-> R
                let mono_in = (in_l + in_r) * 0.65;
                (
                    (mono_in + self.lp_r * fb).tanh(),
                    (self.lp_l * fb).tanh(),
                )
            } else {
                (
                    (in_l + self.lp_l * fb).tanh(),
                    (in_r + self.lp_r * fb).tanh(),
                )
            }
        } else {
            // Gently flush tail when bypassed
            (self.lp_l * 0.88, self.lp_r * 0.88)
        };

        self.buf_l[self.write_idx] = next_l;
        self.buf_r[self.write_idx] = next_r;
        self.write_idx = (self.write_idx + 1) % len;

        if !params.enabled {
            return (0.0, 0.0);
        }
        let mix = params.mix.clamp(0.0, 1.0);
        (self.lp_l * mix * 1.15, self.lp_r * mix * 1.15)
    }
}

// ============================================================================
// STEREO ALGORITHMIC REVERB (8 PARALLEL DAMPED COMBS + 4 ALLPASSES PER CH)
// ============================================================================
struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(16)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * damp2 + self.filter_store * damp1;
        if self.filter_store.abs() < 1e-15 {
            self.filter_store = 0.0;
        }
        self.buf[self.idx] = input + self.filter_store * feedback;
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
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        self.buf[self.idx] = input + bufout * 0.5;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct StereoReverb {
    combs_l: [CombFilter; 8],
    combs_r: [CombFilter; 8],
    allpass_l: [AllpassFilter; 4],
    allpass_r: [AllpassFilter; 4],
}

impl StereoReverb {
    fn new(sample_rate: f32) -> Self {
        const COMB_BASE: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
        const ALLPASS_BASE: [usize; 4] = [556, 441, 341, 225];
        const STEREO_SPREAD: usize = 23;
        let scale = (sample_rate / 44100.0).clamp(0.5, 4.5);

        let combs_l = std::array::from_fn(|i| {
            CombFilter::new(((COMB_BASE[i] as f32) * scale).round() as usize)
        });
        let combs_r = std::array::from_fn(|i| {
            CombFilter::new((((COMB_BASE[i] + STEREO_SPREAD) as f32) * scale).round() as usize)
        });
        let allpass_l = std::array::from_fn(|i| {
            AllpassFilter::new(((ALLPASS_BASE[i] as f32) * scale).round() as usize)
        });
        let allpass_r = std::array::from_fn(|i| {
            AllpassFilter::new((((ALLPASS_BASE[i] + STEREO_SPREAD) as f32) * scale).round() as usize)
        });

        Self {
            combs_l,
            combs_r,
            allpass_l,
            allpass_r,
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32, params: &ReverbParams) -> (f32, f32) {
        if !params.enabled || params.mix <= 0.001 {
            return (0.0, 0.0);
        }

        let input = (in_l + in_r) * 0.048;
        let feedback = 0.72 + params.size.clamp(0.0, 1.0) * 0.255;
        let damp1 = params.damping.clamp(0.0, 1.0) * 0.65;
        let damp2 = 1.0 - damp1;

        let mut out_l = 0.0_f32;
        let mut out_r = 0.0_f32;
        for i in 0..8 {
            out_l += self.combs_l[i].process(input, feedback, damp1, damp2);
            out_r += self.combs_r[i].process(input, feedback, damp1, damp2);
        }
        for i in 0..4 {
            out_l = self.allpass_l[i].process(out_l);
            out_r = self.allpass_r[i].process(out_r);
        }

        let width = params.width.clamp(0.0, 1.0);
        let mix = params.mix.clamp(0.0, 1.0);
        let wet1 = (width * 0.5 + 0.5) * mix * 1.65;
        let wet2 = ((1.0 - width) * 0.5) * mix * 1.65;
        (
            (out_l * wet1 + out_r * wet2).tanh(),
            (out_r * wet1 + out_l * wet2).tanh(),
        )
    }
}

// ============================================================================
// MASTER BUS STEREO GLUE COMPRESSOR (SOFT-KNEE + PARALLEL MIX + GR METER)
// ============================================================================
struct StereoBusCompressor {
    env_db: f32,
    gain_reduction_db: f32,
}

impl StereoBusCompressor {
    fn new() -> Self {
        Self {
            env_db: -96.0,
            gain_reduction_db: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, sr: f32, params: &CompressorParams) -> (f32, f32) {
        if !params.enabled {
            self.gain_reduction_db *= (-12.0 / sr).exp();
            return (l, r);
        }

        let peak = l.abs().max(r.abs()).max(1e-6);
        let level_db = 20.0 * peak.log10();

        let atk_sec = params.attack_ms.clamp(0.5, 80.0) * 0.001;
        let rel_sec = params.release_ms.clamp(20.0, 600.0) * 0.001;
        let atk_coeff = (-1.0 / (atk_sec * sr)).exp();
        let rel_coeff = (-1.0 / (rel_sec * sr)).exp();

        if level_db > self.env_db {
            self.env_db = atk_coeff * self.env_db + (1.0 - atk_coeff) * level_db;
        } else {
            self.env_db = rel_coeff * self.env_db + (1.0 - rel_coeff) * level_db;
        }

        let thresh = params.threshold_db.clamp(-36.0, 0.0);
        let ratio = params.ratio.clamp(1.2, 16.0);
        let knee = 4.0_f32;
        let over = self.env_db - thresh;

        let gr_db = if over <= -knee * 0.5 {
            0.0
        } else if over >= knee * 0.5 {
            over * (1.0 - 1.0 / ratio)
        } else {
            let x = over + knee * 0.5;
            (1.0 - 1.0 / ratio) * (x * x) / (2.0 * knee)
        };

        self.gain_reduction_db = gr_db.clamp(0.0, 24.0);

        let makeup = params.makeup_db.clamp(0.0, 18.0);
        let lin_gain = 10.0_f32.powf((makeup - self.gain_reduction_db) / 20.0);
        let wet_l = l * lin_gain;
        let wet_r = r * lin_gain;

        let mix = params.mix.clamp(0.0, 1.0);
        (l * (1.0 - mix) + wet_l * mix, r * (1.0 - mix) + wet_r * mix)
    }

    #[inline]
    fn gr_db(&self) -> f32 {
        self.gain_reduction_db
    }
}

// ============================================================================
// UNIFIED LOCK-FREE MASTER FX BUS
// ============================================================================
pub struct FxEngine {
    pub params: MasterFxParams,
    chorus: StereoChorus,
    delay: StereoDelay,
    reverb: StereoReverb,
    compressor: StereoBusCompressor,
}

impl FxEngine {
    pub fn new(sample_rate: f32, params: MasterFxParams) -> Self {
        let sr = sample_rate.max(22050.0);
        Self {
            params,
            chorus: StereoChorus::new(sr),
            delay: StereoDelay::new(sr),
            reverb: StereoReverb::new(sr),
            compressor: StereoBusCompressor::new(),
        }
    }

    #[inline]
    pub fn comp_gr_db(&self) -> f32 {
        self.compressor.gr_db()
    }

    /// Processes stereo dry bus + stereo Reverb/Delay aux sends with zero heap allocations.
    #[inline]
    pub fn process(
        &mut self,
        dry_l: f32,
        dry_r: f32,
        rev_send_l: f32,
        rev_send_r: f32,
        dly_send_l: f32,
        dly_send_r: f32,
        sr: f32,
        bpm: f32,
    ) -> (f32, f32) {
        // 1. Master Chorus on dry bus
        let (ch_l, ch_r) = self.chorus.process(dry_l, dry_r, sr, &self.params.chorus);

        // 2. Stereo Delay & Stereo Reverb
        //    - BUS mode (send_only == false): processes full stereo bus immediately
        //    - AUX mode (send_only == true):  processes only per-track Rev/Dly Send bus
        let (dly_in_l, dly_in_r) = if self.params.delay.send_only {
            (dly_send_l, dly_send_r)
        } else {
            (ch_l, ch_r)
        };
        let (rev_in_l, rev_in_r) = if self.params.reverb.send_only {
            (rev_send_l, rev_send_r)
        } else {
            (ch_l, ch_r)
        };

        let (dly_l, dly_r) = self.delay.process(dly_in_l, dly_in_r, sr, bpm, &self.params.delay);
        let (rev_l, rev_r) = self.reverb.process(rev_in_l, rev_in_r, &self.params.reverb);

        // Gently attenuate dry in BUS mode when Delay/Reverb mix is pushed high
        let mut dry_scale = 1.0_f32;
        if self.params.reverb.enabled && !self.params.reverb.send_only {
            dry_scale *= 1.0 - self.params.reverb.mix.clamp(0.0, 1.0) * 0.42;
        }
        if self.params.delay.enabled && !self.params.delay.send_only {
            dry_scale *= 1.0 - self.params.delay.mix.clamp(0.0, 1.0) * 0.25;
        }

        // 3. Sum Dry/Chorus + Delay Return + Reverb Return
        let sum_l = ch_l * dry_scale + dly_l + rev_l;
        let sum_r = ch_r * dry_scale + dly_r + rev_r;

        // 4. Master Bus Glue Compressor (pre-limiter)
        self.compressor.process(sum_l, sum_r, sr, &self.params.compressor)
    }
}
