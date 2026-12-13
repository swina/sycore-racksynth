use crate::voice_engine::{
    decode_wav_file, FilterType, SampleBuffer, SynthAlgo, TrackDspParams, VoiceMode, TRACK_COUNT,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CcTargetParam {
    Level,
    Cutoff,
    Decay,
    Tune,
    Drive,
    Pan,
    Resonance,
    StartTrim,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiCcMapping {
    pub cc: u8,
    pub track: usize,
    pub param: CcTargetParam,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackKitEntry {
    pub name: String,
    pub params: TrackDspParams,
    pub sample_path: Option<String>,
    #[serde(default)]
    pub cc_mappings: Vec<MidiCcMapping>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrumKit {
    pub name: String,
    pub version: u32,
    pub tracks: Vec<TrackKitEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitListItem {
    pub name: String,
    pub path: String,
    pub is_factory: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedSampleSummary {
    pub track: usize,
    pub file_name: String,
    pub path: String,
    pub preview: Vec<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedKitPayload {
    pub kit: DrumKit,
    pub samples: Vec<LoadedSampleSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepCellJson {
    pub active: bool,
    pub velocity: f32,
    pub probability: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternJson {
    pub length: usize,
    pub track_lengths: Vec<usize>,
    pub steps: Vec<Vec<StepCellJson>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    pub name: String,
    pub bpm: f32,
    pub swing: f32,
    pub kit: DrumKit,
    pub patterns: Vec<PatternJson>,
}

pub fn kits_directory(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("kits")
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "Untitled_Kit".to_string()
    } else {
        cleaned
    }
}

pub fn build_factory_analog_kit() -> DrumKit {
    let defs: [(&str, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, u8, u8); TRACK_COUNT] = [
        ("BD ANALOG",  SynthAlgo::Kick,      -2.0, 0.52, 0.88, 0.14, FilterType::Lp, 0.25,  0.00, 0, 36),
        ("BD SUB",     SynthAlgo::Kick,      -6.0, 0.72, 0.62, 0.08, FilterType::Lp, 0.18,  0.00, 0, 35),
        ("SD CRISP",   SynthAlgo::Snare,      0.0, 0.42, 0.90, 0.12, FilterType::Lp, 0.22, -0.06, 0, 38),
        ("CLAP 808",   SynthAlgo::Clap,       0.0, 0.46, 0.88, 0.18, FilterType::Lp, 0.16,  0.10, 0, 39),
        ("RIM SHOT",   SynthAlgo::Rim,        1.0, 0.28, 0.92, 0.20, FilterType::Lp, 0.14, -0.22, 0, 37),
        ("LOW TOM",    SynthAlgo::Tom,       -5.0, 0.48, 0.82, 0.12, FilterType::Lp, 0.18, -0.32, 0, 41),
        ("MID TOM",    SynthAlgo::Tom,        0.0, 0.44, 0.84, 0.12, FilterType::Lp, 0.16,  0.08, 0, 45),
        ("HI TOM",     SynthAlgo::Tom,        5.0, 0.40, 0.86, 0.12, FilterType::Lp, 0.14,  0.34, 0, 48),
        ("CL HAT",     SynthAlgo::ClosedHat,  0.0, 0.22, 0.96, 0.10, FilterType::Lp, 0.08, -0.26, 1, 42),
        ("OP HAT",     SynthAlgo::OpenHat,    0.0, 0.58, 0.95, 0.12, FilterType::Lp, 0.10, -0.20, 1, 46),
        ("FM PERC A",  SynthAlgo::PercFm,     2.0, 0.36, 0.90, 0.22, FilterType::Lp, 0.18,  0.28, 2, 49),
        ("FM BELL B",  SynthAlgo::PercFm,     9.0, 0.62, 0.94, 0.24, FilterType::Lp, 0.12,  0.40, 2, 51),
    ];

    let tracks = defs
        .iter()
        .map(|(name, algo, tune, decay, cutoff, res, ft, drive, pan, choke, midi)| TrackKitEntry {
            name: (*name).to_string(),
            params: TrackDspParams {
                mode: VoiceMode::Synth,
                synth_algo: *algo,
                tune: *tune,
                start_trim: 0.0,
                attack: 0.0,
                decay: *decay,
                cutoff: *cutoff,
                resonance: *res,
                filter_type: *ft,
                drive: *drive,
                pan: *pan,
                level: 0.84,
                mute: false,
                solo: false,
                choke_group: *choke,
                midi_note_in: *midi,
                midi_note_out: *midi,
            },
            sample_path: None,
            cc_mappings: vec![],
        })
        .collect();

    DrumKit {
        name: "01_Analog_Synth_Kit".to_string(),
        version: 1,
        tracks,
    }
}

pub fn build_factory_electro_kit() -> DrumKit {
    let mut kit = build_factory_analog_kit();
    kit.name = "02_Hybrid_Electro_Kit".to_string();

    let tweaks: [(usize, &str, f32, f32, f32, f32, VoiceMode); 12] = [
        (0,  "ELECTRO BD",  1.5, 0.38, 0.94, 0.45, VoiceMode::Both),
        (1,  "ZAP KICK",    6.0, 0.30, 0.86, 0.35, VoiceMode::Synth),
        (2,  "SNAP SNARE",  3.5, 0.34, 0.96, 0.38, VoiceMode::Both),
        (3,  "TIGHT CLAP",  2.0, 0.32, 0.94, 0.30, VoiceMode::Both),
        (4,  "WOOD CLICK",  5.0, 0.20, 0.92, 0.24, VoiceMode::Synth),
        (5,  "LASER TOM",  -3.0, 0.34, 0.88, 0.32, VoiceMode::Synth),
        (6,  "SYNTH TOM",   3.0, 0.32, 0.90, 0.28, VoiceMode::Synth),
        (7,  "GLITCH RIM",  9.0, 0.22, 0.94, 0.42, VoiceMode::Synth),
        (8,  "CRISP CH",    4.0, 0.16, 0.98, 0.18, VoiceMode::Both),
        (9,  "SIZZLE OH",   3.0, 0.48, 0.96, 0.22, VoiceMode::Both),
        (10, "METAL CLANG", -2.0, 0.44, 0.92, 0.40, VoiceMode::Synth),
        (11, "FM STAB",     12.0, 0.50, 0.95, 0.30, VoiceMode::Synth),
    ];

    for (idx, name, tune, decay, cutoff, drive, mode) in tweaks {
        if let Some(t) = kit.tracks.get_mut(idx) {
            t.name = name.to_string();
            t.params.tune = tune;
            t.params.decay = decay;
            t.params.cutoff = cutoff;
            t.params.drive = drive;
            t.params.mode = mode;
        }
    }

    kit
}

/// Ensures the user kits directory and the 2 default factory kits exist on disk.
pub fn ensure_factory_kits(app_data_dir: &Path) -> Result<PathBuf, String> {
    let dir = kits_directory(app_data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create kits dir: {}", e))?;

    let f1 = dir.join("01_Analog_Synth_Kit.kit.json");
    if !f1.exists() {
        let json = serde_json::to_string_pretty(&build_factory_analog_kit())
            .map_err(|e| e.to_string())?;
        let _ = fs::write(&f1, json);
    }

    let f2 = dir.join("02_Hybrid_Electro_Kit.kit.json");
    if !f2.exists() {
        let json = serde_json::to_string_pretty(&build_factory_electro_kit())
            .map_err(|e| e.to_string())?;
        let _ = fs::write(&f2, json);
    }

    Ok(dir)
}

pub fn list_user_kits(app_data_dir: &Path) -> Result<Vec<KitListItem>, String> {
    let dir = ensure_factory_kits(app_data_dir)?;
    let mut items = Vec::new();

    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed to read kits dir: {}", e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !fname.ends_with(".kit.json") {
            continue;
        }
        let display_name = fname.trim_end_matches(".kit.json").to_string();
        let is_factory = display_name == "01_Analog_Synth_Kit"
            || display_name == "02_Hybrid_Electro_Kit";
        items.push(KitListItem {
            name: display_name,
            path: path.to_string_lossy().to_string(),
            is_factory,
        });
    }

    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(items)
}

/// Saves a DrumKit into `app_data_dir/kits/<name>.kit.json` (or custom destination path).
/// When `copy_samples` is true, copies referenced `.wav` files into `<kit_dir>/<safe_name>_samples/`
/// and rewrites `sample_path` to portable relative paths (`./<safe_name>_samples/<file.wav>`).
pub fn save_kit_to_disk(
    app_data_dir: &Path,
    mut kit: DrumKit,
    custom_target_file: Option<PathBuf>,
    copy_samples: bool,
) -> Result<(String, DrumKit), String> {
    let safe_name = sanitize_filename(&kit.name);
    kit.name = safe_name.clone();
    kit.version = 1;

    let target_file = if let Some(custom) = custom_target_file {
        if let Some(parent) = custom.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        custom
    } else {
        let dir = ensure_factory_kits(app_data_dir)?;
        dir.join(format!("{}.kit.json", safe_name))
    };

    let kit_parent = target_file
        .parent()
        .ok_or_else(|| "Invalid target kit path".to_string())?;

    if copy_samples {
        let samples_folder_name = format!("{}_samples", safe_name);
        let samples_dir = kit_parent.join(&samples_folder_name);
        let mut created = false;

        for (idx, track) in kit.tracks.iter_mut().enumerate() {
            if let Some(ref raw_path) = track.sample_path {
                let src_path = resolve_sample_path(kit_parent, raw_path);
                if src_path.exists() && src_path.is_file() {
                    if !created {
                        fs::create_dir_all(&samples_dir).map_err(|e| e.to_string())?;
                        created = true;
                    }
                    let orig_name = src_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("sample.wav");
                    let dest_file_name = format!("t{:02}_{}", idx + 1, orig_name);
                    let dest_path = samples_dir.join(&dest_file_name);
                    if src_path != dest_path {
                        fs::copy(&src_path, &dest_path).map_err(|e| {
                            format!("Failed to copy sample '{}': {}", src_path.display(), e)
                        })?;
                    }
                    track.sample_path = Some(format!("./{}/{}", samples_folder_name, dest_file_name));
                }
            }
        }
    }

    let json = serde_json::to_string_pretty(&kit).map_err(|e| e.to_string())?;
    fs::write(&target_file, json)
        .map_err(|e| format!("Failed to write kit '{}': {}", target_file.display(), e))?;

    Ok((target_file.to_string_lossy().to_string(), kit))
}

pub fn resolve_sample_path(kit_dir: &Path, raw: &str) -> PathBuf {
    let p = PathBuf::from(raw);
    if p.is_absolute() {
        p
    } else {
        kit_dir.join(p)
    }
}

/// Reads a DrumKit JSON by name (inside `kits/`) or full file path and decodes all WAVs off-RT.
pub fn load_kit_and_decode_samples(
    app_data_dir: &Path,
    path_or_name: &str,
) -> Result<(DrumKit, Vec<(usize, Option<Arc<SampleBuffer>>, Option<LoadedSampleSummary>)>), String> {
    let dir = ensure_factory_kits(app_data_dir)?;
    let candidate = PathBuf::from(path_or_name);
    let kit_path = if candidate.exists() && candidate.is_file() {
        candidate
    } else {
        let by_name = dir.join(format!("{}.kit.json", path_or_name.trim_end_matches(".kit.json")));
        if by_name.exists() {
            by_name
        } else {
            return Err(format!("Kit '{}' not found", path_or_name));
        }
    };

    let kit_dir = kit_path.parent().unwrap_or(&dir);
    let raw = fs::read_to_string(&kit_path)
        .map_err(|e| format!("Failed to read kit '{}': {}", kit_path.display(), e))?;
    let mut kit: DrumKit = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid kit JSON '{}': {}", kit_path.display(), e))?;

    // Guarantee exactly 12 tracks
    let fallback = build_factory_analog_kit();
    while kit.tracks.len() < TRACK_COUNT {
        kit.tracks.push(fallback.tracks[kit.tracks.len()].clone());
    }
    kit.tracks.truncate(TRACK_COUNT);

    let mut decoded = Vec::with_capacity(TRACK_COUNT);
    for (idx, entry) in kit.tracks.iter_mut().enumerate() {
        if let Some(ref sp) = entry.sample_path {
            let resolved = resolve_sample_path(kit_dir, sp);
            if resolved.exists() {
                match decode_wav_file(&resolved) {
                    Ok(buf) => {
                        let summary = LoadedSampleSummary {
                            track: idx,
                            file_name: buf.file_name.clone(),
                            path: resolved.to_string_lossy().to_string(),
                            preview: buf.preview.clone(),
                        };
                        entry.sample_path = Some(resolved.to_string_lossy().to_string());
                        decoded.push((idx, Some(buf), Some(summary)));
                    }
                    Err(err) => {
                        eprintln!("[HYBRID-12 kit] failed to decode sample for track {}: {}", idx, err);
                        decoded.push((idx, None, None));
                    }
                }
            } else {
                decoded.push((idx, None, None));
            }
        } else {
            decoded.push((idx, None, None));
        }
    }

    Ok((kit, decoded))
}
