use crate::audio_engine::{AudioCommand, SharedTelemetry};
use crate::modulation_matrix::NUM_MACROS;
use crossbeam_channel::Sender;
use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MidiDeviceList {
    pub inputs: Vec<String>,
    pub active_input: Option<String>,
}

struct MidiConnHolder {
    _conn: Option<MidiInputConnection<()>>,
    active_name: Option<String>,
}

pub struct MidiRouter {
    conn: Mutex<MidiConnHolder>,
    cmd_tx: Sender<AudioCommand>,
    pc_tx: Sender<(usize, u8)>,
    telemetry: Arc<SharedTelemetry>,
}

impl MidiRouter {
    pub fn new(
        cmd_tx: Sender<AudioCommand>,
        pc_tx: Sender<(usize, u8)>,
        telemetry: Arc<SharedTelemetry>,
    ) -> Self {
        Self {
            conn: Mutex::new(MidiConnHolder {
                _conn: None,
                active_name: None,
            }),
            cmd_tx,
            pc_tx,
            telemetry,
        }
    }

    pub fn list_inputs(&self) -> MidiDeviceList {
        let mut inputs = Vec::new();
        if let Ok(mut midi_in) = MidiInput::new("SYCORE-Z16-Scan") {
            midi_in.ignore(Ignore::None);
            for p in midi_in.ports() {
                if let Ok(name) = midi_in.port_name(&p) {
                    inputs.push(name);
                }
            }
        }
        let active_input = self.conn.lock().unwrap().active_name.clone();
        MidiDeviceList {
            inputs,
            active_input,
        }
    }

    pub fn disconnect(&self) {
        let mut h = self.conn.lock().unwrap();
        h._conn = None;
        h.active_name = None;
    }

    pub fn connect_input(&self, port_name: &str) -> Result<String, String> {
        self.disconnect();
        if port_name.is_empty() || port_name.eq_ignore_ascii_case("None") {
            return Ok("Disconnected".to_string());
        }

        let mut midi_in =
            MidiInput::new("SYCORE-Z16-IN").map_err(|e| format!("MIDI init error: {}", e))?;
        midi_in.ignore(Ignore::None);

        let target_port = midi_in
            .ports()
            .into_iter()
            .find(|p| midi_in.port_name(p).map(|n| n == port_name).unwrap_or(false))
            .ok_or_else(|| format!("MIDI IN port '{}' not found", port_name))?;

        let cmd_tx = self.cmd_tx.clone();
        let pc_tx = self.pc_tx.clone();
        let telemetry = Arc::clone(&self.telemetry);

        // Lock-free MIDI Clock 24-PPQN BPM estimator state local to the MIDI callback thread
        let mut last_clock: Option<Instant> = None;
        let mut smoothed_bpm = 120.0f32;
        let mut clock_ticks = 0u32;

        let conn = midi_in
            .connect(
                &target_port,
                "sycore-z16-multitimbral-in",
                move |_stamp, msg, _| {
                    if msg.is_empty() {
                        return;
                    }
                    let status = msg[0];

                    // Real-time MIDI Clock (`0xF8`) for LFO tempo sync
                    if status == 0xF8 {
                        let now = Instant::now();
                        if let Some(prev) = last_clock {
                            let dt = now.duration_since(prev).as_secs_f32();
                            if dt > 0.004 && dt < 0.15 {
                                let inst_bpm = (60.0 / (dt * 24.0)).clamp(30.0, 300.0);
                                smoothed_bpm = smoothed_bpm * 0.90 + inst_bpm * 0.10;
                                clock_ticks = clock_ticks.wrapping_add(1);
                                if clock_ticks % 6 == 0 {
                                    let _ = cmd_tx.try_send(AudioCommand::SetBpm(smoothed_bpm));
                                }
                            }
                        }
                        last_clock = Some(now);
                        return;
                    }

                    if status >= 0xF0 {
                        return;
                    }

                    let msg_type = status & 0xF0;
                    let channel = (status & 0x0F) as usize;

                    match msg_type {
                        0x90 if msg.len() >= 3 => {
                            let note = msg[1] & 0x7F;
                            let vel = msg[2] & 0x7F;
                            if vel > 0 {
                                let _ = cmd_tx.try_send(AudioCommand::NoteOn {
                                    channel,
                                    note,
                                    velocity: vel,
                                });
                            } else {
                                let _ = cmd_tx.try_send(AudioCommand::NoteOff { channel, note });
                            }
                        }
                        0x80 if msg.len() >= 3 => {
                            let note = msg[1] & 0x7F;
                            let _ = cmd_tx.try_send(AudioCommand::NoteOff { channel, note });
                        }
                        0xE0 if msg.len() >= 3 => {
                            let lsb = (msg[1] & 0x7F) as i32;
                            let msb = (msg[2] & 0x7F) as i32;
                            let raw14 = (msb << 7) | lsb;
                            let norm = ((raw14 - 8192) as f32) / 8192.0;
                            let _ = cmd_tx.try_send(AudioCommand::PitchBend {
                                channel,
                                value: norm,
                            });
                        }
                        0xD0 if msg.len() >= 2 => {
                            let pressure = ((msg[1] & 0x7F) as f32) / 127.0;
                            let _ = cmd_tx.try_send(AudioCommand::Aftertouch {
                                channel,
                                value: pressure,
                            });
                        }
                        0xC0 if msg.len() >= 2 => {
                            // Per-channel Program Change -> dispatched asynchronously to BankManager worker
                            let pc = msg[1] & 0x7F;
                            let _ = pc_tx.try_send((channel, pc));
                            telemetry.ch_activity[channel].store(10000, Ordering::Relaxed);
                        }
                        0xB0 if msg.len() >= 3 => {
                            let cc = msg[1] & 0x7F;
                            let val_u7 = msg[2] & 0x7F;
                            let norm = (val_u7 as f32) / 127.0;

                            // Check instant MIDI Learn for MIDI A..P macros first!
                            let armed = telemetry.learn_armed_macro.load(Ordering::Relaxed);
                            if (0..NUM_MACROS as i32).contains(&armed) && cc != 64 && cc < 120 {
                                let idx = armed as usize;
                                telemetry.macro_ccs[idx].store(cc, Ordering::Relaxed);
                                telemetry.learn_armed_macro.store(-1, Ordering::Relaxed);
                                let _ = cmd_tx.try_send(AudioCommand::SetMacroValue {
                                    index: idx,
                                    value: norm,
                                });
                                return;
                            }

                            // Standard channel CCs
                            match cc {
                                1 => {
                                    let _ = cmd_tx.try_send(AudioCommand::ModWheel {
                                        channel,
                                        value: norm,
                                    });
                                }
                                64 => {
                                    let _ = cmd_tx.try_send(AudioCommand::Sustain {
                                        channel,
                                        held: val_u7 >= 64,
                                    });
                                }
                                120 | 123 => {
                                    let _ = cmd_tx.try_send(AudioCommand::AllNotesOff { channel });
                                }
                                _ => {}
                            }

                            // Route to any matching MIDI A..P macro controls
                            for m in 0..NUM_MACROS {
                                if telemetry.macro_ccs[m].load(Ordering::Relaxed) == cc {
                                    let _ = cmd_tx.try_send(AudioCommand::SetMacroValue {
                                        index: m,
                                        value: norm,
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                },
                (),
            )
            .map_err(|e| format!("Failed to open MIDI IN '{}': {}", port_name, e))?;

        let mut h = self.conn.lock().unwrap();
        h._conn = Some(conn);
        h.active_name = Some(port_name.to_string());
        Ok(port_name.to_string())
    }
}
