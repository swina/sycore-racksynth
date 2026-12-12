mod audio;
mod dsp;
mod midi;

use audio::{NativeAudioEngine, NativeAudioInfo};
use dsp::{DspCommand, PartMix, SynthParams, TelemetrySnapshot};
use midi::{NativeMidiDevice, NativeMidiManager};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

struct AppState {
    audio: Mutex<NativeAudioEngine>,
    midi: Mutex<NativeMidiManager>,
}

#[tauri::command]
fn audio_get_info(state: State<'_, AppState>) -> Result<NativeAudioInfo, String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    Ok(audio.info())
}

#[tauri::command]
fn audio_set_device(
    state: State<'_, AppState>,
    device_name: Option<String>,
) -> Result<NativeAudioInfo, String> {
    let mut audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.open_device(device_name)
}

#[tauri::command]
fn synth_note_on(
    state: State<'_, AppState>,
    part: usize,
    note: u8,
    velocity: f32,
) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::NoteOn { part, note, velocity });
    Ok(())
}

#[tauri::command]
fn synth_note_off(state: State<'_, AppState>, part: usize, note: u8) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::NoteOff { part, note });
    Ok(())
}

#[tauri::command]
fn synth_all_notes_off(state: State<'_, AppState>, part: Option<usize>) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::AllNotesOff { part });
    Ok(())
}

#[tauri::command]
fn synth_silence_non_held(state: State<'_, AppState>, part: usize) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::SilenceNonHeld { part });
    Ok(())
}

#[tauri::command]
fn synth_update_params(
    state: State<'_, AppState>,
    part: usize,
    params: SynthParams,
) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::UpdateParams { part, params });
    Ok(())
}

#[tauri::command]
fn synth_update_part_mix(
    state: State<'_, AppState>,
    part: usize,
    mix: PartMix,
) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::UpdatePartMix { part, mix });
    Ok(())
}

#[tauri::command]
fn synth_set_pitch_bend(
    state: State<'_, AppState>,
    part: usize,
    semitones: f32,
) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::SetPitchBend { part, semitones });
    Ok(())
}

#[tauri::command]
fn synth_set_mod_wheel(state: State<'_, AppState>, part: usize, value: f32) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::SetModWheel { part, value });
    Ok(())
}

#[tauri::command]
fn synth_set_sustain(state: State<'_, AppState>, part: usize, is_down: bool) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::SetSustain { part, is_down });
    Ok(())
}

#[tauri::command]
fn synth_set_master_volume(state: State<'_, AppState>, volume: f32) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::SetMasterVolume(volume));
    Ok(())
}

#[tauri::command]
fn synth_play_switch_click(state: State<'_, AppState>) -> Result<(), String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    audio.send(DspCommand::PlaySwitchClick);
    Ok(())
}

#[tauri::command]
fn synth_get_telemetry(state: State<'_, AppState>) -> Result<TelemetrySnapshot, String> {
    let audio = state.audio.lock().map_err(|_| "Audio lock poisoned")?;
    Ok(audio.telemetry_snapshot())
}

#[tauri::command]
fn midi_list_devices(state: State<'_, AppState>) -> Result<Vec<NativeMidiDevice>, String> {
    let midi = state.midi.lock().map_err(|_| "MIDI lock poisoned")?;
    Ok(midi.list_devices())
}

#[tauri::command]
fn midi_connect(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<Vec<NativeMidiDevice>, String> {
    let mut midi = state.midi.lock().map_err(|_| "MIDI lock poisoned")?;
    midi.connect(device_id)
}

#[tauri::command]
fn midi_set_channel(state: State<'_, AppState>, channel: u8) -> Result<(), String> {
    let midi = state.midi.lock().map_err(|_| "MIDI lock poisoned")?;
    midi.set_channel(channel);
    Ok(())
}

#[tauri::command]
fn midi_set_part_channels(state: State<'_, AppState>, channels: Vec<i8>) -> Result<(), String> {
    let midi = state.midi.lock().map_err(|_| "MIDI lock poisoned")?;
    midi.set_part_channels(&channels);
    Ok(())
}

#[tauri::command]
async fn export_text_file(
    app: AppHandle,
    default_name: String,
    content: String,
    filter_name: String,
    extension: String,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_file_name(&default_name)
        .add_filter(&filter_name, &[extension.as_str()]);

    if let Ok(dir) = app.path().download_dir() {
        dialog = dialog.set_directory(dir);
    }

    match dialog.save_file().await {
        Some(file_handle) => {
            let path = file_handle.path().to_path_buf();
            std::fs::write(&path, content.as_bytes())
                .map_err(|e| format!("Failed to write file: {}", e))?;
            Ok(Some(path.to_string_lossy().to_string()))
        }
        None => Ok(None),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let audio_engine = NativeAudioEngine::new()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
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
            synth_note_on,
            synth_note_off,
            synth_all_notes_off,
            synth_silence_non_held,
            synth_update_params,
            synth_update_part_mix,
            synth_set_pitch_bend,
            synth_set_mod_wheel,
            synth_set_sustain,
            synth_set_master_volume,
            synth_play_switch_click,
            synth_get_telemetry,
            midi_list_devices,
            midi_connect,
            midi_set_channel,
            midi_set_part_channels,
            export_text_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SY.CORE RS-802 native desktop application");
}
