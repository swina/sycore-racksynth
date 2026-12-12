use crate::dsp::SwarmCommand;
use crossbeam_channel::Sender;
use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiNotice {
    pub label: String,
}

pub struct NativeMidiManager {
    connections: Vec<MidiInputConnection<()>>,
    cmd_tx: Sender<SwarmCommand>,
    app_handle: AppHandle,
}

impl NativeMidiManager {
    pub fn new(cmd_tx: Sender<SwarmCommand>, app_handle: AppHandle) -> Self {
        let mut manager = Self {
            connections: Vec::new(),
            cmd_tx,
            app_handle,
        };
        let _ = manager.connect("all".to_string());
        manager
    }

    pub fn list_devices(&self) -> Vec<NativeMidiDevice> {
        let midi_in = match MidiInput::new("AETHER-SWARM Scanner") {
            Ok(m) => m,
            Err(_) => return vec![],
        };
        midi_in
            .ports()
            .iter()
            .enumerate()
            .map(|(idx, port)| {
                let name = midi_in
                    .port_name(port)
                    .unwrap_or_else(|_| format!("MIDI Port {}", idx + 1));
                NativeMidiDevice {
                    id: idx.to_string(),
                    name,
                }
            })
            .collect()
    }

    pub fn connect(&mut self, device_id: String) -> Result<Vec<NativeMidiDevice>, String> {
        self.connections.clear();

        let scanner = MidiInput::new("AETHER-SWARM Probe").map_err(|e| e.to_string())?;
        let port_count = scanner.ports().len();

        for idx in 0..port_count {
            let id_str = idx.to_string();
            if device_id != "all" && device_id != id_str {
                continue;
            }

            let mut midi_in = MidiInput::new(&format!("AETHER-SWARM In {}", idx))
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
                &format!("aether-swarm-in-{}", idx),
                move |_stamp, message, _| {
                    if message.len() < 2 {
                        return;
                    }
                    let status = message[0] & 0xF0;
                    let d1 = message[1] & 0x7F;
                    let d2 = message.get(2).copied().unwrap_or(0) & 0x7F;

                    match status {
                        0x90 => {
                            if d2 > 0 {
                                let _ = tx.try_send(SwarmCommand::NoteOn {
                                    note: d1,
                                    velocity: d2 as f32 / 127.0,
                                });
                                let _ = app.emit(
                                    "swarm-midi-notice",
                                    NativeMidiNotice {
                                        label: format!("MIDI Note On #{} (vel {})", d1, d2),
                                    },
                                );
                            } else {
                                let _ = tx.try_send(SwarmCommand::NoteOff { note: d1 });
                                let _ = app.emit(
                                    "swarm-midi-notice",
                                    NativeMidiNotice {
                                        label: format!("MIDI Note Off #{}", d1),
                                    },
                                );
                            }
                        }
                        0x80 => {
                            let _ = tx.try_send(SwarmCommand::NoteOff { note: d1 });
                            let _ = app.emit(
                                "swarm-midi-notice",
                                NativeMidiNotice {
                                    label: format!("MIDI Note Off #{}", d1),
                                },
                            );
                        }
                        0xB0 => {
                            let norm = d2 as f32 / 127.0;
                            match d1 {
                                1 => {
                                    let _ = tx.try_send(SwarmCommand::SetTemperature(norm));
                                    let _ = app.emit(
                                        "swarm-midi-notice",
                                        NativeMidiNotice {
                                            label: format!(
                                                "MIDI CC 01 -> Temperature {}%",
                                                (norm * 100.0).round() as u32
                                            ),
                                        },
                                    );
                                }
                                74 => {
                                    let _ = tx.try_send(SwarmCommand::SetMaterial(norm));
                                    let _ = app.emit(
                                        "swarm-midi-notice",
                                        NativeMidiNotice {
                                            label: format!(
                                                "MIDI CC 74 -> Material Morph {}%",
                                                (norm * 100.0).round() as u32
                                            ),
                                        },
                                    );
                                }
                                64 => {
                                    let _ = tx.try_send(SwarmCommand::SetSustain(d2 >= 64));
                                }
                                120 | 123 => {
                                    let _ = tx.try_send(SwarmCommand::AllNotesOff);
                                }
                                _ => {}
                            }
                        }
                        0xE0 => {
                            let raw = (d1 as i32) | ((d2 as i32) << 7);
                            let offset = (raw - 8192) as f32 / 8192.0;
                            let _ = tx.try_send(SwarmCommand::SetPitchBend(offset));
                            let _ = app.emit(
                                "swarm-midi-notice",
                                NativeMidiNotice {
                                    label: format!(
                                        "MIDI Pitch Bend -> Gravity {:+}%",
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
                self.connections.push(active_conn);
            }
        }

        Ok(self.list_devices())
    }
}
