mod audio_engine;
mod fx_engine;
mod kit_manager;
mod midi_sync;
mod voice_engine;

use audio_engine::{
    AudioCommand, AudioEngine, AudioHardwareInfo, PatternBankSlot, PatternMidiMode, SyncMode,
    TelemetryFrame, PATTERN_SLOTS,
};
use fx_engine::MasterFxParams;
use kit_manager::{
    ensure_factory_kits, list_user_kits as scan_user_kits, load_app_settings,
    load_kit_and_decode_samples, save_app_settings, save_kit_to_disk, AppSettings, CcTargetParam,
    DrumKit, KitListItem, LoadedKitPayload, LoadedSampleSummary, MidiCcMapping, PatternJson,
    ProjectFile,
};
use midi_sync::{MidiDevicesPayload, MidiSyncManager};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use voice_engine::{decode_wav_file, TrackDspParams, TRACK_COUNT};

struct AppState {
    audio: Mutex<AudioEngine>,
    midi: Mutex<MidiSyncManager>,
    settings: Mutex<AppSettings>,
    app_data_dir: PathBuf,
}

// ============================================================================
// TELEMETRY & AUDIO HARDWARE COMMANDS
// ============================================================================
#[tauri::command]
fn subscribe_telemetry(
    on_event: Channel<TelemetryFrame>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    audio.set_telemetry_channel(on_event);
    Ok(())
}

#[tauri::command]
fn audio_get_info(state: State<'_, AppState>) -> Result<AudioHardwareInfo, String> {
    let audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    Ok(audio.info())
}

#[tauri::command]
fn settings_get(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let s = state
        .settings
        .lock()
        .map_err(|_| "Settings lock poisoned".to_string())?;
    Ok(s.clone())
}

#[tauri::command]
fn audio_configure(
    driver: Option<String>,
    device_name: Option<String>,
    buffer_size: Option<u32>,
    sample_rate: Option<u32>,
    state: State<'_, AppState>,
) -> Result<AudioHardwareInfo, String> {
    let info = {
        let mut audio = state
            .audio
            .lock()
            .map_err(|_| "Audio lock poisoned".to_string())?;
        audio.configure_hardware(driver, device_name, buffer_size, sample_rate)?
    };
    if let Ok(mut s) = state.settings.lock() {
        s.driver = Some(info.driver.clone());
        s.device_name = Some(info.device_name.clone());
        s.buffer_size = if info.requested_buffer_size > 0 {
            Some(info.requested_buffer_size)
        } else {
            None
        };
        s.sample_rate = sample_rate.filter(|&sr| sr > 0);
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
    Ok(info)
}

// ============================================================================
// MIDI IN / OUT & MIDI LEARN COMMANDS
// ============================================================================
#[tauri::command]
fn midi_list_devices(state: State<'_, AppState>) -> Result<MidiDevicesPayload, String> {
    let midi = state
        .midi
        .lock()
        .map_err(|_| "MIDI lock poisoned".to_string())?;
    Ok(midi.list_devices())
}

#[tauri::command]
fn midi_connect_in(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<MidiDevicesPayload, String> {
    let (payload, setting_val) = {
        let mut midi = state
            .midi
            .lock()
            .map_err(|_| "MIDI lock poisoned".to_string())?;
        let p = midi.connect_in(device_id)?;
        let sv = midi.selected_in_setting();
        (p, sv)
    };
    if let Ok(mut s) = state.settings.lock() {
        s.midi_in = setting_val;
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
    Ok(payload)
}

#[tauri::command]
fn midi_connect_out(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<MidiDevicesPayload, String> {
    let (payload, setting_val) = {
        let mut midi = state
            .midi
            .lock()
            .map_err(|_| "MIDI lock poisoned".to_string())?;
        let p = midi.connect_out(device_id)?;
        let sv = midi.selected_out_setting();
        (p, sv)
    };
    if let Ok(mut s) = state.settings.lock() {
        s.midi_out = setting_val;
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
    Ok(payload)
}

#[tauri::command]
fn midi_arm_learn(
    track: Option<usize>,
    param: Option<CcTargetParam>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let midi = state
        .midi
        .lock()
        .map_err(|_| "MIDI lock poisoned".to_string())?;
    midi.arm_midi_learn(track, param);
    Ok(())
}

#[tauri::command]
fn midi_clear_track_cc(track: usize, state: State<'_, AppState>) -> Result<(), String> {
    let midi = state
        .midi
        .lock()
        .map_err(|_| "MIDI lock poisoned".to_string())?;
    midi.clear_track_cc_mappings(track);
    Ok(())
}

#[tauri::command]
fn midi_set_kit_pc_map(
    map: HashMap<u8, String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut s) = state.settings.lock() {
        s.kit_pc_map = map;
        save_app_settings(&state.app_data_dir, &s)?;
    }
    Ok(())
}

#[tauri::command]
async fn export_text_file(
    default_name: String,
    content: String,
    filter_name: String,
    extension: String,
    app: AppHandle,
) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Export HYBRID-12 MIDI Data")
            .set_file_name(&default_name)
            .add_filter(&filter_name, &[extension.as_str()])
            .blocking_save_file()
    })
    .await
    .map_err(|e| format!("Export dialog failed: {}", e))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let dest = fp
        .into_path()
        .map_err(|e| format!("Invalid export path: {}", e))?;
    fs::write(&dest, content.as_bytes()).map_err(|e| format!("Failed to write export: {}", e))?;
    Ok(Some(dest.to_string_lossy().to_string()))
}

// ============================================================================
// TRANSPORT, SEQUENCER & TRACK DSP COMMANDS
// ============================================================================
#[tauri::command]
fn transport_set_playing(playing: bool, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetPlaying(playing));
    }
}

#[tauri::command]
fn transport_set_recording(recording: bool, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetRecording(recording));
    }
}

#[tauri::command]
fn transport_set_bpm(bpm: f32, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetBpm(bpm));
    }
}

#[tauri::command]
fn transport_set_swing(swing: f32, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetSwing(swing));
    }
}

#[tauri::command]
fn transport_set_sync_mode(mode: SyncMode, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetSyncMode(mode));
    }
    if let Ok(mut s) = state.settings.lock() {
        s.sync_mode = match mode {
            SyncMode::Internal => "INTERNAL".to_string(),
            SyncMode::External => "EXTERNAL".to_string(),
        };
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
}

#[tauri::command]
fn transport_set_slave_play_pattern(play_pattern: bool, state: State<'_, AppState>) {
    let mode = if play_pattern {
        PatternMidiMode::Play
    } else {
        PatternMidiMode::Disable
    };
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetPatternMidiMode(mode));
    }
    if let Ok(mut s) = state.settings.lock() {
        s.slave_play_pattern = play_pattern;
        s.pattern_midi_mode = Some(if play_pattern { "PLAY" } else { "DISABLE" }.to_string());
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
}

#[tauri::command]
fn transport_set_pattern_midi_mode(mode: PatternMidiMode, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetPatternMidiMode(mode));
    }
    if let Ok(mut s) = state.settings.lock() {
        let mode_str = match mode {
            PatternMidiMode::Play => "PLAY",
            PatternMidiMode::Disable => "DISABLE",
            PatternMidiMode::AutoImport => "AUTOIMPORT",
        };
        s.pattern_midi_mode = Some(mode_str.to_string());
        s.slave_play_pattern = mode == PatternMidiMode::Play;
        let _ = save_app_settings(&state.app_data_dir, &s);
    }
}

#[tauri::command]
fn master_set_volume(volume: f32, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetMasterVolume(volume));
    }
}

#[tauri::command]
fn fx_get_master(state: State<'_, AppState>) -> Result<MasterFxParams, String> {
    let audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    Ok(audio.current_fx_params())
}

#[tauri::command]
fn fx_set_master(params: MasterFxParams, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetMasterFx(params));
    }
}

#[tauri::command]
fn pattern_select(slot: usize, immediate: bool, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SelectPattern { slot, immediate });
    }
}

#[tauri::command]
fn pattern_get_all(state: State<'_, AppState>) -> Result<Vec<PatternJson>, String> {
    let audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    Ok(audio.export_patterns_json())
}

#[tauri::command]
fn pattern_set_length(slot: usize, length: usize, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetPatternLength { slot, length });
    }
}

#[tauri::command]
fn pattern_set_track_length(slot: usize, track: usize, length: usize, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetTrackLength {
            slot,
            track,
            length,
        });
    }
}

#[tauri::command]
fn pattern_set_step(
    slot: usize,
    track: usize,
    step: usize,
    active: bool,
    velocity: f32,
    probability: f32,
    state: State<'_, AppState>,
) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetStep {
            slot,
            track,
            step,
            active,
            velocity,
            probability,
        });
    }
}

#[tauri::command]
fn pattern_clear(slot: usize, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::ClearPattern { slot });
    }
}

#[tauri::command]
fn track_set_params(track: usize, params: TrackDspParams, state: State<'_, AppState>) {
    if let Ok(midi) = state.midi.lock() {
        midi.set_track_note_in(track, params.midi_note_in);
    }
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::SetTrackParams { track, params });
    }
}

#[tauri::command]
fn track_trigger(track: usize, velocity: f32, state: State<'_, AppState>) {
    if let Ok(mut audio) = state.audio.lock() {
        audio.send(AudioCommand::TriggerTrack {
            track,
            velocity,
            from_midi: false,
        });
    }
}

/// Decodes a WAV file asynchronously on a blocking worker pool and sends Arc<SampleBuffer>
/// lock-free to the RT audio thread.
#[tauri::command]
async fn track_load_wav_path(
    track: usize,
    path: String,
    state: State<'_, AppState>,
) -> Result<LoadedSampleSummary, String> {
    if track >= TRACK_COUNT {
        return Err("Invalid track index".to_string());
    }
    let path_buf = PathBuf::from(&path);
    let buf = tauri::async_runtime::spawn_blocking(move || decode_wav_file(&path_buf))
        .await
        .map_err(|e| format!("Decode worker failed: {}", e))??;

    let summary = LoadedSampleSummary {
        track,
        file_name: buf.file_name.clone(),
        path,
        preview: buf.preview.clone(),
    };

    let mut audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    audio.send(AudioCommand::LoadTrackSample {
        track,
        sample: Some(buf),
    });

    Ok(summary)
}

#[tauri::command]
async fn track_pick_wav_dialog(
    track: usize,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<LoadedSampleSummary>, String> {
    if track >= TRACK_COUNT {
        return Err("Invalid track index".to_string());
    }

    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Load WAV Drum Sample")
            .add_filter("WAV Audio", &["wav", "WAV"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| format!("File dialog worker failed: {}", e))?;

    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path_buf = file_path
        .into_path()
        .map_err(|e| format!("Unsupported file path: {}", e))?;
    let path_str = path_buf.to_string_lossy().to_string();

    let buf = tauri::async_runtime::spawn_blocking(move || decode_wav_file(&path_buf))
        .await
        .map_err(|e| format!("Decode worker failed: {}", e))??;

    let summary = LoadedSampleSummary {
        track,
        file_name: buf.file_name.clone(),
        path: path_str,
        preview: buf.preview.clone(),
    };

    let mut audio = state
        .audio
        .lock()
        .map_err(|_| "Audio lock poisoned".to_string())?;
    audio.send(AudioCommand::LoadTrackSample {
        track,
        sample: Some(buf),
    });

    Ok(Some(summary))
}

// ============================================================================
// DRUM KIT MANAGER COMMANDS (LIST / SAVE / LOAD / IMPORT / EXPORT)
// ============================================================================
#[tauri::command]
fn list_user_kits(state: State<'_, AppState>) -> Result<Vec<KitListItem>, String> {
    scan_user_kits(&state.app_data_dir)
}

#[tauri::command]
async fn save_user_kit(
    kit: DrumKit,
    copy_samples: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let data_dir = state.app_data_dir.clone();
    let (saved_path, _) = tauri::async_runtime::spawn_blocking(move || {
        save_kit_to_disk(&data_dir, kit, None, copy_samples)
    })
    .await
    .map_err(|e| format!("Save kit worker failed: {}", e))??;
    Ok(saved_path)
}

#[tauri::command]
async fn export_kit_dialog(
    kit: DrumKit,
    copy_samples: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let default_name = format!("{}.kit.json", kit.name);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Export HYBRID-12 Drum Kit")
            .set_file_name(&default_name)
            .add_filter("HYBRID-12 Kit", &["json"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| format!("Save dialog failed: {}", e))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let dest_path = fp
        .into_path()
        .map_err(|e| format!("Invalid save path: {}", e))?;
    let data_dir = state.app_data_dir.clone();

    let (saved_path, _) = tauri::async_runtime::spawn_blocking(move || {
        save_kit_to_disk(&data_dir, kit, Some(dest_path), copy_samples)
    })
    .await
    .map_err(|e| format!("Export kit worker failed: {}", e))??;

    Ok(Some(saved_path))
}

#[tauri::command]
async fn load_user_kit(
    path_or_name: String,
    state: State<'_, AppState>,
) -> Result<LoadedKitPayload, String> {
    let data_dir = state.app_data_dir.clone();
    let (kit, decoded) = tauri::async_runtime::spawn_blocking(move || {
        load_kit_and_decode_samples(&data_dir, &path_or_name)
    })
    .await
    .map_err(|e| format!("Kit decode worker failed: {}", e))??;

    apply_loaded_kit(&kit, decoded, &state)
}

#[tauri::command]
async fn import_kit_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<LoadedKitPayload>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Import HYBRID-12 Drum Kit")
            .add_filter("HYBRID-12 Kit", &["json"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| format!("Import dialog failed: {}", e))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path_str = fp
        .into_path()
        .map_err(|e| format!("Invalid kit path: {}", e))?
        .to_string_lossy()
        .to_string();

    let data_dir = state.app_data_dir.clone();
    let (kit, decoded) = tauri::async_runtime::spawn_blocking(move || {
        load_kit_and_decode_samples(&data_dir, &path_str)
    })
    .await
    .map_err(|e| format!("Import decode worker failed: {}", e))??;

    let payload = apply_loaded_kit(&kit, decoded, &state)?;
    Ok(Some(payload))
}

fn apply_loaded_kit(
    kit: &DrumKit,
    decoded: Vec<(usize, Option<Arc<voice_engine::SampleBuffer>>, Option<LoadedSampleSummary>)>,
    state: &State<'_, AppState>,
) -> Result<LoadedKitPayload, String> {
    let mut all_cc: Vec<MidiCcMapping> = Vec::new();
    {
        let midi = state
            .midi
            .lock()
            .map_err(|_| "MIDI lock poisoned".to_string())?;
        for (i, entry) in kit.tracks.iter().enumerate().take(TRACK_COUNT) {
            midi.set_track_note_in(i, entry.params.midi_note_in);
            all_cc.extend_from_slice(&entry.cc_mappings);
        }
        midi.set_cc_mappings(all_cc);
    }

    let mut samples = Vec::new();
    {
        let mut audio = state
            .audio
            .lock()
            .map_err(|_| "Audio lock poisoned".to_string())?;

        for (i, entry) in kit.tracks.iter().enumerate().take(TRACK_COUNT) {
            audio.send(AudioCommand::SetTrackParams {
                track: i,
                params: entry.params,
            });
        }
        audio.send(AudioCommand::SetMasterFx(kit.fx));
        for (idx, maybe_buf, maybe_summary) in decoded {
            audio.send(AudioCommand::LoadTrackSample {
                track: idx,
                sample: maybe_buf,
            });
            if let Some(s) = maybe_summary {
                samples.push(s);
            }
        }
    }

    Ok(LoadedKitPayload {
        kit: kit.clone(),
        samples,
    })
}

// ============================================================================
// FULL PROJECT SAVE / LOAD (KIT + 8 PATTERNS)
// ============================================================================
#[tauri::command]
async fn save_project_dialog(
    project: ProjectFile,
    app: AppHandle,
) -> Result<Option<String>, String> {
    let default_name = format!("{}.hybrid12.json", project.name);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Save HYBRID-12 Project")
            .set_file_name(&default_name)
            .add_filter("HYBRID-12 Project", &["json"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| format!("Project dialog failed: {}", e))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let dest = fp
        .into_path()
        .map_err(|e| format!("Invalid save path: {}", e))?;
    let json = serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?;
    fs::write(&dest, json).map_err(|e| format!("Failed to save project: {}", e))?;
    Ok(Some(dest.to_string_lossy().to_string()))
}

#[tauri::command]
async fn load_project_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<(ProjectFile, Vec<LoadedSampleSummary>)>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Load HYBRID-12 Project")
            .add_filter("HYBRID-12 Project", &["json"])
            .blocking_pick_file()
    })
    .await
    .map_err(|e| format!("Project open dialog failed: {}", e))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp
        .into_path()
        .map_err(|e| format!("Invalid project path: {}", e))?;
    let project_dir = path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| state.app_data_dir.clone());

    let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read project: {}", e))?;
    let project: ProjectFile =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid project JSON: {}", e))?;

    // Decode any referenced WAVs off-RT
    let tracks_clone = project.kit.tracks.clone();
    let decoded = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::with_capacity(TRACK_COUNT);
        for (idx, entry) in tracks_clone.iter().enumerate().take(TRACK_COUNT) {
            if let Some(ref sp) = entry.sample_path {
                let resolved = kit_manager::resolve_sample_path(&project_dir, sp);
                if resolved.exists() {
                    if let Ok(buf) = decode_wav_file(&resolved) {
                        let summary = LoadedSampleSummary {
                            track: idx,
                            file_name: buf.file_name.clone(),
                            path: resolved.to_string_lossy().to_string(),
                            preview: buf.preview.clone(),
                        };
                        out.push((idx, Some(buf), Some(summary)));
                        continue;
                    }
                }
            }
            out.push((idx, None, None));
        }
        out
    })
    .await
    .map_err(|e| format!("Project sample decode failed: {}", e))?;

    let loaded = apply_loaded_kit(&project.kit, decoded, &state)?;
    {
        let mut audio = state
            .audio
            .lock()
            .map_err(|_| "Audio lock poisoned".to_string())?;
        audio.send(AudioCommand::SetBpm(project.bpm));
        audio.send(AudioCommand::SetSwing(project.swing));
        for (slot, pj) in project.patterns.iter().enumerate().take(PATTERN_SLOTS) {
            audio.send(AudioCommand::LoadPatternSlot {
                slot,
                data: Box::new(PatternBankSlot::from_json(pj)),
            });
        }
    }

    Ok(Some((project, loaded.samples)))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("hybrid-12"));
            let _ = ensure_factory_kits(&app_data_dir);
            let saved_settings = load_app_settings(&app_data_dir);

            let (cmd_tx, cmd_rx) = crossbeam_channel::bounded::<AudioCommand>(2048);
            let rx_led = Arc::new(AtomicBool::new(false));
            let tx_led = Arc::new(AtomicBool::new(false));

            let midi_manager = MidiSyncManager::new(
                cmd_tx.clone(),
                Arc::clone(&rx_led),
                Arc::clone(&tx_led),
                app.handle().clone(),
                &saved_settings.midi_in,
                &saved_settings.midi_out,
            );
            let midi_out_tx = midi_manager.midi_out_sender();
            let audio_engine = AudioEngine::new(
                cmd_tx,
                cmd_rx,
                midi_out_tx,
                rx_led,
                tx_led,
                &saved_settings,
            );

            app.manage(AppState {
                audio: Mutex::new(audio_engine),
                midi: Mutex::new(midi_manager),
                settings: Mutex::new(saved_settings),
                app_data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            subscribe_telemetry,
            settings_get,
            audio_get_info,
            audio_configure,
            midi_list_devices,
            midi_connect_in,
            midi_connect_out,
            midi_arm_learn,
            midi_clear_track_cc,
            midi_set_kit_pc_map,
            export_text_file,
            transport_set_playing,
            transport_set_recording,
            transport_set_bpm,
            transport_set_swing,
            transport_set_sync_mode,
            transport_set_slave_play_pattern,
            transport_set_pattern_midi_mode,
            master_set_volume,
            fx_get_master,
            fx_set_master,
            pattern_select,
            pattern_get_all,
            pattern_set_length,
            pattern_set_track_length,
            pattern_set_step,
            pattern_clear,
            track_set_params,
            track_trigger,
            track_load_wav_path,
            track_pick_wav_dialog,
            list_user_kits,
            save_user_kit,
            export_kit_dialog,
            load_user_kit,
            import_kit_dialog,
            save_project_dialog,
            load_project_dialog,
        ])
        .run(tauri::generate_context!())
        .expect("error while running HYBRID-12");
}
