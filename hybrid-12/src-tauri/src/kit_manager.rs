use crate::fx_engine::{
    ChorusParams, CompressorParams, DelayDivision, DelayParams, MasterFxParams, ReverbParams,
};
use crate::voice_engine::{
    decode_wav_file, FilterType, SampleBuffer, SynthAlgo, TrackDspParams, VoiceMode, TRACK_COUNT,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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
    ReverbSend,
    DelaySend,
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
    #[serde(default)]
    pub fx: MasterFxParams,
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

fn default_midi_in() -> String {
    "all".to_string()
}

fn default_midi_out() -> String {
    "none".to_string()
}

fn default_sync_mode() -> String {
    "INTERNAL".to_string()
}

fn default_slave_play_pattern() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub driver: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    #[serde(default)]
    pub buffer_size: Option<u32>,
    #[serde(default = "default_midi_in")]
    pub midi_in: String,
    #[serde(default = "default_midi_out")]
    pub midi_out: String,
    #[serde(default = "default_sync_mode")]
    pub sync_mode: String,
    #[serde(default = "default_slave_play_pattern")]
    pub slave_play_pattern: bool,
    #[serde(default)]
    pub pattern_midi_mode: Option<String>,
    #[serde(default)]
    pub kit_pc_map: HashMap<u8, String>,
}

impl AppSettings {
    pub fn effective_pattern_midi_mode(&self) -> &'static str {
        if let Some(ref mode) = self.pattern_midi_mode {
            if mode.eq_ignore_ascii_case("DISABLE") || mode.eq_ignore_ascii_case("OFF") {
                return "DISABLE";
            }
            if mode.eq_ignore_ascii_case("AUTOIMPORT") || mode.eq_ignore_ascii_case("IMPORT") {
                return "AUTOIMPORT";
            }
            if mode.eq_ignore_ascii_case("PLAY") {
                return "PLAY";
            }
        }
        if self.slave_play_pattern {
            "PLAY"
        } else {
            "DISABLE"
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            driver: None,
            device_name: None,
            sample_rate: None,
            buffer_size: None,
            midi_in: default_midi_in(),
            midi_out: default_midi_out(),
            sync_mode: default_sync_mode(),
            slave_play_pattern: default_slave_play_pattern(),
            pattern_midi_mode: Some("PLAY".to_string()),
            kit_pc_map: HashMap::new(),
        }
    }
}

pub fn settings_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("settings.json")
}

pub fn load_app_settings(app_data_dir: &Path) -> AppSettings {
    let path = settings_path(app_data_dir);
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw) {
            return parsed;
        }
    }
    AppSettings::default()
}

pub fn save_app_settings(app_data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Failed to create app data dir: {}", e))?;
    let path = settings_path(app_data_dir);
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Failed to write settings: {}", e))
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

    let default_rev = [0.0, 0.0, 0.24, 0.34, 0.22, 0.16, 0.18, 0.20, 0.12, 0.22, 0.30, 0.38];
    let default_dly = [0.0, 0.0, 0.10, 0.22, 0.28, 0.08, 0.10, 0.14, 0.06, 0.12, 0.32, 0.36];

    let tracks = defs
        .iter()
        .enumerate()
        .map(|(i, (name, algo, tune, decay, cutoff, res, ft, drive, pan, choke, midi))| TrackKitEntry {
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
                reverb_send: default_rev[i],
                delay_send: default_dly[i],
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
        version: 2,
        tracks,
        fx: MasterFxParams::default(),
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

fn build_kit_from_defs(
    kit_name: &str,
    defs: &[(&str, VoiceMode, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, f32, u8, u8); TRACK_COUNT],
    fx: MasterFxParams,
) -> DrumKit {
    let default_rev = [0.0, 0.0, 0.24, 0.34, 0.22, 0.16, 0.18, 0.20, 0.12, 0.22, 0.30, 0.38];
    let default_dly = [0.0, 0.0, 0.10, 0.22, 0.28, 0.08, 0.10, 0.14, 0.06, 0.12, 0.32, 0.36];

    let tracks = defs
        .iter()
        .enumerate()
        .map(
            |(i, (name, mode, algo, tune, decay, cutoff, res, ft, drive, pan, level, choke, midi))| {
                TrackKitEntry {
                    name: (*name).to_string(),
                    params: TrackDspParams {
                        mode: *mode,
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
                        level: *level,
                        reverb_send: default_rev[i],
                        delay_send: default_dly[i],
                        mute: false,
                        solo: false,
                        choke_group: *choke,
                        midi_note_in: *midi,
                        midi_note_out: *midi,
                    },
                    sample_path: None,
                    cc_mappings: vec![],
                }
            },
        )
        .collect();

    DrumKit {
        name: kit_name.to_string(),
        version: 2,
        tracks,
        fx,
    }
}

pub fn build_factory_techno_kit() -> DrumKit {
    let defs: [(&str, VoiceMode, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, f32, u8, u8); TRACK_COUNT] = [
        ("909 PUNCH",   VoiceMode::Synth, SynthAlgo::Kick,      -1.0, 0.58, 0.84, 0.16, FilterType::Lp, 0.62,  0.00, 0.92, 0, 36),
        ("RUMBLE SUB",  VoiceMode::Synth, SynthAlgo::Kick,      -9.0, 0.88, 0.42, 0.24, FilterType::Lp, 0.72,  0.00, 0.86, 0, 35),
        ("IND SNARE",   VoiceMode::Synth, SynthAlgo::Snare,     -2.5, 0.48, 0.86, 0.22, FilterType::Lp, 0.58, -0.05, 0.84, 0, 38),
        ("WARE CLAP",   VoiceMode::Synth, SynthAlgo::Clap,      -1.5, 0.54, 0.82, 0.26, FilterType::Lp, 0.48,  0.12, 0.82, 0, 39),
        ("STEEL RIM",   VoiceMode::Synth, SynthAlgo::Rim,        3.0, 0.24, 0.92, 0.34, FilterType::Hp, 0.50, -0.25, 0.80, 0, 37),
        ("DARK TOM L",  VoiceMode::Synth, SynthAlgo::Tom,       -8.0, 0.52, 0.68, 0.20, FilterType::Lp, 0.46, -0.30, 0.82, 0, 41),
        ("DARK TOM M",  VoiceMode::Synth, SynthAlgo::Tom,       -3.0, 0.46, 0.74, 0.18, FilterType::Lp, 0.42,  0.10, 0.80, 0, 45),
        ("METL HIT",    VoiceMode::Synth, SynthAlgo::PercFm,    -4.0, 0.42, 0.88, 0.38, FilterType::Lp, 0.64,  0.30, 0.82, 0, 48),
        ("909 CL HAT",  VoiceMode::Synth, SynthAlgo::ClosedHat,  2.0, 0.18, 0.34, 0.18, FilterType::Hp, 0.24, -0.22, 0.78, 1, 42),
        ("909 OP HAT",  VoiceMode::Synth, SynthAlgo::OpenHat,    1.5, 0.64, 0.30, 0.20, FilterType::Hp, 0.28, -0.18, 0.78, 1, 46),
        ("FM CLANG",    VoiceMode::Synth, SynthAlgo::PercFm,     4.5, 0.54, 0.90, 0.42, FilterType::Lp, 0.56, -0.36, 0.78, 2, 49),
        ("RIDE METAL",  VoiceMode::Synth, SynthAlgo::OpenHat,    7.0, 0.78, 0.44, 0.26, FilterType::Hp, 0.22,  0.38, 0.74, 2, 51),
    ];
    let fx = MasterFxParams {
        chorus: ChorusParams::default(),
        delay: DelayParams {
            enabled: true,
            send_only: true,
            sync: true,
            division: DelayDivision::DottedEighth,
            time_ms: 360.0,
            feedback: 0.44,
            tone: 0.48,
            ping_pong: true,
            mix: 0.36,
        },
        reverb: ReverbParams {
            enabled: true,
            send_only: true,
            size: 0.74,
            damping: 0.50,
            width: 0.88,
            mix: 0.38,
        },
        compressor: CompressorParams {
            enabled: true,
            threshold_db: -14.0,
            ratio: 4.5,
            attack_ms: 8.0,
            release_ms: 110.0,
            makeup_db: 3.5,
            mix: 0.85,
        },
    };
    build_kit_from_defs("03_Deep_Techno_909_Kit", &defs, fx)
}

pub fn build_factory_lofi_kit() -> DrumKit {
    let defs: [(&str, VoiceMode, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, f32, u8, u8); TRACK_COUNT] = [
        ("DUSTY BD",    VoiceMode::Synth, SynthAlgo::Kick,      -4.5, 0.46, 0.54, 0.22, FilterType::Lp, 0.42,  0.00, 0.90, 0, 36),
        ("THUMP SUB",   VoiceMode::Synth, SynthAlgo::Kick,      -8.0, 0.66, 0.44, 0.14, FilterType::Lp, 0.36,  0.00, 0.82, 0, 35),
        ("TAPE SNARE",  VoiceMode::Synth, SynthAlgo::Snare,     -3.5, 0.36, 0.62, 0.20, FilterType::Lp, 0.44, -0.08, 0.84, 0, 38),
        ("VINYL CLAP",  VoiceMode::Synth, SynthAlgo::Clap,      -4.0, 0.40, 0.58, 0.18, FilterType::Lp, 0.38,  0.14, 0.78, 0, 39),
        ("WOOD KNOCK",  VoiceMode::Synth, SynthAlgo::Rim,       -5.0, 0.22, 0.64, 0.26, FilterType::Lp, 0.28, -0.24, 0.82, 0, 37),
        ("WARM TOM L",  VoiceMode::Synth, SynthAlgo::Tom,       -7.0, 0.44, 0.56, 0.18, FilterType::Lp, 0.32, -0.32, 0.80, 0, 41),
        ("WARM TOM M",  VoiceMode::Synth, SynthAlgo::Tom,       -2.0, 0.38, 0.60, 0.16, FilterType::Lp, 0.30,  0.10, 0.80, 0, 45),
        ("WARM TOM H",  VoiceMode::Synth, SynthAlgo::Tom,        2.0, 0.34, 0.62, 0.16, FilterType::Lp, 0.26,  0.30, 0.78, 0, 48),
        ("SOFT CH",     VoiceMode::Synth, SynthAlgo::ClosedHat, -5.0, 0.16, 0.66, 0.14, FilterType::Lp, 0.22, -0.28, 0.72, 1, 42),
        ("DUST OH",     VoiceMode::Synth, SynthAlgo::OpenHat,   -4.0, 0.46, 0.64, 0.16, FilterType::Lp, 0.24, -0.20, 0.72, 1, 46),
        ("KALIMBA FM",  VoiceMode::Synth, SynthAlgo::PercFm,     0.0, 0.34, 0.58, 0.28, FilterType::Lp, 0.24,  0.26, 0.78, 2, 49),
        ("TAPE CHIME",  VoiceMode::Synth, SynthAlgo::PercFm,     7.0, 0.58, 0.60, 0.22, FilterType::Lp, 0.20, -0.34, 0.74, 2, 51),
    ];
    let fx = MasterFxParams {
        chorus: ChorusParams {
            enabled: true,
            rate_hz: 0.42,
            depth: 0.42,
            mix: 0.26,
        },
        delay: DelayParams::default(),
        reverb: ReverbParams {
            enabled: true,
            send_only: true,
            size: 0.58,
            damping: 0.68,
            width: 0.72,
            mix: 0.36,
        },
        compressor: CompressorParams {
            enabled: true,
            threshold_db: -16.0,
            ratio: 3.5,
            attack_ms: 14.0,
            release_ms: 160.0,
            makeup_db: 3.0,
            mix: 0.80,
        },
    };
    build_kit_from_defs("04_LoFi_Tape_Dust_Kit", &defs, fx)
}

pub fn build_factory_idm_glitch_kit() -> DrumKit {
    let defs: [(&str, VoiceMode, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, f32, u8, u8); TRACK_COUNT] = [
        ("CLICK KICK",  VoiceMode::Synth, SynthAlgo::Kick,       4.0, 0.28, 0.94, 0.32, FilterType::Lp, 0.52,  0.00, 0.90, 0, 36),
        ("SUB DROP",    VoiceMode::Synth, SynthAlgo::Kick,     -11.0, 0.82, 0.48, 0.30, FilterType::Lp, 0.40,  0.00, 0.84, 0, 35),
        ("MICRO SNR",   VoiceMode::Synth, SynthAlgo::Snare,      9.0, 0.18, 0.96, 0.46, FilterType::Lp, 0.48, -0.18, 0.82, 0, 38),
        ("GLITCH CLP",  VoiceMode::Synth, SynthAlgo::Clap,       8.0, 0.22, 0.42, 0.44, FilterType::Hp, 0.45,  0.24, 0.80, 0, 39),
        ("TICK IMP",    VoiceMode::Synth, SynthAlgo::Rim,       14.0, 0.10, 0.98, 0.52, FilterType::Lp, 0.36, -0.45, 0.82, 0, 37),
        ("ZAP FM 1",    VoiceMode::Synth, SynthAlgo::PercFm,    -6.0, 0.24, 0.88, 0.48, FilterType::Lp, 0.54, -0.42, 0.82, 3, 41),
        ("ZAP FM 2",    VoiceMode::Synth, SynthAlgo::PercFm,     6.0, 0.20, 0.92, 0.52, FilterType::Lp, 0.48,  0.38, 0.82, 3, 45),
        ("RESO BLIP",   VoiceMode::Synth, SynthAlgo::Tom,       15.0, 0.16, 0.82, 0.62, FilterType::Lp, 0.38,  0.50, 0.80, 0, 48),
        ("TINY HAT",    VoiceMode::Synth, SynthAlgo::ClosedHat, 11.0, 0.08, 0.55, 0.36, FilterType::Hp, 0.30, -0.52, 0.76, 1, 42),
        ("SHIMMER OH",  VoiceMode::Synth, SynthAlgo::OpenHat,   10.0, 0.44, 0.48, 0.42, FilterType::Hp, 0.34,  0.46, 0.74, 1, 46),
        ("GLASS RING",  VoiceMode::Synth, SynthAlgo::PercFm,    13.0, 0.62, 0.96, 0.44, FilterType::Lp, 0.26, -0.60, 0.78, 2, 49),
        ("METAL PING",  VoiceMode::Synth, SynthAlgo::PercFm,    19.0, 0.74, 0.52, 0.48, FilterType::Hp, 0.28,  0.60, 0.74, 2, 51),
    ];
    let fx = MasterFxParams {
        chorus: ChorusParams {
            enabled: true,
            rate_hz: 1.15,
            depth: 0.55,
            mix: 0.22,
        },
        delay: DelayParams {
            enabled: true,
            send_only: true,
            sync: true,
            division: DelayDivision::Sixteenth,
            time_ms: 140.0,
            feedback: 0.56,
            tone: 0.78,
            ping_pong: true,
            mix: 0.44,
        },
        reverb: ReverbParams {
            enabled: true,
            send_only: true,
            size: 0.78,
            damping: 0.28,
            width: 1.0,
            mix: 0.38,
        },
        compressor: CompressorParams::default(),
    };
    build_kit_from_defs("05_IDM_FM_Glitch_Kit", &defs, fx)
}

pub fn build_factory_acid_house_kit() -> DrumKit {
    let defs: [(&str, VoiceMode, SynthAlgo, f32, f32, f32, f32, FilterType, f32, f32, f32, u8, u8); TRACK_COUNT] = [
        ("HOUSE BD",    VoiceMode::Synth, SynthAlgo::Kick,       0.0, 0.54, 0.90, 0.14, FilterType::Lp, 0.34,  0.00, 0.92, 0, 36),
        ("BOOM 808",    VoiceMode::Synth, SynthAlgo::Kick,      -5.0, 0.82, 0.58, 0.10, FilterType::Lp, 0.26,  0.00, 0.84, 0, 35),
        ("CLUB SNARE",  VoiceMode::Synth, SynthAlgo::Snare,      2.0, 0.36, 0.92, 0.16, FilterType::Lp, 0.30, -0.04, 0.86, 0, 38),
        ("HOUSE CLAP",  VoiceMode::Synth, SynthAlgo::Clap,       1.5, 0.48, 0.90, 0.20, FilterType::Lp, 0.26,  0.08, 0.86, 0, 39),
        ("707 RIM",     VoiceMode::Synth, SynthAlgo::Rim,        3.0, 0.24, 0.94, 0.22, FilterType::Lp, 0.20, -0.20, 0.82, 0, 37),
        ("ACID TOM L",  VoiceMode::Synth, SynthAlgo::Tom,       -4.0, 0.44, 0.86, 0.24, FilterType::Lp, 0.26, -0.28, 0.82, 0, 41),
        ("ACID TOM M",  VoiceMode::Synth, SynthAlgo::Tom,        1.0, 0.40, 0.88, 0.24, FilterType::Lp, 0.24,  0.06, 0.82, 0, 45),
        ("ACID TOM H",  VoiceMode::Synth, SynthAlgo::Tom,        6.0, 0.36, 0.90, 0.26, FilterType::Lp, 0.22,  0.30, 0.80, 0, 48),
        ("SHAKER CH",   VoiceMode::Synth, SynthAlgo::ClosedHat,  3.0, 0.16, 0.32, 0.14, FilterType::Hp, 0.14, -0.24, 0.78, 1, 42),
        ("OFFBEAT OH",  VoiceMode::Synth, SynthAlgo::OpenHat,    2.0, 0.52, 0.28, 0.16, FilterType::Hp, 0.16, -0.16, 0.80, 1, 46),
        ("COWBELL FM",  VoiceMode::Synth, SynthAlgo::PercFm,     5.0, 0.30, 0.88, 0.30, FilterType::Lp, 0.30,  0.24, 0.80, 2, 49),
        ("CHORD STAB",  VoiceMode::Synth, SynthAlgo::PercFm,    12.0, 0.46, 0.84, 0.34, FilterType::Lp, 0.28, -0.28, 0.78, 2, 51),
    ];
    let fx = MasterFxParams {
        chorus: ChorusParams::default(),
        delay: DelayParams {
            enabled: true,
            send_only: true,
            sync: true,
            division: DelayDivision::Eighth,
            time_ms: 250.0,
            feedback: 0.36,
            tone: 0.72,
            ping_pong: true,
            mix: 0.34,
        },
        reverb: ReverbParams {
            enabled: true,
            send_only: true,
            size: 0.56,
            damping: 0.45,
            width: 0.82,
            mix: 0.32,
        },
        compressor: CompressorParams {
            enabled: true,
            threshold_db: -12.0,
            ratio: 3.0,
            attack_ms: 12.0,
            release_ms: 95.0,
            makeup_db: 2.5,
            mix: 0.90,
        },
    };
    build_kit_from_defs("06_Acid_House_Club_Kit", &defs, fx)
}

const FACTORY_KIT_NAMES: [&str; 6] = [
    "01_Analog_Synth_Kit",
    "02_Hybrid_Electro_Kit",
    "03_Deep_Techno_909_Kit",
    "04_LoFi_Tape_Dust_Kit",
    "05_IDM_FM_Glitch_Kit",
    "06_Acid_House_Club_Kit",
];

/// Ensures the user kits directory and all 6 default factory kits exist on disk.
pub fn ensure_factory_kits(app_data_dir: &Path) -> Result<PathBuf, String> {
    let dir = kits_directory(app_data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create kits dir: {}", e))?;

    let factory_kits = [
        build_factory_analog_kit(),
        build_factory_electro_kit(),
        build_factory_techno_kit(),
        build_factory_lofi_kit(),
        build_factory_idm_glitch_kit(),
        build_factory_acid_house_kit(),
    ];

    for kit in &factory_kits {
        let path = dir.join(format!("{}.kit.json", kit.name));
        let needs_write = if !path.exists() {
            true
        } else if let Ok(raw) = fs::read_to_string(&path) {
            // Upgrade pre-FX v1 factory kits automatically so sends & FX presets are present
            serde_json::from_str::<DrumKit>(&raw)
                .map(|existing| existing.version < 2)
                .unwrap_or(true)
        } else {
            true
        };
        if needs_write {
            let json = serde_json::to_string_pretty(kit).map_err(|e| e.to_string())?;
            let _ = fs::write(&path, json);
        }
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
        let is_factory = FACTORY_KIT_NAMES.contains(&display_name.as_str());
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
    kit.version = 2;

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
