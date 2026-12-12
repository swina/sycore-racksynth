use crate::aether_swarm::{AetherSwarmDsp, SwarmMacros, SwarmTelemetry};
use crate::kinetic_perc::{KineticPercDsp, PercMacros, PercTelemetry, RingParamsUpdate, RING_COUNT};
use crate::midi::MidiOutEvent;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, SampleRate, Stream, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::ipc::Channel;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CouplingParams {
    pub shockwave_amount: f32,
    pub drum_resonator_send: f32,
    pub sync_quantize: bool,
}

impl Default for CouplingParams {
    fn default() -> Self {
        Self {
            shockwave_amount: 0.55,
            drum_resonator_send: 0.38,
            sync_quantize: true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum EngineCommand {
    // Master Transport & Coupling
    SetPlaying(bool),
    SetBpm(f32),
    SetMasterVolume(f32),
    SetCoupling(CouplingParams),

    // AETHER-SWARM
    SwarmNoteOn { note: u8, velocity: f32 },
    SwarmNoteOff { note: u8 },
    SwarmSetSustain(bool),
    SwarmSetDroneHold { enabled: bool, base_note: u8 },
    SwarmAllNotesOff,
    SwarmSetMacros(SwarmMacros),
    SwarmSetTemperature(f32),
    SwarmSetMaterial(f32),
    SwarmSetPitchBend(f32),
    SwarmSetAttractor { x: f32, y: f32 },
    SwarmInjectImpulse(f32),
    SwarmSetMuted(bool),

    // KINETIC-PERC
    PercSetMacros(PercMacros),
    PercSetRingParams(RingParamsUpdate),
    PercSetEuclidean { ring: usize, steps: usize, pulses: usize, rotation: usize },
    PercToggleStep { ring: usize, step: usize },
    PercTrigger { ring: usize, velocity: f32 },
    PercLoadPreset(u8),
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryFrame {
    pub swarm: SwarmTelemetry,
    pub perc: PercTelemetry,
    pub playing: bool,
    pub bpm: f32,
    pub beat_phase: f32,
    pub cpu_percent: f32,
    pub active_voices: u32,
    pub master_peak: f32,
    pub shockwave_amount: f32,
    pub drum_resonator_send: f32,
    pub sync_quantize: bool,
}

impl Default for TelemetryFrame {
    fn default() -> Self {
        Self {
            swarm: SwarmTelemetry::default(),
            perc: PercTelemetry::default(),
            playing: false,
            bpm: 120.0,
            beat_phase: 0.0,
            cpu_percent: 0.0,
            active_voices: 0,
            master_peak: 0.0,
            shockwave_amount: 0.55,
            drum_resonator_send: 0.38,
            sync_quantize: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEngineInfo {
    pub backend: String,
    pub device_name: String,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub channels: u16,
    pub estimated_latency_ms: f32,
    pub available_devices: Vec<String>,
    pub supported_buffer_sizes: Vec<u32>,
}

/// Shared lock-free atomic counters written by the cpal RT callback and read anywhere.
pub struct RtAtomics {
    pub cpu_permille: AtomicU32,
    pub active_voices: AtomicU32,
    pub peak_permille: AtomicU32,
    pub playing: AtomicBool,
}

impl Default for RtAtomics {
    fn default() -> Self {
        Self {
            cpu_permille: AtomicU32::new(0),
            active_voices: AtomicU32::new(0),
            peak_permille: AtomicU32::new(0),
            playing: AtomicBool::new(false),
        }
    }
}

/// Complete real-time processor owned exclusively by the cpal audio thread.
/// ZERO mutexes, ZERO heap allocations inside `process_block`.
struct MasterDspState {
    sample_rate: f32,
    swarm: AetherSwarmDsp,
    perc: KineticPercDsp,
    coupling: CouplingParams,

    playing: bool,
    bpm: f32,
    beat_phase: f32,
    midi_clock_accum: f32,

    master_volume: f32,
    smooth_master: f32,

    telemetry_accum: usize,
    telemetry_interval: usize,
    telemetry_buf: TelemetryFrame,
}

impl MasterDspState {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(22050.0);
        Self {
            sample_rate: sr,
            swarm: AetherSwarmDsp::new(sr),
            perc: KineticPercDsp::new(sr),
            coupling: CouplingParams::default(),
            playing: false,
            bpm: 120.0,
            beat_phase: 0.0,
            midi_clock_accum: 0.0,
            master_volume: 0.80,
            smooth_master: 0.80,
            telemetry_accum: 0,
            telemetry_interval: ((sr / 60.0).round() as usize).max(256),
            telemetry_buf: TelemetryFrame::default(),
        }
    }

    fn handle_command(&mut self, cmd: EngineCommand, midi_out_tx: &Sender<MidiOutEvent>) {
        match cmd {
            EngineCommand::SetPlaying(play) => {
                if play && !self.playing {
                    self.beat_phase = 0.0;
                    self.midi_clock_accum = 0.0;
                    self.perc.reset_playheads();
                    let _ = midi_out_tx.try_send(MidiOutEvent::TransportStart);
                } else if !play && self.playing {
                    let _ = midi_out_tx.try_send(MidiOutEvent::TransportStop);
                }
                self.playing = play;
            }
            EngineCommand::SetBpm(bpm) => {
                self.bpm = bpm.clamp(40.0, 240.0);
            }
            EngineCommand::SetMasterVolume(v) => {
                self.master_volume = v.clamp(0.0, 1.2);
            }
            EngineCommand::SetCoupling(c) => {
                self.coupling = CouplingParams {
                    shockwave_amount: c.shockwave_amount.clamp(0.0, 1.0),
                    drum_resonator_send: c.drum_resonator_send.clamp(0.0, 1.0),
                    sync_quantize: c.sync_quantize,
                };
            }
            EngineCommand::SwarmNoteOn { note, velocity } => self.swarm.note_on(note, velocity),
            EngineCommand::SwarmNoteOff { note } => self.swarm.note_off(note),
            EngineCommand::SwarmSetSustain(down) => self.swarm.set_sustain(down),
            EngineCommand::SwarmSetDroneHold { enabled, base_note } => {
                self.swarm.set_drone_hold(enabled, base_note)
            }
            EngineCommand::SwarmAllNotesOff => self.swarm.all_notes_off(),
            EngineCommand::SwarmSetMacros(m) => self.swarm.set_macros(m),
            EngineCommand::SwarmSetTemperature(t) => self.swarm.set_temperature(t),
            EngineCommand::SwarmSetMaterial(m) => self.swarm.set_material(m),
            EngineCommand::SwarmSetPitchBend(o) => self.swarm.set_pitch_bend(o),
            EngineCommand::SwarmSetAttractor { x, y } => self.swarm.set_attractor(x, y),
            EngineCommand::SwarmInjectImpulse(s) => self.swarm.inject_impulse(s),
            EngineCommand::SwarmSetMuted(m) => self.swarm.set_muted(m),
            EngineCommand::PercSetMacros(m) => self.perc.set_macros(m),
            EngineCommand::PercSetRingParams(u) => self.perc.set_ring_params(u),
            EngineCommand::PercSetEuclidean {
                ring,
                steps,
                pulses,
                rotation,
            } => self.perc.set_ring_euclidean(ring, steps, pulses, rotation),
            EngineCommand::PercToggleStep { ring, step } => self.perc.toggle_ring_step(ring, step),
            EngineCommand::PercTrigger { ring, velocity } => {
                let shock = self.perc.trigger_voice(ring, velocity);
                if shock > 0.005 && self.coupling.shockwave_amount > 0.005 {
                    self.swarm
                        .apply_kinetic_shockwave(shock, self.coupling.shockwave_amount);
                }
                let _ = midi_out_tx.try_send(MidiOutEvent::DrumTrigger {
                    ring,
                    velocity: ((velocity * 127.0).round() as u8).clamp(16, 127),
                });
            }
            EngineCommand::PercLoadPreset(id) => self.perc.load_preset(id),
        }
    }

    #[inline]
    fn next_frame(&mut self, midi_out_tx: &Sender<MidiOutEvent>) -> (f32, f32) {
        let beat_delta = if self.playing {
            (self.bpm / 60.0) / self.sample_rate
        } else {
            0.0
        };

        if self.playing {
            self.beat_phase = (self.beat_phase + beat_delta).fract();
            // 24 PPQN sample-accurate MIDI Clock Out
            self.midi_clock_accum += beat_delta * 24.0;
            while self.midi_clock_accum >= 1.0 {
                self.midi_clock_accum -= 1.0;
                let _ = midi_out_tx.try_send(MidiOutEvent::ClockTick);
            }
        }

        // 1. Step KINETIC-PERC sample-accurate polymetric sequencer & 5 physical drum voices
        let perc_out = self.perc.next_frame(
            self.playing,
            beat_delta,
            self.bpm,
            self.coupling.drum_resonator_send,
        );

        // Emit GM Drum Note Out for any triggered rings (lock-free try_send)
        for ring in 0..RING_COUNT {
            let vel = perc_out.triggered_velocities[ring];
            if vel > 0 {
                let _ = midi_out_tx.try_send(MidiOutEvent::DrumTrigger { ring, velocity: vel });
            }
        }

        // 2. Physical Cross-Coupling: KINETIC SHOCKWAVE -> AETHER-SWARM 32 Agents
        if perc_out.shockwave_impulse > 0.005 && self.coupling.shockwave_amount > 0.005 {
            self.swarm.apply_kinetic_shockwave(
                perc_out.shockwave_impulse,
                self.coupling.shockwave_amount,
            );
        }

        // 3. Step AETHER-SWARM with Drum -> 3-Band Resonator Send
        let (swarm_l, swarm_r) = self.swarm.next_frame_coupled(
            perc_out.resonator_send,
            self.beat_phase,
            self.coupling.sync_quantize,
        );

        // 4. Master Sum + Soft Limiter / Saturator
        self.smooth_master += (self.master_volume - self.smooth_master) * 0.002;
        let sum_l = (perc_out.dry_l + swarm_l) * self.smooth_master * 0.92;
        let sum_r = (perc_out.dry_r + swarm_r) * self.smooth_master * 0.92;

        let out_l = sum_l.tanh() * 0.96;
        let out_r = sum_r.tanh() * 0.96;
        (out_l, out_r)
    }

    fn emit_telemetry_if_due(
        &mut self,
        frames_processed: usize,
        block_peak: f32,
        cpu_pct: f32,
        atomics: &RtAtomics,
        telemetry_tx: &Sender<TelemetryFrame>,
    ) {
        let voices = self.swarm.active_voice_count() + self.perc.active_voice_count();
        atomics
            .cpu_permille
            .store((cpu_pct.clamp(0.0, 100.0) * 10.0) as u32, Ordering::Relaxed);
        atomics.active_voices.store(voices, Ordering::Relaxed);
        atomics
            .peak_permille
            .store((block_peak.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
        atomics.playing.store(self.playing, Ordering::Relaxed);

        self.telemetry_accum += frames_processed;
        if self.telemetry_accum >= self.telemetry_interval {
            self.telemetry_accum = 0;
            self.swarm.fill_telemetry(&mut self.telemetry_buf.swarm);
            self.perc.fill_telemetry(&mut self.telemetry_buf.perc);
            self.telemetry_buf.playing = self.playing;
            self.telemetry_buf.bpm = self.bpm;
            self.telemetry_buf.beat_phase = self.beat_phase;
            self.telemetry_buf.cpu_percent = cpu_pct;
            self.telemetry_buf.active_voices = voices;
            self.telemetry_buf.master_peak = block_peak;
            self.telemetry_buf.shockwave_amount = self.coupling.shockwave_amount;
            self.telemetry_buf.drum_resonator_send = self.coupling.drum_resonator_send;
            self.telemetry_buf.sync_quantize = self.coupling.sync_quantize;

            // Non-blocking lock-free try_send (drops frame if UI falls behind; never blocks RT!)
            let _ = telemetry_tx.try_send(self.telemetry_buf);
        }
    }
}

pub struct MasterAudioEngine {
    cmd_tx: Sender<EngineCommand>,
    cmd_rx: Receiver<EngineCommand>,
    midi_out_tx: Sender<MidiOutEvent>,
    telemetry_tx: Sender<TelemetryFrame>,
    telemetry_channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>>,
    atomics: Arc<RtAtomics>,
    _stream: Option<Stream>,
    info: AudioEngineInfo,
}

unsafe impl Send for MasterAudioEngine {}

impl MasterAudioEngine {
    pub fn new_with_channels(
        cmd_tx: Sender<EngineCommand>,
        cmd_rx: Receiver<EngineCommand>,
        midi_out_tx: Sender<MidiOutEvent>,
    ) -> Result<Self, String> {
        let (telemetry_tx, telemetry_rx) = bounded::<TelemetryFrame>(4);
        let telemetry_channel: Arc<Mutex<Option<Channel<TelemetryFrame>>>> =
            Arc::new(Mutex::new(None));
        let atomics = Arc::new(RtAtomics::default());

        // Dedicated 60fps Telemetry Forwarder Thread (outside RT audio callback)
        let chan_ref = Arc::clone(&telemetry_channel);
        thread::spawn(move || {
            while let Ok(frame) = telemetry_rx.recv() {
                if let Ok(guard) = chan_ref.lock() {
                    if let Some(ch) = guard.as_ref() {
                        let _ = ch.send(frame);
                    }
                }
            }
        });

        let mut engine = Self {
            cmd_tx,
            cmd_rx,
            midi_out_tx,
            telemetry_tx,
            telemetry_channel,
            atomics,
            _stream: None,
            info: AudioEngineInfo {
                backend: host_name(),
                device_name: "None".to_string(),
                sample_rate: 48000,
                buffer_size: 256,
                channels: 2,
                estimated_latency_ms: 5.33,
                available_devices: vec![],
                supported_buffer_sizes: vec![0, 128, 256, 512, 1024],
            },
        };

        if let Err(err) = engine.configure_device(None, None, None) {
            eprintln!(
                "[AETHER-KINETIC cpal] default audio output unavailable at startup: {}",
                err
            );
        }

        Ok(engine)
    }

    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn set_telemetry_channel(&self, channel: Channel<TelemetryFrame>) {
        if let Ok(mut guard) = self.telemetry_channel.lock() {
            *guard = Some(channel);
        }
    }

    pub fn info(&self) -> AudioEngineInfo {
        self.info.clone()
    }

    pub fn atomic_meters(&self) -> (f32, u32, f32, bool) {
        (
            self.atomics.cpu_permille.load(Ordering::Relaxed) as f32 / 10.0,
            self.atomics.active_voices.load(Ordering::Relaxed),
            self.atomics.peak_permille.load(Ordering::Relaxed) as f32 / 1000.0,
            self.atomics.playing.load(Ordering::Relaxed),
        )
    }

    pub fn configure_device(
        &mut self,
        preferred_device: Option<String>,
        preferred_buffer_size: Option<u32>,
        preferred_sample_rate: Option<u32>,
    ) -> Result<AudioEngineInfo, String> {
        let host = select_host();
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
            .map_err(|e| format!("Failed to get default output config: {}", e))?;

        let channels = supported.channels();
        let sample_format = supported.sample_format();
        let default_sr = supported.sample_rate().0;

        self._stream = None;

        let mut config: StreamConfig = supported.into();
        if let Some(req_sr) = preferred_sample_rate {
            if req_sr >= 44100 && req_sr <= 192000 {
                config.sample_rate = SampleRate(req_sr);
            }
        }

        let requested_buf = preferred_buffer_size.unwrap_or(0);
        let use_pro_fixed = cfg!(any(feature = "asio", feature = "jack"));

        let (stream, actual_sr, actual_buf) = if requested_buf > 0 {
            config.buffer_size = BufferSize::Fixed(requested_buf);
            match self.build_stream(&device, &config, sample_format, config.sample_rate.0, channels) {
                Ok(s) => (s, config.sample_rate.0, requested_buf),
                Err(_) => {
                    // Fallback to device default SR & default buffer if requested combo rejected
                    config.sample_rate = SampleRate(default_sr);
                    config.buffer_size = BufferSize::Default;
                    let s = self.build_stream(&device, &config, sample_format, default_sr, channels)?;
                    (s, default_sr, 256)
                }
            }
        } else if use_pro_fixed {
            config.buffer_size = BufferSize::Fixed(256);
            match self.build_stream(&device, &config, sample_format, config.sample_rate.0, channels) {
                Ok(s) => (s, config.sample_rate.0, 256),
                Err(_) => {
                    config.sample_rate = SampleRate(default_sr);
                    config.buffer_size = BufferSize::Default;
                    let s = self.build_stream(&device, &config, sample_format, default_sr, channels)?;
                    (s, default_sr, 256)
                }
            }
        } else {
            config.buffer_size = BufferSize::Default;
            match self.build_stream(&device, &config, sample_format, config.sample_rate.0, channels) {
                Ok(s) => (s, config.sample_rate.0, 256),
                Err(_) => {
                    config.sample_rate = SampleRate(default_sr);
                    let s = self.build_stream(&device, &config, sample_format, default_sr, channels)?;
                    (s, default_sr, 256)
                }
            }
        };

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {}", e))?;

        self._stream = Some(stream);
        self.info = AudioEngineInfo {
            backend: host_name(),
            device_name,
            sample_rate: actual_sr,
            buffer_size: actual_buf,
            channels,
            estimated_latency_ms:
                ((actual_buf as f32 / actual_sr as f32) * 1000.0 * 100.0).round() / 100.0,
            available_devices,
            supported_buffer_sizes: vec![0, 128, 256, 512, 1024],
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
        let telemetry_tx = self.telemetry_tx.clone();
        let atomics = Arc::clone(&self.atomics);
        let mut dsp = MasterDspState::new(sample_rate as f32);
        let ch_count = channels.max(1) as usize;
        let sr_f = sample_rate.max(22050) as f32;

        let err_fn = |err| {
            eprintln!("[AETHER-KINETIC cpal] audio stream error: {}", err);
        };

        match sample_format {
            SampleFormat::F32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [f32], _| {
                        let t0 = Instant::now();
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd, &midi_out_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut peak = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            peak = peak.max(l.abs()).max(r.abs());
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
                        let budget_sec = (frames.max(1) as f32) / sr_f;
                        let cpu_pct = (t0.elapsed().as_secs_f32() / budget_sec) * 100.0;
                        dsp.emit_telemetry_if_due(frames, peak, cpu_pct, &atomics, &telemetry_tx);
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
                            dsp.handle_command(cmd, &midi_out_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut peak = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            peak = peak.max(l.abs()).max(r.abs());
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
                        let budget_sec = (frames.max(1) as f32) / sr_f;
                        let cpu_pct = (t0.elapsed().as_secs_f32() / budget_sec) * 100.0;
                        dsp.emit_telemetry_if_due(frames, peak, cpu_pct, &atomics, &telemetry_tx);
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
                            dsp.handle_command(cmd, &midi_out_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut peak = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            peak = peak.max(l.abs()).max(r.abs());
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
                        let budget_sec = (frames.max(1) as f32) / sr_f;
                        let cpu_pct = (t0.elapsed().as_secs_f32() / budget_sec) * 100.0;
                        dsp.emit_telemetry_if_due(frames, peak, cpu_pct, &atomics, &telemetry_tx);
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
                            dsp.handle_command(cmd, &midi_out_tx);
                        }
                        let frames = data.len() / ch_count;
                        let mut peak = 0.0_f32;
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame(&midi_out_tx);
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            peak = peak.max(l.abs()).max(r.abs());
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
                        let budget_sec = (frames.max(1) as f32) / sr_f;
                        let cpu_pct = (t0.elapsed().as_secs_f32() / budget_sec) * 100.0;
                        dsp.emit_telemetry_if_due(frames, peak, cpu_pct, &atomics, &telemetry_tx);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            other => Err(format!("Unsupported sample format: {:?}", other)),
        }
    }
}

fn select_host() -> cpal::Host {
    #[cfg(feature = "asio")]
    {
        if let Ok(asio_host) = cpal::host_from_id(cpal::HostId::Asio) {
            let has_output = asio_host
                .output_devices()
                .map(|mut devs| devs.next().is_some())
                .unwrap_or(false);
            if has_output {
                return asio_host;
            }
        }
    }
    #[cfg(feature = "jack")]
    {
        if let Ok(jack_host) = cpal::host_from_id(cpal::HostId::Jack) {
            let has_output = jack_host
                .output_devices()
                .map(|mut devs| devs.next().is_some())
                .unwrap_or(false);
            if has_output {
                return jack_host;
            }
        }
    }
    cpal::default_host()
}

fn host_name() -> String {
    let host = select_host();
    format!("{:?}", host.id())
}
