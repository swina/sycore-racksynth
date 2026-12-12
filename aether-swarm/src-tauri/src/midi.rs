use crate::engine::EngineCommand;
use crate::kinetic_perc::GM_DRUM_NOTES;
use crossbeam_channel::{bounded, Receiver, Sender};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiDevices {
    pub inputs: Vec<NativeMidiDevice>,
    pub outputs: Vec<NativeMidiDevice>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiNotice {
    pub label: String,
}

#[derive(Debug, Clone, Copy)]
pub enum MidiOutEvent {
    DrumTrigger { ring: usize, velocity: u8 },
    ClockTick,
    TransportStart,
    TransportStop,
}

pub struct NativeMidiManager {
    in_connections: Vec<MidiInputConnection<()>>,
    out_conn: Arc<Mutex<Option<MidiOutputConnection>>>,
    cmd_tx: Sender<EngineCommand>,
    midi_out_tx: Sender<MidiOutEvent>,
    app_handle: AppHandle,
}

impl NativeMidiManager {
    pub fn new(cmd_tx: Sender<EngineCommand>, app_handle: AppHandle) -> Self {
        let (midi_out_tx, midi_out_rx): (Sender<MidiOutEvent>, Receiver<MidiOutEvent>) =
            bounded(1024);
        let out_conn: Arc<Mutex<Option<MidiOutputConnection>>> = Arc::new(Mutex::new(None));

        // Dedicated non-RT MIDI Output worker thread: consumes lock-free events from cpal callback
        let worker_conn = Arc::clone(&out_conn);
        thread::spawn(move || {
            while let Ok(ev) = midi_out_rx.recv() {
                if let Ok(mut guard) = worker_conn.lock() {
                    if let Some(conn) = guard.as_mut() {
                        match ev {
                            MidiOutEvent::DrumTrigger { ring, velocity } => {
                                if ring < GM_DRUM_NOTES.len() {
                                    let note = GM_DRUM_NOTES[ring];
                                    let vel = velocity.clamp(1, 127);
                                    // GM Channel 10 (0x99 Note On, 0x89 Note Off)
                                    let _ = conn.send(&[0x99, note, vel]);
                                    let _ = conn.send(&[0x89, note, 0]);
                                }
                            }
                            MidiOutEvent::ClockTick => {
                                let _ = conn.send(&[0xF8]);
                            }
                            MidiOutEvent::TransportStart => {
                                let _ = conn.send(&[0xFA]);
                            }
                            MidiOutEvent::TransportStop => {
                                let _ = conn.send(&[0xFC]);
                            }
                        }
                    }
                }
            }
        });

        let mut manager = Self {
            in_connections: Vec::new(),
            out_conn,
            cmd_tx,
            midi_out_tx,
            app_handle,
        };
        let _ = manager.connect_in("all".to_string());
        manager
    }

    pub fn midi_out_sender(&self) -> Sender<MidiOutEvent> {
        self.midi_out_tx.clone()
    }

    pub fn list_devices(&self) -> NativeMidiDevices {
        let inputs = match MidiInput::new("AETHER-KINETIC In Scanner") {
            Ok(midi_in) => midi_in
                .ports()
                .iter()
                .enumerate()
                .map(|(idx, port)| {
                    let name = midi_in
                        .port_name(port)
                        .unwrap_or_else(|_| format!("MIDI In {}", idx + 1));
                    NativeMidiDevice {
                        id: idx.to_string(),
                        name,
                    }
                })
                .collect(),
            Err(_) => vec![],
        };

        let outputs = match MidiOutput::new("AETHER-KINETIC Out Scanner") {
            Ok(midi_out) => midi_out
                .ports()
                .iter()
                .enumerate()
                .map(|(idx, port)| {
                    let name = midi_out
                        .port_name(port)
                        .unwrap_or_else(|_| format!("MIDI Out {}", idx + 1));
                    NativeMidiDevice {
                        id: idx.to_string(),
                        name,
                    }
                })
                .collect(),
            Err(_) => vec![],
        };

        NativeMidiDevices { inputs, outputs }
    }

    pub fn connect_in(&mut self, device_id: String) -> Result<NativeMidiDevices, String> {
        self.in_connections.clear();
        if device_id == "none" {
            return Ok(self.list_devices());
        }

        let scanner = MidiInput::new("AETHER-KINETIC Probe").map_err(|e| e.to_string())?;
        let port_count = scanner.ports().len();

        for idx in 0..port_count {
            let id_str = idx.to_string();
            if device_id != "all" && device_id != id_str {
                continue;
            }

            let mut midi_in = MidiInput::new(&format!("AETHER-KINETIC In {}", idx))
                .map_err(|e| e.to_string())?;
            midi_in.ignore(Ignore::SysexAndTime);

            let ports = midi_in.ports();
            let Some(port) = ports.get(idx) else {
                continue;
            };

            let tx = self.cmd_tx.clone();
            let app = self.app_handle.clone();

            let conn = midi_in.connect(
                port,
                &format!("aether-kinetic-in-{}", idx),
                move |_stamp, message, _| {
                    if message.len() < 2 {
                        return;
                    }
                    let raw_status = message[0];
                    let status = raw_status & 0xF0;
                    let channel = raw_status & 0x0F; // 9 = GM Drum Channel 10
                    let d1 = message[1] & 0x7F;
                    let d2 = message.get(2).copied().unwrap_or(0) & 0x7F;

                    match status {
                        0x90 => {
                            if d2 > 0 {
                                let vel = d2 as f32 / 127.0;
                                // Channel 10 triggers KINETIC-PERC rings directly via GM Drum map
                                if channel == 9 {
                                    if let Some(ring) = map_gm_note_to_ring(d1) {
                                        let _ = tx.try_send(EngineCommand::PercTrigger {
                                            ring,
                                            velocity: vel,
                                        });
                                        let _ = app.emit(
                                            "midi-notice",
                                            NativeMidiNotice {
                                                label: format!("MIDI Ch10 Drum Ring {} (vel {})", ring + 1, d2),
                                            },
                                        );
                                        return;
                                    }
                                }
                                let _ = tx.try_send(EngineCommand::SwarmNoteOn {
                                    note: d1,
                                    velocity: vel,
                                });
                                let _ = app.emit(
                                    "midi-notice",
                                    NativeMidiNotice {
                                        label: format!("MIDI Note On #{} (vel {})", d1, d2),
                                    },
                                );
                            } else if channel != 9 {
                                let _ = tx.try_send(EngineCommand::SwarmNoteOff { note: d1 });
                                let _ = app.emit(
                                    "midi-notice",
                                    NativeMidiNotice {
                                        label: format!("MIDI Note Off #{}", d1),
                                    },
                                );
                            }
                        }
                        0x80 => {
                            if channel != 9 {
                                let _ = tx.try_send(EngineCommand::SwarmNoteOff { note: d1 });
                                let _ = app.emit(
                                    "midi-notice",
                                    NativeMidiNotice {
                                        label: format!("MIDI Note Off #{}", d1),
                                    },
                                );
                            }
                        }
                        0xB0 => {
                            let norm = d2 as f32 / 127.0;
                            match d1 {
                                1 => {
                                    let _ = tx.try_send(EngineCommand::SwarmSetTemperature(norm));
                                    let _ = app.emit(
                                        "midi-notice",
                                        NativeMidiNotice {
                                            label: format!(
                                                "MIDI CC 01 · Temperature {}%",
                                                (norm * 100.0).round() as u32
                                            ),
                                        },
                                    );
                                }
                                74 => {
                                    let _ = tx.try_send(EngineCommand::SwarmSetMaterial(norm));
                                    let _ = app.emit(
                                        "midi-notice",
                                        NativeMidiNotice {
                                            label: format!(
                                                "MIDI CC 74 · Material Morph {}%",
                                                (norm * 100.0).round() as u32
                                            ),
                                        },
                                    );
                                }
                                64 => {
                                    let _ = tx.try_send(EngineCommand::SwarmSetSustain(d2 >= 64));
                                }
                                120 | 123 => {
                                    let _ = tx.try_send(EngineCommand::SwarmAllNotesOff);
                                }
                                _ => {}
                            }
                        }
                        0xE0 => {
                            let raw = (d1 as i32) | ((d2 as i32) << 7);
                            let offset = (raw - 8192) as f32 / 8192.0;
                            let _ = tx.try_send(EngineCommand::SwarmSetPitchBend(offset));
                            let _ = app.emit(
                                "midi-notice",
                                NativeMidiNotice {
                                    label: format!(
                                        "MIDI Pitch Bend · Gravity {:+}%",
                                        (offset * 48.0).round() as i32
                                    ),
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

        Ok(self.list_devices())
    }

    pub fn connect_out(&mut self, device_id: String) -> Result<NativeMidiDevices, String> {
        if let Ok(mut guard) = self.out_conn.lock() {
            *guard = None;
        }
        if device_id == "none" || device_id.is_empty() {
            return Ok(self.list_devices());
        }

        let target_idx: usize = device_id
            .parse()
            .map_err(|_| format!("Invalid MIDI Out port id '{}'", device_id))?;

        let midi_out = MidiOutput::new("AETHER-KINETIC Out").map_err(|e| e.to_string())?;
        let ports = midi_out.ports();
        let port = ports
            .get(target_idx)
            .ok_or_else(|| format!("MIDI Out port '{}' not found", device_id))?;

        let conn = midi_out
            .connect(port, "aether-kinetic-out")
            .map_err(|e| format!("Failed to open MIDI Out: {}", e))?;

        if let Ok(mut guard) = self.out_conn.lock() {
            *guard = Some(conn);
        }

        Ok(self.list_devices())
    }
}

#[inline]
fn map_gm_note_to_ring(note: u8) -> Option<usize> {
    match note {
        35 | 36 => Some(0),         // KICK
        38 | 40 => Some(1),         // SNARE
        37 | 39 | 75 | 76 => Some(2), // RIM / WOOD
        42 | 44 | 46 => Some(3),    // HI-HAT
        49 | 51 | 52 | 55 | 57 => Some(4), // METAL / FM
        _ => None,
    }
}
