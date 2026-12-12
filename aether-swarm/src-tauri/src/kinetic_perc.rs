use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const RING_COUNT: usize = 5;
pub const MAX_STEPS: usize = 32;
const KS_BUF_LEN: usize = 512;

pub const GM_DRUM_NOTES: [u8; RING_COUNT] = [36, 38, 37, 42, 49];

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PercMacros {
    pub gravity_groove: f32,
    pub tension: f32,
    pub mutation: f32,
    pub level: f32,
}

impl Default for PercMacros {
    fn default() -> Self {
        Self {
            gravity_groove: 0.22,
            tension: 0.30,
            mutation: 0.14,
            level: 0.84,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RingParamsUpdate {
    pub ring: usize,
    pub pitch: f32,
    pub decay: f32,
    pub material: f32,
    pub resonator_send: f32,
    pub level: f32,
    pub speed_div: f32,
    pub muted: bool,
    pub solo: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RingTelemetry {
    pub phase: f32,
    pub current_step: u8,
    pub steps: u8,
    pub pulses: u8,
    pub rotation: u8,
    pub trigger_flash: f32,
    pub envelope: f32,
    pub speed_div: f32,
    pub muted: bool,
    pub solo: bool,
    pub pattern: [bool; MAX_STEPS],
}

impl Default for RingTelemetry {
    fn default() -> Self {
        Self {
            phase: 0.0,
            current_step: 0,
            steps: 16,
            pulses: 4,
            rotation: 0,
            trigger_flash: 0.0,
            envelope: 0.0,
            speed_div: 1.0,
            muted: false,
            solo: false,
            pattern: [false; MAX_STEPS],
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PercTelemetry {
    pub rings: [RingTelemetry; RING_COUNT],
    pub gravity_groove: f32,
    pub tension: f32,
    pub mutation: f32,
}

pub struct PercAudioOutput {
    pub dry_l: f32,
    pub dry_r: f32,
    pub resonator_send: f32,
    pub shockwave_impulse: f32,
    pub triggered_velocities: [u8; RING_COUNT],
}

// ============================================================================
// EUCLIDEAN RHYTHM GENERATOR (BJORKLUND / BRESENHAM)
// ============================================================================
pub fn fill_euclidean(pattern: &mut [bool; MAX_STEPS], steps: usize, pulses: usize, rotation: usize) {
    pattern.fill(false);
    let s = steps.clamp(1, MAX_STEPS);
    let p = pulses.min(s);
    if p == 0 {
        return;
    }
    let rot = rotation % s;
    for i in 0..s {
        let hit = ((i * p) % s) < p;
        let idx = (i + rot) % s;
        pattern[idx] = hit;
    }
}

// ============================================================================
// LIGHTWEIGHT TPT SVF FOR PHYSICAL PERCUSSION VOICES
// ============================================================================
#[derive(Clone, Copy, Default)]
struct SimpleSvf {
    ic1eq: f32,
    ic2eq: f32,
}

impl SimpleSvf {
    #[inline]
    fn process(&mut self, input: f32, freq: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let f = freq.clamp(30.0, (sr * 0.44).min(18000.0));
        let g = (PI * f / sr).tan().min(4.0);
        let k = 1.0 / q.clamp(0.5, 24.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = input - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        if self.ic1eq.abs() < 1e-15 {
            self.ic1eq = 0.0;
        }
        if self.ic2eq.abs() < 1e-15 {
            self.ic2eq = 0.0;
        }
        let lp = v2;
        let bp = k * v1;
        let hp = input - k * v1 - v2;
        (lp, bp, hp)
    }
}

// ============================================================================
// VOICE 1: KICK (Exponential Pitch Sine + Transient Click + Waveshaper)
// ============================================================================
struct KickVoice {
    phase: f32,
    amp_env: f32,
    pitch_env: f32,
    click_env: f32,
    vel: f32,
}

impl KickVoice {
    fn new() -> Self {
        Self {
            phase: 0.0,
            amp_env: 0.0,
            pitch_env: 0.0,
            click_env: 0.0,
            vel: 0.0,
        }
    }

    fn trigger(&mut self, vel: f32) {
        self.phase = 0.0;
        self.amp_env = 1.0;
        self.pitch_env = 1.0;
        self.click_env = 1.0;
        self.vel = vel.clamp(0.15, 1.0);
    }

    #[inline]
    fn process(&mut self, sr: f32, pitch: f32, decay: f32, material: f32, tension: f32, noise: f32) -> f32 {
        if self.amp_env < 1e-5 {
            self.amp_env = 0.0;
            return 0.0;
        }
        let base_hz = 36.0 + pitch * 46.0 + tension * 14.0;
        let sweep_hz = 120.0 + material * 240.0 + tension * 90.0;
        let inst_hz = base_hz + sweep_hz * self.pitch_env;

        self.phase = (self.phase + inst_hz / sr).fract();
        let body = (self.phase * TAU).sin();
        let transient = ((self.phase * TAU * 3.5).sin() * 0.55 + noise * 0.45) * self.click_env * (0.35 + material * 0.65);

        let drive = 1.15 + material * 2.4;
        let sample = ((body * self.amp_env + transient) * drive).tanh() * self.vel;

        let amp_tau = 0.06 + decay * 0.48;
        let pitch_tau = 0.012 + (1.0 - tension) * 0.028;
        self.amp_env *= (-1.0 / (amp_tau * sr)).exp();
        self.pitch_env *= (-1.0 / (pitch_tau * sr)).exp();
        self.click_env *= (-1.0 / (0.0032 * sr)).exp();
        sample * 0.92
    }
}

// ============================================================================
// VOICE 2: SNARE (Dual-Membrane Modes + Bandpass Wire Noise)
// ============================================================================
struct SnareVoice {
    phase1: f32,
    phase2: f32,
    body_env: f32,
    wire_env: f32,
    pitch_env: f32,
    vel: f32,
    wire_bp: SimpleSvf,
}

impl SnareVoice {
    fn new() -> Self {
        Self {
            phase1: 0.0,
            phase2: 0.0,
            body_env: 0.0,
            wire_env: 0.0,
            pitch_env: 0.0,
            vel: 0.0,
            wire_bp: SimpleSvf::default(),
        }
    }

    fn trigger(&mut self, vel: f32) {
        self.phase1 = 0.0;
        self.phase2 = 0.0;
        self.body_env = 1.0;
        self.wire_env = 1.0;
        self.pitch_env = 1.0;
        self.vel = vel.clamp(0.15, 1.0);
    }

    #[inline]
    fn process(&mut self, sr: f32, pitch: f32, decay: f32, material: f32, tension: f32, noise: f32) -> f32 {
        if self.body_env < 1e-5 && self.wire_env < 1e-5 {
            self.body_env = 0.0;
            self.wire_env = 0.0;
            return 0.0;
        }
        let f1 = 135.0 + pitch * 145.0 + tension * 55.0 + self.pitch_env * 85.0;
        let f2 = f1 * (1.52 + material * 0.22);

        self.phase1 = (self.phase1 + f1 / sr).fract();
        self.phase2 = (self.phase2 + f2 / sr).fract();

        let membrane = ((self.phase1 * TAU).sin() * 0.65 + (self.phase2 * TAU).sin() * 0.45) * self.body_env;

        let wire_freq = 1600.0 + material * 3600.0 + tension * 1200.0;
        let (_, bp, hp) = self.wire_bp.process(noise, wire_freq, 1.4 + material * 1.8, sr);
        let wires = (bp * 0.78 + hp * 0.36) * self.wire_env * (0.45 + material * 0.75);

        let body_tau = 0.035 + decay * 0.16;
        let wire_tau = 0.05 + decay * 0.34;
        self.body_env *= (-1.0 / (body_tau * sr)).exp();
        self.wire_env *= (-1.0 / (wire_tau * sr)).exp();
        self.pitch_env *= (-1.0 / (0.011 * sr)).exp();

        ((membrane * 0.85 + wires) * 1.35).tanh() * self.vel * 0.82
    }
}

// ============================================================================
// VOICE 3: RIM / WOOD (Karplus-Strong Plucked/Struck Delay + Modal Resonator)
// ============================================================================
struct RimWoodVoice {
    ks_buf: [f32; KS_BUF_LEN],
    write_pos: usize,
    damp_z: f32,
    exciter_env: f32,
    amp_env: f32,
    vel: f32,
    modal_bp: SimpleSvf,
}

impl RimWoodVoice {
    fn new() -> Self {
        Self {
            ks_buf: [0.0; KS_BUF_LEN],
            write_pos: 0,
            damp_z: 0.0,
            exciter_env: 0.0,
            amp_env: 0.0,
            vel: 0.0,
            modal_bp: SimpleSvf::default(),
        }
    }

    fn trigger(&mut self, vel: f32) {
        self.exciter_env = 1.0;
        self.amp_env = 1.0;
        self.vel = vel.clamp(0.15, 1.0);
    }

    #[inline]
    fn process(&mut self, sr: f32, pitch: f32, decay: f32, material: f32, tension: f32, noise: f32) -> f32 {
        if self.amp_env < 1e-5 {
            self.amp_env = 0.0;
            return 0.0;
        }
        let freq = (280.0 + pitch * 1150.0 + tension * 320.0).clamp(160.0, 2600.0);
        let delay_samples = (sr / freq).clamp(6.0, (KS_BUF_LEN - 4) as f32);
        let read_pos = (self.write_pos as f32 - delay_samples).rem_euclid(KS_BUF_LEN as f32);
        let i0 = read_pos as usize;
        let i1 = (i0 + 1) % KS_BUF_LEN;
        let frac = read_pos - i0 as f32;
        let delayed = self.ks_buf[i0] + (self.ks_buf[i1] - self.ks_buf[i0]) * frac;

        // Low-pass damping in Karplus-Strong loop (Wood -> Ceramic/Rim)
        let damp_c = 0.16 + material * 0.68;
        self.damp_z += (delayed - self.damp_z) * damp_c;
        if self.damp_z.abs() < 1e-15 {
            self.damp_z = 0.0;
        }

        let exciter = noise * self.exciter_env * 0.95;
        let fb = 0.72 + decay * 0.24;
        let ks_in = (exciter + self.damp_z * fb).clamp(-2.0, 2.0);
        self.ks_buf[self.write_pos] = ks_in;
        self.write_pos = (self.write_pos + 1) % KS_BUF_LEN;

        let (_, bp, _) = self.modal_bp.process(ks_in, freq * (1.0 + material * 1.45), 6.5 + material * 9.0, sr);
        let out = (ks_in * 0.45 + bp * 1.15) * self.amp_env * self.vel;

        self.exciter_env *= (-1.0 / (0.0022 * sr)).exp();
        let amp_tau = 0.025 + decay * 0.24;
        self.amp_env *= (-1.0 / (amp_tau * sr)).exp();

        out.tanh() * 0.78
    }
}

// ============================================================================
// VOICE 4: HI-HAT (6 Inharmonic Square Oscillators + Dual HP/BP Filters)
// ============================================================================
struct HiHatVoice {
    phases: [f32; 6],
    amp_env: f32,
    vel: f32,
    hp_svf: SimpleSvf,
    bp_svf: SimpleSvf,
}

impl HiHatVoice {
    fn new() -> Self {
        Self {
            phases: [0.0; 6],
            amp_env: 0.0,
            vel: 0.0,
            hp_svf: SimpleSvf::default(),
            bp_svf: SimpleSvf::default(),
        }
    }

    fn trigger(&mut self, vel: f32) {
        self.amp_env = 1.0;
        self.vel = vel.clamp(0.15, 1.0);
    }

    #[inline]
    fn process(&mut self, sr: f32, pitch: f32, decay: f32, material: f32, tension: f32, noise: f32) -> f32 {
        if self.amp_env < 1e-5 {
            self.amp_env = 0.0;
            return 0.0;
        }
        const RATIOS: [f32; 6] = [1.0, 1.342, 1.617, 1.926, 2.502, 2.663];
        let base_hz = 260.0 + pitch * 420.0 + tension * 160.0;

        let mut metal = 0.0_f32;
        for i in 0..6 {
            let f = base_hz * RATIOS[i] * (1.0 + material * 0.35);
            self.phases[i] = (self.phases[i] + f / sr).fract();
            metal += if self.phases[i] < 0.5 { 1.0 } else { -1.0 };
        }
        metal = metal * (1.0 / 6.0) + noise * (0.28 + material * 0.25);

        let hp_cut = 5200.0 + material * 3600.0 + tension * 1100.0;
        let (_, _, hp_out) = self.hp_svf.process(metal, hp_cut, 1.1, sr);
        let (_, bp_out, _) = self.bp_svf.process(hp_out, 7800.0 + pitch * 3400.0, 2.2 + material * 2.5, sr);

        let tau = 0.016 + decay * 0.36;
        self.amp_env *= (-1.0 / (tau * sr)).exp();

        ((hp_out * 0.55 + bp_out * 0.85) * self.amp_env * self.vel).tanh() * 0.62
    }
}

// ============================================================================
// VOICE 5: METAL / FM (2-Operator Non-Integer FM Percussion with Self-Feedback)
// ============================================================================
struct MetalFmVoice {
    carrier_phase: f32,
    mod_phase: f32,
    last_mod: f32,
    amp_env: f32,
    mod_env: f32,
    vel: f32,
}

impl MetalFmVoice {
    fn new() -> Self {
        Self {
            carrier_phase: 0.0,
            mod_phase: 0.0,
            last_mod: 0.0,
            amp_env: 0.0,
            mod_env: 0.0,
            vel: 0.0,
        }
    }

    fn trigger(&mut self, vel: f32) {
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.last_mod = 0.0;
        self.amp_env = 1.0;
        self.mod_env = 1.0;
        self.vel = vel.clamp(0.15, 1.0);
    }

    #[inline]
    fn process(&mut self, sr: f32, pitch: f32, decay: f32, material: f32, tension: f32) -> f32 {
        if self.amp_env < 1e-5 {
            self.amp_env = 0.0;
            return 0.0;
        }
        let carrier_hz = 190.0 + pitch * 780.0 + tension * 220.0;
        let non_int_ratio = 1.414 + material * 2.318; // sqrt(2) -> glassy bell/gong ratios
        let mod_hz = carrier_hz * non_int_ratio;

        let fb_amt = 0.25 + material * 0.85;
        self.mod_phase = (self.mod_phase + mod_hz / sr).fract();
        let mod_val = (self.mod_phase * TAU + self.last_mod * fb_amt).sin();
        self.last_mod = mod_val;

        let index_hz = carrier_hz * (1.2 + material * 4.5 + tension * 2.0) * self.mod_env;
        let inst_hz = (carrier_hz + mod_val * index_hz).clamp(24.0, 16000.0);
        self.carrier_phase = (self.carrier_phase + inst_hz / sr).fract();

        let out = (self.carrier_phase * TAU).sin() * self.amp_env * self.vel;

        let amp_tau = 0.04 + decay * 0.55;
        let mod_tau = 0.015 + decay * 0.22;
        self.amp_env *= (-1.0 / (amp_tau * sr)).exp();
        self.mod_env *= (-1.0 / (mod_tau * sr)).exp();

        (out * 1.25).tanh() * 0.72
    }
}

// ============================================================================
// POLYMETRIC RING SEQUENCER STATE
// ============================================================================
struct RingState {
    steps: usize,
    pulses: usize,
    rotation: usize,
    pattern: [bool; MAX_STEPS],
    speed_div: f32,
    pitch: f32,
    decay: f32,
    material: f32,
    resonator_send: f32,
    level: f32,
    pan: f32,
    muted: bool,
    solo: bool,

    raw_phase: f32,
    warped_phase: f32,
    last_step: usize,
    trigger_flash: f32,
    envelope: f32,

    // Mutation ratchet sub-trigger countdown
    ratchet_remaining: u8,
    ratchet_samples_left: usize,
    ratchet_interval_samples: usize,
    ratchet_vel: f32,
}

impl RingState {
    #[allow(clippy::too_many_arguments)]
    fn new(
        steps: usize,
        pulses: usize,
        rotation: usize,
        speed_div: f32,
        pitch: f32,
        decay: f32,
        material: f32,
        resonator_send: f32,
        level: f32,
        pan: f32,
    ) -> Self {
        let mut pattern = [false; MAX_STEPS];
        fill_euclidean(&mut pattern, steps, pulses, rotation);
        Self {
            steps,
            pulses,
            rotation,
            pattern,
            speed_div,
            pitch,
            decay,
            material,
            resonator_send,
            level,
            pan,
            muted: false,
            solo: false,
            raw_phase: 0.0,
            warped_phase: 0.0,
            last_step: usize::MAX,
            trigger_flash: 0.0,
            envelope: 0.0,
            ratchet_remaining: 0,
            ratchet_samples_left: 0,
            ratchet_interval_samples: 2400,
            ratchet_vel: 0.5,
        }
    }
}

pub struct KineticPercDsp {
    sample_rate: f32,
    macros: PercMacros,
    rings: [RingState; RING_COUNT],
    kick: KickVoice,
    snare: SnareVoice,
    rim: RimWoodVoice,
    hihat: HiHatVoice,
    metal: MetalFmVoice,
    rng_state: u32,
}

impl KineticPercDsp {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(22050.0),
            macros: PercMacros::default(),
            rings: [
                // 0: KICK — 16 steps, 5 pulses (polymetric anchor)
                RingState::new(16, 5, 0, 1.0, 0.34, 0.44, 0.32, 0.18, 0.92, 0.0),
                // 1: SNARE — 12 steps, 3 pulses, rotated
                RingState::new(12, 3, 2, 1.0, 0.45, 0.40, 0.52, 0.32, 0.82, -0.14),
                // 2: RIM/WOOD — 11 steps, 4 pulses (polyrhythmic wood pulse)
                RingState::new(11, 4, 1, 1.0, 0.52, 0.35, 0.42, 0.58, 0.72, 0.28),
                // 3: HI-HAT — 14 steps, 9 pulses (shimmering top groove)
                RingState::new(14, 9, 0, 1.0, 0.58, 0.24, 0.55, 0.24, 0.64, -0.34),
                // 4: METAL/FM — 9 steps, 3 pulses (metallic counter-cycle)
                RingState::new(9, 3, 1, 0.5, 0.48, 0.52, 0.68, 0.65, 0.68, 0.38),
            ],
            kick: KickVoice::new(),
            snare: SnareVoice::new(),
            rim: RimWoodVoice::new(),
            hihat: HiHatVoice::new(),
            metal: MetalFmVoice::new(),
            rng_state: 0xC0DE_91F3,
        }
    }

    #[inline]
    fn next_rand_unit(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f32) / (u32::MAX as f32)
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        self.next_rand_unit() * 2.0 - 1.0
    }

    pub fn active_voice_count(&self) -> u32 {
        let mut c = 0u32;
        if self.kick.amp_env > 0.002 { c += 1; }
        if self.snare.body_env > 0.002 || self.snare.wire_env > 0.002 { c += 1; }
        if self.rim.amp_env > 0.002 { c += 1; }
        if self.hihat.amp_env > 0.002 { c += 1; }
        if self.metal.amp_env > 0.002 { c += 1; }
        c
    }

    pub fn reset_playheads(&mut self) {
        for r in &mut self.rings {
            r.raw_phase = 0.0;
            r.warped_phase = 0.0;
            r.last_step = usize::MAX;
            r.ratchet_remaining = 0;
        }
    }

    pub fn set_macros(&mut self, macros: PercMacros) {
        self.macros = PercMacros {
            gravity_groove: macros.gravity_groove.clamp(0.0, 1.0),
            tension: macros.tension.clamp(0.0, 1.0),
            mutation: macros.mutation.clamp(0.0, 1.0),
            level: macros.level.clamp(0.0, 1.0),
        };
    }

    pub fn set_ring_params(&mut self, u: RingParamsUpdate) {
        if u.ring >= RING_COUNT {
            return;
        }
        let r = &mut self.rings[u.ring];
        r.pitch = u.pitch.clamp(0.0, 1.0);
        r.decay = u.decay.clamp(0.0, 1.0);
        r.material = u.material.clamp(0.0, 1.0);
        r.resonator_send = u.resonator_send.clamp(0.0, 1.0);
        r.level = u.level.clamp(0.0, 1.0);
        r.speed_div = u.speed_div.clamp(0.25, 4.0);
        r.muted = u.muted;
        r.solo = u.solo;
    }

    pub fn set_ring_euclidean(&mut self, ring: usize, steps: usize, pulses: usize, rotation: usize) {
        if ring >= RING_COUNT {
            return;
        }
        let r = &mut self.rings[ring];
        r.steps = steps.clamp(3, MAX_STEPS);
        r.pulses = pulses.min(r.steps);
        r.rotation = rotation % r.steps;
        fill_euclidean(&mut r.pattern, r.steps, r.pulses, r.rotation);
    }

    pub fn toggle_ring_step(&mut self, ring: usize, step: usize) {
        if ring >= RING_COUNT {
            return;
        }
        let r = &mut self.rings[ring];
        if step < r.steps {
            r.pattern[step] = !r.pattern[step];
            let mut count = 0;
            for i in 0..r.steps {
                if r.pattern[i] {
                    count += 1;
                }
            }
            r.pulses = count;
        }
    }

    pub fn clear_all_patterns(&mut self) {
        for r in &mut self.rings {
            r.pattern.fill(false);
            r.pulses = 0;
        }
    }

    pub fn load_preset(&mut self, preset_id: u8) {
        match preset_id {
            // 0: Polymetric 5/7 Studio Groove
            0 => {
                self.set_ring_euclidean(0, 16, 5, 0);
                self.set_ring_euclidean(1, 12, 3, 2);
                self.set_ring_euclidean(2, 11, 4, 1);
                self.set_ring_euclidean(3, 14, 9, 0);
                self.set_ring_euclidean(4, 9, 3, 1);
            }
            // 1: Driving Euclidean Techno
            1 => {
                self.set_ring_euclidean(0, 16, 4, 0);
                self.set_ring_euclidean(1, 16, 2, 4);
                self.set_ring_euclidean(2, 16, 5, 2);
                self.set_ring_euclidean(3, 16, 11, 1);
                self.set_ring_euclidean(4, 12, 5, 0);
            }
            // 2: Ambient Polyrhythm / IDM
            2 => {
                self.set_ring_euclidean(0, 13, 3, 0);
                self.set_ring_euclidean(1, 17, 4, 3);
                self.set_ring_euclidean(2, 15, 7, 2);
                self.set_ring_euclidean(3, 19, 8, 1);
                self.set_ring_euclidean(4, 7, 3, 0);
            }
            _ => self.clear_all_patterns(),
        }
    }

    pub fn trigger_voice(&mut self, ring: usize, velocity: f32) -> f32 {
        if ring >= RING_COUNT {
            return 0.0;
        }
        let vel = velocity.clamp(0.15, 1.0);
        match ring {
            0 => self.kick.trigger(vel),
            1 => self.snare.trigger(vel),
            2 => self.rim.trigger(vel),
            3 => self.hihat.trigger(vel),
            4 => self.metal.trigger(vel),
            _ => {}
        }
        self.rings[ring].trigger_flash = 1.0;
        // Kick & Snare impart strongest shockwave to AETHER-SWARM
        let shock_weight = match ring {
            0 => 1.0,
            1 => 0.72,
            2 => 0.38,
            3 => 0.22,
            _ => 0.50,
        };
        vel * shock_weight
    }

    #[inline]
    pub fn next_frame(
        &mut self,
        playing: bool,
        beat_delta: f32,
        bpm: f32,
        global_resonator_send: f32,
    ) -> PercAudioOutput {
        let mut triggered_velocities = [0u8; RING_COUNT];
        let mut shockwave_impulse = 0.0_f32;

        let any_solo = self.rings.iter().any(|r| r.solo);
        let groove = self.macros.gravity_groove;
        let mutation = self.macros.mutation;
        let samples_per_step_base = ((60.0 / bpm.max(30.0)) * 0.25 * self.sample_rate) as usize;
        let flash_decay = (-10.0 / self.sample_rate).exp();

        for i in 0..RING_COUNT {
            self.rings[i].trigger_flash *= flash_decay;

            let audible = if any_solo {
                self.rings[i].solo
            } else {
                !self.rings[i].muted
            };

            // Process pending mutation ratchets
            if self.rings[i].ratchet_remaining > 0 {
                if self.rings[i].ratchet_samples_left == 0 {
                    self.rings[i].ratchet_remaining -= 1;
                    self.rings[i].ratchet_samples_left = self.rings[i].ratchet_interval_samples;
                    if audible {
                        let rv = self.rings[i].ratchet_vel;
                        shockwave_impulse += self.trigger_voice(i, rv) * 0.45;
                        triggered_velocities[i] = ((rv * 127.0) as u8).max(20);
                    }
                } else {
                    self.rings[i].ratchet_samples_left -= 1;
                }
            }

            if !playing {
                continue;
            }

            let steps = self.rings[i].steps.max(1);
            // 4 steps per beat at speed_div = 1.0 (16th-note resolution)
            let cycle_delta = (beat_delta * 4.0 * self.rings[i].speed_div) / (steps as f32);
            self.rings[i].raw_phase = (self.rings[i].raw_phase + cycle_delta).fract();

            // GRAVITY GROOVE: sinusoidal micro-timing pull toward beat attractors
            let raw = self.rings[i].raw_phase;
            let warped = (raw - groove * 0.135 * (raw * TAU).sin()).rem_euclid(1.0);
            self.rings[i].warped_phase = warped;

            let cur_step = ((warped * steps as f32) as usize).min(steps - 1);
            if cur_step != self.rings[i].last_step {
                self.rings[i].last_step = cur_step;
                let primary_hit = self.rings[i].pattern[cur_step];

                let mut fire_vel: Option<f32> = None;
                if primary_hit {
                    // Slight gravitational accent near downbeat
                    let accent = if cur_step == 0 { 1.0 } else { 0.84 };
                    fire_vel = Some(accent);

                    // Mutation ratchet chance on primary hit
                    if mutation > 0.02 && self.next_rand_unit() < mutation * 0.34 {
                        let sub = if self.next_rand_unit() < 0.35 { 2 } else { 1 };
                        let interval = (samples_per_step_base / (sub as usize + 1)).max(420);
                        self.rings[i].ratchet_remaining = sub;
                        self.rings[i].ratchet_interval_samples = interval;
                        self.rings[i].ratchet_samples_left = interval;
                        self.rings[i].ratchet_vel = 0.56;
                    }
                } else if mutation > 0.05 && self.next_rand_unit() < mutation * 0.11 {
                    // Mutation ghost note on rest step
                    fire_vel = Some(0.32 + self.next_rand_unit() * 0.24);
                }

                if let Some(vel) = fire_vel {
                    if audible {
                        shockwave_impulse += self.trigger_voice(i, vel);
                        triggered_velocities[i] = ((vel * 127.0).round() as u8).clamp(16, 127);
                    }
                }
            }
        }

        // Synthesize all 5 physical drum voices
        let n0 = self.next_noise();
        let n1 = self.next_noise();
        let n2 = self.next_noise();
        let n3 = self.next_noise();
        let tension = self.macros.tension;

        let s_kick = self.kick.process(
            self.sample_rate,
            self.rings[0].pitch,
            self.rings[0].decay,
            self.rings[0].material,
            tension,
            n0,
        );
        let s_snare = self.snare.process(
            self.sample_rate,
            self.rings[1].pitch,
            self.rings[1].decay,
            self.rings[1].material,
            tension,
            n1,
        );
        let s_rim = self.rim.process(
            self.sample_rate,
            self.rings[2].pitch,
            self.rings[2].decay,
            self.rings[2].material,
            tension,
            n2,
        );
        let s_hat = self.hihat.process(
            self.sample_rate,
            self.rings[3].pitch,
            self.rings[3].decay,
            self.rings[3].material,
            tension,
            n3,
        );
        let s_metal = self.metal.process(
            self.sample_rate,
            self.rings[4].pitch,
            self.rings[4].decay,
            self.rings[4].material,
            tension,
        );

        let voices = [s_kick, s_snare, s_rim, s_hat, s_metal];
        let envs = [
            self.kick.amp_env,
            self.snare.body_env.max(self.snare.wire_env),
            self.rim.amp_env,
            self.hihat.amp_env,
            self.metal.amp_env,
        ];

        let mut dry_l = 0.0_f32;
        let mut dry_r = 0.0_f32;
        let mut resonator_send = 0.0_f32;

        for i in 0..RING_COUNT {
            self.rings[i].envelope = envs[i];
            let audible = if any_solo {
                self.rings[i].solo
            } else {
                !self.rings[i].muted
            };
            if !audible {
                continue;
            }
            let sig = voices[i] * self.rings[i].level * self.macros.level;
            let pan_angle = (self.rings[i].pan * 0.5 + 0.5) * FRAC_PI_2;
            dry_l += sig * pan_angle.cos();
            dry_r += sig * pan_angle.sin();
            resonator_send += sig * self.rings[i].resonator_send * global_resonator_send;
        }

        PercAudioOutput {
            dry_l,
            dry_r,
            resonator_send,
            shockwave_impulse: shockwave_impulse.min(1.5),
            triggered_velocities,
        }
    }

    pub fn fill_telemetry(&self, dst: &mut PercTelemetry) {
        for i in 0..RING_COUNT {
            let r = &self.rings[i];
            dst.rings[i] = RingTelemetry {
                phase: r.warped_phase,
                current_step: if r.last_step == usize::MAX {
                    0
                } else {
                    r.last_step as u8
                },
                steps: r.steps as u8,
                pulses: r.pulses as u8,
                rotation: r.rotation as u8,
                trigger_flash: r.trigger_flash,
                envelope: r.envelope,
                speed_div: r.speed_div,
                muted: r.muted,
                solo: r.solo,
                pattern: r.pattern,
            };
        }
        dst.gravity_groove = self.macros.gravity_groove;
        dst.tension = self.macros.tension;
        dst.mutation = self.macros.mutation;
    }
}
