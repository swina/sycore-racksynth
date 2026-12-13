use crate::fx_engine::{FxEngine, MasterFxParams};
use crate::kit_manager::{
    build_factory_analog_kit, AppSettings, CcTargetParam, PatternJson, StepCellJson,
};
use crate::midi_sync::MidiOutEvent;
use crate::voice_engine::{
    HybridTrackVoice, MasterBrickwallLimiter, SampleBuffer, TrackDspParams, TRACK_COUNT,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, SampleRate, Stream, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::ipc::Channel;

pub const PATTERN_SLOTS: usize = 8;
pub const MAX_STEPS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SyncMode {
    Internal,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PatternMidiMode {
    Play,
    Disable,
    AutoImport,
}

impl PatternMidiMode {
    pub fn from_setting(s: &str) -> Self {
        if s.eq_ignore_ascii_case("DISABLE") || s.eq_ignore_ascii_case("OFF") {
            Self::Disable
        } else if s.eq_ignore_ascii_case("AUTOIMPORT") || s.eq_ignore_ascii_case("IMPORT") {
            Self::AutoImport
        } else {
            Self::Play
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedStepEvent {
    pub slot: usize,
    pub track: usize,
    pub step: usize,
    pub velocity: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct StepCell {
    pub active: bool,
    pub velocity: f32,
    pub probability: f32,
}

impl Default for StepCell {
    fn default() -> Self {
        Self {
            active: false,
            velocity: 0.85,
            probability: 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatternBankSlot {
    pub length: usize,
    pub track_lengths: [usize; TRACK_COUNT],
    pub steps: [[StepCell; MAX_STEPS]; TRACK_COUNT],
}

impl Default for PatternBankSlot {
    fn default() -> Self {
        Self {
            length: 16,
            track_lengths: [16; TRACK_COUNT],
            steps: [[StepCell::default(); MAX_STEPS]; TRACK_COUNT],
        }
    }
}

impl PatternBankSlot {
    pub fn to_json(&self) -> PatternJson {
        let mut steps = Vec::with_capacity(TRACK_COUNT);
        for t in 0..TRACK_COUNT {
            let mut row = Vec::with_capacity(MAX_STEPS);
            for s in 0..MAX_STEPS {
                let c = self.steps[t][s];
                row.push(StepCellJson {
                    active: c.active,
                    velocity: c.velocity,
                    probability: c.probability,
                });
            }
            steps.push(row);
        }
        PatternJson {
            length: self.length,
            track_lengths: self.track_lengths.to_vec(),
            steps,
        }
    }

    pub fn from_json(j: &PatternJson) -> Self {
        let mut slot = Self::default();
        slot.length = j.length.clamp(16, MAX_STEPS);
        for t in 0..TRACK_COUNT {
            if let Some(&tl) = j.track_lengths.get(t) {
                slot.track_lengths[t] = tl.clamp(1, MAX_STEPS);
            }
            if let Some(row) = j.steps.get(t) {
                for s in 0..MAX_STEPS {
                    if let Some(c) = row.get(s) {
                        slot.steps[t][s] = StepCell {
                            active: c.active,
                            velocity: c.velocity.clamp(0.05, 1.0),
                            probability: c.probability.clamp(0.0, 1.0),
                        };
                    }
                }
            }
        }
        slot
    }
}

#[derive(Debug, Clone)]
pub enum AudioCommand {
    // Transport & Clock
    SetPlaying(bool),
    SetRecording(bool),
    SetBpm(f32),
    SetSwing(f32),
    SetMasterVolume(f32),
    SetSyncMode(SyncMode),
    SetSlavePlayPattern(bool),
    SetPatternMidiMode(PatternMidiMode),

    // External MIDI Slave Clock
    ExternalClockTick { estimated_bpm: f32 },
    ExternalStart,
    ExternalContinue,
    ExternalStop,

    // Pattern & Step Control
    SelectPattern { slot: usize, immediate: bool },
    SetPatternLength { slot: usize, length: usize },
    SetTrackLength { slot: usize, track: usize, length: usize },
    SetStep {
        slot: usize,
        track: usize,
        step: usize,
        active: bool,
        velocity: f32,
        probability: f32,
    },
    ClearPattern { slot: usize },
    LoadPatternSlot { slot: usize, data: Box<PatternBankSlot> },

    // Track DSP, Master FX & Sample Loading
    SetTrackParams { track: usize, params: TrackDspParams },
    SetMasterFx(MasterFxParams),
    ApplyCcValue { track: usize, param: CcTargetParam, norm: f32 },
    LoadTrackSample { track: usize, sample: Option<Arc<SampleBuffer>> },
    TriggerTrack { track: usize, velocity: f32, from_midi: bool },
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryFrame {
    pub playing: bool,
    pub sync_mode: SyncMode,
    pub pattern_midi_mode: PatternMidiMode,
    pub clock_locked: bool,
    pub bpm: f32,
    pub current_pattern: usize,
    pub queued_pattern: Option<usize>,
    pub master_step: usize,
    pub track_steps: [usize; TRACK_COUNT],
    pub track_flashes: [f32; TRACK_COUNT],
    pub track_peaks: [f32; TRACK_COUNT],
    pub cpu_percent: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub comp_gr_db: f32,
    pub active_voices: u32,
    pub midi_rx: bool,
    pub midi_tx: bool,
    pub captured_count: usize,
    pub captured_steps: [CapturedStepEvent; 16],
    pub cleared_pattern_slot: Option<usize>,
}

impl Default for TelemetryFrame {
    fn default() -> Self {
        Self {
            playing: false,
            sync_mode: SyncMode::Internal,
            pattern_midi_mode: PatternMidiMode::Play,
            clock_locked: false,
            bpm: 120.0,
            current_pattern: 0,
            queued_pattern: None,
            master_step: 0,
            track_steps: [0; TRACK_COUNT],
            track_flashes: [0.0; TRACK_COUNT],
            track_peaks: [0.0; TRACK_COUNT],
            cpu_percent: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            comp_gr_db: 0.0,
            active_voices: 0,
            midi_rx: false,
            midi_tx: false,
            captured_count: 0,
            captured_steps: [CapturedStepEvent::default(); 16],
            cleared_pattern_slot: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioHardwareInfo {
    pub driver: String,
    pub available_drivers: Vec<String>,
    pub device_name: String,
    pub available_devices: Vec<String>,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub requested_buffer_size: u32,
    pub channels: u16,
    pub estimated_latency_ms: f32,
}

pub struct RtAtomics {
    pub cpu_permille: AtomicU32,
    pub peak_l_permille: AtomicU32,
    pub peak_r_permille: AtomicU32,
    pub active_voices: AtomicU32,
    pub midi_rx_led: Arc<AtomicBool>,
    pub midi_tx_led: Arc<AtomicBool>,
}

impl RtAtomics {
    pub fn new(midi_rx_led: Arc<AtomicBool>, midi_tx_led: Arc<AtomicBool>) -> Self {
        Self {
            cpu_permille: AtomicU32::new(0),
            peak_l_permille: AtomicU32::new(0),
            peak_r_permille: AtomicU32::new(0),
            active_voices: AtomicU32::new(0),
            midi_rx_led,
            midi_tx_led,
        }
    }
}

/// Non-RT mirror kept on the host struct so hot-swapping audio drivers/devices/buffers
/// seamlessly restores all 8 patterns, track DSP parameters, and loaded WAV samples!
struct EngineShadowState {
    bpm: f32,
    swing: f32,
    master_volume: f32,
    sync_mode: SyncMode,
    pattern_midi_mode: PatternMidiMode,
    current_pattern: usize,
    track_params: [TrackDspParams; TRACK_COUNT],
    track_samples: [Option<Arc<SampleBuffer>>; TRACK_COUNT],
    patterns: Arc<Mutex<[PatternBankSlot; PATTERN_SLOTS]>>,
    fx_params: MasterFxParams,
}

impl EngineShadowState {
    fn new() -> Self {
        let factory = build_factory_analog_kit();
        let mut track_params = [TrackDspParams::default(); TRACK_COUNT];
        for (i, entry) in factory.tracks.iter().enumerate().take(TRACK_COUNT) {
            track_params[i] = entry.params;
        }
        let mut patterns: [PatternBankSlot; PATTERN_SLOTS] =
            std::array::from_fn(|_| PatternBankSlot::default());

        // Seed Pattern 0 with a classic punchy 16-step groove ready on first Play
        for s in [0, 4, 8, 12] {
            patterns[0].steps[0][s] = StepCell { active: true, velocity: 0.96, probability: 1.0 };
        }
        for s in [4, 12] {
            patterns[0].steps[2][s] = StepCell { active: true, velocity: 0.92, probability: 1.0 };
        }
        for s in [4, 12, 15] {
            patterns[0].steps[3][s] = StepCell { active: true, velocity: if s == 15 { 0.55 } else { 0.80 }, probability: 1.0 };
        }
        for s in [0, 2, 4, 6, 8, 10, 12, 14] {
            patterns[0].steps[8][s] = StepCell { active: true, velocity: if s % 4 == 0 { 0.85 } else { 0.60 }, probability: 1.0 };
        }
        patterns[0].steps[9][14] = StepCell { active: true, velocity: 0.78, probability: 1.0 };
        patterns[0].steps[10][3] = StepCell { active: true, velocity: 0.65, probability: 0.85 };
        patterns[0].steps[10][11] = StepCell { active: true, velocity: 0.72, probability: 0.85 };

        Self {
            bpm: 122.0,
            swing: 0.54,
            master_volume: 0.82,
            sync_mode: SyncMode::Internal,
            pattern_midi_mode: PatternMidiMode::Play,
            current_pattern: 0,
            track_params,
            track_samples: std::array::from_fn(|_| None),
            patterns: Arc::new(Mutex::new(patterns)),
            fx_params: factory.fx,
        }
    }
}

/// Real-time sequencer + 12-track hybrid DSP owned exclusively by the cpal callback.
/// ZERO mutexes and ZERO heap allocations inside `next_frame`.
struct SequencerDsp {
    sample_rate: f32,
    voices: [HybridTrackVoice; TRACK_COUNT],
    fx: FxEngine,
    limiter: MasterBrickwallLimiter,
    patterns: [PatternBankSlot; PATTERN_SLOTS],

    playing: bool,
    recording: bool,
    sync_mode: SyncMode,
    pattern_midi_mode: PatternMidiMode,
    bpm: f32,
    swing: f32, // 0.50 (straight) .. 0.75 (heavy triplet swing)
    master_volume: f32,
    smooth_master: f32,

    current_pattern: usize,
    queued_pattern: Option<usize>,

    // Sample-accurate Master Clock
    master_step: usize,
    track_steps: [usize; TRACK_COUNT],
    sample_in_step: f64,
    clock_tick_accum: f64,

    // Slave MIDI Clock State
    ext_tick_count: u8,
    ext_pending_swing_samples: usize,
    ext_has_pending_step: bool,
    ext_samples_since_tick: usize,
    clock_locked: bool,

    // Live MIDI Auto-Import / REC Step Sync Buffer (zero RT allocations)
    captured_steps: [CapturedStepEvent; 16],
    captured_count: usize,
    cleared_pattern_slot: Option<usize>,

    // Telemetry cadence
    telemetry_accum: usize,
    telemetry_interval: usize,
    telemetry_frame: TelemetryFrame,
    rng_state: u32,
}

impl SequencerDsp {
    fn from_shadow(sample_rate: f32, shadow: &EngineShadowState) -> Self {
        let sr = sample_rate.max(22050.0);
        let mut voices: [HybridTrackVoice; TRACK_COUNT] =
            std::array::from_fn(|i| HybridTrackVoice::new(i, shadow.track_params[i]));
        for i in 0..TRACK_COUNT {
            if let Some(ref buf) = shadow.track_samples[i] {
                let _ = voices[i].replace_sample(Some(Arc::clone(buf)));
            }
        }
        let cloned_patterns = shadow
            .patterns
            .lock()
            .map(|p| p.clone())
            .unwrap_or_else(|_| std::array::from_fn(|_| PatternBankSlot::default()));
        Self {
            sample_rate: sr,
            voices,
            fx: FxEngine::new(sr, shadow.fx_params),
            limiter: MasterBrickwallLimiter::new(),
            patterns: cloned_patterns,
            playing: false,
            recording: false,
            sync_mode: shadow.sync_mode,
            pattern_midi_mode: shadow.pattern_midi_mode,
            bpm: shadow.bpm,
            swing: shadow.swing,
            master_volume: shadow.master_volume,
            smooth_master: shadow.master_volume,
            current_pattern: shadow.current_pattern,
            queued_pattern: None,
            master_step: 0,
            track_steps: [0; TRACK_COUNT],
            sample_in_step: 0.0,
            clock_tick_accum: 0.0,
            ext_tick_count: 0,
            ext_pending_swing_samples: 0,
            ext_has_pending_step: false,
            ext_samples_since_tick: sr as usize,
            clock_locked: false,
            captured_steps: [CapturedStepEvent::default(); 16],
            captured_count: 0,
            cleared_pattern_slot: None,
            telemetry_accum: 0,
            telemetry_interval: ((sr / 60.0).round() as usize).max(256),
            telemetry_frame: TelemetryFrame::default(),
            rng_state: 0x51A7_E12B,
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
    fn step_duration_samples(&self, step_idx: usize) -> f64 {
        let base_sixteenth = (60.0 / (self.bpm.clamp(40.0, 240.0) as f64)) * 0.25 * (self.sample_rate as f64);
        let sw = self.swing.clamp(0.50, 0.75) as f64;
        // Pair of 16ths = 2 * base_sixteenth; even step gets 2*sw, odd step gets 2*(1-sw)
        if step_idx % 2 == 0 {
            base_sixteenth * (2.0 * sw)
        } else {
            base_sixteenth * (2.0 * (1.0 - sw))
        }
    }

    fn trigger_track_with_choke(
        &mut self,
        track: usize,
        velocity: f32,
        send_midi_out: bool,
        midi_out_tx: &Sender<MidiOutEvent>,
    ) {
        if track >= TRACK_COUNT {
            return;
        }
        let choke_grp = self.voices[track].params.choke_group;
        if choke_grp > 0 {
            for (i, v) in self.voices.iter_mut().enumerate() {
                if i != track && v.params.choke_group == choke_grp {
                    v.choke();
                }
            }
        }
        self.voices[track].trigger(velocity);

        if send_midi_out {
            let note_out = self.voices[track].params.midi_note_out;
            let vel_u8 = ((velocity * 127.0).round() as u8).clamp(1, 127);
            let _ = midi_out_tx.try_send(MidiOutEvent::NoteTrigger {
                note: note_out,
                velocity: vel_u8,
            });
        }
    }

    fn fire_current_step(&mut self, midi_out_tx: &Sender<MidiOutEvent>) {
        // Suppress internal pattern playback when Disabled or Auto-Importing external MIDI notes
        if self.pattern_midi_mode != PatternMidiMode::Play {
            return;
        }
        let pat_idx = self.current_pattern;
        let any_solo = self.voices.iter().any(|v| v.params.solo);

        for t in 0..TRACK_COUNT {
            let step_idx = self.track_steps[t];
            let cell = self.patterns[pat_idx].steps[t][step_idx];
            if !cell.active {
                continue;
            }
            let audible = if any_solo {
                self.voices[t].params.solo
            } else {
                !self.voices[t].params.mute
            };
            if !audible {
                continue;
            }
            if cell.probability >= 0.999 || self.next_rand_unit() <= cell.probability {
                self.trigger_track_with_choke(t, cell.velocity, true, midi_out_tx);
            }
        }
    }

    fn advance_step(&mut self, midi_out_tx: &Sender<MidiOutEvent>) {
        let pat_len = self.patterns[self.current_pattern].length.clamp(1, MAX_STEPS);
        self.master_step = (self.master_step + 1) % pat_len;

        // Quantized pattern change right on bar/pattern wrap (step 0)
        if self.master_step == 0 {
            if let Some(next_pat) = self.queued_pattern.take() {
                if next_pat < PATTERN_SLOTS {
                    self.current_pattern = next_pat;
                    self.track_steps = [0; TRACK_COUNT];
                    self.fire_current_step(midi_out_tx);
                    return;
                }
            }
        }

        let pat_idx = self.current_pattern;
        for t in 0..TRACK_COUNT {
            let t_len = self.patterns[pat_idx].track_lengths[t].clamp(1, MAX_STEPS);
            self.track_steps[t] = (self.track_steps[t] + 1) % t_len;
        }
        self.fire_current_step(midi_out_tx);
    }

    fn handle_command(
        &mut self,
        cmd: AudioCommand,
        midi_out_tx: &Sender<MidiOutEvent>,
        garbage_tx: &Sender<Arc<SampleBuffer>>,
    ) {
        match cmd {
            AudioCommand::SetPlaying(play) => {
                if self.sync_mode == SyncMode::Internal {
                    if play && !self.playing {
                        self.playing = true;
                        self.master_step = 0;
                        self.track_steps = [0; TRACK_COUNT];
                        self.sample_in_step = 0.0;
                        self.clock_tick_accum = 0.0;
                        let _ = midi_out_tx.try_send(MidiOutEvent::Start);
                        let _ = midi_out_tx.try_send(MidiOutEvent::ClockTick);
                        self.fire_current_step(midi_out_tx);
                    } else if !play && self.playing {
                        self.playing = false;
                        let _ = midi_out_tx.try_send(MidiOutEvent::Stop);
                    }
                } else {
                    self.playing = play;
                }
            }
            AudioCommand::SetRecording(rec) => {
                self.recording = rec;
            }
            AudioCommand::SetBpm(bpm) => {
                self.bpm = bpm.clamp(40.0, 240.0);
            }
            AudioCommand::SetSwing(sw) => {
                self.swing = sw.clamp(0.50, 0.75);
            }
            AudioCommand::SetMasterVolume(v) => {
                self.master_volume = v.clamp(0.0, 1.2);
            }
            AudioCommand::SetSyncMode(mode) => {
                self.sync_mode = mode;
                self.ext_tick_count = 0;
                self.ext_has_pending_step = false;
                if mode == SyncMode::Internal {
                    self.clock_locked = false;
                } else if self.pattern_midi_mode == PatternMidiMode::Disable {
                    self.playing = false;
                }
            }
            AudioCommand::SetSlavePlayPattern(enabled) => {
                let next_mode = if enabled {
                    PatternMidiMode::Play
                } else {
                    PatternMidiMode::Disable
                };
                self.pattern_midi_mode = next_mode;
                if self.sync_mode == SyncMode::External && next_mode == PatternMidiMode::Disable {
                    self.playing = false;
                    self.ext_has_pending_step = false;
                }
            }
            AudioCommand::SetPatternMidiMode(mode) => {
                self.pattern_midi_mode = mode;
                if mode == PatternMidiMode::Disable && self.sync_mode == SyncMode::External {
                    self.playing = false;
                    self.ext_has_pending_step = false;
                }
            }
            AudioCommand::ExternalStart => {
                if self.sync_mode == SyncMode::External {
                    self.master_step = 0;
                    self.track_steps = [0; TRACK_COUNT];
                    self.sample_in_step = 0.0;
                    self.ext_tick_count = 0;
                    self.ext_has_pending_step = false;
                    match self.pattern_midi_mode {
                        PatternMidiMode::Play => {
                            self.playing = true;
                            self.fire_current_step(midi_out_tx);
                        }
                        PatternMidiMode::AutoImport => {
                            // Clear active pattern cleanly on DAW Start so incoming MIDI notes populate fresh
                            self.patterns[self.current_pattern].steps =
                                [[StepCell::default(); MAX_STEPS]; TRACK_COUNT];
                            self.cleared_pattern_slot = Some(self.current_pattern);
                            self.captured_count = 0;
                            self.playing = true;
                        }
                        PatternMidiMode::Disable => {
                            self.playing = false;
                        }
                    }
                }
            }
            AudioCommand::ExternalContinue => {
                if self.sync_mode == SyncMode::External
                    && self.pattern_midi_mode != PatternMidiMode::Disable
                {
                    self.playing = true;
                }
            }
            AudioCommand::ExternalStop => {
                if self.sync_mode == SyncMode::External {
                    self.playing = false;
                    self.ext_has_pending_step = false;
                }
            }
            AudioCommand::ExternalClockTick { estimated_bpm } => {
                if self.sync_mode == SyncMode::External {
                    self.bpm = estimated_bpm.clamp(40.0, 240.0);
                    self.ext_samples_since_tick = 0;
                    self.clock_locked = true;
                    if self.playing && self.pattern_midi_mode != PatternMidiMode::Disable {
                        // 24 PPQN -> 6 MIDI Clock ticks per 16th-note step
                        self.ext_tick_count = (self.ext_tick_count + 1) % 6;
                        if self.ext_tick_count == 0 {
                            let next_is_odd = (self.master_step + 1) % 2 == 1;
                            let swing_extra = if self.pattern_midi_mode == PatternMidiMode::Play {
                                ((self.swing - 0.50).max(0.0) * 2.0)
                                    * (60.0 / self.bpm)
                                    * 0.25
                                    * self.sample_rate
                            } else {
                                0.0
                            };
                            if next_is_odd && swing_extra > 4.0 {
                                self.ext_pending_swing_samples = swing_extra as usize;
                                self.ext_has_pending_step = true;
                            } else {
                                self.advance_step(midi_out_tx);
                            }
                        }
                    }
                }
            }
            AudioCommand::SelectPattern { slot, immediate } => {
                if slot < PATTERN_SLOTS {
                    if immediate || !self.playing {
                        self.current_pattern = slot;
                        self.queued_pattern = None;
                        self.master_step = 0;
                        self.track_steps = [0; TRACK_COUNT];
                    } else {
                        self.queued_pattern = Some(slot);
                    }
                }
            }
            AudioCommand::SetPatternLength { slot, length } => {
                if slot < PATTERN_SLOTS {
                    self.patterns[slot].length = length.clamp(16, MAX_STEPS);
                }
            }
            AudioCommand::SetTrackLength {
                slot,
                track,
                length,
            } => {
                if slot < PATTERN_SLOTS && track < TRACK_COUNT {
                    self.patterns[slot].track_lengths[track] = length.clamp(1, MAX_STEPS);
                }
            }
            AudioCommand::SetStep {
                slot,
                track,
                step,
                active,
                velocity,
                probability,
            } => {
                if slot < PATTERN_SLOTS && track < TRACK_COUNT && step < MAX_STEPS {
                    self.patterns[slot].steps[track][step] = StepCell {
                        active,
                        velocity: velocity.clamp(0.05, 1.0),
                        probability: probability.clamp(0.0, 1.0),
                    };
                }
            }
            AudioCommand::ClearPattern { slot } => {
                if slot < PATTERN_SLOTS {
                    self.patterns[slot].steps = [[StepCell::default(); MAX_STEPS]; TRACK_COUNT];
                }
            }
            AudioCommand::LoadPatternSlot { slot, data } => {
                if slot < PATTERN_SLOTS {
                    self.patterns[slot] = *data;
                }
            }
            AudioCommand::SetTrackParams { track, params } => {
                if track < TRACK_COUNT {
                    self.voices[track].params = params;
                }
            }
            AudioCommand::SetMasterFx(fx_params) => {
                self.fx.params = fx_params;
            }
            AudioCommand::ApplyCcValue { track, param, norm } => {
                if track < TRACK_COUNT {
                    let p = &mut self.voices[track].params;
                    let n = norm.clamp(0.0, 1.0);
                    match param {
                        CcTargetParam::Level => p.level = n * 1.15,
                        CcTargetParam::Cutoff => p.cutoff = n,
                        CcTargetParam::Decay => p.decay = n,
                        CcTargetParam::Tune => p.tune = (n * 48.0) - 24.0,
                        CcTargetParam::Drive => p.drive = n,
                        CcTargetParam::Pan => p.pan = (n * 2.0) - 1.0,
                        CcTargetParam::Resonance => p.resonance = n,
                        CcTargetParam::StartTrim => p.start_trim = n * 0.90,
                        CcTargetParam::ReverbSend => p.reverb_send = n,
                        CcTargetParam::DelaySend => p.delay_send = n,
                    }
                }
            }
            AudioCommand::LoadTrackSample { track, sample } => {
                if track < TRACK_COUNT {
                    // Send replaced Arc<SampleBuffer> off the RT thread so deallocation never occurs here
                    if let Some(old_arc) = self.voices[track].replace_sample(sample) {
                        let _ = garbage_tx.try_send(old_arc);
                    }
                }
            }
            AudioCommand::TriggerTrack {
                track,
                velocity,
                from_midi,
            } => {
                if track < TRACK_COUNT {
                    self.trigger_track_with_choke(track, velocity, !from_midi, midi_out_tx);

                    let auto_import_hit =
                        from_midi && self.pattern_midi_mode == PatternMidiMode::AutoImport;
                    if auto_import_hit && !self.playing {
                        // Auto-arm step timeline on first external MIDI note (even if DAW sends no 0xFA)
                        self.playing = true;
                        self.master_step = 0;
                        self.track_steps = [0; TRACK_COUNT];
                        self.sample_in_step = 0.0;
                        self.ext_tick_count = 0;
                    }

                    // Live capture for Auto-Import MIDI Notes OR manual REC overdub
                    if auto_import_hit || (self.playing && self.recording) {
                        let pat_idx = self.current_pattern;
                        let t_len = self.patterns[pat_idx].track_lengths[track].clamp(1, MAX_STEPS);
                        let mut step_idx = self.track_steps[track] % t_len;

                        // Quantize slightly early hits to the upcoming 16th-note step
                        let snap_next = if self.sync_mode == SyncMode::External && self.clock_locked {
                            self.ext_tick_count >= 4
                        } else {
                            let step_dur = self.step_duration_samples(self.master_step);
                            step_dur > 1.0 && self.sample_in_step > step_dur * 0.65
                        };
                        if snap_next {
                            step_idx = (step_idx + 1) % t_len;
                        }

                        let vel = velocity.clamp(0.15, 1.0);
                        self.patterns[pat_idx].steps[track][step_idx] = StepCell {
                            active: true,
                            velocity: vel,
                            probability: 1.0,
                        };
                        let ev = CapturedStepEvent {
                            slot: pat_idx,
                            track,
                            step: step_idx,
                            velocity: vel,
                        };
                        if self.captured_count < self.captured_steps.len() {
                            self.captured_steps[self.captured_count] = ev;
                            self.captured_count += 1;
                        } else {
                            let last = self.captured_steps.len() - 1;
                            self.captured_steps[last] = ev;
                        }
                    }
                }
            }
        }
    }

    #[inline]
    fn next_frame(&mut self, midi_out_tx: &Sender<MidiOutEvent>) -> (f32, f32) {
        // 1. Sample-Accurate Sequencer Clock
        if self.sync_mode == SyncMode::Internal {
            if self.playing {
                // 24 PPQN MIDI Clock Out
                let ticks_per_sample = (self.bpm.clamp(40.0, 240.0) as f64 / 60.0) * 24.0
                    / (self.sample_rate as f64);
                self.clock_tick_accum += ticks_per_sample;
                while self.clock_tick_accum >= 1.0 {
                    self.clock_tick_accum -= 1.0;
                    let _ = midi_out_tx.try_send(MidiOutEvent::ClockTick);
                }

                // Sample-accurate step counter with Swing
                let step_dur = self.step_duration_samples(self.master_step);
                self.sample_in_step += 1.0;
                if self.sample_in_step >= step_dur {
                    self.sample_in_step -= step_dur;
                    self.advance_step(midi_out_tx);
                }
            }
        } else {
            // External Slave Clock Watchdog & Swing Delay
            self.ext_samples_since_tick = self.ext_samples_since_tick.saturating_add(1);
            if self.ext_samples_since_tick > (self.sample_rate * 0.5) as usize {
                self.clock_locked = false;
            }
            if self.ext_has_pending_step {
                if self.ext_pending_swing_samples == 0 {
                    self.ext_has_pending_step = false;
                    self.advance_step(midi_out_tx);
                } else {
                    self.ext_pending_swing_samples -= 1;
                }
            } else if self.playing
                && !self.clock_locked
                && self.pattern_midi_mode == PatternMidiMode::AutoImport
            {
                // Fallback freewheel step clock when receiving external MIDI notes without 0xF8 clock
                let step_dur = self.step_duration_samples(self.master_step);
                self.sample_in_step += 1.0;
                if self.sample_in_step >= step_dur {
                    self.sample_in_step -= step_dur;
                    self.advance_step(midi_out_tx);
                }
            }
        }

        // 2. Render all 12 Hybrid Synth + Sample Tracks + Reverb/Delay Aux Sends
        let any_solo = self.voices.iter().any(|v| v.params.solo);
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        let mut rev_l = 0.0_f32;
        let mut rev_r = 0.0_f32;
        let mut dly_l = 0.0_f32;
        let mut dly_r = 0.0_f32;

        for v in &mut self.voices {
            let audible = if any_solo {
                v.params.solo
            } else {
                !v.params.mute
            };
            let (vl, vr) = v.process(self.sample_rate, audible);
            sum_l += vl;
            sum_r += vr;
            let rs = v.params.reverb_send.clamp(0.0, 1.0);
            if rs > 0.001 {
                rev_l += vl * rs;
                rev_r += vr * rs;
            }
            let ds = v.params.delay_send.clamp(0.0, 1.0);
            if ds > 0.001 {
                dly_l += vl * ds;
                dly_r += vr * ds;
            }
        }

        // 3. Master FX Bus (Chorus -> Delay/Reverb Returns -> Glue Compressor)
        let (fx_l, fx_r) = self.fx.process(
            sum_l,
            sum_r,
            rev_l,
            rev_r,
            dly_l,
            dly_r,
            self.sample_rate,
            self.bpm,
        );

        // 4. Master Gain + Transparent Brickwall Safety Limiter
        self.smooth_master += (self.master_volume - self.smooth_master) * 0.002;
        let pre_l = fx_l * self.smooth_master * 0.88;
        let pre_r = fx_r * self.smooth_master * 0.88;
        self.limiter.process(pre_l, pre_r, self.sample_rate)
    }

    fn emit_telemetry_if_due(
        &mut self,
        frames: usize,
        peak_l: f32,
        peak_r: f32,
        cpu_pct: f32,
        atomics: &RtAtomics,
        telemetry_tx: &Sender<TelemetryFrame>,
    ) {
        let mut active_voices = 0u32;
        for v in &self.voices {
            if v.is_active() {
                active_voices += 1;
            }
        }

        atomics
            .cpu_permille
            .store((cpu_pct.clamp(0.0, 100.0) * 10.0) as u32, Ordering::Relaxed);
        atomics
            .peak_l_permille
            .store((peak_l.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
        atomics
            .peak_r_permille
            .store((peak_r.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
        atomics.active_voices.store(active_voices, Ordering::Relaxed);

        self.telemetry_accum += frames;
        if self.telemetry_accum >= self.telemetry_interval {
            self.telemetry_accum = 0;
            self.telemetry_frame.playing = self.playing;
            self.telemetry_frame.sync_mode = self.sync_mode;
            self.telemetry_frame.pattern_midi_mode = self.pattern_midi_mode;
            self.telemetry_frame.clock_locked = self.clock_locked;
            self.telemetry_frame.bpm = self.bpm;
            self.telemetry_frame.current_pattern = self.current_pattern;
            self.telemetry_frame.queued_pattern = self.queued_pattern;
            self.telemetry_frame.master_step = self.master_step;
            self.telemetry_frame.track_steps = self.track_steps;
            for i in 0..TRACK_COUNT {
                self.telemetry_frame.track_flashes[i] = self.voices[i].trigger_flash();
                self.telemetry_frame.track_peaks[i] = self.voices[i].meter_peak();
            }
            self.telemetry_frame.cpu_percent = cpu_pct;
            self.telemetry_frame.peak_l = peak_l;
            self.telemetry_frame.peak_r = peak_r;
            self.telemetry_frame.comp_gr_db = self.fx.comp_gr_db();
            self.telemetry_frame.active_voices = active_voices;
            self.telemetry_frame.midi_rx = atomics.midi_rx_led.swap(false, Ordering::Relaxed);
            self.telemetry_frame.midi_tx = atomics.midi_tx_led.swap(false, Ordering::Relaxed);
            self.telemetry_frame.captured_count = self.captured_count;
            self.telemetry_frame.captured_steps = self.captured_steps;
            self.telemetry_frame.cleared_pattern_slot = self.cleared_pattern_slot;

            if telemetry_tx.try_send(self.telemetry_frame).is_ok() {
                self.captured_count = 0;
                self.cleared_pattern_slot = None;
            }
        }
    }
}

// ============================================================================
// HOST-SIDE CPAL STREAM CONTROLLER
// ============================================================================
pub struct AudioEngine {
    cmd_tx: Sender<AudioCommand>,
    cmd_rx: Receiver<AudioCommand>,
    midi_out_tx: Sender<MidiOutEvent>,
    garbage_tx: Sender<Arc<SampleBuffer>>,
    telemetry_tx: Sender<TelemetryFrame>,
    telemetry_channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>>,
    atomics: Arc<RtAtomics>,
    shadow: EngineShadowState,
    _stream: Option<Stream>,
    info: AudioHardwareInfo,
}

unsafe impl Send for AudioEngine {}

impl AudioEngine {
    pub fn new(
        cmd_tx: Sender<AudioCommand>,
        cmd_rx: Receiver<AudioCommand>,
        midi_out_tx: Sender<MidiOutEvent>,
        rx_led: Arc<AtomicBool>,
        tx_led: Arc<AtomicBool>,
        initial_settings: &AppSettings,
    ) -> Self {
        let (telemetry_tx, telemetry_rx) = bounded::<TelemetryFrame>(4);
        let (garbage_tx, garbage_rx) = bounded::<Arc<SampleBuffer>>(64);
        let telemetry_channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>> =
            Arc::new(Mutex::new(None));
        let atomics = Arc::new(RtAtomics::new(rx_led, tx_led));

        let available_drivers = list_available_drivers();
        let default_driver = available_drivers
            .first()
            .cloned()
            .unwrap_or_else(|| format!("{:?}", cpal::default_host().id()));

        let mut shadow = EngineShadowState::new();
        shadow.sync_mode = if initial_settings.sync_mode.eq_ignore_ascii_case("EXTERNAL") {
            SyncMode::External
        } else {
            SyncMode::Internal
        };
        shadow.pattern_midi_mode =
            PatternMidiMode::from_setting(initial_settings.effective_pattern_midi_mode());

        // Background 60fps telemetry forwarder thread (outside RT audio callback)
        // Also mirrors live MIDI auto-imported steps back into host shadow patterns
        let chan_ref = Arc::clone(&telemetry_channel);
        let shadow_pats_ref = Arc::clone(&shadow.patterns);
        thread::spawn(move || {
            while let Ok(frame) = telemetry_rx.recv() {
                if frame.cleared_pattern_slot.is_some() || frame.captured_count > 0 {
                    if let Ok(mut pats) = shadow_pats_ref.lock() {
                        if let Some(slot) = frame.cleared_pattern_slot {
                            if slot < PATTERN_SLOTS {
                                pats[slot].steps = [[StepCell::default(); MAX_STEPS]; TRACK_COUNT];
                            }
                        }
                        let n = frame.captured_count.min(frame.captured_steps.len());
                        for ev in frame.captured_steps.iter().take(n) {
                            if ev.slot < PATTERN_SLOTS
                                && ev.track < TRACK_COUNT
                                && ev.step < MAX_STEPS
                            {
                                pats[ev.slot].steps[ev.track][ev.step] = StepCell {
                                    active: true,
                                    velocity: ev.velocity.clamp(0.15, 1.0),
                                    probability: 1.0,
                                };
                            }
                        }
                    }
                }
                if let Ok(guard) = chan_ref.lock() {
                    if let Some(ch) = guard.as_ref() {
                        let _ = ch.send(frame);
                    }
                }
            }
        });

        // Background sample-buffer deallocator thread (keeps Vec<f32> drops off RT thread)
        thread::spawn(move || {
            while let Ok(old_buf) = garbage_rx.recv() {
                drop(old_buf);
            }
        });

        let mut engine = Self {
            cmd_tx,
            cmd_rx,
            midi_out_tx,
            garbage_tx,
            telemetry_tx,
            telemetry_channel,
            atomics,
            shadow,
            _stream: None,
            info: AudioHardwareInfo {
                driver: default_driver.clone(),
                available_drivers,
                device_name: "None".to_string(),
                available_devices: vec![],
                sample_rate: 48000,
                buffer_size: 256,
                requested_buffer_size: initial_settings.buffer_size.unwrap_or(0),
                channels: 2,
                estimated_latency_ms: 5.33,
            },
        };

        let target_driver = initial_settings.driver.clone().or(Some(default_driver));
        if let Err(err) = engine.configure_hardware(
            target_driver,
            initial_settings.device_name.clone(),
            initial_settings.buffer_size,
            initial_settings.sample_rate,
        ) {
            eprintln!("[HYBRID-12 cpal] saved audio config failed ({}), falling back to default", err);
            let _ = engine.configure_hardware(None, None, None, None);
        }

        engine
    }

    pub fn set_telemetry_channel(&self, ch: Channel<TelemetryFrame>) {
        if let Ok(mut guard) = self.telemetry_channel.lock() {
            *guard = Some(ch);
        }
    }

    pub fn info(&self) -> AudioHardwareInfo {
        self.info.clone()
    }

    pub fn export_patterns_json(&self) -> Vec<PatternJson> {
        self.shadow
            .patterns
            .lock()
            .map(|pats| pats.iter().map(|p| p.to_json()).collect())
            .unwrap_or_default()
    }

    pub fn current_fx_params(&self) -> MasterFxParams {
        self.shadow.fx_params
    }

    pub fn send(&mut self, cmd: AudioCommand) {
        // Mirror stateful mutations into shadow so hot-swapping audio devices preserves state
        match &cmd {
            AudioCommand::SetBpm(b) => self.shadow.bpm = b.clamp(40.0, 240.0),
            AudioCommand::SetSwing(s) => self.shadow.swing = s.clamp(0.50, 0.75),
            AudioCommand::SetMasterVolume(v) => self.shadow.master_volume = v.clamp(0.0, 1.2),
            AudioCommand::SetSyncMode(m) => self.shadow.sync_mode = *m,
            AudioCommand::SetSlavePlayPattern(v) => {
                self.shadow.pattern_midi_mode = if *v {
                    PatternMidiMode::Play
                } else {
                    PatternMidiMode::Disable
                };
            }
            AudioCommand::SetPatternMidiMode(m) => self.shadow.pattern_midi_mode = *m,
            AudioCommand::SetMasterFx(fx) => self.shadow.fx_params = *fx,
            AudioCommand::SelectPattern { slot, .. } if *slot < PATTERN_SLOTS => {
                self.shadow.current_pattern = *slot;
            }
            AudioCommand::SetPatternLength { slot, length } if *slot < PATTERN_SLOTS => {
                if let Ok(mut pats) = self.shadow.patterns.lock() {
                    pats[*slot].length = (*length).clamp(16, MAX_STEPS);
                }
            }
            AudioCommand::SetTrackLength {
                slot,
                track,
                length,
            } if *slot < PATTERN_SLOTS && *track < TRACK_COUNT => {
                if let Ok(mut pats) = self.shadow.patterns.lock() {
                    pats[*slot].track_lengths[*track] = (*length).clamp(1, MAX_STEPS);
                }
            }
            AudioCommand::SetStep {
                slot,
                track,
                step,
                active,
                velocity,
                probability,
            } if *slot < PATTERN_SLOTS && *track < TRACK_COUNT && *step < MAX_STEPS => {
                if let Ok(mut pats) = self.shadow.patterns.lock() {
                    pats[*slot].steps[*track][*step] = StepCell {
                        active: *active,
                        velocity: velocity.clamp(0.05, 1.0),
                        probability: probability.clamp(0.0, 1.0),
                    };
                }
            }
            AudioCommand::ClearPattern { slot } if *slot < PATTERN_SLOTS => {
                if let Ok(mut pats) = self.shadow.patterns.lock() {
                    pats[*slot].steps = [[StepCell::default(); MAX_STEPS]; TRACK_COUNT];
                }
            }
            AudioCommand::LoadPatternSlot { slot, data } if *slot < PATTERN_SLOTS => {
                if let Ok(mut pats) = self.shadow.patterns.lock() {
                    pats[*slot] = (**data).clone();
                }
            }
            AudioCommand::SetTrackParams { track, params } if *track < TRACK_COUNT => {
                self.shadow.track_params[*track] = *params;
            }
            AudioCommand::LoadTrackSample { track, sample } if *track < TRACK_COUNT => {
                self.shadow.track_samples[*track] = sample.clone();
            }
            _ => {}
        }
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn configure_hardware(
        &mut self,
        preferred_driver: Option<String>,
        preferred_device: Option<String>,
        preferred_buffer: Option<u32>,
        preferred_sr: Option<u32>,
    ) -> Result<AudioHardwareInfo, String> {
        let available_drivers = list_available_drivers();
        let host = resolve_host(preferred_driver.as_deref());
        let driver_name = format!("{:?}", host.id());

        let available_devices: Vec<String> = host
            .output_devices()
            .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();

        let device = if let Some(ref target) = preferred_device {
            if target.is_empty() {
                host.default_output_device()
                    .ok_or_else(|| "No default audio output device found".to_string())?
            } else {
                host.output_devices()
                    .map_err(|e| e.to_string())?
                    .find(|d| d.name().ok().as_deref() == Some(target.as_str()))
                    .or_else(|| host.default_output_device())
                    .ok_or_else(|| format!("Output device '{}' not found", target))?
            }
        } else {
            host.default_output_device()
                .ok_or_else(|| "No default audio output device found".to_string())?
        };

        let device_name = device
            .name()
            .unwrap_or_else(|_| "Default Audio Device".to_string());

        let supported = device
            .default_output_config()
            .map_err(|e| format!("Failed to query default output config: {}", e))?;

        let channels = supported.channels();
        let sample_format = supported.sample_format();
        let default_sr = supported.sample_rate().0;

        self._stream = None;

        let mut config: StreamConfig = supported.into();
        if let Some(req_sr) = preferred_sr {
            if (44100..=192000).contains(&req_sr) {
                config.sample_rate = SampleRate(req_sr);
            }
        }

        let req_buf = preferred_buffer.unwrap_or(0);
        let (stream, actual_sr, actual_buf) = if req_buf > 0 {
            config.buffer_size = BufferSize::Fixed(req_buf);
            match self.build_stream(&device, &config, sample_format, config.sample_rate.0, channels)
            {
                Ok(s) => (s, config.sample_rate.0, req_buf),
                Err(_) => {
                    config.sample_rate = SampleRate(default_sr);
                    config.buffer_size = BufferSize::Default;
                    let s =
                        self.build_stream(&device, &config, sample_format, default_sr, channels)?;
                    (s, default_sr, 256)
                }
            }
        } else {
            config.buffer_size = BufferSize::Default;
            match self.build_stream(&device, &config, sample_format, config.sample_rate.0, channels)
            {
                Ok(s) => (s, config.sample_rate.0, 256),
                Err(_) => {
                    config.sample_rate = SampleRate(default_sr);
                    let s =
                        self.build_stream(&device, &config, sample_format, default_sr, channels)?;
                    (s, default_sr, 256)
                }
            }
        };

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {}", e))?;

        self._stream = Some(stream);
        self.info = AudioHardwareInfo {
            driver: driver_name,
            available_drivers,
            device_name,
            available_devices,
            sample_rate: actual_sr,
            buffer_size: actual_buf,
            requested_buffer_size: req_buf,
            channels,
            estimated_latency_ms:
                ((actual_buf as f32 / actual_sr as f32) * 1000.0 * 100.0).round() / 100.0,
        };

        Ok(self.info.clone())
    }

    fn build_stream(
        &self,
        device: &cpal::Device,
        config: &StreamConfig,
        sample_format: SampleFormat,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Stream, String> {
        let rx = self.cmd_rx.clone();
        let midi_out_tx = self.midi_out_tx.clone();
        let garbage_tx = self.garbage_tx.clone();
        let telemetry_tx = self.telemetry_tx.clone();
        let atomics = Arc::clone(&self.atomics);
        let mut dsp = SequencerDsp::from_shadow(sample_rate as f32, &self.shadow);
        let ch_count = channels.max(1) as usize;
        let sr_f = sample_rate.max(22050) as f32;

        let err_fn = |err| {
            eprintln!("[HYBRID-12 cpal] stream error: {}", err);
        };

        match sample_format {
            SampleFormat::F32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [f32], _| {
                        let t0 = Instant::now();
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd, &midi_out_tx, &garbage_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut pk_l = 0.0_f32;
                        let mut pk_r = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            pk_l = pk_l.max(l.abs());
                            pk_r = pk_r.max(r.abs());
                            if ch_count == 1 {
                                frame[0] = (l + r) * 0.5;
                            } else {
                                frame[0] = l;
                                frame[1] = r;
                                for extra in frame.iter_mut().skip(2) {
                                    *extra = 0.0;
                                }
                            }
                        }
                        let budget = (frames.max(1) as f32) / sr_f;
                        let cpu = (t0.elapsed().as_secs_f32() / budget) * 100.0;
                        dsp.emit_telemetry_if_due(frames, pk_l, pk_r, cpu, &atomics, &telemetry_tx);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::I16 => device
                .build_output_stream(
                    config,
                    move |data: &mut [i16], _| {
                        let t0 = Instant::now();
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd, &midi_out_tx, &garbage_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut pk_l = 0.0_f32;
                        let mut pk_r = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            pk_l = pk_l.max(l.abs());
                            pk_r = pk_r.max(r.abs());
                            let il = (l * i16::MAX as f32) as i16;
                            let ir = (r * i16::MAX as f32) as i16;
                            if ch_count == 1 {
                                frame[0] = ((il as i32 + ir as i32) / 2) as i16;
                            } else {
                                frame[0] = il;
                                frame[1] = ir;
                                for extra in frame.iter_mut().skip(2) {
                                    *extra = 0;
                                }
                            }
                        }
                        let budget = (frames.max(1) as f32) / sr_f;
                        let cpu = (t0.elapsed().as_secs_f32() / budget) * 100.0;
                        dsp.emit_telemetry_if_due(frames, pk_l, pk_r, cpu, &atomics, &telemetry_tx);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::U16 => device
                .build_output_stream(
                    config,
                    move |data: &mut [u16], _| {
                        let t0 = Instant::now();
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd, &midi_out_tx, &garbage_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut pk_l = 0.0_f32;
                        let mut pk_r = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            pk_l = pk_l.max(l.abs());
                            pk_r = pk_r.max(r.abs());
                            let ul = ((l * 0.5 + 0.5) * u16::MAX as f32) as u16;
                            let ur = ((r * 0.5 + 0.5) * u16::MAX as f32) as u16;
                            if ch_count == 1 {
                                frame[0] = ((ul as u32 + ur as u32) / 2) as u16;
                            } else {
                                frame[0] = ul;
                                frame[1] = ur;
                                for extra in frame.iter_mut().skip(2) {
                                    *extra = u16::MAX / 2;
                                }
                            }
                        }
                        let budget = (frames.max(1) as f32) / sr_f;
                        let cpu = (t0.elapsed().as_secs_f32() / budget) * 100.0;
                        dsp.emit_telemetry_if_due(frames, pk_l, pk_r, cpu, &atomics, &telemetry_tx);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::I32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [i32], _| {
                        let t0 = Instant::now();
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd, &midi_out_tx, &garbage_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut pk_l = 0.0_f32;
                        let mut pk_r = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            pk_l = pk_l.max(l.abs());
                            pk_r = pk_r.max(r.abs());
                            let il = (l * 2_147_483_520.0_f32) as i32;
                            let ir = (r * 2_147_483_520.0_f32) as i32;
                            if ch_count == 1 {
                                frame[0] = ((il as i64 + ir as i64) / 2) as i32;
                            } else {
                                frame[0] = il;
                                frame[1] = ir;
                                for extra in frame.iter_mut().skip(2) {
                                    *extra = 0;
                                }
                            }
                        }
                        let budget = (frames.max(1) as f32) / sr_f;
                        let cpu = (t0.elapsed().as_secs_f32() / budget) * 100.0;
                        dsp.emit_telemetry_if_due(frames, pk_l, pk_r, cpu, &atomics, &telemetry_tx);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            other => Err(format!("Unsupported sample format: {:?}", other)),
        }
    }
}

fn list_available_drivers() -> Vec<String> {
    cpal::available_hosts()
        .into_iter()
        .map(|id| format!("{:?}", id))
        .collect()
}

fn resolve_host(preferred_driver: Option<&str>) -> cpal::Host {
    if let Some(name) = preferred_driver {
        for host_id in cpal::available_hosts() {
            if format!("{:?}", host_id).eq_ignore_ascii_case(name) {
                if let Ok(h) = cpal::host_from_id(host_id) {
                    return h;
                }
            }
        }
    }
    #[cfg(feature = "asio")]
    {
        if let Ok(h) = cpal::host_from_id(cpal::HostId::Asio) {
            if h.output_devices().map(|mut d| d.next().is_some()).unwrap_or(false) {
                return h;
            }
        }
    }
    #[cfg(feature = "jack")]
    {
        if let Ok(h) = cpal::host_from_id(cpal::HostId::Jack) {
            if h.output_devices().map(|mut d| d.next().is_some()).unwrap_or(false) {
                return h;
            }
        }
    }
    cpal::default_host()
}
