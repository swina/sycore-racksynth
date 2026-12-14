use crate::modulation_matrix::{
    evaluate_mod_matrix, EnvParams, LfoParams, LfoState, ModInputs, ModMatrixSlot, NUM_MACROS,
};
use crate::voice_engine::{
    ChannelMix, ChannelProgram, ChannelRuntime, InsertFxSlot, InsertFxType, PresetFxConfig,
    SampleBuffer, SynthConfig, VoicePool, MAX_VOICES, NUM_CHANNELS, NUM_STEREO_BUSES,
};
use crate::zplane_filter::ZPlaneParams;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, HostId, SampleFormat, SampleRate, Stream, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicI32, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

// ==================== SHARED LOCK-FREE TELEMETRY & MIDI MAP ====================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MidiLogEntry {
    pub seq: u64,
    pub channel: u8,
    pub msg_type: String,
    pub raw_hex: String,
    pub detail: String,
}

pub struct SharedTelemetry {
    pub cpu_tenths: AtomicU32,
    pub active_voices: AtomicU32,
    pub bpm_hundredths: AtomicU32,
    pub active_hw_channels: AtomicU16,
    pub ch_peaks: [AtomicU32; NUM_CHANNELS],
    pub ch_activity: [AtomicU32; NUM_CHANNELS],
    pub ch_preset_idx: [AtomicU32; NUM_CHANNELS],
    pub pc_revision: AtomicU64,
    pub bus_peaks_l: [AtomicU32; NUM_STEREO_BUSES],
    pub bus_peaks_r: [AtomicU32; NUM_STEREO_BUSES],
    pub macro_values: [AtomicU32; NUM_MACROS],
    pub macro_activity: [AtomicU32; NUM_MACROS],
    pub macro_ccs: [AtomicU8; NUM_MACROS],
    pub learn_armed_macro: AtomicI32,
    pub midi_seq: AtomicU64,
    pub midi_log: Mutex<VecDeque<MidiLogEntry>>,
}

impl SharedTelemetry {
    pub fn new() -> Self {
        Self {
            cpu_tenths: AtomicU32::new(0),
            active_voices: AtomicU32::new(0),
            bpm_hundredths: AtomicU32::new(12000),
            active_hw_channels: AtomicU16::new(2),
            ch_peaks: std::array::from_fn(|_| AtomicU32::new(0)),
            ch_activity: std::array::from_fn(|_| AtomicU32::new(0)),
            ch_preset_idx: std::array::from_fn(|i| AtomicU32::new(i as u32)),
            pc_revision: AtomicU64::new(0),
            bus_peaks_l: std::array::from_fn(|_| AtomicU32::new(0)),
            bus_peaks_r: std::array::from_fn(|_| AtomicU32::new(0)),
            macro_values: std::array::from_fn(|_| AtomicU32::new(0)),
            macro_activity: std::array::from_fn(|_| AtomicU32::new(0)),
            macro_ccs: std::array::from_fn(|i| AtomicU8::new(20 + (i as u8))),
            learn_armed_macro: AtomicI32::new(-1),
            midi_seq: AtomicU64::new(0),
            midi_log: Mutex::new(VecDeque::with_capacity(64)),
        }
    }

    pub fn push_midi_log(&self, channel: u8, msg_type: &str, raw_hex: String, detail: String) {
        let seq = self.midi_seq.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut q) = self.midi_log.lock() {
            if q.len() >= 128 {
                q.pop_front();
            }
            q.push_back(MidiLogEntry {
                seq,
                channel,
                msg_type: msg_type.to_string(),
                raw_hex,
                detail,
            });
        }
    }

    pub fn snapshot(&self) -> TelemetryFrame {
        let mut channel_peaks = [0.0f32; NUM_CHANNELS];
        let mut channel_activity = [0.0f32; NUM_CHANNELS];
        let mut channel_preset_indices = [0u32; NUM_CHANNELS];
        for i in 0..NUM_CHANNELS {
            channel_peaks[i] = (self.ch_peaks[i].load(Ordering::Relaxed) as f32) / 10000.0;
            let act = self.ch_activity[i].load(Ordering::Relaxed);
            channel_activity[i] = (act as f32) / 10000.0;
            if act > 0 {
                self.ch_activity[i].store(act.saturating_sub(1400), Ordering::Relaxed);
            }
            channel_preset_indices[i] = self.ch_preset_idx[i].load(Ordering::Relaxed);
        }
        let mut bus_peaks_l = [0.0f32; NUM_STEREO_BUSES];
        let mut bus_peaks_r = [0.0f32; NUM_STEREO_BUSES];
        for b in 0..NUM_STEREO_BUSES {
            bus_peaks_l[b] = (self.bus_peaks_l[b].load(Ordering::Relaxed) as f32) / 10000.0;
            bus_peaks_r[b] = (self.bus_peaks_r[b].load(Ordering::Relaxed) as f32) / 10000.0;
        }
        let mut macro_values = [0.0f32; NUM_MACROS];
        let mut macro_activity = [0.0f32; NUM_MACROS];
        let mut macro_ccs = [0u8; NUM_MACROS];
        for m in 0..NUM_MACROS {
            macro_values[m] = (self.macro_values[m].load(Ordering::Relaxed) as f32) / 10000.0;
            let ma = self.macro_activity[m].load(Ordering::Relaxed);
            macro_activity[m] = (ma as f32) / 10000.0;
            if ma > 0 {
                self.macro_activity[m].store(ma.saturating_sub(1500), Ordering::Relaxed);
            }
            macro_ccs[m] = self.macro_ccs[m].load(Ordering::Relaxed);
        }
        let midi_events = if let Ok(mut q) = self.midi_log.lock() {
            q.drain(..).collect()
        } else {
            Vec::new()
        };
        let armed = self.learn_armed_macro.load(Ordering::Relaxed);
        TelemetryFrame {
            cpu_percent: (self.cpu_tenths.load(Ordering::Relaxed) as f32) / 10.0,
            active_voices: self.active_voices.load(Ordering::Relaxed),
            max_voices: MAX_VOICES as u32,
            bpm: (self.bpm_hundredths.load(Ordering::Relaxed) as f32) / 100.0,
            active_channels: self.active_hw_channels.load(Ordering::Relaxed),
            channel_peaks,
            channel_activity,
            channel_preset_indices,
            pc_revision: self.pc_revision.load(Ordering::Relaxed),
            bus_peaks_l,
            bus_peaks_r,
            macro_values,
            macro_activity,
            macro_ccs,
            learn_armed_macro: if (0..NUM_MACROS as i32).contains(&armed) {
                Some(armed as u8)
            } else {
                None
            },
            midi_events,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryFrame {
    pub cpu_percent: f32,
    pub active_voices: u32,
    pub max_voices: u32,
    pub bpm: f32,
    pub active_channels: u16,
    pub channel_peaks: [f32; NUM_CHANNELS],
    pub channel_activity: [f32; NUM_CHANNELS],
    pub channel_preset_indices: [u32; NUM_CHANNELS],
    pub pc_revision: u64,
    pub bus_peaks_l: [f32; NUM_STEREO_BUSES],
    pub bus_peaks_r: [f32; NUM_STEREO_BUSES],
    pub macro_values: [f32; NUM_MACROS],
    pub macro_activity: [f32; NUM_MACROS],
    pub macro_ccs: [u8; NUM_MACROS],
    pub learn_armed_macro: Option<u8>,
    pub midi_events: Vec<MidiLogEntry>,
}

// ==================== MULTI-BUS & AUX FX CONFIG ====================

fn default_master_gain() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusMatrixConfig {
    #[serde(default = "default_master_gain")]
    pub master_gain: f32,
    pub bus_gains: [f32; NUM_STEREO_BUSES],
    pub bus_mutes: [bool; NUM_STEREO_BUSES],
    /// When true, buses exceeding physical device channel count downmix safely into MAIN 1/2.
    pub downmix_to_main: bool,
    /// Aux FX A (Stereo Chorus + Ping-Pong Delay) return stereo bus index (0..7)
    pub aux_a_return_bus: usize,
    pub aux_a_level: f32,
    pub aux_a_time_ms: f32,
    pub aux_a_feedback: f32,
    pub aux_a_chorus_depth: f32,
    /// Aux FX B (Algorithmic Stereo Reverb) return stereo bus index (0..7)
    pub aux_b_return_bus: usize,
    pub aux_b_level: f32,
    pub aux_b_size: f32,
    pub aux_b_damp: f32,
}

impl Default for BusMatrixConfig {
    fn default() -> Self {
        Self {
            master_gain: 1.0,
            bus_gains: [0.92; NUM_STEREO_BUSES],
            bus_mutes: [false; NUM_STEREO_BUSES],
            downmix_to_main: true,
            aux_a_return_bus: 0,
            aux_a_level: 0.72,
            aux_a_time_ms: 340.0,
            aux_a_feedback: 0.36,
            aux_a_chorus_depth: 0.32,
            aux_b_return_bus: 0,
            aux_b_level: 0.78,
            aux_b_size: 0.74,
            aux_b_damp: 0.36,
        }
    }
}

// ==================== LOCK-FREE AUDIO COMMANDS ====================

#[derive(Debug)]
pub enum AudioCommand {
    NoteOn { channel: usize, note: u8, velocity: u8 },
    NoteOff { channel: usize, note: u8 },
    PitchBend { channel: usize, value: f32 },
    ModWheel { channel: usize, value: f32 },
    Aftertouch { channel: usize, value: f32 },
    Sustain { channel: usize, held: bool },
    AllNotesOff { channel: usize },
    Panic,
    SetBpm(f32),
    SetMacroValue { index: usize, value: f32 },
    SetChannelProgram { channel: usize, program: Box<ChannelProgram> },
    SetChannelMix { channel: usize, mix: ChannelMix },
    SetChannelFilter { channel: usize, filter: ZPlaneParams },
    SetChannelSynth { channel: usize, synth: SynthConfig },
    SetChannelEnv { channel: usize, env_idx: u8, env: EnvParams },
    SetChannelLfo { channel: usize, lfo_idx: u8, lfo: LfoParams },
    SetChannelModSlot { channel: usize, slot_idx: usize, slot: ModMatrixSlot },
    SetChannelFx { channel: usize, fx: PresetFxConfig },
    SetBusConfig(BusMatrixConfig),
}

// ==================== PRE-ALLOCATED AUX FX PROCESSORS ====================

/// FX A: Stereo Modulated Chorus + Ping-Pong Delay (zero RT allocations).
struct AuxDelayChorus {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    lfo_phase: f32,
    sample_rate: f32,
}

impl AuxDelayChorus {
    fn new(sample_rate: f32) -> Self {
        let max_samples = ((sample_rate * 1.5) as usize).max(4096);
        Self {
            buf_l: vec![0.0; max_samples],
            buf_r: vec![0.0; max_samples],
            write_pos: 0,
            lfo_phase: 0.0,
            sample_rate,
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32, cfg: &BusMatrixConfig) -> (f32, f32) {
        let len = self.buf_l.len();
        self.lfo_phase = (self.lfo_phase + 0.65 / self.sample_rate).fract();
        let mod_s = (self.lfo_phase * std::f32::consts::TAU).sin()
            * cfg.aux_a_chorus_depth.clamp(0.0, 1.0)
            * (self.sample_rate * 0.0035);

        let delay_l = ((cfg.aux_a_time_ms.clamp(25.0, 1300.0) * 0.001 * self.sample_rate) + mod_s)
            .clamp(16.0, (len - 4) as f32);
        let delay_r = ((cfg.aux_a_time_ms.clamp(25.0, 1300.0) * 0.00075 * self.sample_rate) - mod_s)
            .clamp(16.0, (len - 4) as f32);

        let rd_l = self.read_interp(&self.buf_l, delay_l);
        let rd_r = self.read_interp(&self.buf_r, delay_r);

        let fb = cfg.aux_a_feedback.clamp(0.0, 0.88);
        self.buf_l[self.write_pos] = (in_l + rd_r * fb).clamp(-2.0, 2.0);
        self.buf_r[self.write_pos] = (in_r + rd_l * fb).clamp(-2.0, 2.0);
        self.write_pos += 1;
        if self.write_pos >= len {
            self.write_pos = 0;
        }
        let lvl = cfg.aux_a_level.clamp(0.0, 1.5);
        (rd_l * lvl, rd_r * lvl)
    }

    #[inline]
    fn read_interp(&self, buf: &[f32], delay: f32) -> f32 {
        let len = buf.len();
        let d_int = delay as usize;
        let frac = delay - (d_int as f32);
        let i0 = (self.write_pos + len - d_int) % len;
        let i1 = (i0 + len - 1) % len;
        buf[i0] * (1.0 - frac) + buf[i1] * frac
    }
}

/// FX B: Algorithmic Schroeder Stereo Reverb (4 parallel combs + 2 allpass per channel, zero RT allocations).
struct Comb {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
}

impl Comb {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(16)],
            idx: 0,
            lp: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, fb: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.lp = out * (1.0 - damp) + self.lp * damp;
        self.buf[self.idx] = (input + self.lp * fb).clamp(-2.0, 2.0);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(16)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buf[self.idx];
        let out = -input + buf_out;
        self.buf[self.idx] = (input + buf_out * 0.5).clamp(-2.0, 2.0);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct AuxReverb {
    combs_l: [Comb; 4],
    combs_r: [Comb; 4],
    ap_l: [Allpass; 2],
    ap_r: [Allpass; 2],
}

impl AuxReverb {
    fn new(sample_rate: f32) -> Self {
        let s = sample_rate / 44100.0;
        let sc = |n: usize| ((n as f32) * s).max(32.0) as usize;
        Self {
            combs_l: [
                Comb::new(sc(1116)),
                Comb::new(sc(1277)),
                Comb::new(sc(1422)),
                Comb::new(sc(1617)),
            ],
            combs_r: [
                Comb::new(sc(1139)),
                Comb::new(sc(1300)),
                Comb::new(sc(1445)),
                Comb::new(sc(1640)),
            ],
            ap_l: [Allpass::new(sc(556)), Allpass::new(sc(441))],
            ap_r: [Allpass::new(sc(579)), Allpass::new(sc(464))],
        }
    }

    #[inline]
    fn process(&mut self, in_l: f32, in_r: f32, cfg: &BusMatrixConfig) -> (f32, f32) {
        let fb = 0.55 + cfg.aux_b_size.clamp(0.0, 0.98) * 0.40;
        let damp = cfg.aux_b_damp.clamp(0.0, 0.95);
        let mono_in = (in_l + in_r) * 0.25;

        let mut sl = 0.0;
        let mut sr = 0.0;
        for c in &mut self.combs_l {
            sl += c.process(mono_in + in_l * 0.12, fb, damp);
        }
        for c in &mut self.combs_r {
            sr += c.process(mono_in + in_r * 0.12, fb, damp);
        }
        for ap in &mut self.ap_l {
            sl = ap.process(sl);
        }
        for ap in &mut self.ap_r {
            sr = ap.process(sr);
        }
        let lvl = cfg.aux_b_level.clamp(0.0, 1.5) * 0.42;
        (sl * lvl, sr * lvl)
    }
}

// ==================== PER-PRESET INSERT FX PROCESSOR (ZERO RT ALLOC) ====================

struct InsertFxProcessor {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    lfo_phase: f32,
    ap_l: [f32; 4],
    ap_r: [f32; 4],
    fb_l: f32,
    fb_r: f32,
    lp_l: f32,
    lp_r: f32,
    hp_l: f32,
    hp_r: f32,
    hold_l: f32,
    hold_r: f32,
    hold_count: f32,
}

impl InsertFxProcessor {
    fn new(sample_rate: f32) -> Self {
        let max_samples = ((sample_rate * 0.85) as usize).max(4096);
        Self {
            buf_l: vec![0.0; max_samples],
            buf_r: vec![0.0; max_samples],
            write_pos: 0,
            lfo_phase: 0.0,
            ap_l: [0.0; 4],
            ap_r: [0.0; 4],
            fb_l: 0.0,
            fb_r: 0.0,
            lp_l: 0.0,
            lp_r: 0.0,
            hp_l: 0.0,
            hp_r: 0.0,
            hold_l: 0.0,
            hold_r: 0.0,
            hold_count: 0.0,
        }
    }

    #[inline]
    fn read_delay(&self, buf: &[f32], delay: f32) -> f32 {
        let len = buf.len();
        let d = delay.clamp(1.0, (len - 2) as f32);
        let d_int = d as usize;
        let frac = d - (d_int as f32);
        let i0 = (self.write_pos + len - d_int) % len;
        let i1 = (i0 + len - 1) % len;
        buf[i0] * (1.0 - frac) + buf[i1] * frac
    }

    #[inline]
    fn process(
        &mut self,
        in_l: f32,
        in_r: f32,
        slot: &InsertFxSlot,
        mod_mix: f32,
        mod_p1: f32,
        sr: f32,
    ) -> (f32, f32) {
        if !slot.enabled || slot.fx_type == InsertFxType::Off {
            return (in_l, in_r);
        }

        let mix = (slot.mix + mod_mix).clamp(0.0, 1.0);
        let p1 = (slot.param1 + mod_p1).clamp(0.0, 1.0);
        let p2 = slot.param2.clamp(0.0, 1.0);
        let p3 = slot.param3.clamp(0.0, 1.0);

        let (wet_l, wet_r) = match slot.fx_type {
            InsertFxType::Off => (in_l, in_r),
            InsertFxType::Chorus => {
                // p1 = Rate (0.1..5Hz), p2 = Depth, p3 = Tone
                let rate = 0.12 + p1 * p1 * 5.0;
                self.lfo_phase = (self.lfo_phase + rate / sr).fract();
                let lfo_l = (self.lfo_phase * std::f32::consts::TAU).sin();
                let lfo_r = ((self.lfo_phase + 0.25) * std::f32::consts::TAU).sin();
                let base_d = sr * 0.014;
                let depth = sr * (0.001 + p2 * 0.0085);
                let dl = self.read_delay(&self.buf_l, base_d + lfo_l * depth);
                let dr = self.read_delay(&self.buf_r, base_d + lfo_r * depth);
                self.buf_l[self.write_pos] = (in_l + dl * 0.18).clamp(-2.0, 2.0);
                self.buf_r[self.write_pos] = (in_r + dr * 0.18).clamp(-2.0, 2.0);
                self.write_pos = (self.write_pos + 1) % self.buf_l.len();
                let tone = 0.12 + p3 * 0.85;
                self.lp_l += tone * (dl - self.lp_l);
                self.lp_r += tone * (dr - self.lp_r);
                (self.lp_l, self.lp_r)
            }
            InsertFxType::Flanger => {
                // p1 = Rate, p2 = Depth, p3 = Feedback
                let rate = 0.08 + p1 * p1 * 4.2;
                self.lfo_phase = (self.lfo_phase + rate / sr).fract();
                let lfo_l = 0.5 + 0.5 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let lfo_r = 0.5 + 0.5 * ((self.lfo_phase + 0.18) * std::f32::consts::TAU).sin();
                let min_d = sr * 0.0005;
                let span = sr * (0.0015 + p2 * 0.0065);
                let dl = self.read_delay(&self.buf_l, min_d + lfo_l * span);
                let dr = self.read_delay(&self.buf_r, min_d + lfo_r * span);
                let fb = -0.05 + p3 * 0.82;
                self.buf_l[self.write_pos] = (in_l + dl * fb).clamp(-2.0, 2.0);
                self.buf_r[self.write_pos] = (in_r + dr * fb).clamp(-2.0, 2.0);
                self.write_pos = (self.write_pos + 1) % self.buf_l.len();
                (0.5 * (in_l + dl), 0.5 * (in_r + dr))
            }
            InsertFxType::Phaser => {
                // 4-stage stereo all-pass phaser: p1 = Rate, p2 = Depth, p3 = Feedback
                let rate = 0.08 + p1 * p1 * 5.0;
                self.lfo_phase = (self.lfo_phase + rate / sr).fract();
                let s_l = 0.5 + 0.5 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let s_r = 0.5 + 0.5 * ((self.lfo_phase + 0.25) * std::f32::consts::TAU).sin();
                let f_l = 240.0 * 2.0f32.powf(s_l * (1.2 + p2 * 3.8));
                let f_r = 240.0 * 2.0f32.powf(s_r * (1.2 + p2 * 3.8));
                let a_l = ((std::f32::consts::PI * f_l / sr).tan() - 1.0)
                    / ((std::f32::consts::PI * f_l / sr).tan() + 1.0);
                let a_r = ((std::f32::consts::PI * f_r / sr).tan() - 1.0)
                    / ((std::f32::consts::PI * f_r / sr).tan() + 1.0);
                let fb = p3 * 0.72;
                let mut xl = (in_l + self.fb_l * fb).clamp(-2.0, 2.0);
                let mut xr = (in_r + self.fb_r * fb).clamp(-2.0, 2.0);
                for st in 0..4 {
                    let yl = -a_l * xl + self.ap_l[st];
                    self.ap_l[st] = xl + a_l * yl;
                    xl = yl;
                    let yr = -a_r * xr + self.ap_r[st];
                    self.ap_r[st] = xr + a_r * yr;
                    xr = yr;
                }
                self.fb_l = xl;
                self.fb_r = xr;
                (0.5 * (in_l + xl), 0.5 * (in_r + xr))
            }
            InsertFxType::Delay => {
                // Stereo ping-pong tape delay: p1 = Time (40..780ms), p2 = Feedback, p3 = Tone
                let time_ms = 40.0 + p1 * 740.0;
                let d_l = (time_ms * 0.001 * sr).clamp(8.0, (self.buf_l.len() - 4) as f32);
                let d_r = (time_ms * 0.00075 * sr).clamp(8.0, (self.buf_r.len() - 4) as f32);
                let rd_l = self.read_delay(&self.buf_l, d_l);
                let rd_r = self.read_delay(&self.buf_r, d_r);
                let tone = 0.14 + p3 * 0.84;
                self.lp_l += tone * (rd_l - self.lp_l);
                self.lp_r += tone * (rd_r - self.lp_r);
                let fb = p2 * 0.84;
                self.buf_l[self.write_pos] = (in_l + self.lp_r * fb).clamp(-2.0, 2.0);
                self.buf_r[self.write_pos] = (in_r + self.lp_l * fb).clamp(-2.0, 2.0);
                self.write_pos = (self.write_pos + 1) % self.buf_l.len();
                (self.lp_l, self.lp_r)
            }
            InsertFxType::Drive => {
                // Warm analog tube/tape overdrive: p1 = Drive, p2 = Tone, p3 = Output Trim
                let gain = 1.0 + p1 * p1 * 14.0;
                let sat_l = (in_l * gain + 0.06 * p1).tanh() - (0.06 * p1).tanh();
                let sat_r = (in_r * gain + 0.06 * p1).tanh() - (0.06 * p1).tanh();
                let tone = 0.12 + p2 * 0.86;
                self.lp_l += tone * (sat_l - self.lp_l);
                self.lp_r += tone * (sat_r - self.lp_r);
                let trim = 0.45 + p3 * 0.85;
                (self.lp_l * trim, self.lp_r * trim)
            }
            InsertFxType::EqTilt => {
                // 3-band shelf/tilt EQ: p1 = Low (-9..+9dB), p2 = High (-9..+9dB), p3 = Mid Punch
                let alpha_lo = (TAU_F32 * 240.0 / sr).clamp(0.005, 0.45);
                let alpha_hi = (TAU_F32 * 2600.0 / sr).clamp(0.02, 0.75);
                self.lp_l += alpha_lo * (in_l - self.lp_l);
                self.lp_r += alpha_lo * (in_r - self.lp_r);
                self.hp_l += alpha_hi * (in_l - self.hp_l);
                self.hp_r += alpha_hi * (in_r - self.hp_r);
                let lo_l = self.lp_l;
                let lo_r = self.lp_r;
                let hi_l = in_l - self.hp_l;
                let hi_r = in_r - self.hp_r;
                let mid_l = in_l - lo_l - hi_l;
                let mid_r = in_r - lo_r - hi_r;
                let g_lo = 2.0f32.powf((p1 - 0.5) * 2.4);
                let g_hi = 2.0f32.powf((p2 - 0.5) * 2.4);
                let g_mid = 2.0f32.powf((p3 - 0.5) * 2.0);
                (
                    (lo_l * g_lo + mid_l * g_mid + hi_l * g_hi).clamp(-2.0, 2.0),
                    (lo_r * g_lo + mid_r * g_mid + hi_r * g_hi).clamp(-2.0, 2.0),
                )
            }
            InsertFxType::Tremolo => {
                // Stereo tremolo / auto-pan: p1 = Rate, p2 = Depth, p3 = Stereo Spread
                let rate = 0.25 + p1 * p1 * 14.0;
                self.lfo_phase = (self.lfo_phase + rate / sr).fract();
                let l_mod = 0.5 + 0.5 * (self.lfo_phase * std::f32::consts::TAU).sin();
                let r_mod =
                    0.5 + 0.5 * ((self.lfo_phase + 0.5 * p3) * std::f32::consts::TAU).sin();
                let gl = 1.0 - p2 * (1.0 - l_mod);
                let gr = 1.0 - p2 * (1.0 - r_mod);
                (in_l * gl, in_r * gr)
            }
            InsertFxType::Bitcrush => {
                // Vintage E-MU 12-bit / sample-rate reducer: p1 = Bit Depth, p2 = Downsample, p3 = Tone
                let step = 1.0 + p2 * p2 * 26.0;
                self.hold_count += 1.0;
                if self.hold_count >= step {
                    self.hold_count -= step;
                    let bits = 2.5 + (1.0 - p1) * 13.5; // p1=0 -> 16-bit clean, p1=1 -> crunchy 2.5-bit
                    let levels = 2.0f32.powf(bits);
                    self.hold_l = (in_l * levels).round() / levels;
                    self.hold_r = (in_r * levels).round() / levels;
                }
                let tone = 0.15 + p3 * 0.85;
                self.lp_l += tone * (self.hold_l - self.lp_l);
                self.lp_r += tone * (self.hold_r - self.lp_r);
                (self.lp_l, self.lp_r)
            }
        };

        (
            in_l * (1.0 - mix) + wet_l * mix,
            in_r * (1.0 - mix) + wet_r * mix,
        )
    }
}

const TAU_F32: f32 = std::f32::consts::TAU;

// ==================== RT ENGINE KERNEL (ZERO ALLOC / ZERO LOCKS) ====================

struct RtDspState {
    channels: [ChannelRuntime; NUM_CHANNELS],
    macros: [f32; NUM_MACROS],
    bus_cfg: BusMatrixConfig,
    bpm: f32,
    sample_rate: f32,
    voice_pool: VoicePool,
    insert_fx1: Vec<InsertFxProcessor>,
    insert_fx2: Vec<InsertFxProcessor>,
    ch_lfo1: [LfoState; NUM_CHANNELS],
    ch_lfo2: [LfoState; NUM_CHANNELS],
    aux_a: AuxDelayChorus,
    aux_b: AuxReverb,
    cmd_rx: Receiver<AudioCommand>,
    prog_gc_tx: Sender<Box<ChannelProgram>>,
    telemetry: Arc<SharedTelemetry>,
    hw_channels: usize,
}

impl RtDspState {
    #[inline]
    fn soft_limit(x: f32) -> f32 {
        if x.abs() <= 0.85 {
            x
        } else {
            let sign = x.signum();
            let over = x.abs() - 0.85;
            sign * (0.85 + 0.149 * (over / (1.0 + over * 4.5)))
        }
    }

    fn drain_commands(&mut self) {
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            match cmd {
                AudioCommand::NoteOn {
                    channel,
                    note,
                    velocity,
                } => {
                    if channel < NUM_CHANNELS {
                        self.voice_pool.note_on(
                            channel,
                            note,
                            velocity,
                            &self.channels[channel],
                            &self.macros,
                            self.sample_rate,
                        );
                        self.telemetry.ch_activity[channel].store(10000, Ordering::Relaxed);
                    }
                }
                AudioCommand::NoteOff { channel, note } => {
                    if channel < NUM_CHANNELS {
                        let sus = self.channels[channel].sustain;
                        self.voice_pool.note_off(channel, note, sus);
                    }
                }
                AudioCommand::PitchBend { channel, value } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].pitch_bend = value.clamp(-1.0, 1.0);
                    }
                }
                AudioCommand::ModWheel { channel, value } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].mod_wheel = value.clamp(0.0, 1.0);
                    }
                }
                AudioCommand::Aftertouch { channel, value } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].aftertouch = value.clamp(0.0, 1.0);
                    }
                }
                AudioCommand::Sustain { channel, held } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].sustain = held;
                        if !held {
                            self.voice_pool.release_sustain(channel);
                        }
                    }
                }
                AudioCommand::AllNotesOff { channel } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].sustain = false;
                        self.voice_pool.all_notes_off_channel(channel);
                    }
                }
                AudioCommand::Panic => {
                    for ch in &mut self.channels {
                        ch.sustain = false;
                    }
                    self.voice_pool.panic_all();
                }
                AudioCommand::SetBpm(bpm) => {
                    self.bpm = bpm.clamp(30.0, 300.0);
                    self.telemetry
                        .bpm_hundredths
                        .store((self.bpm * 100.0) as u32, Ordering::Relaxed);
                }
                AudioCommand::SetMacroValue { index, value } => {
                    if index < NUM_MACROS {
                        let v = value.clamp(0.0, 1.0);
                        self.macros[index] = v;
                        self.telemetry.macro_values[index]
                            .store((v * 10000.0) as u32, Ordering::Relaxed);
                        self.telemetry.macro_activity[index].store(10000, Ordering::Relaxed);
                    }
                }
                AudioCommand::SetChannelProgram { channel, program } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].mix.aux_a_send =
                            program.fx.master_fx1_send.clamp(0.0, 1.0);
                        self.channels[channel].mix.aux_b_send =
                            program.fx.master_fx2_send.clamp(0.0, 1.0);
                        let old = std::mem::replace(&mut self.channels[channel].program, *program);
                        // Drop old program (and its Vec<KeyZone>) on the non-RT GC thread!
                        let _ = self.prog_gc_tx.try_send(Box::new(old));
                    }
                }
                AudioCommand::SetChannelMix { channel, mix } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].mix = mix;
                        self.channels[channel].program.fx.master_fx1_send =
                            mix.aux_a_send.clamp(0.0, 1.0);
                        self.channels[channel].program.fx.master_fx2_send =
                            mix.aux_b_send.clamp(0.0, 1.0);
                    }
                }
                AudioCommand::SetChannelFilter { channel, filter } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].program.filter = filter;
                    }
                }
                AudioCommand::SetChannelSynth { channel, synth } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].program.synth = synth;
                    }
                }
                AudioCommand::SetChannelEnv {
                    channel,
                    env_idx,
                    env,
                } => {
                    if channel < NUM_CHANNELS {
                        match env_idx {
                            0 => self.channels[channel].program.env1 = env,
                            1 => self.channels[channel].program.env2 = env,
                            _ => self.channels[channel].program.env3 = env,
                        }
                    }
                }
                AudioCommand::SetChannelLfo {
                    channel,
                    lfo_idx,
                    lfo,
                } => {
                    if channel < NUM_CHANNELS {
                        if lfo_idx == 0 {
                            self.channels[channel].program.lfo1 = lfo;
                        } else {
                            self.channels[channel].program.lfo2 = lfo;
                        }
                    }
                }
                AudioCommand::SetChannelModSlot {
                    channel,
                    slot_idx,
                    slot,
                } => {
                    if channel < NUM_CHANNELS && slot_idx < 16 {
                        self.channels[channel].program.mod_matrix[slot_idx] = slot;
                    }
                }
                AudioCommand::SetChannelFx { channel, fx } => {
                    if channel < NUM_CHANNELS {
                        self.channels[channel].program.fx = fx;
                        self.channels[channel].mix.aux_a_send = fx.master_fx1_send.clamp(0.0, 1.0);
                        self.channels[channel].mix.aux_b_send = fx.master_fx2_send.clamp(0.0, 1.0);
                    }
                }
                AudioCommand::SetBusConfig(cfg) => {
                    self.bus_cfg = cfg;
                }
            }
        }
    }

    /// Renders an interleaved multi-channel f32 block with strict bounds-checked Multi-Out bus routing.
    fn render_block_f32(&mut self, output: &mut [f32]) {
        let t0 = Instant::now();
        self.drain_commands();

        let num_hw = self.hw_channels.max(1);
        let frames = output.len() / num_hw;
        if frames == 0 {
            return;
        }

        let any_solo = self.channels.iter().any(|c| c.mix.solo);
        let mut ch_peaks = [0.0f32; NUM_CHANNELS];
        let mut bus_peaks_l = [0.0f32; NUM_STEREO_BUSES];
        let mut bus_peaks_r = [0.0f32; NUM_STEREO_BUSES];

        for frame_idx in 0..frames {
            let mut ch_accum = [(0.0f32, 0.0f32); NUM_CHANNELS];
            self.voice_pool.render_frame(
                &self.channels,
                &self.macros,
                self.bpm,
                self.sample_rate,
                &mut ch_accum,
            );

            let mut buses = [(0.0f32, 0.0f32); NUM_STEREO_BUSES];
            let mut aux_a_in = (0.0f32, 0.0f32);
            let mut aux_b_in = (0.0f32, 0.0f32);

            let dt = 1.0 / self.sample_rate;
            for c in 0..NUM_CHANNELS {
                let mix = self.channels[c].mix;
                if mix.mute || (any_solo && !mix.solo) {
                    continue;
                }
                let fx_cfg = self.channels[c].program.fx;
                let fx1_on = fx_cfg.slot1.enabled && fx_cfg.slot1.fx_type != InsertFxType::Off;
                let fx2_on = fx_cfg.slot2.enabled && fx_cfg.slot2.fx_type != InsertFxType::Off;

                let (raw_l, raw_r) = ch_accum[c];
                if raw_l == 0.0 && raw_r == 0.0 && !fx1_on && !fx2_on {
                    continue;
                }

                // Channel-level Modulation Matrix evaluation (MIDI A–P, ModWheel, Aftertouch, LFO1/2, Cord-to-Cord)
                let lfo1_val = self.ch_lfo1[c].advance(
                    &self.channels[c].program.lfo1,
                    0.0,
                    self.bpm,
                    dt,
                );
                let lfo2_val = self.ch_lfo2[c].advance(
                    &self.channels[c].program.lfo2,
                    0.0,
                    self.bpm,
                    dt,
                );
                let ch_mod = evaluate_mod_matrix(
                    &self.channels[c].program.mod_matrix,
                    &ModInputs {
                        velocity: 0.0,
                        key_track: 0.0,
                        mod_wheel: self.channels[c].mod_wheel,
                        aftertouch: self.channels[c].aftertouch,
                        env1: 0.0,
                        env2: 0.0,
                        env3: 0.0,
                        lfo1: lfo1_val,
                        lfo2: lfo2_val,
                        macros: &self.macros,
                    },
                );

                // Per-Preset Dual Insert FX Chain (Series: FX 1 -> FX 2)
                let (mut fx_l, mut fx_r) = (raw_l, raw_r);
                if fx1_on {
                    (fx_l, fx_r) = self.insert_fx1[c].process(
                        fx_l,
                        fx_r,
                        &fx_cfg.slot1,
                        ch_mod.insert_fx1_mix,
                        ch_mod.insert_fx1_param,
                        self.sample_rate,
                    );
                }
                if fx2_on {
                    (fx_l, fx_r) = self.insert_fx2[c].process(
                        fx_l,
                        fx_r,
                        &fx_cfg.slot2,
                        ch_mod.insert_fx2_mix,
                        ch_mod.insert_fx2_param,
                        self.sample_rate,
                    );
                }

                // Equal-power channel pan + level
                let angle = (mix.pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI;
                let pl = angle.cos() * 1.4142 * mix.level;
                let pr = angle.sin() * 1.4142 * mix.level;
                let l = fx_l * pl;
                let r = fx_r * pr;

                let pk = l.abs().max(r.abs());
                if pk > ch_peaks[c] {
                    ch_peaks[c] = pk;
                }

                // Route to Stereo Bus or Dedicated Mono Out
                let (bus_idx, mono_sub) = mix.output_bus.routing_info();
                match mono_sub {
                    None => {
                        buses[bus_idx].0 += l;
                        buses[bus_idx].1 += r;
                    }
                    Some(0) => {
                        buses[bus_idx].0 += (l + r) * 0.7071;
                    }
                    Some(_) => {
                        buses[bus_idx].1 += (l + r) * 0.7071;
                    }
                }

                // Master FX 1 & 2 Sends (post-fader, modulated by MIDI A–P / Mod Matrix)
                let eff_aux_a = (mix.aux_a_send + ch_mod.aux_a_send).clamp(0.0, 1.0);
                let eff_aux_b = (mix.aux_b_send + ch_mod.aux_b_send).clamp(0.0, 1.0);
                if eff_aux_a > 0.001 {
                    aux_a_in.0 += l * eff_aux_a;
                    aux_a_in.1 += r * eff_aux_a;
                }
                if eff_aux_b > 0.001 {
                    aux_b_in.0 += l * eff_aux_b;
                    aux_b_in.1 += r * eff_aux_b;
                }
            }

            // Process Aux FX A & B and route returns to configured stereo bus
            let (fx_a_l, fx_a_r) = self.aux_a.process(aux_a_in.0, aux_a_in.1, &self.bus_cfg);
            let ret_a = self.bus_cfg.aux_a_return_bus.min(NUM_STEREO_BUSES - 1);
            buses[ret_a].0 += fx_a_l;
            buses[ret_a].1 += fx_a_r;

            let (fx_b_l, fx_b_r) = self.aux_b.process(aux_b_in.0, aux_b_in.1, &self.bus_cfg);
            let ret_b = self.bus_cfg.aux_b_return_bus.min(NUM_STEREO_BUSES - 1);
            buses[ret_b].0 += fx_b_l;
            buses[ret_b].1 += fx_b_r;

            // Optional automatic downmix to MAIN 1/2 for buses beyond physical hardware channel count
            if self.bus_cfg.downmix_to_main {
                for b in 1..NUM_STEREO_BUSES {
                    if b * 2 >= num_hw && !self.bus_cfg.bus_mutes[b] {
                        let g = self.bus_cfg.bus_gains[b];
                        buses[0].0 += buses[b].0 * g;
                        buses[0].1 += buses[b].1 * g;
                    }
                }
            }

            // Zero this hardware frame then write every active bus with per-bus soft limiter
            let base = frame_idx * num_hw;
            for ch_off in 0..num_hw {
                output[base + ch_off] = 0.0;
            }

            let master = self.bus_cfg.master_gain.clamp(0.0, 1.5);
            for b in 0..NUM_STEREO_BUSES {
                let (bl, br) = if self.bus_cfg.bus_mutes[b] {
                    (0.0, 0.0)
                } else {
                    let g = self.bus_cfg.bus_gains[b].clamp(0.0, 1.5) * master;
                    (Self::soft_limit(buses[b].0 * g), Self::soft_limit(buses[b].1 * g))
                };

                if bl.abs() > bus_peaks_l[b] {
                    bus_peaks_l[b] = bl.abs();
                }
                if br.abs() > bus_peaks_r[b] {
                    bus_peaks_r[b] = br.abs();
                }

                let out_l = b * 2;
                let out_r = b * 2 + 1;
                if out_l < num_hw {
                    if out_r < num_hw {
                        output[base + out_l] = bl;
                        output[base + out_r] = br;
                    } else {
                        // Mono hardware device fallback
                        output[base + out_l] = (bl + br) * 0.5;
                    }
                }
            }
        }

        // Lock-free telemetry publish
        let elapsed_us = t0.elapsed().as_micros() as f32;
        let budget_us = ((frames as f32) / self.sample_rate) * 1_000_000.0;
        let cpu_pct = ((elapsed_us / budget_us.max(1.0)) * 100.0).clamp(0.0, 100.0);
        self.telemetry
            .cpu_tenths
            .store((cpu_pct * 10.0) as u32, Ordering::Relaxed);
        self.telemetry
            .active_voices
            .store(self.voice_pool.active_count(), Ordering::Relaxed);

        for c in 0..NUM_CHANNELS {
            let prev = self.telemetry.ch_peaks[c].load(Ordering::Relaxed);
            let cur = (ch_peaks[c].min(1.0) * 10000.0) as u32;
            let smoothed = cur.max((prev * 7) / 10);
            self.telemetry.ch_peaks[c].store(smoothed, Ordering::Relaxed);
        }
        for b in 0..NUM_STEREO_BUSES {
            let prev_l = self.telemetry.bus_peaks_l[b].load(Ordering::Relaxed);
            let prev_r = self.telemetry.bus_peaks_r[b].load(Ordering::Relaxed);
            let cl = (bus_peaks_l[b].min(1.0) * 10000.0) as u32;
            let cr = (bus_peaks_r[b].min(1.0) * 10000.0) as u32;
            self.telemetry.bus_peaks_l[b].store(cl.max((prev_l * 7) / 10), Ordering::Relaxed);
            self.telemetry.bus_peaks_r[b].store(cr.max((prev_r * 7) / 10), Ordering::Relaxed);
        }
    }
}

// ==================== CPAL HOST & AUDIO ENGINE CONTROLLER ====================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub max_channels: u16,
    pub default_sample_rate: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioHardwareInfo {
    pub drivers: Vec<String>,
    pub active_driver: String,
    pub devices: Vec<AudioDeviceInfo>,
    pub active_device: String,
    pub active_channels: u16,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub status: String,
}

struct ActiveStreamHolder {
    _stream: Option<Stream>,
    driver: String,
    device: String,
    channels: u16,
    sample_rate: u32,
    buffer_size: u32,
    status: String,
}

// SAFETY: Stream is created, stored, and dropped only behind the control-plane Mutex (never sent across audio threads).
unsafe impl Send for ActiveStreamHolder {}

pub struct AudioEngine {
    pub cmd_tx: Sender<AudioCommand>,
    pub telemetry: Arc<SharedTelemetry>,
    cmd_rx_template: Mutex<Option<Receiver<AudioCommand>>>,
    sample_gc_tx: Sender<Arc<SampleBuffer>>,
    prog_gc_tx: Sender<Box<ChannelProgram>>,
    stream_holder: Mutex<ActiveStreamHolder>,
    /// Control-plane shadow mirror of all 16 channels & bus config for UI reads and stream restarts.
    pub shadow_channels: Mutex<[ChannelRuntime; NUM_CHANNELS]>,
    pub shadow_bus_cfg: Mutex<BusMatrixConfig>,
}

impl AudioEngine {
    pub fn new(initial_channels: [ChannelRuntime; NUM_CHANNELS]) -> Self {
        let (cmd_tx, cmd_rx) = bounded::<AudioCommand>(2048);
        let (sample_gc_tx, sample_gc_rx) = bounded::<Arc<SampleBuffer>>(512);
        let (prog_gc_tx, prog_gc_rx) = bounded::<Box<ChannelProgram>>(128);

        // Non-RT garbage collector thread: ensures SampleBuffer/ChannelProgram heap drops NEVER occur on the audio thread!
        thread::spawn(move || loop {
            crossbeam_channel::select! {
                recv(sample_gc_rx) -> msg => {
                    if msg.is_err() { break; }
                }
                recv(prog_gc_rx) -> msg => {
                    if msg.is_err() { break; }
                }
            }
        });

        let telemetry = Arc::new(SharedTelemetry::new());
        let engine = Self {
            cmd_tx,
            telemetry,
            cmd_rx_template: Mutex::new(Some(cmd_rx)),
            sample_gc_tx,
            prog_gc_tx,
            stream_holder: Mutex::new(ActiveStreamHolder {
                _stream: None,
                driver: default_driver_name(),
                device: "Default".to_string(),
                channels: 2,
                sample_rate: 48000,
                buffer_size: 256,
                status: "Initializing".to_string(),
            }),
            shadow_channels: Mutex::new(initial_channels),
            shadow_bus_cfg: Mutex::new(BusMatrixConfig::default()),
        };

        let _ = engine.configure(None, None, 48000, 256);
        engine
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn available_drivers() -> Vec<String> {
        cpal::available_hosts()
            .into_iter()
            .map(host_id_name)
            .collect()
    }

    fn host_by_name(name: Option<&str>) -> (cpal::Host, String) {
        if let Some(target) = name {
            for hid in cpal::available_hosts() {
                if host_id_name(hid).eq_ignore_ascii_case(target) {
                    if let Ok(h) = cpal::host_from_id(hid) {
                        return (h, host_id_name(hid));
                    }
                }
            }
        }
        let h = cpal::default_host();
        let n = host_id_name(h.id());
        (h, n)
    }

    pub fn list_devices(driver_name: Option<&str>) -> Vec<AudioDeviceInfo> {
        let (host, _) = Self::host_by_name(driver_name);
        let Ok(devs) = host.output_devices() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for d in devs {
            let name = d.name().unwrap_or_else(|_| "Unknown Output".to_string());
            let mut max_ch = 2u16;
            let mut def_sr = 48000u32;
            if let Ok(cfg) = d.default_output_config() {
                max_ch = cfg.channels();
                def_sr = cfg.sample_rate().0;
            }
            if let Ok(ranges) = d.supported_output_configs() {
                for r in ranges {
                    if r.channels() > max_ch {
                        max_ch = r.channels();
                    }
                }
            }
            out.push(AudioDeviceInfo {
                name,
                max_channels: max_ch,
                default_sample_rate: def_sr,
            });
        }
        out
    }

    pub fn get_hardware_info(&self) -> AudioHardwareInfo {
        let holder = self.stream_holder.lock().unwrap();
        let drivers = Self::available_drivers();
        let devices = Self::list_devices(Some(&holder.driver));
        AudioHardwareInfo {
            drivers,
            active_driver: holder.driver.clone(),
            devices,
            active_device: holder.device.clone(),
            active_channels: holder.channels,
            sample_rate: holder.sample_rate,
            buffer_size: holder.buffer_size,
            status: holder.status.clone(),
        }
    }

    /// Rebuilds the `cpal` multi-channel output stream while preserving all 16 channel programs & bus routing.
    pub fn configure(
        &self,
        driver_name: Option<String>,
        device_name: Option<String>,
        requested_sr: u32,
        requested_buf: u32,
    ) -> Result<AudioHardwareInfo, String> {
        // Drop existing stream first so audio device is released cleanly (critical for ASIO/WASAPI exclusive)
        {
            let mut holder = self.stream_holder.lock().unwrap();
            holder._stream = None;
        }

        let (host, actual_driver) = Self::host_by_name(driver_name.as_deref());
        let device = if let Some(ref want) = device_name {
            host.output_devices()
                .ok()
                .and_then(|mut it| {
                    it.find(|d| d.name().map(|n| n == *want).unwrap_or(false))
                })
                .or_else(|| host.default_output_device())
        } else {
            host.default_output_device()
        };

        let Some(device) = device else {
            let mut holder = self.stream_holder.lock().unwrap();
            holder.status = "No Audio Output Device Found".to_string();
            return Err("No audio output device available".to_string());
        };

        let actual_device = device.name().unwrap_or_else(|_| "Default Output".to_string());
        let default_cfg = device
            .default_output_config()
            .map_err(|e| format!("Failed to query output config: {}", e))?;

        // Choose maximum multi-out channels (up to 16 = 8 stereo buses!) supported by this device
        let mut chosen_channels = default_cfg.channels().clamp(1, 16);
        let mut chosen_sr = requested_sr.clamp(22050, 192000);
        let mut chosen_fmt = default_cfg.sample_format();

        if let Ok(ranges) = device.supported_output_configs() {
            let mut best_ch = 0u16;
            for r in ranges {
                let c = r.channels().min(16);
                let sr_ok =
                    chosen_sr >= r.min_sample_rate().0 && chosen_sr <= r.max_sample_rate().0;
                if c > best_ch && (sr_ok || best_ch == 0) {
                    best_ch = c;
                    chosen_fmt = r.sample_format();
                    if !sr_ok {
                        chosen_sr = r
                            .max_sample_rate()
                            .0
                            .min(default_cfg.sample_rate().0)
                            .max(r.min_sample_rate().0);
                    }
                }
            }
            if best_ch > 0 {
                chosen_channels = best_ch;
            }
        }

        let buf_size = if requested_buf >= 32 && requested_buf <= 4096 {
            BufferSize::Fixed(requested_buf)
        } else {
            BufferSize::Default
        };

        let stream_cfg = StreamConfig {
            channels: chosen_channels,
            sample_rate: SampleRate(chosen_sr),
            buffer_size: buf_size,
        };

        // Recreate command channel pair if previous stream consumed the receiver
        let cmd_rx = {
            let mut slot = self.cmd_rx_template.lock().unwrap();
            if let Some(rx) = slot.take() {
                rx
            } else {
                // Keep existing sender alive by reusing? Actually if stream restarts, create fresh state
                // Wait: cmd_tx is shared across MidiRouter and Tauri commands!
                // Therefore we NEVER discard cmd_rx; instead we pass a clone of Receiver (crossbeam_channel::Receiver is Clone!).
                unreachable!("cmd_rx_template always keeps a cloned Receiver")
            }
        };
        // Immediately store a clone back in template so future restarts reuse the EXACT same channel!
        {
            let mut slot = self.cmd_rx_template.lock().unwrap();
            *slot = Some(cmd_rx.clone());
        }

        let channels_snapshot = self.shadow_channels.lock().unwrap().clone();
        let bus_cfg_snapshot = self.shadow_bus_cfg.lock().unwrap().clone();
        let mut initial_macros = [0.0f32; NUM_MACROS];
        for (i, slot) in initial_macros.iter_mut().enumerate() {
            *slot = (self.telemetry.macro_values[i].load(Ordering::Relaxed) as f32) / 10000.0;
        }

        let mut rt = RtDspState {
            channels: channels_snapshot,
            macros: initial_macros,
            bus_cfg: bus_cfg_snapshot,
            bpm: (self.telemetry.bpm_hundredths.load(Ordering::Relaxed) as f32) / 100.0,
            sample_rate: chosen_sr as f32,
            voice_pool: VoicePool::new(self.sample_gc_tx.clone()),
            insert_fx1: (0..NUM_CHANNELS)
                .map(|_| InsertFxProcessor::new(chosen_sr as f32))
                .collect(),
            insert_fx2: (0..NUM_CHANNELS)
                .map(|_| InsertFxProcessor::new(chosen_sr as f32))
                .collect(),
            ch_lfo1: std::array::from_fn(|i| LfoState::new(0x1337_0001 + (i as u32) * 17)),
            ch_lfo2: std::array::from_fn(|i| LfoState::new(0x55AA_0003 + (i as u32) * 29)),
            aux_a: AuxDelayChorus::new(chosen_sr as f32),
            aux_b: AuxReverb::new(chosen_sr as f32),
            cmd_rx,
            prog_gc_tx: self.prog_gc_tx.clone(),
            telemetry: Arc::clone(&self.telemetry),
            hw_channels: chosen_channels as usize,
        };

        // Pre-allocated scratch buffer for non-f32 device formats (zero allocations in audio callback!)
        let max_scratch = ((requested_buf as usize).max(4096)) * (chosen_channels as usize);
        let mut scratch_f32 = vec![0.0f32; max_scratch];

        let err_fn = |err| {
            eprintln!("[SY.CORE Z-16] Audio stream error: {}", err);
        };

        let build_res = match chosen_fmt {
            SampleFormat::F32 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [f32], _| {
                    rt.render_block_f32(data);
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [i16], _| {
                    let n = data.len().min(scratch_f32.len());
                    rt.render_block_f32(&mut scratch_f32[..n]);
                    for i in 0..n {
                        data[i] = (scratch_f32[i].clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                    for s in &mut data[n..] {
                        *s = 0;
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [u16], _| {
                    let n = data.len().min(scratch_f32.len());
                    rt.render_block_f32(&mut scratch_f32[..n]);
                    for i in 0..n {
                        let norm = (scratch_f32[i].clamp(-1.0, 1.0) * 0.5) + 0.5;
                        data[i] = (norm * 65535.0) as u16;
                    }
                    for s in &mut data[n..] {
                        *s = 32768;
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I32 => device.build_output_stream(
                &stream_cfg,
                move |data: &mut [i32], _| {
                    let n = data.len().min(scratch_f32.len());
                    rt.render_block_f32(&mut scratch_f32[..n]);
                    for i in 0..n {
                        data[i] = (scratch_f32[i].clamp(-1.0, 1.0) * 2_147_483_000.0) as i32;
                    }
                    for s in &mut data[n..] {
                        *s = 0;
                    }
                },
                err_fn,
                None,
            ),
            _ => {
                // Retry with default F32 fallback if exotic sample format encountered
                let fallback_cfg = StreamConfig {
                    channels: default_cfg.channels().clamp(1, 16),
                    sample_rate: default_cfg.sample_rate(),
                    buffer_size: BufferSize::Default,
                };
                device.build_output_stream(
                    &fallback_cfg,
                    move |data: &mut [f32], _| {
                        rt.render_block_f32(data);
                    },
                    err_fn,
                    None,
                )
            }
        };

        let stream = match build_res {
            Ok(s) => s,
            Err(e) => {
                // Graceful fallback to default buffer size if Fixed buffer size rejected by WASAPI/CoreAudio
                let mut retry_cfg = stream_cfg;
                retry_cfg.buffer_size = BufferSize::Default;
                let channels_retry = self.shadow_channels.lock().unwrap().clone();
                let bus_retry = self.shadow_bus_cfg.lock().unwrap().clone();
                let rx_retry = self.cmd_rx_template.lock().unwrap().clone().unwrap();
                let mut rt2 = RtDspState {
                    channels: channels_retry,
                    macros: initial_macros,
                    bus_cfg: bus_retry,
                    bpm: (self.telemetry.bpm_hundredths.load(Ordering::Relaxed) as f32) / 100.0,
                    sample_rate: chosen_sr as f32,
                    voice_pool: VoicePool::new(self.sample_gc_tx.clone()),
                    insert_fx1: (0..NUM_CHANNELS)
                        .map(|_| InsertFxProcessor::new(chosen_sr as f32))
                        .collect(),
                    insert_fx2: (0..NUM_CHANNELS)
                        .map(|_| InsertFxProcessor::new(chosen_sr as f32))
                        .collect(),
                    ch_lfo1: std::array::from_fn(|i| LfoState::new(0x1337_0001 + (i as u32) * 17)),
                    ch_lfo2: std::array::from_fn(|i| LfoState::new(0x55AA_0003 + (i as u32) * 29)),
                    aux_a: AuxDelayChorus::new(chosen_sr as f32),
                    aux_b: AuxReverb::new(chosen_sr as f32),
                    cmd_rx: rx_retry,
                    prog_gc_tx: self.prog_gc_tx.clone(),
                    telemetry: Arc::clone(&self.telemetry),
                    hw_channels: chosen_channels as usize,
                };
                device
                    .build_output_stream(
                        &retry_cfg,
                        move |data: &mut [f32], _| {
                            rt2.render_block_f32(data);
                        },
                        |err| eprintln!("[SY.CORE Z-16] Audio fallback error: {}", err),
                        None,
                    )
                    .map_err(|e2| format!("Audio stream failed: {} / fallback: {}", e, e2))?
            }
        };

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {}", e))?;

        self.telemetry
            .active_hw_channels
            .store(chosen_channels, Ordering::Relaxed);

        {
            let mut holder = self.stream_holder.lock().unwrap();
            holder._stream = Some(stream);
            holder.driver = actual_driver;
            holder.device = actual_device;
            holder.channels = chosen_channels;
            holder.sample_rate = chosen_sr;
            holder.buffer_size = requested_buf;
            holder.status = format!("Active ({} CH OUT @ {} Hz)", chosen_channels, chosen_sr);
        }

        Ok(self.get_hardware_info())
    }
}

#[allow(unreachable_patterns)]
fn host_id_name(id: HostId) -> String {
    match id {
        #[cfg(target_os = "windows")]
        HostId::Wasapi => "WASAPI".to_string(),
        #[cfg(all(target_os = "windows", feature = "asio"))]
        HostId::Asio => "ASIO".to_string(),
        #[cfg(target_os = "macos")]
        HostId::CoreAudio => "CoreAudio".to_string(),
        #[cfg(target_os = "linux")]
        HostId::Alsa => "ALSA".to_string(),
        #[cfg(all(target_os = "linux", feature = "jack"))]
        HostId::Jack => "JACK".to_string(),
        other => format!("{:?}", other),
    }
}

fn default_driver_name() -> String {
    host_id_name(cpal::default_host().id())
}
