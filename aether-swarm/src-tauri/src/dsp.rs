use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const AGENT_COUNT: usize = 32;
const MAX_NOTES: usize = 12;
const MAX_LINKS: usize = 96;
const SCOPE_LEN: usize = 128;
const PHYSICS_BLOCK: usize = 256;
const COMB_BUF_LEN: usize = 4096;
const COLLISION_DIST: f32 = 0.21;
const REPULSION_DIST: f32 = 0.145;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwarmMacros {
    pub gravity: f32,
    pub temperature: f32,
    pub friction: f32,
    pub collision_fm: f32,
    pub material: f32,
    pub body_mix: f32,
    pub master_gain: f32,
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
            master_gain: 0.76,
        }
    }
}

#[derive(Debug, Clone)]
pub enum SwarmCommand {
    NoteOn { note: u8, velocity: f32 },
    NoteOff { note: u8 },
    SetSustain(bool),
    SetDroneHold { enabled: bool, base_note: u8 },
    AllNotesOff,
    SetMacros(SwarmMacros),
    SetTemperature(f32),
    SetMaterial(f32),
    SetPitchBend(f32),
    SetAttractor { x: f32, y: f32 },
    InjectImpulse(f32),
    SetMuted(bool),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSnapshot {
    pub x: f32,
    pub y: f32,
    pub mass: f32,
    pub charge: f32,
    pub fm_energy: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSnapshot {
    pub a: u8,
    pub b: u8,
    pub strength: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwarmSnapshot {
    pub agents: Vec<AgentSnapshot>,
    pub links: Vec<LinkSnapshot>,
    pub waveform: Vec<f32>,
    pub active_notes: Vec<u8>,
    pub attractor_x: f32,
    pub attractor_y: f32,
    pub gravity: f32,
    pub temperature: f32,
    pub material: f32,
    pub pitch_bend_offset: f32,
    pub drone_hold: bool,
}

impl Default for SwarmSnapshot {
    fn default() -> Self {
        Self {
            agents: Vec::with_capacity(AGENT_COUNT),
            links: Vec::with_capacity(MAX_LINKS),
            waveform: vec![0.0; SCOPE_LEN],
            active_notes: Vec::with_capacity(MAX_NOTES),
            attractor_x: 0.0,
            attractor_y: 0.0,
            gravity: 0.58,
            temperature: 0.24,
            material: 0.72,
            pitch_bend_offset: 0.0,
            drone_hold: false,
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
    // 2-pole State Variable Bandpass Filter
    ic1eq: f32,
    ic2eq: f32,
    // Comb delay line with 1-pole low-pass damping
    buf: Vec<f32>,
    write_pos: usize,
    damp_z: f32,
    pan: f32,
    out_gain: f32,
    // Smoothed band parameters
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
            buf: vec![0.0; COMB_BUF_LEN],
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

        // Read fractional delay tap from comb line
        let delay_samples = (sample_rate / freq).clamp(2.0, (COMB_BUF_LEN - 4) as f32);
        let read_pos = (self.write_pos as f32 - delay_samples).rem_euclid(COMB_BUF_LEN as f32);
        let idx0 = read_pos as usize;
        let idx1 = (idx0 + 1) % COMB_BUF_LEN;
        let frac = read_pos - idx0 as f32;
        let delayed = self.buf[idx0] + (self.buf[idx1] - self.buf[idx0]) * frac;

        // 1-pole low-pass damping inside feedback loop
        let damp_alpha = (TAU * self.smooth_damp.clamp(250.0, 14000.0) / sample_rate).clamp(0.02, 0.92);
        self.damp_z += (delayed - self.damp_z) * damp_alpha;
        if self.damp_z.abs() < 1e-15 {
            self.damp_z = 0.0;
        }

        // Soft-saturated feedback injection into SVF Bandpass (strictly < 1.0 loop gain)
        let bp_in = input + (self.damp_z * fb).tanh() * 0.92;

        // TPT SVF Bandpass: peak gain of v1 at resonance is Q (= 1/k),
        // so k * v1 provides exact 0 dB unit-peak gain and guarantees stability.
        let g = (std::f32::consts::PI * freq / sample_rate).tan().min(3.5);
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

        let mono = (bp_out * 0.72 + self.damp_z * 0.58) * self.out_gain;
        let pan_angle = (self.pan * 0.5 + 0.5) * std::f32::consts::FRAC_PI_2;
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
    // phase in [0, 1) -> triangle in [-1, 1]
    let t = phase * 4.0;
    if t < 1.0 {
        t
    } else if t < 3.0 {
        2.0 - t
    } else {
        t - 4.0
    }
}

pub struct SwarmDsp {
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

    agents: Vec<SwarmAgent>,
    links: Vec<LinkSnapshot>,
    resonators: [ResonatorBand; 3],

    physics_counter: usize,
    rng_state: u32,
    smooth_master: f32,
    smooth_body_mix: f32,

    scope_buf: [f32; SCOPE_LEN],
    scope_pos: usize,
    scope_decim: usize,
}

impl SwarmDsp {
    pub fn new(sample_rate: f32) -> Self {
        let mut agents = Vec::with_capacity(AGENT_COUNT);
        for i in 0..AGENT_COUNT {
            let angle = (i as f32 / AGENT_COUNT as f32) * TAU;
            let radius = 0.24 + (i % 4) as f32 * 0.12;
            let x = angle.cos() * radius;
            let y = angle.sin() * radius;
            agents.push(SwarmAgent {
                x,
                y,
                vx: -angle.sin() * 0.28,
                vy: angle.cos() * 0.28,
                mass: 0.75 + ((i * 37) % 100) as f32 / 115.0,
                charge: if i % 2 == 0 { 1.0 } else { -1.0 },
                fm_energy: 0.0,
                base_freq: 261.63,
                velocity: 0.0,
                use_triangle: i % 3 == 0,
                carrier_phase: (i as f32) / (AGENT_COUNT as f32),
                mod_phase: 0.0,
                target_freq: 261.63,
                target_mod_freq: 392.44,
                target_fm_index: 0.0,
                target_gain: 0.0,
                target_pan: x.clamp(-1.0, 1.0),
                smooth_freq: 261.63,
                smooth_mod_freq: 392.44,
                smooth_fm_index: 0.0,
                smooth_gain: 0.0,
                smooth_pan: x.clamp(-1.0, 1.0),
            });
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
            links: Vec::with_capacity(MAX_LINKS),
            resonators: [
                ResonatorBand::new(0.0, 0.56),
                ResonatorBand::new(-0.44, 0.45),
                ResonatorBand::new(0.44, 0.38),
            ],
            physics_counter: 0,
            rng_state: 0xA37E_5802,
            smooth_master: 0.76,
            smooth_body_mix: 0.48,
            scope_buf: [0.0; SCOPE_LEN],
            scope_pos: 0,
            scope_decim: 0,
        }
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

    pub fn handle_command(&mut self, cmd: SwarmCommand) {
        match cmd {
            SwarmCommand::NoteOn { note, velocity } => {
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
                        // Replace oldest slot (slot 0)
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
            SwarmCommand::NoteOff { note } => {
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
            SwarmCommand::SetSustain(down) => {
                self.sustain_pedal = down;
                if !down && !self.drone_hold {
                    self.release_non_held();
                }
            }
            SwarmCommand::SetDroneHold { enabled, base_note } => {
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
            SwarmCommand::AllNotesOff => {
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
            SwarmCommand::SetMacros(m) => {
                self.macros = SwarmMacros {
                    gravity: m.gravity.clamp(0.0, 1.0),
                    temperature: m.temperature.clamp(0.0, 1.0),
                    friction: m.friction.clamp(0.0, 1.0),
                    collision_fm: m.collision_fm.clamp(0.0, 1.0),
                    material: m.material.clamp(0.0, 1.0),
                    body_mix: m.body_mix.clamp(0.0, 1.0),
                    master_gain: m.master_gain.clamp(0.0, 1.0),
                };
            }
            SwarmCommand::SetTemperature(t) => {
                self.macros.temperature = t.clamp(0.0, 1.0);
            }
            SwarmCommand::SetMaterial(m) => {
                self.macros.material = m.clamp(0.0, 1.0);
            }
            SwarmCommand::SetPitchBend(offset) => {
                self.pitch_bend_offset = offset.clamp(-1.0, 1.0);
            }
            SwarmCommand::SetAttractor { x, y } => {
                self.attractor_x = x.clamp(-0.95, 0.95);
                self.attractor_y = y.clamp(-0.95, 0.95);
            }
            SwarmCommand::InjectImpulse(strength) => {
                self.inject_impulse(strength.clamp(0.1, 1.5));
            }
            SwarmCommand::SetMuted(muted) => {
                self.muted = muted;
            }
        }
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

    fn inject_impulse(&mut self, strength: f32) {
        for i in 0..AGENT_COUNT {
            let ang = (self.next_rand_bipolar() * 0.5 + 0.5) * TAU;
            let mag = (0.35 + (self.next_rand_bipolar() * 0.5 + 0.5) * 0.65) * strength;
            let a = &mut self.agents[i];
            a.vx += ang.cos() * mag;
            a.vy += ang.sin() * mag;
            a.fm_energy = (a.fm_energy + 0.35 * strength).min(1.0);
        }
    }

    fn step_physics(&mut self, dt: f32) {
        let eff_gravity = (self.macros.gravity + self.pitch_bend_offset * 0.48).clamp(0.02, 1.25);
        let temp = self.macros.temperature;
        let fric = self.macros.friction;
        let fm_scale = self.macros.collision_fm;
        let ax = self.attractor_x;
        let ay = self.attractor_y;

        let damping = (-(0.55 + fric * 6.2) * dt).exp();
        let grav_strength = 0.55 + eff_gravity * 5.8;
        let brownian = temp * 5.4;
        let swirl_strength = 0.25 + (1.0 - eff_gravity) * 0.55;
        let fm_decay = (-(3.2 + fric * 4.5) * dt).exp();

        self.links.clear();
        for a in &mut self.agents {
            a.fm_energy *= fm_decay;
        }

        // Pairwise repulsion, Boids alignment, and collision FM energy transfer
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

                    if self.links.len() < MAX_LINKS {
                        self.links.push(LinkSnapshot {
                            a: i as u8,
                            b: j as u8,
                            strength: prox,
                        });
                    }
                }
            }
        }

        let mat = compute_material_params(self.macros.material);
        let active_count = self.active_note_count;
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

            // Couple physical state to micro-voice DSP targets
            let focus_factor = 1.15 - eff_gravity * 0.85;
            let detune_cents = (dist_a * 26.0 * a.charge * focus_factor)
                + (a.vy * 38.0 * (0.4 + temp * 1.4));
            let target_freq = (a.base_freq * 2.0_f32.powf(detune_cents / 1200.0)).clamp(24.0, 14000.0);

            let mod_ratio = mat.fm_ratio * (0.985 + (a.mass - 1.0) * 0.06);
            let target_mod_freq = (target_freq * mod_ratio).clamp(20.0, 18000.0);

            let target_fm_index =
                target_freq * fm_scale * (a.fm_energy * 2.4 + speed * temp * 0.18);

            let proximity_weight = 0.62 + 0.38 * (-dist_a * 1.35).exp();
            let kinetic_boost = 1.0 + (speed * 0.28 + a.fm_energy * 0.25).min(0.45);
            let target_gain = if active_count > 0 && !self.muted {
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

    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        if self.physics_counter == 0 {
            let dt = PHYSICS_BLOCK as f32 / self.sample_rate;
            self.step_physics(dt);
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

            // 2-Operator FM micro-voice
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
            let pan_angle = (a.smooth_pan * 0.5 + 0.5) * std::f32::consts::FRAC_PI_2;
            sum_l += voice_out * pan_angle.cos();
            sum_r += voice_out * pan_angle.sin();
        }

        // Gentle organic waveshaping on swarm bus
        let norm_shaper = 1.0 / 1.85_f32.tanh();
        let shaped_l = (sum_l * 1.65).tanh() * norm_shaper;
        let shaped_r = (sum_r * 1.65).tanh() * norm_shaper;
        let mono_exciter = (shaped_l + shaped_r) * 0.5;

        // 3-Band Parallel Acoustic Body Resonator (Wood -> Membrane -> Glass/Metal)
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
        self.smooth_master += (self.macros.master_gain - self.smooth_master) * 0.002;

        let dry = 1.0 - self.smooth_body_mix * 0.42;
        let wet = self.smooth_body_mix * 0.92;
        let master = self.smooth_master * 1.18;

        let out_l = ((shaped_l * dry + wet_l * wet) * master).tanh() * 0.94;
        let out_r = ((shaped_r * dry + wet_r * wet) * master).tanh() * 0.94;

        // Decimated oscilloscope capture (~12 kHz effective window)
        self.scope_decim += 1;
        if self.scope_decim >= 4 {
            self.scope_decim = 0;
            self.scope_buf[self.scope_pos] = (out_l + out_r) * 0.5;
            self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
        }

        (out_l, out_r)
    }

    pub fn copy_snapshot(&self, dst: &mut SwarmSnapshot) {
        dst.agents.clear();
        for a in &self.agents {
            dst.agents.push(AgentSnapshot {
                x: a.x,
                y: a.y,
                mass: a.mass,
                charge: a.charge,
                fm_energy: a.fm_energy,
            });
        }

        dst.links.clear();
        dst.links.extend_from_slice(&self.links);

        dst.waveform.clear();
        for i in 0..SCOPE_LEN {
            let idx = (self.scope_pos + i) % SCOPE_LEN;
            dst.waveform.push(self.scope_buf[idx]);
        }

        dst.active_notes.clear();
        for slot in &self.notes {
            if slot.active {
                dst.active_notes.push(slot.note);
            }
        }

        dst.attractor_x = self.attractor_x;
        dst.attractor_y = self.attractor_y;
        dst.gravity = self.macros.gravity;
        dst.temperature = self.macros.temperature;
        dst.material = self.macros.material;
        dst.pitch_bend_offset = self.pitch_bend_offset;
        dst.drone_hold = self.drone_hold;
    }
}
