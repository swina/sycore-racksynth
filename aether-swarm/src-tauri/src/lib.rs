mod aether_swarm;
mod engine;
mod kinetic_perc;
mod midi;

use aether_swarm::SwarmMacros;
use engine::{AudioEngineInfo, CouplingParams, EngineCommand, MasterAudioEngine, TelemetryFrame};
use kinetic_perc::{PercMacros, RingParamsUpdate};
use midi::{NativeMidiDevices, NativeMidiManager};
use std::sync::Mutex;
use tauri::ipc::Channel;
use tauri::{Manager, State};

struct AppState {
    engine: Mutex<MasterAudioEngine>,
    midi: Mutex<NativeMidiManager>,
}

// ============================================================================
// AUDIO & TELEMETRY COMMANDS
// ============================================================================
#[tauri::command]
fn subscribe_telemetry(
    on_event: Channel<TelemetryFrame>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let engine = state
        .engine
        .lock()
        .map_err(|_| "Engine lock poisoned".to_string())?;
    engine.set_telemetry_channel(on_event);
    Ok(())
}

#[tauri::command]
fn audio_get_info(state: State<'_, AppState>) -> Result<AudioEngineInfo, String> {
    let engine = state
        .engine
        .lock()
        .map_err(|_| "Engine lock poisoned".to_string())?;
    Ok(engine.info())
}

#[tauri::command]
fn engine_get_meters(state: State<'_, AppState>) -> Result<(f32, u32, f32, bool), String> {
    let engine = state
        .engine
        .lock()
        .map_err(|_| "Engine lock poisoned".to_string())?;
    Ok(engine.atomic_meters())
}

#[tauri::command]
fn audio_configure(
    device_name: Option<String>,
    buffer_size: Option<u32>,
    sample_rate: Option<u32>,
    state: State<'_, AppState>,
) -> Result<AudioEngineInfo, String> {
    let mut engine = state
        .engine
        .lock()
        .map_err(|_| "Engine lock poisoned".to_string())?;
    engine.configure_device(device_name, buffer_size, sample_rate)
}

// ============================================================================
// MIDI IN / OUT COMMANDS
// ============================================================================
#[tauri::command]
fn midi_list_devices(state: State<'_, AppState>) -> Result<NativeMidiDevices, String> {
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
) -> Result<NativeMidiDevices, String> {
    let mut midi = state
        .midi
        .lock()
        .map_err(|_| "MIDI lock poisoned".to_string())?;
    midi.connect_in(device_id)
}

#[tauri::command]
fn midi_connect_out(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<NativeMidiDevices, String> {
    let mut midi = state
        .midi
        .lock()
        .map_err(|_| "MIDI lock poisoned".to_string())?;
    midi.connect_out(device_id)
}

// ============================================================================
// MASTER TRANSPORT & BRIDGE COUPLING COMMANDS
// ============================================================================
#[tauri::command]
fn transport_set_playing(playing: bool, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SetPlaying(playing));
    }
}

#[tauri::command]
fn transport_set_bpm(bpm: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SetBpm(bpm));
    }
}

#[tauri::command]
fn master_set_volume(volume: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SetMasterVolume(volume));
    }
}

#[tauri::command]
fn coupling_set_params(params: CouplingParams, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SetCoupling(params));
    }
}

// ============================================================================
// AETHER-SWARM COMMANDS
// ============================================================================
#[tauri::command]
fn swarm_note_on(note: u8, velocity: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmNoteOn { note, velocity });
    }
}

#[tauri::command]
fn swarm_note_off(note: u8, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmNoteOff { note });
    }
}

#[tauri::command]
fn swarm_all_notes_off(state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmAllNotesOff);
    }
}

#[tauri::command]
fn swarm_set_drone_hold(enabled: bool, base_note: u8, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmSetDroneHold { enabled, base_note });
    }
}

#[tauri::command]
fn swarm_set_macros(macros: SwarmMacros, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmSetMacros(macros));
    }
}

#[tauri::command]
fn swarm_set_attractor(x: f32, y: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmSetAttractor { x, y });
    }
}

#[tauri::command]
fn swarm_inject_impulse(strength: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmInjectImpulse(strength));
    }
}

#[tauri::command]
fn swarm_set_muted(muted: bool, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::SwarmSetMuted(muted));
    }
}

// ============================================================================
// KINETIC-PERC COMMANDS
// ============================================================================
#[tauri::command]
fn perc_set_macros(macros: PercMacros, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercSetMacros(macros));
    }
}

#[tauri::command]
fn perc_set_ring_params(params: RingParamsUpdate, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercSetRingParams(params));
    }
}

#[tauri::command]
fn perc_set_euclidean(
    ring: usize,
    steps: usize,
    pulses: usize,
    rotation: usize,
    state: State<'_, AppState>,
) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercSetEuclidean {
            ring,
            steps,
            pulses,
            rotation,
        });
    }
}

#[tauri::command]
fn perc_toggle_step(ring: usize, step: usize, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercToggleStep { ring, step });
    }
}

#[tauri::command]
fn perc_trigger(ring: usize, velocity: f32, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercTrigger { ring, velocity });
    }
}

#[tauri::command]
fn perc_load_preset(preset_id: u8, state: State<'_, AppState>) {
    if let Ok(engine) = state.engine.lock() {
        engine.send(EngineCommand::PercLoadPreset(preset_id));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let (cmd_tx, cmd_rx) = crossbeam_channel::bounded::<EngineCommand>(2048);
            let midi_manager = NativeMidiManager::new(cmd_tx.clone(), app.handle().clone());
            let midi_out_tx = midi_manager.midi_out_sender();
            let audio_engine = MasterAudioEngine::new_with_channels(cmd_tx, cmd_rx, midi_out_tx)
                .map_err(|e| format!("Master audio engine init failed: {}", e))?;

            app.manage(AppState {
                engine: Mutex::new(audio_engine),
                midi: Mutex::new(midi_manager),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            subscribe_telemetry,
            audio_get_info,
            engine_get_meters,
            audio_configure,
            midi_list_devices,
            midi_connect_in,
            midi_connect_out,
            transport_set_playing,
            transport_set_bpm,
            master_set_volume,
            coupling_set_params,
            swarm_note_on,
            swarm_note_off,
            swarm_all_notes_off,
            swarm_set_drone_hold,
            swarm_set_macros,
            swarm_set_attractor,
            swarm_inject_impulse,
            swarm_set_muted,
            perc_set_macros,
            perc_set_ring_params,
            perc_set_euclidean,
            perc_toggle_step,
            perc_trigger,
            perc_load_preset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AETHER-SWARM x KINETIC-PERC");
}
