use crate::audio_engine::AudioCommand;
use crate::kit_manager::{CcTargetParam, MidiCcMapping};
use crate::voice_engine::TRACK_COUNT;
use crossbeam_channel::{bounded, Receiver, Sender};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiPortInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiDevicesPayload {
    pub inputs: Vec<MidiPortInfo>,
    pub outputs: Vec<MidiPortInfo>,
    pub selected_in: String,
    pub selected_in_name: String,
    pub selected_out: String,
    pub selected_out_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiLearnBoundEvent {
    pub cc: u8,
    pub track: usize,
    pub param: CcTargetParam,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiNoticeEvent {
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiProgramChangeEvent {
    pub pc: u8,
    pub channel: u8,
}

#[derive(Debug, Clone, Copy)]
pub enum MidiOutEvent {
    NoteTrigger { note: u8, velocity: u8 },
    ClockTick,
    Start,
    Stop,
}

struct MidiRoutingState {
    track_notes_in: [u8; TRACK_COUNT],
    cc_mappings: Vec<MidiCcMapping>,
    learn_target: Option<(usize, CcTargetParam)>,
    // External MIDI Clock PLL / EMA interval estimator
    last_clock_instant: Option<Instant>,
    ema_tick_sec: f32,
}

impl Default for MidiRoutingState {
    fn default() -> Self {
        Self {
            track_notes_in: [36, 35, 38, 39, 37, 41, 45, 48, 42, 46, 49, 51],
            cc_mappings: Vec::new(),
            learn_target: None,
            last_clock_instant: None,
            ema_tick_sec: 60.0 / (120.0 * 24.0),
        }
    }
}

pub struct MidiSyncManager {
    in_connections: Vec<MidiInputConnection<()>>,
    out_conn: Arc<Mutex<Option<MidiOutputConnection>>>,
    routing: Arc<Mutex<MidiRoutingState>>,
    cmd_tx: Sender<AudioCommand>,
    midi_out_tx: Sender<MidiOutEvent>,
    rx_led: Arc<AtomicBool>,
    app_handle: AppHandle,
    selected_in_id: String,
    selected_in_name: String,
    selected_out_id: String,
    selected_out_name: String,
}

impl MidiSyncManager {
    pub fn new(
        cmd_tx: Sender<AudioCommand>,
        rx_led: Arc<AtomicBool>,
        tx_led: Arc<AtomicBool>,
        app_handle: AppHandle,
        initial_midi_in: &str,
        initial_midi_out: &str,
    ) -> Self {
        let (midi_out_tx, midi_out_rx): (Sender<MidiOutEvent>, Receiver<MidiOutEvent>) =
            bounded(2048);
        let out_conn: Arc<Mutex<Option<MidiOutputConnection>>> = Arc::new(Mutex::new(None));

        // Dedicated non-RT MIDI Output worker thread (receives lock-free clock & note events from audio thread)
        let worker_conn = Arc::clone(&out_conn);
        let worker_tx_led = tx_led;
        thread::spawn(move || {
            while let Ok(ev) = midi_out_rx.recv() {
                if let Ok(mut guard) = worker_conn.lock() {
                    if let Some(conn) = guard.as_mut() {
                        match ev {
                            MidiOutEvent::NoteTrigger { note, velocity } => {
                                let n = note & 0x7F;
                                let v = velocity.clamp(1, 127);
                                // GM Drum Channel 10 (0x99 / 0x89)
                                let _ = conn.send(&[0x99, n, v]);
                                let _ = conn.send(&[0x89, n, 0]);
                                worker_tx_led.store(true, Ordering::Relaxed);
                            }
                            MidiOutEvent::ClockTick => {
                                let _ = conn.send(&[0xF8]);
                                worker_tx_led.store(true, Ordering::Relaxed);
                            }
                            MidiOutEvent::Start => {
                                let _ = conn.send(&[0xFA]);
                                worker_tx_led.store(true, Ordering::Relaxed);
                            }
                            MidiOutEvent::Stop => {
                                let _ = conn.send(&[0xFC]);
                                worker_tx_led.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
        });

        let mut mgr = Self {
            in_connections: Vec::new(),
            out_conn,
            routing: Arc::new(Mutex::new(MidiRoutingState::default())),
            cmd_tx,
            midi_out_tx,
            rx_led,
            app_handle,
            selected_in_id: "all".to_string(),
            selected_in_name: "all".to_string(),
            selected_out_id: "none".to_string(),
            selected_out_name: "none".to_string(),
        };
        let in_target = if initial_midi_in.trim().is_empty() {
            "all"
        } else {
            initial_midi_in
        };
        if mgr.connect_in(in_target.to_string()).is_err() {
            let _ = mgr.connect_in("all".to_string());
        }
        let out_target = if initial_midi_out.trim().is_empty() {
            "none"
        } else {
            initial_midi_out
        };
        if out_target != "none" && mgr.connect_out(out_target.to_string()).is_err() {
            let _ = mgr.connect_out("none".to_string());
        }
        mgr
    }

    pub fn midi_out_sender(&self) -> Sender<MidiOutEvent> {
        self.midi_out_tx.clone()
    }

    pub fn set_track_note_in(&self, track: usize, note: u8) {
        if track < TRACK_COUNT {
            if let Ok(mut r) = self.routing.lock() {
                r.track_notes_in[track] = note & 0x7F;
            }
        }
    }

    pub fn set_cc_mappings(&self, mappings: Vec<MidiCcMapping>) {
        if let Ok(mut r) = self.routing.lock() {
            r.cc_mappings = mappings;
        }
    }

    pub fn arm_midi_learn(&self, track: Option<usize>, param: Option<CcTargetParam>) {
        if let Ok(mut r) = self.routing.lock() {
            r.learn_target = match (track, param) {
                (Some(t), Some(p)) if t < TRACK_COUNT => Some((t, p)),
                _ => None,
            };
        }
    }

    pub fn clear_track_cc_mappings(&self, track: usize) {
        if let Ok(mut r) = self.routing.lock() {
            r.cc_mappings.retain(|m| m.track != track);
        }
    }

    pub fn list_devices(&self) -> MidiDevicesPayload {
        let inputs = match MidiInput::new("HYBRID-12 In Scan") {
            Ok(midi_in) => midi_in
                .ports()
                .iter()
                .enumerate()
                .map(|(idx, p)| MidiPortInfo {
                    id: idx.to_string(),
                    name: midi_in
                        .port_name(p)
                        .unwrap_or_else(|_| format!("MIDI In {}", idx + 1)),
                })
                .collect(),
            Err(_) => vec![],
        };

        let outputs = match MidiOutput::new("HYBRID-12 Out Scan") {
            Ok(midi_out) => midi_out
                .ports()
                .iter()
                .enumerate()
                .map(|(idx, p)| MidiPortInfo {
                    id: idx.to_string(),
                    name: midi_out
                        .port_name(p)
                        .unwrap_or_else(|_| format!("MIDI Out {}", idx + 1)),
                })
                .collect(),
            Err(_) => vec![],
        };

        MidiDevicesPayload {
            inputs,
            outputs,
            selected_in: self.selected_in_id.clone(),
            selected_in_name: self.selected_in_name.clone(),
            selected_out: self.selected_out_id.clone(),
            selected_out_name: self.selected_out_name.clone(),
        }
    }

    pub fn selected_in_setting(&self) -> String {
        self.selected_in_name.clone()
    }

    pub fn selected_out_setting(&self) -> String {
        self.selected_out_name.clone()
    }

    pub fn connect_in(&mut self, device_id: String) -> Result<MidiDevicesPayload, String> {
        self.in_connections.clear();
        if device_id == "none" {
            self.selected_in_id = "none".to_string();
            self.selected_in_name = "none".to_string();
            return Ok(self.list_devices());
        }

        let scanner = MidiInput::new("HYBRID-12 Probe").map_err(|e| e.to_string())?;
        let scan_ports = scanner.ports();
        let port_names: Vec<String> = scan_ports
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                scanner
                    .port_name(p)
                    .unwrap_or_else(|_| format!("MIDI In {}", idx + 1))
            })
            .collect();

        // Resolve target: "all", exact port name, or numeric index
        let matched_indices: Vec<usize> = if device_id == "all" {
            (0..port_names.len()).collect()
        } else if let Some(idx) = port_names.iter().position(|n| n == &device_id) {
            vec![idx]
        } else if let Ok(idx) = device_id.parse::<usize>() {
            if idx < port_names.len() {
                vec![idx]
            } else {
                vec![]
            }
        } else {
            vec![]
        };

        if device_id != "all" && matched_indices.is_empty() {
            return Err(format!("MIDI In port '{}' not found", device_id));
        }

        for idx in &matched_indices {
            let idx = *idx;
            let mut midi_in =
                MidiInput::new(&format!("HYBRID-12 In {}", idx)).map_err(|e| e.to_string())?;
            // IMPORTANT: Do NOT ignore Time/Clock (0xF8/0xFA/0xFB/0xFC) so Slave sync works!
            midi_in.ignore(Ignore::Sysex);

            let ports = midi_in.ports();
            let Some(port) = ports.get(idx) else {
                continue;
            };

            let tx = self.cmd_tx.clone();
            let routing = Arc::clone(&self.routing);
            let rx_led = Arc::clone(&self.rx_led);
            let app = self.app_handle.clone();

            let conn = midi_in.connect(
                port,
                &format!("hybrid12-in-{}", idx),
                move |_stamp, message, _| {
                    if message.is_empty() {
                        return;
                    }
                    rx_led.store(true, Ordering::Relaxed);
                    let first = message[0];

                    // System Realtime MIDI Clock & Transport (1-byte messages)
                    match first {
                        0xF8 => {
                            let now = Instant::now();
                            let estimated_bpm = if let Ok(mut r) = routing.lock() {
                                if let Some(prev) = r.last_clock_instant {
                                    let dt = now.duration_since(prev).as_secs_f32();
                                    if dt > 0.004 && dt < 0.12 {
                                        // Smooth PLL/EMA estimator for rock-solid slave tempo
                                        r.ema_tick_sec = r.ema_tick_sec * 0.85 + dt * 0.15;
                                    }
                                }
                                r.last_clock_instant = Some(now);
                                (60.0 / (r.ema_tick_sec.max(0.005) * 24.0)).clamp(40.0, 240.0)
                            } else {
                                120.0
                            };
                            let _ = tx.try_send(AudioCommand::ExternalClockTick { estimated_bpm });
                            return;
                        }
                        0xFA => {
                            if let Ok(mut r) = routing.lock() {
                                r.last_clock_instant = None;
                            }
                            let _ = tx.try_send(AudioCommand::ExternalStart);
                            let _ = app.emit(
                                "midi-notice",
                                MidiNoticeEvent {
                                    label: "MIDI Clock: Start (0xFA)".to_string(),
                                },
                            );
                            return;
                        }
                        0xFB => {
                            let _ = tx.try_send(AudioCommand::ExternalContinue);
                            let _ = app.emit(
                                "midi-notice",
                                MidiNoticeEvent {
                                    label: "MIDI Clock: Continue (0xFB)".to_string(),
                                },
                            );
                            return;
                        }
                        0xFC => {
                            let _ = tx.try_send(AudioCommand::ExternalStop);
                            let _ = app.emit(
                                "midi-notice",
                                MidiNoticeEvent {
                                    label: "MIDI Clock: Stop (0xFC)".to_string(),
                                },
                            );
                            return;
                        }
                        _ => {}
                    }

                    if message.len() < 2 {
                        return;
                    }
                    let status = first & 0xF0;
                    let d1 = message[1] & 0x7F;
                    let d2 = message.get(2).copied().unwrap_or(0) & 0x7F;

                    match status {
                        0x90 if d2 > 0 => {
                            let vel = d2 as f32 / 127.0;
                            let mut matched = false;
                            if let Ok(r) = routing.lock() {
                                for (t_idx, &note_in) in r.track_notes_in.iter().enumerate() {
                                    if note_in == d1 {
                                        let _ = tx.try_send(AudioCommand::TriggerTrack {
                                            track: t_idx,
                                            velocity: vel,
                                            from_midi: true,
                                        });
                                        matched = true;
                                    }
                                }
                            }
                            if matched {
                                let _ = app.emit(
                                    "midi-notice",
                                    MidiNoticeEvent {
                                        label: format!("MIDI Note #{} Trigger (vel {})", d1, d2),
                                    },
                                );
                            }
                        }
                        0xB0 => {
                            let norm = d2 as f32 / 127.0;
                            let mut learned: Option<MidiLearnBoundEvent> = None;
                            let mut to_apply: Vec<(usize, CcTargetParam)> = Vec::new();

                            if let Ok(mut r) = routing.lock() {
                                if let Some((l_track, l_param)) = r.learn_target.take() {
                                    r.cc_mappings
                                        .retain(|m| !(m.track == l_track && m.param == l_param));
                                    r.cc_mappings.push(MidiCcMapping {
                                        cc: d1,
                                        track: l_track,
                                        param: l_param,
                                    });
                                    learned = Some(MidiLearnBoundEvent {
                                        cc: d1,
                                        track: l_track,
                                        param: l_param,
                                    });
                                }
                                for m in &r.cc_mappings {
                                    if m.cc == d1 {
                                        to_apply.push((m.track, m.param));
                                    }
                                }
                            }

                            if let Some(ev) = learned {
                                let _ = app.emit("midi-learn-bound", ev.clone());
                                let _ = app.emit(
                                    "midi-notice",
                                    MidiNoticeEvent {
                                        label: format!(
                                            "MIDI Learn: CC {} -> T{} {:?}",
                                            ev.cc,
                                            ev.track + 1,
                                            ev.param
                                        ),
                                    },
                                );
                            }

                            for (t_idx, param) in &to_apply {
                                let _ = tx.try_send(AudioCommand::ApplyCcValue {
                                    track: *t_idx,
                                    param: *param,
                                    norm,
                                });
                            }

                            // Built-in standard Master/FX & System CC# (when not overridden by a learned track CC)
                            if d1 == 120 || d1 == 123 {
                                let _ = tx.try_send(AudioCommand::AllSoundOff);
                                let _ = app.emit(
                                    "midi-notice",
                                    MidiNoticeEvent {
                                        label: if d1 == 120 {
                                            "MIDI CC#120: All Sound Off".to_string()
                                        } else {
                                            "MIDI CC#123: All Notes Off".to_string()
                                        },
                                    },
                                );
                            } else if to_apply.is_empty() && matches!(d1, 7 | 91 | 93 | 94) {
                                let _ = tx.try_send(AudioCommand::ApplyMasterCc { cc: d1, norm });
                            }
                        }
                        0xC0 => {
                            let ch = (first & 0x0F) + 1;
                            let _ = app.emit(
                                "midi-program-change",
                                MidiProgramChangeEvent { pc: d1, channel: ch },
                            );
                            let _ = app.emit(
                                "midi-notice",
                                MidiNoticeEvent {
                                    label: format!("Program Change: PC #{} (CH {})", d1, ch),
                                },
                            );
                        }
                        _ => {}
                    }
                },
                (),
            );

            if let Ok(active_conn) = conn {
                self.in_connections.push(active_conn);
            }
        }

        if device_id == "all" {
            self.selected_in_id = "all".to_string();
            self.selected_in_name = "all".to_string();
        } else if let Some(&idx) = matched_indices.first() {
            self.selected_in_id = idx.to_string();
            self.selected_in_name = port_names
                .get(idx)
                .cloned()
                .unwrap_or_else(|| idx.to_string());
        }

        Ok(self.list_devices())
    }

    pub fn connect_out(&mut self, device_id: String) -> Result<MidiDevicesPayload, String> {
        if let Ok(mut guard) = self.out_conn.lock() {
            *guard = None;
        }
        if device_id == "none" || device_id.is_empty() {
            self.selected_out_id = "none".to_string();
            self.selected_out_name = "none".to_string();
            return Ok(self.list_devices());
        }

        let midi_out = MidiOutput::new("HYBRID-12 Out").map_err(|e| e.to_string())?;
        let ports = midi_out.ports();
        let port_names: Vec<String> = ports
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                midi_out
                    .port_name(p)
                    .unwrap_or_else(|_| format!("MIDI Out {}", idx + 1))
            })
            .collect();

        // Match by exact port name first, then numeric index
        let target_idx = if let Some(idx) = port_names.iter().position(|n| n == &device_id) {
            idx
        } else {
            device_id
                .parse::<usize>()
                .map_err(|_| format!("MIDI Out port '{}' not found", device_id))?
        };

        let port = ports
            .get(target_idx)
            .ok_or_else(|| format!("MIDI Out port '{}' not found", device_id))?;
        let resolved_name = port_names
            .get(target_idx)
            .cloned()
            .unwrap_or_else(|| target_idx.to_string());

        let conn = midi_out
            .connect(port, "hybrid12-out")
            .map_err(|e| format!("Failed to open MIDI Out: {}", e))?;

        if let Ok(mut guard) = self.out_conn.lock() {
            *guard = Some(conn);
        }

        self.selected_out_id = target_idx.to_string();
        self.selected_out_name = resolved_name;

        Ok(self.list_devices())
    }
}
