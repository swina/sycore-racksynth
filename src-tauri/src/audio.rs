use crate::dsp::{DspCommand, SynthDsp, TelemetrySnapshot};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig};
use crossbeam_channel::{bounded, Receiver, Sender};
use serde::Serialize;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeAudioInfo {
    pub backend: String,
    pub device_name: String,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub channels: u16,
    pub estimated_latency_ms: f32,
    pub available_devices: Vec<String>,
}

pub struct NativeAudioEngine {
    cmd_tx: Sender<DspCommand>,
    cmd_rx: Receiver<DspCommand>,
    telemetry: Arc<Mutex<TelemetrySnapshot>>,
    _stream: Option<Stream>,
    info: NativeAudioInfo,
}

// Stream is managed strictly under Mutex on the Tauri backend state
unsafe impl Send for NativeAudioEngine {}

impl NativeAudioEngine {
    pub fn new() -> Result<Self, String> {
        let (cmd_tx, cmd_rx) = bounded::<DspCommand>(1024);
        let telemetry = Arc::new(Mutex::new(TelemetrySnapshot::default()));

        let mut engine = Self {
            cmd_tx,
            cmd_rx,
            telemetry,
            _stream: None,
            info: NativeAudioInfo {
                backend: host_name(),
                device_name: "None".to_string(),
                sample_rate: 48000,
                buffer_size: 128,
                channels: 2,
                estimated_latency_ms: 2.67,
                available_devices: vec![],
            },
        };

        engine.open_device(None)?;
        Ok(engine)
    }

    pub fn command_sender(&self) -> Sender<DspCommand> {
        self.cmd_tx.clone()
    }

    pub fn send(&self, cmd: DspCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn info(&self) -> NativeAudioInfo {
        self.info.clone()
    }

    pub fn telemetry_snapshot(&self) -> TelemetrySnapshot {
        if let Ok(guard) = self.telemetry.lock() {
            guard.clone()
        } else {
            TelemetrySnapshot::default()
        }
    }

    pub fn open_device(&mut self, preferred_name: Option<String>) -> Result<NativeAudioInfo, String> {
        let host = select_host();
        let available_devices: Vec<String> = host
            .output_devices()
            .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default();

        let device = if let Some(ref target) = preferred_name {
            host.output_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().ok().as_deref() == Some(target.as_str()))
                .ok_or_else(|| format!("Output device '{}' not found", target))?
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

        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels();
        let sample_format = supported.sample_format();

        // Drop old stream before opening new one
        self._stream = None;

        // Use OS driver native period on shared-mode hosts (WASAPI/CoreAudio/ALSA)
        // to eliminate fixed-128 buffer-size jitter/dropouts; use fixed 256 only on pro ASIO/JACK drivers.
        let mut config: StreamConfig = supported.into();
        let use_fixed_pro_buffer = cfg!(any(feature = "asio", feature = "jack"));
        let (stream, actual_buffer) = if use_fixed_pro_buffer {
            let preferred_buffer = 256_u32;
            config.buffer_size = BufferSize::Fixed(preferred_buffer);
            match self.build_stream(&device, &config, sample_format, sample_rate, channels) {
                Ok(s) => (s, preferred_buffer),
                Err(_) => {
                    config.buffer_size = BufferSize::Default;
                    let s = self.build_stream(&device, &config, sample_format, sample_rate, channels)?;
                    (s, 256)
                }
            }
        } else {
            config.buffer_size = BufferSize::Default;
            let s = self.build_stream(&device, &config, sample_format, sample_rate, channels)?;
            (s, 256)
        };

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {}", e))?;

        self._stream = Some(stream);
        self.info = NativeAudioInfo {
            backend: host_name(),
            device_name,
            sample_rate,
            buffer_size: actual_buffer,
            channels,
            estimated_latency_ms: ((actual_buffer as f32 / sample_rate as f32) * 1000.0 * 100.0).round() / 100.0,
            available_devices,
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
        let telemetry = Arc::clone(&self.telemetry);
        let mut dsp = SynthDsp::new(sample_rate as f32);
        let ch_count = channels.max(1) as usize;

        let err_fn = |err| {
            eprintln!("[RackSynth cpal] audio stream error: {}", err);
        };

        match sample_format {
            SampleFormat::F32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [f32], _| {
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd);
                        }
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame();
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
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
                        if let Ok(mut guard) = telemetry.try_lock() {
                            dsp.copy_telemetry(&mut guard);
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::I16 => device
                .build_output_stream(
                    config,
                    move |data: &mut [i16], _| {
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd);
                        }
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame();
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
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
                        if let Ok(mut guard) = telemetry.try_lock() {
                            dsp.copy_telemetry(&mut guard);
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::U16 => device
                .build_output_stream(
                    config,
                    move |data: &mut [u16], _| {
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd);
                        }
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame();
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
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
                        if let Ok(mut guard) = telemetry.try_lock() {
                            dsp.copy_telemetry(&mut guard);
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string()),
            SampleFormat::I32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [i32], _| {
                        while let Ok(cmd) = rx.try_recv() {
                            dsp.handle_command(cmd);
                        }
                        for frame in data.chunks_mut(ch_count) {
                            let (raw_l, raw_r) = dsp.next_frame();
                            let l = if raw_l.is_finite() { raw_l.clamp(-1.0, 1.0) } else { 0.0 };
                            let r = if raw_r.is_finite() { raw_r.clamp(-1.0, 1.0) } else { 0.0 };
                            let il = (l * i32::MAX as f32) as i32;
                            let ir = (r * i32::MAX as f32) as i32;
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
                        if let Ok(mut guard) = telemetry.try_lock() {
                            dsp.copy_telemetry(&mut guard);
                        }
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
