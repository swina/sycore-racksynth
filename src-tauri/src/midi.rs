use crate::dsp::{DspCommand, NUM_PARTS};
use crossbeam_channel::Sender;
use midir::{Ignore, MidiInput, MidiInputConnection};
use serde::Serialize;
use std::sync::atomic::{AtomicI8, AtomicU8, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiDevice {
    pub id: String,
    pub name: String,
    pub manufacturer: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMidiPacket {
    pub device_id: String,
    pub bytes: Vec<u8>,
}

pub struct NativeMidiManager {
    connections: Vec<MidiInputConnection<()>>,
    selected_device_id: String,
    channel_filter: Arc<AtomicU8>, // 0 = Omni (respect per-part channels), 1..=16 = global channel gate
    part_channels: Arc<[AtomicI8; NUM_PARTS]>, // -1 = OFF, 0 = OMNI, 1..=16 = MIDI CH
    cmd_tx: Sender<DspCommand>,
    app_handle: AppHandle,
}

impl NativeMidiManager {
    pub fn new(cmd_tx: Sender<DspCommand>, app_handle: AppHandle) -> Self {
        let mut manager = Self {
            connections: Vec::new(),
            selected_device_id: "all".to_string(),
            channel_filter: Arc::new(AtomicU8::new(0)),
            part_channels: Arc::new([
                AtomicI8::new(1),
                AtomicI8::new(2),
                AtomicI8::new(3),
                AtomicI8::new(4),
            ]),
            cmd_tx,
            app_handle,
        };
        let _ = manager.connect("all".to_string());
        manager
    }

    pub fn list_devices(&self) -> Vec<NativeMidiDevice> {
        let midi_in = match MidiInput::new("SY.CORE RS-802 Scanner") {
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
                    manufacturer: "Native OS MIDI".to_string(),
                    state: "connected".to_string(),
                }
            })
            .collect()
    }

    pub fn set_channel(&self, channel: u8) {
        self.channel_filter.store(channel.min(16), Ordering::Relaxed);
    }

    pub fn set_part_channels(&self, channels: &[i8]) {
        for (i, ch) in channels.iter().take(NUM_PARTS).enumerate() {
            self.part_channels[i].store((*ch).clamp(-1, 16), Ordering::Relaxed);
        }
    }

    pub fn connect(&mut self, device_id: String) -> Result<Vec<NativeMidiDevice>, String> {
        self.connections.clear();
        self.selected_device_id = device_id.clone();

        let scanner = MidiInput::new("SY.CORE RS-802 Probe").map_err(|e| e.to_string())?;
        let port_count = scanner.ports().len();

        for idx in 0..port_count {
            let id_str = idx.to_string();
            if device_id != "all" && device_id != id_str {
                continue;
            }

            let mut midi_in = MidiInput::new(&format!("SY.CORE RS-802 In {}", idx))
                .map_err(|e| e.to_string())?;
            midi_in.ignore(Ignore::SysexAndTime);

            let ports = midi_in.ports();
            let Some(port) = ports.get(idx) else {
                continue;
            };

            let tx = self.cmd_tx.clone();
            let app = self.app_handle.clone();
            let ch_filter = Arc::clone(&self.channel_filter);
            let part_chs = Arc::clone(&self.part_channels);
            let dev_id = id_str.clone();

            let conn = midi_in.connect(
                port,
                &format!("racksynth-in-{}", idx),
                move |_stamp, message, _| {
                    if message.is_empty() {
                        return;
                    }
                    let status = message[0];
                    let msg_type = status & 0xF0;
                    let channel = (status & 0x0F) + 1;
                    let filter = ch_filter.load(Ordering::Relaxed);
                    if filter != 0 && filter != channel {
                        return;
                    }

                    let d1 = message.get(1).copied().unwrap_or(0);
                    let d2 = message.get(2).copied().unwrap_or(0);

                    // Direct MIDI -> Audio Thread fast path across all matching Parts (0..4)
                    for part in 0..NUM_PARTS {
                        let part_ch = part_chs[part].load(Ordering::Relaxed);
                        if part_ch < 0 {
                            continue;
                        }
                        if part_ch != 0 && part_ch != channel as i8 {
                            continue;
                        }

                        match msg_type {
                            0x90 => {
                                if d2 > 0 {
                                    let _ = tx.try_send(DspCommand::NoteOn {
                                        part,
                                        note: d1,
                                        velocity: d2 as f32 / 127.0,
                                    });
                                } else {
                                    let _ = tx.try_send(DspCommand::NoteOff { part, note: d1 });
                                }
                            }
                            0x80 => {
                                let _ = tx.try_send(DspCommand::NoteOff { part, note: d1 });
                            }
                            0xE0 => {
                                let bend_raw = (d1 as i32) | ((d2 as i32) << 7);
                                let semitones = ((bend_raw - 8192) as f32 / 8192.0) * 2.0;
                                let _ = tx.try_send(DspCommand::SetPitchBend { part, semitones });
                            }
                            0xB0 => {
                                if d1 == 1 {
                                    let _ = tx.try_send(DspCommand::SetModWheel {
                                        part,
                                        value: d2 as f32 / 127.0,
                                    });
                                } else if d1 == 64 {
                                    let _ = tx.try_send(DspCommand::SetSustain {
                                        part,
                                        is_down: d2 >= 64,
                                    });
                                } else if d1 == 120 || d1 == 123 {
                                    let _ = tx.try_send(DspCommand::AllNotesOff {
                                        part: Some(part),
                                    });
                                }
                            }
                            _ => {}
                        }
                    }

                    // Notify WebView for UI feedback, CC routing, Program Change & LED RX indicator
                    let _ = app.emit(
                        "native-midi-message",
                        NativeMidiPacket {
                            device_id: dev_id.clone(),
                            bytes: message.to_vec(),
                        },
                    );
                },
                (),
            );

            if let Ok(connection) = conn {
                self.connections.push(connection);
            }
        }

        Ok(self.list_devices())
    }
}
