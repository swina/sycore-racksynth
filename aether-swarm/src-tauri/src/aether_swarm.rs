use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const AGENT_COUNT: usize = 32;
pub const MAX_NOTES: usize = 12;
pub const MAX_LINKS: usize = 64;
pub const SCOPE_LEN: usize = 128;
const PHYSICS_BLOCK: usize = 256;
const COMB_BUF_LEN: usize = 4096;
const COLLISION_DIST: f32 = 0.21;
const REPULSION_DIST: f32 = 0.145;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwarmMacros {
    pub gravity: f32,
    pub temperature: f32,
    pub friction: f32,
    pub collision_fm: f32,
    pub material: f32,
    pub body_mix: f32,
    pub level: f32,
}

impl Default for SwarmMacros {
    fn default() -> Self {
        Self {
            gravity: 0.58,
            temperature: 0.24,
            friction: 0.36,
            collision_fm: 0.54,
            material: 0.72,
            body_mix: 0.48,
            level: 0.80,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTelemetry {
    pub x: f32,
    pub y: f32,
    pub mass: f32,
    pub charge: f32,
    pub fm_energy: f32,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTelemetry {
    pub a: u8,
    pub b: u8,
    pub strength: f32,
}

fn serialize_links_arr<S>(arr: &[LinkTelemetry; MAX_LINKS], s: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    arr.as_slice().serialize(s)
}

fn serialize_scope_arr<S>(arr: &[f32; SCOPE_LEN], s: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    arr.as_slice().serialize(s)
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwarmTelemetry {
    pub agents: [AgentTelemetry; AGENT_COUNT],
    #[serde(serialize_with = "serialize_links_arr")]
    pub links: [LinkTelemetry; MAX_LINKS],
    pub link_count: usize,
    #[serde(serialize_with = "serialize_scope_arr")]
    pub waveform: [f32; SCOPE_LEN],
    pub active_notes: [u8; MAX_NOTES],
    pub active_note_count: usize,
    pub attractor_x: f32,
    pub attractor_y: f32,
    pub gravity: f32,
    pub temperature: f32,
    pub material: f32,
    pub pitch_bend_offset: f32,
    pub drone_hold: bool,
    pub shockwave_energy: f32,
}

impl Default for SwarmTelemetry {
    fn default() -> Self {
        Self {
            agents: [AgentTelemetry::default(); AGENT_COUNT],
            links: [LinkTelemetry::default(); MAX_LINKS],
            link_count: 0,
            waveform: [0.0; SCOPE_LEN],
            active_notes: [0; MAX_NOTES],
            active_note_count: 0,
            attractor_x: 0.0,
            attractor_y: 0.0,
            gravity: 0.58,
            temperature: 0.24,
            material: 0.72,
            pitch_bend_offset: 0.0,
            drone_hold: false,
            shockwave_energy: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct NoteSlot {
    active: bool,
    note: u8,
    velocity: f32,
    held: bool,
}

impl Default for NoteSlot {
    fn default() -> Self {
        Self {
            active: false,
            note: 60,
            velocity: 0.0,
            held: false,
        }
    }
}

#[derive(Clone, Copy)]
struct SwarmAgent {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    mass: f32,
    charge: f32,
    fm_energy: f32,
    base_freq: f32,
    velocity: f32,
    use_triangle: bool,

    carrier_phase: f32,
    mod_phase: f32,

    target_freq: f32,
    target_mod_freq: f32,
    target_fm_index: f32,
    target_gain: f32,
    target_pan: f32,

    smooth_freq: f32,
    smooth_mod_freq: f32,
    smooth_fm_index: f32,
    smooth_gain: f32,
    smooth_pan: f32,
}

struct ResonatorBand {
    ic1eq: f32,
    ic2eq: f32,
    buf: Box<[f32; COMB_BUF_LEN]>,
    write_pos: usize,
    damp_z: f32,
    pan: f32,
    out_gain: f32,
    smooth_freq: f32,
    smooth_q: f32,
    smooth_fb: f32,
    smooth_damp: f32,
}

impl ResonatorBand {
    fn new(pan: f32, out_gain: f32) -> Self {
        Self {
            ic1eq: 0.0,
            ic2eq: 0.0,
            buf: Box::new([0.0; COMB_BUF_LEN]),
            write_pos: 0,
            damp_z: 0.0,
            pan,
            out_gain,
            smooth_freq: 440.0,
            smooth_q: 8.0,
            smooth_fb: 0.4,
            smooth_damp: 4500.0,
        }
    }

    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
        self.damp_z = 0.0;
        self.buf.fill(0.0);
    }

    #[inline]
    fn process(
        &mut self,
        input: f32,
        target_freq: f32,
        target_q: f32,
        target_fb: f32,
        target_damp_hz: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        self.smooth_freq += (target_freq - self.smooth_freq) * 0.0018;
        self.smooth_q += (target_q - self.smooth_q) * 0.0018;
        self.smooth_fb += (target_fb - self.smooth_fb) * 0.0018;
        self.smooth_damp += (target_damp_hz - self.smooth_damp) * 0.0018;

        let freq = self.smooth_freq.clamp(55.0, (sample_rate * 0.42).min(12500.0));
        let q = self.smooth_q.clamp(1.2, 18.0);
        let fb = self.smooth_fb.clamp(0.0, 0.68);

        let delay_samples = (sample_rate / freq).clamp(2.0, (COMB_BUF_LEN - 4) as f32);
        let read_pos = (self.write_pos as f32 - delay_samples).rem_euclid(COMB_BUF_LEN as f32);
        let idx0 = read_pos as usize;
        let idx1 = (idx0 + 1) % COMB_BUF_LEN;
        let frac = read_pos - idx0 as f32;
        let delayed = self.buf[idx0] + (self.buf[idx1] - self.buf[idx0]) * frac;

        let damp_alpha = (TAU * self.smooth_damp.clamp(250.0, 14000.0) / sample_rate).clamp(0.02, 0.92);
        self.damp_z += (delayed - self.damp_z) * damp_alpha;
        if self.damp_z.abs() < 1e-15 {
            self.damp_z = 0.0;
        }

        // Strict < 1.0 round-trip loop gain guarantees decay after Note Off
        let bp_in = input + (self.damp_z * fb).tanh() * 0.92;

        // TPT SVF Bandpass normalized to exact 0 dB resonant peak (k * v1)
        let g = (PI * freq / sample_rate).tan().min(3.5);
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;

        let v3 = bp_in - self.ic2eq;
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

        let bp_out = (k * v1).clamp(-2.5, 2.5);
        self.buf[self.write_pos] = bp_out;
        self.write_pos = (self.write_pos + 1) % COMB_BUF_LEN;

        let mono = (bp_out * 0.74 + self.damp_z * 0.58) * self.out_gain;
        let pan_angle = (self.pan * 0.5 + 0.5) * FRAC_PI_2;
        (mono * pan_angle.cos(), mono * pan_angle.sin())
    }
}

struct MaterialParams {
    ratios: [f32; 3],
    q: f32,
    feedback: f32,
    damp_hz: f32,
    fm_ratio: f32,
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn compute_material_params(morph: f32) -> MaterialParams {
    let m = morph.clamp(0.0, 1.0);
    if m <= 0.5 {
        let t = m * 2.0;
        MaterialParams {
            ratios: [1.0, lerp(2.0, 1.59, t), lerp(3.93, 2.14, t)],
            q: lerp(4.5, 9.0, t),
            feedback: lerp(0.20, 0.44, t),
            damp_hz: lerp(1900.0, 4600.0, t),
            fm_ratio: lerp(1.0, 1.5, t),
        }
    } else {
        let t = (m - 0.5) * 2.0;
        MaterialParams {
            ratios: [1.0, lerp(1.59, 1.50, t), lerp(2.14, 2.76, t)],
            q: lerp(9.0, 15.5, t),
            feedback: lerp(0.44, 0.64, t),
            damp_hz: lerp(4600.0, 11500.0, t),
            fm_ratio: lerp(1.5, 2.76, t),
        }
    }
}

#[inline]
fn midi_to_freq(note: u8) -> f32 {
    440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0)
}

#[inline]
fn fast_triangle(phase: f32) -> f32 {
    let t = phase * 4.0;
    if t < 1.0 {
        t
    } else if t < 3.0 {
        2.0 - t
    } else {
        t - 4.0
    }
}

pub struct AetherSwarmDsp {
    sample_rate: f32,
    macros: SwarmMacros,
    pitch_bend_offset: f32,
    attractor_x: f32,
    attractor_y: f32,
    muted: bool,
    drone_hold: bool,
    sustain_pedal: bool,
    resonator_root_freq: f32,

    notes: [NoteSlot; MAX_NOTES],
    active_note_count: usize,

    agents: [SwarmAgent; AGENT_COUNT],
    links: [LinkTelemetry; MAX_LINKS],
    link_count: usize,
    resonators: [ResonatorBand; 3],

    // Cross-coupling transient accumulators from KINETIC-PERC
    shock_temp_boost: f32,
    shock_grav_boost: f32,
    shockwave_energy: f32,

    physics_counter: usize,
    rng_state: u32,
    smooth_level: f32,
    smooth_body_mix: f32,

    scope_buf: [f32; SCOPE_LEN],
    scope_pos: usize,
    scope_decim: usize,
}

impl AetherSwarmDsp {
    pub fn new(sample_rate: f32) -> Self {
        let mut agents = [SwarmAgent {
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            mass: 1.0,
            charge: 1.0,
            fm_energy: 0.0,
            base_freq: 261.63,
            velocity: 0.0,
            use_triangle: false,
            carrier_phase: 0.0,
            mod_phase: 0.0,
            target_freq: 261.63,
            target_mod_freq: 392.44,
            target_fm_index: 0.0,
            target_gain: 0.0,
            target_pan: 0.0,
            smooth_freq: 261.63,
            smooth_mod_freq: 392.44,
            smooth_fm_index: 0.0,
            smooth_gain: 0.0,
            smooth_pan: 0.0,
        }; AGENT_COUNT];

        for (i, a) in agents.iter_mut().enumerate() {
            let angle = (i as f32 / AGENT_COUNT as f32) * TAU;
            let radius = 0.24 + (i % 4) as f32 * 0.12;
            let x = angle.cos() * radius;
            let y = angle.sin() * radius;
            a.x = x;
            a.y = y;
            a.vx = -angle.sin() * 0.28;
            a.vy = angle.cos() * 0.28;
            a.mass = 0.75 + ((i * 37) % 100) as f32 / 115.0;
            a.charge = if i % 2 == 0 { 1.0 } else { -1.0 };
            a.use_triangle = i % 3 == 0;
            a.carrier_phase = (i as f32) / (AGENT_COUNT as f32);
            a.target_pan = x.clamp(-1.0, 1.0);
            a.smooth_pan = a.target_pan;
        }

        Self {
            sample_rate: sample_rate.max(22050.0),
            macros: SwarmMacros::default(),
            pitch_bend_offset: 0.0,
            attractor_x: 0.0,
            attractor_y: 0.0,
            muted: false,
            drone_hold: false,
            sustain_pedal: false,
            resonator_root_freq: 261.63,
            notes: [NoteSlot::default(); MAX_NOTES],
            active_note_count: 0,
            agents,
            links: [LinkTelemetry::default(); MAX_LINKS],
            link_count: 0,
            resonators: [
                ResonatorBand::new(0.0, 0.58),
                ResonatorBand::new(-0.44, 0.46),
                ResonatorBand::new(0.44, 0.40),
            ],
            shock_temp_boost: 0.0,
            shock_grav_boost: 0.0,
            shockwave_energy: 0.0,
            physics_counter: 0,
            rng_state: 0xA37E_5802,
            smooth_level: 0.80,
            smooth_body_mix: 0.48,
            scope_buf: [0.0; SCOPE_LEN],
            scope_pos: 0,
            scope_decim: 0,
        }
    }

    pub fn active_voice_count(&self) -> u32 {
        let mut count = 0u32;
        for a in &self.agents {
            if a.smooth_gain > 0.0005 {
                count += 1;
            }
        }
        count
    }

    #[inline]
    fn next_rand_bipolar(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        let vel = velocity.clamp(0.15, 1.0);
        let mut existed = false;
        for slot in &mut self.notes {
            if slot.active && slot.note == note {
                slot.velocity = vel;
                slot.held = true;
                existed = true;
                break;
            }
        }
        if !existed {
            if let Some(empty) = self.notes.iter_mut().find(|s| !s.active) {
                *empty = NoteSlot {
                    active: true,
                    note,
                    velocity: vel,
                    held: true,
                };
            } else {
                self.notes[0] = NoteSlot {
                    active: true,
                    note,
                    velocity: vel,
                    held: true,
                };
            }
            self.inject_impulse(0.32 + vel * 0.48);
        }
        self.reassign_agents();
    }

    pub fn note_off(&mut self, note: u8) {
        for slot in &mut self.notes {
            if slot.active && slot.note == note {
                if self.drone_hold || self.sustain_pedal {
                    slot.held = false;
                } else {
                    slot.active = false;
                    slot.held = false;
                }
            }
        }
        self.reassign_agents();
    }

    pub fn set_sustain(&mut self, down: bool) {
        self.sustain_pedal = down;
        if !down && !self.drone_hold {
            self.release_non_held();
        }
    }

    pub fn set_drone_hold(&mut self, enabled: bool, base_note: u8) {
        self.drone_hold = enabled;
        if enabled && self.active_note_count == 0 {
            let chord = [
                (base_note, 0.82_f32),
                (base_note.saturating_add(7).min(120), 0.74_f32),
                (base_note.saturating_add(14).min(124), 0.66_f32),
            ];
            for (idx, (n, v)) in chord.iter().enumerate() {
                self.notes[idx] = NoteSlot {
                    active: true,
                    note: *n,
                    velocity: *v,
                    held: false,
                };
            }
            self.reassign_agents();
            self.inject_impulse(0.55);
        } else if !enabled {
            self.release_non_held();
        }
    }

    pub fn all_notes_off(&mut self) {
        self.drone_hold = false;
        self.sustain_pedal = false;
        for slot in &mut self.notes {
            slot.active = false;
            slot.held = false;
        }
        self.reassign_agents();
        for a in &mut self.agents {
            a.target_gain = 0.0;
            a.smooth_gain = 0.0;
        }
        for res in &mut self.resonators {
            res.reset();
        }
    }

    pub fn set_macros(&mut self, m: SwarmMacros) {
        self.macros = SwarmMacros {
            gravity: m.gravity.clamp(0.0, 1.0),
            temperature: m.temperature.clamp(0.0, 1.0),
            friction: m.friction.clamp(0.0, 1.0),
            collision_fm: m.collision_fm.clamp(0.0, 1.0),
            material: m.material.clamp(0.0, 1.0),
            body_mix: m.body_mix.clamp(0.0, 1.0),
            level: m.level.clamp(0.0, 1.0),
        };
    }

    pub fn set_temperature(&mut self, t: f32) {
        self.macros.temperature = t.clamp(0.0, 1.0);
    }

    pub fn set_material(&mut self, m: f32) {
        self.macros.material = m.clamp(0.0, 1.0);
    }

    pub fn set_pitch_bend(&mut self, offset: f32) {
        self.pitch_bend_offset = offset.clamp(-1.0, 1.0);
    }

    pub fn set_attractor(&mut self, x: f32, y: f32) {
        self.attractor_x = x.clamp(-0.95, 0.95);
        self.attractor_y = y.clamp(-0.95, 0.95);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Physical Cross-Coupling: KINETIC-PERC impact injects a radial shockwave
    /// + transient Temperature / Gravity modulation directly into the 32 agents.
    #[inline]
    pub fn apply_kinetic_shockwave(&mut self, impact_amp: f32, couple_depth: f32) {
        let strength = (impact_amp * couple_depth).clamp(0.0, 1.4);
        if strength < 0.01 {
            return;
        }

        self.shockwave_energy = (self.shockwave_energy + strength * 0.95).min(1.0);
        self.shock_temp_boost = (self.shock_temp_boost + strength * 0.58).min(0.85);
        self.shock_grav_boost = (self.shock_grav_boost + strength * 0.36).min(0.55);

        let ax = self.attractor_x;
        let ay = self.attractor_y;
        for a in &mut self.agents {
            let dx = a.x - ax;
            let dy = a.y - ay;
            let dist = (dx * dx + dy * dy + 0.0025).sqrt();
            let nx = dx / dist;
            let ny = dy / dist;
            let radial = (strength * 1.15) / (0.35 + dist * 1.15) / a.mass;
            a.vx += nx * radial;
            a.vy += ny * radial;
            a.fm_energy = (a.fm_energy + strength * 0.42).min(1.0);
        }
    }

    pub fn inject_impulse(&mut self, strength: f32) {
        let s = strength.clamp(0.1, 1.5);
        for i in 0..AGENT_COUNT {
            let ang = (self.next_rand_bipolar() * 0.5 + 0.5) * TAU;
            let mag = (0.35 + (self.next_rand_bipolar() * 0.5 + 0.5) * 0.65) * s;
            let a = &mut self.agents[i];
            a.vx += ang.cos() * mag;
            a.vy += ang.sin() * mag;
            a.fm_energy = (a.fm_energy + 0.35 * s).min(1.0);
        }
        self.shockwave_energy = (self.shockwave_energy + 0.5 * s).min(1.0);
    }

    fn release_non_held(&mut self) {
        for slot in &mut self.notes {
            if slot.active && !slot.held {
                slot.active = false;
            }
        }
        self.reassign_agents();
    }

    fn reassign_agents(&mut self) {
        let mut active: [(u8, f32); MAX_NOTES] = [(60, 0.0); MAX_NOTES];
        let mut count = 0;
        let mut lowest: u8 = 127;

        for slot in &self.notes {
            if slot.active {
                active[count] = (slot.note, slot.velocity);
                if slot.note < lowest {
                    lowest = slot.note;
                }
                count += 1;
            }
        }

        self.active_note_count = count;
        if count == 0 {
            for a in &mut self.agents {
                a.velocity = 0.0;
                a.target_gain = 0.0;
            }
            return;
        }

        self.resonator_root_freq = midi_to_freq(lowest).clamp(55.0, 880.0);
        for (i, agent) in self.agents.iter_mut().enumerate() {
            let (note, vel) = active[i % count];
            agent.base_freq = midi_to_freq(note);
            agent.velocity = vel;
        }
    }

    fn step_physics(&mut self, dt: f32, beat_phase: f32, sync_quantize: bool) {
        let sync_pulse = if sync_quantize {
            let p = (beat_phase * TAU).cos();
            p * 0.14
        } else {
            0.0
        };

        let eff_gravity = (self.macros.gravity
            + self.pitch_bend_offset * 0.48
            + self.shock_grav_boost
            + sync_pulse)
            .clamp(0.02, 1.35);
        let temp = (self.macros.temperature + self.shock_temp_boost).clamp(0.0, 1.25);
        let fric = self.macros.friction;
        let fm_scale = self.macros.collision_fm;
        let ax = self.attractor_x;
        let ay = self.attractor_y;

        let shock_decay = (-6.5 * dt).exp();
        self.shock_temp_boost *= shock_decay;
        self.shock_grav_boost *= shock_decay;
        self.shockwave_energy *= (-5.2 * dt).exp();

        let damping = (-(0.55 + fric * 6.2) * dt).exp();
        let grav_strength = 0.55 + eff_gravity * 5.8;
        let brownian = temp * 5.4;
        let swirl_strength = 0.25 + (1.0 - eff_gravity.min(1.0)) * 0.55;
        let fm_decay = (-(3.2 + fric * 4.5) * dt).exp();

        self.link_count = 0;
        for a in &mut self.agents {
            a.fm_energy *= fm_decay;
        }

        for i in 0..AGENT_COUNT {
            for j in (i + 1)..AGENT_COUNT {
                let dx = self.agents[j].x - self.agents[i].x;
                let dy = self.agents[j].y - self.agents[i].y;
                let dist = (dx * dx + dy * dy + 0.00018).sqrt();

                if dist < REPULSION_DIST {
                    let rep = ((REPULSION_DIST - dist) / REPULSION_DIST) * 3.8;
                    let nx = dx / dist;
                    let ny = dy / dist;
                    let fx = nx * rep;
                    let fy = ny * rep;
                    let mi = self.agents[i].mass;
                    let mj = self.agents[j].mass;
                    self.agents[i].vx -= (fx / mi) * dt;
                    self.agents[i].vy -= (fy / mi) * dt;
                    self.agents[j].vx += (fx / mj) * dt;
                    self.agents[j].vy += (fy / mj) * dt;
                }

                if dist < COLLISION_DIST {
                    let prox = 1.0 - dist / COLLISION_DIST;
                    let rvx = self.agents[j].vx - self.agents[i].vx;
                    let rvy = self.agents[j].vy - self.agents[i].vy;
                    let rel_speed = (rvx * rvx + rvy * rvy).sqrt();
                    let exchange = prox * (0.35 + rel_speed.min(1.6) * 0.65);

                    self.agents[i].fm_energy = (self.agents[i].fm_energy + exchange * 0.55).min(1.0);
                    self.agents[j].fm_energy = (self.agents[j].fm_energy + exchange * 0.55).min(1.0);

                    let align = 0.35 * dt;
                    let avg_vx = (self.agents[i].vx + self.agents[j].vx) * 0.5;
                    let avg_vy = (self.agents[i].vy + self.agents[j].vy) * 0.5;
                    self.agents[i].vx += (avg_vx - self.agents[i].vx) * align;
                    self.agents[i].vy += (avg_vy - self.agents[i].vy) * align;
                    self.agents[j].vx += (avg_vx - self.agents[j].vx) * align;
                    self.agents[j].vy += (avg_vy - self.agents[j].vy) * align;

                    if self.link_count < MAX_LINKS {
                        self.links[self.link_count] = LinkTelemetry {
                            a: i as u8,
                            b: j as u8,
                            strength: prox,
                        };
                        self.link_count += 1;
                    }
                }
            }
        }

        let mat = compute_material_params(self.macros.material);
        let active_count = self.active_note_count;
        let is_muted = self.muted;
        let voice_scale = if active_count > 0 {
            1.0 / (AGENT_COUNT as f32 * 0.62).sqrt()
        } else {
            0.0
        };

        for i in 0..AGENT_COUNT {
            let jitter_x = self.next_rand_bipolar() * 0.5 * brownian;
            let jitter_y = self.next_rand_bipolar() * 0.5 * brownian;

            let a = &mut self.agents[i];
            let to_ax = ax - a.x;
            let to_ay = ay - a.y;
            let dist_a = (to_ax * to_ax + to_ay * to_ay + 0.0004).sqrt();

            let pull = grav_strength * dist_a / a.mass;
            let tangent_x = (-to_ay / dist_a) * swirl_strength * a.charge * 0.32;
            let tangent_y = (to_ax / dist_a) * swirl_strength * a.charge * 0.32;

            a.vx += (to_ax * pull + tangent_x + jitter_x) * dt;
            a.vy += (to_ay * pull + tangent_y + jitter_y) * dt;
            a.vx *= damping;
            a.vy *= damping;

            let speed = (a.vx * a.vx + a.vy * a.vy).sqrt();
            if speed > 2.4 {
                let s = 2.4 / speed;
                a.vx *= s;
                a.vy *= s;
            }

            a.x += a.vx * dt;
            a.y += a.vy * dt;

            if a.x > 0.96 {
                a.x = 0.96;
                a.vx *= -0.72;
            } else if a.x < -0.96 {
                a.x = -0.96;
                a.vx *= -0.72;
            }
            if a.y > 0.96 {
                a.y = 0.96;
                a.vy *= -0.72;
            } else if a.y < -0.96 {
                a.y = -0.96;
                a.vy *= -0.72;
            }

            let focus_factor = (1.15 - eff_gravity * 0.85).max(0.12);
            let detune_cents = (dist_a * 26.0 * a.charge * focus_factor)
                + (a.vy * 38.0 * (0.4 + temp * 1.4));
            let target_freq = (a.base_freq * 2.0_f32.powf(detune_cents / 1200.0)).clamp(24.0, 14000.0);

            let mod_ratio = mat.fm_ratio * (0.985 + (a.mass - 1.0) * 0.06);
            let target_mod_freq = (target_freq * mod_ratio).clamp(20.0, 18000.0);

            let target_fm_index =
                target_freq * fm_scale * (a.fm_energy * 2.4 + speed * temp * 0.18);

            let proximity_weight = 0.62 + 0.38 * (-dist_a * 1.35).exp();
            let kinetic_boost = 1.0 + (speed * 0.28 + a.fm_energy * 0.25).min(0.45);
            let target_gain = if active_count > 0 && !is_muted {
                (a.velocity * voice_scale * proximity_weight * kinetic_boost).clamp(0.0, 0.34)
            } else {
                0.0
            };

            a.target_freq = target_freq;
            a.target_mod_freq = target_mod_freq;
            a.target_fm_index = target_fm_index;
            a.target_gain = target_gain;
            a.target_pan = a.x.clamp(-1.0, 1.0);
        }
    }

    /// Processes one stereo frame of AETHER-SWARM, coupling external `drum_resonator_exciter`
    /// directly into the 3-band parallel Acoustic Body Resonator (Wood -> Membrane -> Glass/Metal).
    #[inline]
    pub fn next_frame_coupled(
        &mut self,
        drum_resonator_exciter: f32,
        beat_phase: f32,
        sync_quantize: bool,
    ) -> (f32, f32) {
        if self.physics_counter == 0 {
            let dt = PHYSICS_BLOCK as f32 / self.sample_rate;
            self.step_physics(dt, beat_phase, sync_quantize);
        }
        self.physics_counter = (self.physics_counter + 1) % PHYSICS_BLOCK;

        let inv_sr = 1.0 / self.sample_rate;
        let fric = self.macros.friction;
        let attack_alpha = 1.0 - (-1.0 / ((0.020 + (1.0 - fric) * 0.045) * self.sample_rate)).exp();
        let release_alpha = 1.0 - (-1.0 / ((0.050 + (1.0 - fric) * 0.350) * self.sample_rate)).exp();
        let param_alpha = 1.0 - (-1.0 / (0.024 * self.sample_rate)).exp();

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;

        for a in &mut self.agents {
            let g_alpha = if a.target_gain > a.smooth_gain {
                attack_alpha
            } else {
                release_alpha
            };
            a.smooth_gain += (a.target_gain - a.smooth_gain) * g_alpha;

            if a.smooth_gain < 0.00005 && a.target_gain == 0.0 {
                a.smooth_gain = 0.0;
                continue;
            }

            a.smooth_freq += (a.target_freq - a.smooth_freq) * param_alpha;
            a.smooth_mod_freq += (a.target_mod_freq - a.smooth_mod_freq) * param_alpha;
            a.smooth_fm_index += (a.target_fm_index - a.smooth_fm_index) * param_alpha;
            a.smooth_pan += (a.target_pan - a.smooth_pan) * param_alpha;

            a.mod_phase = (a.mod_phase + a.smooth_mod_freq * inv_sr).fract();
            let mod_sample = (a.mod_phase * TAU).sin();

            let inst_freq = (a.smooth_freq + mod_sample * a.smooth_fm_index).clamp(16.0, 18000.0);
            a.carrier_phase = (a.carrier_phase + inst_freq * inv_sr).fract();

            let carrier_sample = if a.use_triangle {
                fast_triangle(a.carrier_phase)
            } else {
                (a.carrier_phase * TAU).sin()
            };

            let voice_out = carrier_sample * a.smooth_gain;
            let pan_angle = (a.smooth_pan * 0.5 + 0.5) * FRAC_PI_2;
            sum_l += voice_out * pan_angle.cos();
            sum_r += voice_out * pan_angle.sin();
        }

        let norm_shaper = 1.0 / 1.85_f32.tanh();
        let shaped_l = (sum_l * 1.65).tanh() * norm_shaper;
        let shaped_r = (sum_r * 1.65).tanh() * norm_shaper;

        // Route both swarm bus and KINETIC-PERC send into the shared 3-band Acoustic Body
        let mono_exciter = (shaped_l + shaped_r) * 0.5 + drum_resonator_exciter;

        let mat = compute_material_params(self.macros.material);
        let mut wet_l = 0.0_f32;
        let mut wet_r = 0.0_f32;

        for b in 0..3 {
            let target_f = (self.resonator_root_freq * mat.ratios[b]).clamp(60.0, 12500.0);
            let (bl, br) = self.resonators[b].process(
                mono_exciter,
                target_f,
                mat.q,
                mat.feedback,
                mat.damp_hz,
                self.sample_rate,
            );
            wet_l += bl;
            wet_r += br;
        }

        self.smooth_body_mix += (self.macros.body_mix - self.smooth_body_mix) * 0.002;
        self.smooth_level += (self.macros.level - self.smooth_level) * 0.002;

        let dry = 1.0 - self.smooth_body_mix * 0.42;
        // Even if swarm level is low, drum resonator wet send remains audible when drums send into body
        let swarm_wet = self.smooth_body_mix * 0.94;
        let drum_body_floor = if drum_resonator_exciter.abs() > 0.0001 {
            0.35_f32
        } else {
            0.0
        };
        let eff_wet = swarm_wet.max(drum_body_floor);

        let out_l = (shaped_l * dry * self.smooth_level) + (wet_l * eff_wet * self.smooth_level.max(0.55));
        let out_r = (shaped_r * dry * self.smooth_level) + (wet_r * eff_wet * self.smooth_level.max(0.55));

        self.scope_decim += 1;
        if self.scope_decim >= 4 {
            self.scope_decim = 0;
            self.scope_buf[self.scope_pos] = (out_l + out_r) * 0.5;
            self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
        }

        (out_l, out_r)
    }

    pub fn fill_telemetry(&self, dst: &mut SwarmTelemetry) {
        for (i, a) in self.agents.iter().enumerate() {
            dst.agents[i] = AgentTelemetry {
                x: a.x,
                y: a.y,
                mass: a.mass,
                charge: a.charge,
                fm_energy: a.fm_energy,
            };
        }

        dst.link_count = self.link_count;
        for i in 0..self.link_count {
            dst.links[i] = self.links[i];
        }

        for i in 0..SCOPE_LEN {
            let idx = (self.scope_pos + i) % SCOPE_LEN;
            dst.waveform[i] = self.scope_buf[idx];
        }

        let mut note_idx = 0;
        for slot in &self.notes {
            if slot.active && note_idx < MAX_NOTES {
                dst.active_notes[note_idx] = slot.note;
                note_idx += 1;
            }
        }
        dst.active_note_count = note_idx;

        dst.attractor_x = self.attractor_x;
        dst.attractor_y = self.attractor_y;
        dst.gravity = self.macros.gravity;
        dst.temperature = self.macros.temperature;
        dst.material = self.macros.material;
        dst.pitch_bend_offset = self.pitch_bend_offset;
        dst.drone_hold = self.drone_hold;
        dst.shockwave_energy = self.shockwave_energy;
    }
}
