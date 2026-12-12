mod audio;
mod dsp;
mod midi;

use audio::{NativeAudioEngine, NativeAudioInfo};
use dsp::{SwarmCommand, SwarmMacros, SwarmSnapshot};
use midi::{NativeMidiDevice, NativeMidiManager};
use std::sync::Mutex;
use tauri::{Manager, State};

struct AppState {
    audio: Mutex<NativeAudioEngine>,
    midi: Mutex<NativeMidiManager>,
}

#[tauri::command]
fn audio_get_info(state: State<'_, AppState>) -> Result<NativeAudioInfo, String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned".to_string())?;
    Ok(audio.info())
}

#[tauri::command]
fn audio_set_device(
    device_name: Option<String>,
    state: State<'_, AppState>,
) -> Result<NativeAudioInfo, String> {
    let mut audio = state.audio.lock().map_err(|_| "Audio lock poisoned".to_string())?;
    audio.open_device(device_name)
}

#[tauri::command]
fn midi_list_devices(state: State<'_, AppState>) -> Result<Vec<NativeMidiDevice>, String> {
    let midi = state.midi.lock().map_err(|_| "MIDI lock poisoned".to_string())?;
    Ok(midi.list_devices())
}

#[tauri::command]
fn midi_connect(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<NativeMidiDevice>, String> {
    let mut midi = state.midi.lock().map_err(|_| "MIDI lock poisoned".to_string())?;
    midi.connect(device_id)
}

#[tauri::command]
fn swarm_note_on(note: u8, velocity: f32, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::NoteOn { note, velocity });
    }
}

#[tauri::command]
fn swarm_note_off(note: u8, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::NoteOff { note });
    }
}

#[tauri::command]
fn swarm_all_notes_off(state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::AllNotesOff);
    }
}

#[tauri::command]
fn swarm_set_drone_hold(enabled: bool, base_note: u8, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::SetDroneHold { enabled, base_note });
    }
}

#[tauri::command]
fn swarm_set_macros(macros: SwarmMacros, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::SetMacros(macros));
    }
}

#[tauri::command]
fn swarm_set_attractor(x: f32, y: f32, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::SetAttractor { x, y });
    }
}

#[tauri::command]
fn swarm_inject_impulse(strength: f32, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::InjectImpulse(strength));
    }
}

#[tauri::command]
fn swarm_set_muted(muted: bool, state: State<'_, AppState>) {
    if let Ok(audio) = state.audio.lock() {
        audio.send(SwarmCommand::SetMuted(muted));
    }
}

#[tauri::command]
fn swarm_get_snapshot(state: State<'_, AppState>) -> SwarmSnapshot {
    if let Ok(audio) = state.audio.lock() {
        audio.snapshot()
    } else {
        SwarmSnapshot::default()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let audio_engine =
                NativeAudioEngine::new().map_err(|e| format!("Native audio init failed: {}", e))?;
            let cmd_tx = audio_engine.command_sender();
            let midi_manager = NativeMidiManager::new(cmd_tx, app.handle().clone());

            app.manage(AppState {
                audio: Mutex::new(audio_engine),
                midi: Mutex::new(midi_manager),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            audio_get_info,
            audio_set_device,
            midi_list_devices,
            midi_connect,
            swarm_note_on,
            swarm_note_off,
            swarm_all_notes_off,
            swarm_set_drone_hold,
            swarm_set_macros,
            swarm_set_attractor,
            swarm_inject_impulse,
            swarm_set_muted,
            swarm_get_snapshot,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AETHER-SWARM");
}
