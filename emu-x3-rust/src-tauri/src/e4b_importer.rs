use crate::voice_engine::{
    build_auto_keyzones, parse_note_from_filename, ChannelProgram, KeyZone, SampleBuffer,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct E4bPresetInfo {
    pub index: usize,
    pub preset_id: u16,
    pub name: String,
    pub zone_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct E4bBankSummary {
    pub bank_name: String,
    pub file_path: String,
    pub sample_count: usize,
    pub presets: Vec<E4bPresetInfo>,
}

#[derive(Debug, Clone)]
pub struct ParsedE4bBank {
    pub summary: E4bBankSummary,
    pub programs: Vec<ChannelProgram>,
}

#[derive(Debug, Clone)]
struct ExtractedE4Sample {
    id: u16,
    root_key: u8,
    loop_enabled: bool,
    loop_start: usize,
    loop_end: usize,
    buffer: Arc<SampleBuffer>,
}

#[derive(Debug, Clone)]
struct ExtractedE4ZoneRef {
    sample_id: u16,
    low_key: u8,
    high_key: u8,
    root_key: u8,
    low_vel: u8,
    high_vel: u8,
    tune_semi: i8,
    fine_cents: i8,
    volume: f32,
    pan: f32,
}

#[derive(Debug, Clone)]
struct ExtractedE4Preset {
    id: u16,
    name: String,
    zones: Vec<ExtractedE4ZoneRef>,
}

/// Parses an E-MU E4 / EOS `.e4b` bank file (`FORM` / `RIFF` + `E4B0` IFF chunk hierarchy).
/// Supports `TOC1`, `E4Ma`, `E4P1`/`E4P2` presets, `E4S1`/`E4S2` 16-bit PCM sample chunks
/// (both big-endian hardware EOS banks and little-endian Emulator X exports).
pub fn parse_e4b_bank(path: &Path) -> Result<ParsedE4bBank, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Failed to read E4B file '{}': {}", path.display(), e))?;
    if bytes.len() < 16 {
        return Err("File is too small to be a valid E-MU .e4b bank".to_string());
    }

    let magic = &bytes[0..4];
    let big_endian = match magic {
        b"FORM" => true,
        b"RIFF" => false,
        _ => {
            // Check if `FORM` / `E4B0` appears after a small sector header (some SCSI dumps)
            if let Some(off) = find_subslice(&bytes[..bytes.len().min(512)], b"FORM") {
                return parse_e4b_container(&bytes[off..], true, path);
            }
            return Err(format!(
                "Invalid E4B header (expected 'FORM' or 'RIFF', found '{}')",
                String::from_utf8_lossy(magic)
            ));
        }
    };

    parse_e4b_container(&bytes, big_endian, path)
}

fn parse_e4b_container(
    bytes: &[u8],
    big_endian: bool,
    path: &Path,
) -> Result<ParsedE4bBank, String> {
    if bytes.len() < 12 {
        return Err("Truncated E4B container".to_string());
    }
    let form_type = &bytes[8..12];
    let valid_form = matches!(form_type, b"E4B0" | b"E4B " | b"E4BK" | b"E4b0" | b"EMU4");
    if !valid_form {
        return Err(format!(
            "Unsupported IFF form type '{}' (expected 'E4B0')",
            String::from_utf8_lossy(form_type)
        ));
    }

    let declared_len = read_u32(&bytes[4..8], big_endian) as usize;
    let container_end = (8usize.saturating_add(declared_len)).min(bytes.len());

    let mut bank_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("E4B Bank")
        .to_string();

    let mut samples: HashMap<u16, ExtractedE4Sample> = HashMap::new();
    let mut sample_order: Vec<u16> = Vec::new();
    let mut presets: Vec<ExtractedE4Preset> = Vec::new();
    let mut toc_names: HashMap<(String, u16), String> = HashMap::new();

    // Walk top-level IFF chunks inside FORM..E4B0
    let mut pos = 12usize;
    let mut fallback_sample_id = 1u16;
    let mut fallback_preset_id = 0u16;

    while pos + 8 <= container_end {
        let fourcc = &bytes[pos..pos + 4];
        let chunk_len = read_u32(&bytes[pos + 4..pos + 8], big_endian) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_len).min(container_end);
        let payload = &bytes[data_start..data_end];

        match fourcc {
            b"TOC1" | b"TOC0" => {
                parse_toc_chunk(payload, big_endian, &mut toc_names);
            }
            b"E4Ma" | b"NAME" => {
                if let Some(name) = extract_clean_ascii(payload, 0, payload.len().min(32)) {
                    if name.len() >= 2 {
                        bank_name = name;
                    }
                }
            }
            b"E4S1" | b"E4S2" | b"SMPL" => {
                if let Some(mut s) = parse_e4s1_sample(
                    payload,
                    big_endian,
                    fallback_sample_id,
                    path,
                ) {
                    if let Some(toc_n) = toc_names.get(&("E4S1".to_string(), s.id)) {
                        if s.buffer.name.starts_with("Sample_") {
                            if let Some(buf) = Arc::get_mut(&mut s.buffer) {
                                buf.name = toc_n.clone();
                            }
                        }
                    }
                    fallback_sample_id = s.id.saturating_add(1).max(fallback_sample_id + 1);
                    if !samples.contains_key(&s.id) {
                        sample_order.push(s.id);
                    }
                    samples.insert(s.id, s);
                }
            }
            b"E4P1" | b"E4P2" | b"PRES" => {
                let mut preset = parse_e4p1_preset(payload, big_endian, fallback_preset_id);
                if let Some(toc_n) = toc_names.get(&("E4P1".to_string(), preset.id)) {
                    if preset.name.starts_with("Preset ") {
                        preset.name = toc_n.clone();
                    }
                }
                fallback_preset_id = preset.id.saturating_add(1).max(fallback_preset_id + 1);
                presets.push(preset);
            }
            b"LIST" | b"FORM" => {
                // Recurse into nested chunk lists if present in Emulator X exports
                if payload.len() > 4 {
                    parse_nested_chunks(
                        &payload[4..],
                        big_endian,
                        path,
                        &mut samples,
                        &mut sample_order,
                        &mut presets,
                        &mut fallback_sample_id,
                        &mut fallback_preset_id,
                    );
                }
            }
            _ => {}
        }

        // Advance with IFF even-byte word alignment
        let padded = chunk_len + (chunk_len & 1);
        let next_pos = data_start.saturating_add(padded);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }

    if samples.is_empty() && presets.is_empty() {
        return Err(format!(
            "No E4S1 samples or E4P1 presets could be decoded from '{}'",
            path.display()
        ));
    }

    // Build playable ChannelPrograms from extracted presets & samples
    let mut programs: Vec<ChannelProgram> = Vec::new();
    let mut preset_infos: Vec<E4bPresetInfo> = Vec::new();

    // Prepare fallback multisample list sorted by root key
    let mut all_samples_sorted: Vec<(u8, &ExtractedE4Sample)> = sample_order
        .iter()
        .filter_map(|id| samples.get(id).map(|s| (s.root_key, s)))
        .collect();
    all_samples_sorted.sort_by_key(|(rk, _)| *rk);

    if presets.is_empty() {
        // Bank contains samples without explicit E4P1 chunks: synthesize a unified bank program
        let pairs: Vec<(u8, Arc<SampleBuffer>)> = all_samples_sorted
            .iter()
            .map(|(rk, s)| (*rk, Arc::clone(&s.buffer)))
            .collect();
        let mut zones = build_auto_keyzones(&pairs);
        for (z, (_, es)) in zones.iter_mut().zip(all_samples_sorted.iter()) {
            z.loop_enabled = es.loop_enabled;
            z.loop_start = es.loop_start;
            z.loop_end = es.loop_end;
        }
        let mut prog = make_e4b_program(&bank_name, zones);
        prog.category = "E4B Bank".to_string();
        preset_infos.push(E4bPresetInfo {
            index: 0,
            preset_id: 0,
            name: prog.name.clone(),
            zone_count: prog.zones.len(),
        });
        programs.push(prog);
    } else {
        for (p_idx, preset) in presets.iter().enumerate() {
            let mut zones: Vec<KeyZone> = Vec::new();
            let mut next_zid = 1u32;

            for zref in &preset.zones {
                if let Some(es) = samples.get(&zref.sample_id) {
                    let mut kz = KeyZone::from_sample(
                        next_zid,
                        Arc::clone(&es.buffer),
                        zref.low_key,
                        zref.high_key.max(zref.low_key),
                        if zref.root_key <= 127 && zref.root_key > 0 {
                            zref.root_key
                        } else {
                            es.root_key
                        },
                    );
                    kz.low_vel = zref.low_vel;
                    kz.high_vel = zref.high_vel.max(zref.low_vel);
                    kz.tune_semitones = zref.tune_semi;
                    kz.fine_cents = zref.fine_cents;
                    kz.volume = zref.volume;
                    kz.pan = zref.pan;
                    kz.loop_enabled = es.loop_enabled;
                    kz.loop_start = es.loop_start;
                    kz.loop_end = es.loop_end;
                    zones.push(kz);
                    next_zid += 1;
                }
            }

            // If preset referenced EOS revision zones we couldn't map 1:1, gracefully bind bank samples
            if zones.is_empty() && !all_samples_sorted.is_empty() {
                if all_samples_sorted.len() >= presets.len() && presets.len() > 1 {
                    // Distribute slice of samples to this preset
                    let per_p = (all_samples_sorted.len() / presets.len()).max(1);
                    let start = (p_idx * per_p).min(all_samples_sorted.len() - 1);
                    let end = (start + per_p).min(all_samples_sorted.len());
                    let slice = &all_samples_sorted[start..end];
                    let pairs: Vec<(u8, Arc<SampleBuffer>)> = slice
                        .iter()
                        .map(|(rk, s)| (*rk, Arc::clone(&s.buffer)))
                        .collect();
                    zones = build_auto_keyzones(&pairs);
                    for (z, (_, es)) in zones.iter_mut().zip(slice.iter()) {
                        z.loop_enabled = es.loop_enabled;
                        z.loop_start = es.loop_start;
                        z.loop_end = es.loop_end;
                    }
                } else {
                    let pairs: Vec<(u8, Arc<SampleBuffer>)> = all_samples_sorted
                        .iter()
                        .map(|(rk, s)| (*rk, Arc::clone(&s.buffer)))
                        .collect();
                    zones = build_auto_keyzones(&pairs);
                    for (z, (_, es)) in zones.iter_mut().zip(all_samples_sorted.iter()) {
                        z.loop_enabled = es.loop_enabled;
                        z.loop_start = es.loop_start;
                        z.loop_end = es.loop_end;
                    }
                }
            }

            let prog = make_e4b_program(&preset.name, zones);
            preset_infos.push(E4bPresetInfo {
                index: programs.len(),
                preset_id: preset.id,
                name: prog.name.clone(),
                zone_count: prog.zones.len(),
            });
            programs.push(prog);
        }
    }

    let summary = E4bBankSummary {
        bank_name,
        file_path: path.to_string_lossy().to_string(),
        sample_count: samples.len(),
        presets: preset_infos,
    };

    Ok(ParsedE4bBank { summary, programs })
}

#[allow(clippy::too_many_arguments)]
fn parse_nested_chunks(
    bytes: &[u8],
    big_endian: bool,
    path: &Path,
    samples: &mut HashMap<u16, ExtractedE4Sample>,
    sample_order: &mut Vec<u16>,
    presets: &mut Vec<ExtractedE4Preset>,
    fallback_sample_id: &mut u16,
    fallback_preset_id: &mut u16,
) {
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let fourcc = &bytes[pos..pos + 4];
        let chunk_len = read_u32(&bytes[pos + 4..pos + 8], big_endian) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_len).min(bytes.len());
        let payload = &bytes[data_start..data_end];

        match fourcc {
            b"E4S1" | b"E4S2" | b"SMPL" => {
                if let Some(s) = parse_e4s1_sample(payload, big_endian, *fallback_sample_id, path) {
                    *fallback_sample_id = s.id.saturating_add(1).max(*fallback_sample_id + 1);
                    if !samples.contains_key(&s.id) {
                        sample_order.push(s.id);
                    }
                    samples.insert(s.id, s);
                }
            }
            b"E4P1" | b"E4P2" | b"PRES" => {
                let p = parse_e4p1_preset(payload, big_endian, *fallback_preset_id);
                *fallback_preset_id = p.id.saturating_add(1).max(*fallback_preset_id + 1);
                presets.push(p);
            }
            _ => {}
        }

        let padded = chunk_len + (chunk_len & 1);
        let next_pos = data_start.saturating_add(padded);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }
}

fn make_e4b_program(name: &str, zones: Vec<KeyZone>) -> ChannelProgram {
    let mut prog = ChannelProgram::default();
    prog.name = name.to_string();
    prog.category = "E4B".to_string();
    prog.synth.use_samples = !zones.is_empty();
    prog.filter.cutoff_hz = 16500.0;
    prog.filter.resonance = 0.08;
    prog.filter.drive = 0.0;
    prog.env1.attack_ms = 2.5;
    prog.env1.decay_ms = 400.0;
    prog.env1.sustain = 0.92;
    prog.env1.release_ms = 260.0;
    prog.zones = zones;
    prog
}

/// Parses `TOC1` directory records (FourCC + object ID + ASCII label where present).
fn parse_toc_chunk(payload: &[u8], big_endian: bool, toc_names: &mut HashMap<(String, u16), String>) {
    // Scan for known object tags inside TOC1
    let mut i = 0usize;
    while i + 24 <= payload.len() {
        let tag = &payload[i..i + 4];
        if matches!(tag, b"E4P1" | b"E4P2" | b"E4S1" | b"E4S2") {
            let tag_str = String::from_utf8_lossy(tag).to_string();
            let obj_id = read_u16(&payload[i + 4..i + 6], big_endian);
            if let Some(name) = extract_clean_ascii(payload, i + 8, 16) {
                if !name.is_empty() {
                    toc_names.insert((tag_str, obj_id), name);
                }
            }
            i += 24;
        } else {
            i += 2;
        }
    }
}

/// Decodes an E-MU `E4S1` / `E4S2` sample chunk into a playable mono/stereo `SampleBuffer`.
fn parse_e4s1_sample(
    payload: &[u8],
    big_endian: bool,
    fallback_id: u16,
    bank_path: &Path,
) -> Option<ExtractedE4Sample> {
    if payload.len() < 48 {
        return None;
    }

    let id_raw = read_u16(&payload[0..2], big_endian);
    let sample_id = if id_raw == 0 || id_raw > 9999 {
        fallback_id
    } else {
        id_raw
    };

    let name = extract_clean_ascii(payload, 2, 16)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Sample_{:03}", sample_id));

    // Check for nested audio data sub-chunk (`DATA` / `SSND` / `PCM `)
    let (pcm_slice, detected_sr, is_stereo, loop_start, loop_end, loop_enabled, root_key) =
        if let Some(sub_off) = find_subslice(&payload[18..payload.len().min(256)], b"DATA")
            .or_else(|| find_subslice(&payload[18..payload.len().min(256)], b"SSND"))
        {
            let abs = 18 + sub_off;
            let len = if abs + 8 <= payload.len() {
                read_u32(&payload[abs + 4..abs + 8], big_endian) as usize
            } else {
                payload.len().saturating_sub(abs + 8)
            };
            let start = (abs + 8).min(payload.len());
            let end = start.saturating_add(len).min(payload.len());
            let sr = detect_sample_rate(&payload[18..abs], big_endian).unwrap_or(44100.0);
            let rk = parse_note_from_filename(&name).unwrap_or(60);
            (&payload[start..end], sr, false, 0usize, 0usize, false, rk)
        } else {
            // Canonical E-MU EOS E4S1 binary header (typical header sizes: 64..128 bytes before 16-bit PCM)
            let header_end = payload.len().min(128);
            let sr = detect_sample_rate(&payload[18..header_end], big_endian).unwrap_or(44100.0);

            // Standard EOS E4S1 layout puts format/channels around bytes 20..28, sample length/loop in 28..64, PCM starting at offset 64 or 80 or 96
            let mut pcm_offset = 64usize;
            if payload.len() > 112 {
                // Check if bytes 64..80 are still metadata zeros/small ints while PCM starts at 80 or 96
                let energy_64 = slice_abs_delta(&payload[64..80], big_endian);
                let energy_96 = slice_abs_delta(&payload[96..112], big_endian);
                if energy_64 < 8 && energy_96 > 64 {
                    pcm_offset = 96;
                }
            }
            pcm_offset = pcm_offset.min(payload.len());

            // Check stereo channel flag commonly stored in EOS header (byte 22 or 23 == 2)
            let stereo_hint = (payload.len() > 24 && (payload[22] == 2 || payload[23] == 2))
                && ((payload.len() - pcm_offset) % 4 == 0);

            let total_frames = if stereo_hint {
                (payload.len() - pcm_offset) / 4
            } else {
                (payload.len() - pcm_offset) / 2
            };

            // Attempt to read loop start / loop end from EOS header u32 pairs
            let (l_en, l_st, l_nd) =
                detect_loop_points(&payload[18..pcm_offset], big_endian, total_frames);

            // Root key: check name first (very reliable in E-MU libraries), else inspect header note byte
            let rk = parse_note_from_filename(&name).unwrap_or_else(|| {
                if payload.len() > 36 && (24..=96).contains(&payload[35]) {
                    payload[35]
                } else {
                    60
                }
            });

            (
                &payload[pcm_offset..],
                sr,
                stereo_hint,
                l_st,
                l_nd,
                l_en,
                rk,
            )
        };

    if pcm_slice.len() < 16 {
        return None;
    }

    // Auto-verify 16-bit PCM endianness via smoothness heuristic (prevents byte-swapped white noise!)
    let pcm_be = choose_pcm_endianness(pcm_slice, big_endian);

    let (left, right) = if is_stereo {
        let frames = pcm_slice.len() / 4;
        let mut l = Vec::with_capacity(frames);
        let mut r = Vec::with_capacity(frames);
        for f in 0..frames {
            let base = f * 4;
            let sl = read_i16(&pcm_slice[base..base + 2], pcm_be) as f32 / 32768.0;
            let sr_v = read_i16(&pcm_slice[base + 2..base + 4], pcm_be) as f32 / 32768.0;
            l.push(sl);
            r.push(sr_v);
        }
        (l, r)
    } else {
        let frames = pcm_slice.len() / 2;
        let mut l = Vec::with_capacity(frames);
        for f in 0..frames {
            let base = f * 2;
            let sl = read_i16(&pcm_slice[base..base + 2], pcm_be) as f32 / 32768.0;
            l.push(sl);
        }
        (l, Vec::new())
    };

    if left.is_empty() {
        return None;
    }

    let safe_loop_end = loop_end.min(left.len().saturating_sub(1));
    let safe_loop_start = loop_start.min(safe_loop_end.saturating_sub(1));
    let valid_loop = loop_enabled && safe_loop_end > safe_loop_start + 32;

    let buf = Arc::new(SampleBuffer::from_pcm(
        name,
        format!("{}#S{}", bank_path.to_string_lossy(), sample_id),
        detected_sr,
        left,
        right,
    ));

    Some(ExtractedE4Sample {
        id: sample_id,
        root_key,
        loop_enabled: valid_loop,
        loop_start: safe_loop_start,
        loop_end: safe_loop_end,
        buffer: buf,
    })
}

/// Decodes an E-MU `E4P1` / `E4P2` preset chunk header and zone references.
fn parse_e4p1_preset(payload: &[u8], big_endian: bool, fallback_id: u16) -> ExtractedE4Preset {
    let id = if payload.len() >= 2 {
        let raw = read_u16(&payload[0..2], big_endian);
        if raw <= 9999 {
            raw
        } else {
            fallback_id
        }
    } else {
        fallback_id
    };

    let name = extract_clean_ascii(payload, 2, 16)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Preset {:03}", id));

    let mut zones: Vec<ExtractedE4ZoneRef> = Vec::new();

    // Look for nested `E4Z1` / `ZONE` sub-chunks or structured voice records inside `E4P1`
    let mut pos = 18usize;
    while pos + 8 <= payload.len() {
        let tag = &payload[pos..pos + 4];
        if matches!(tag, b"E4Z1" | b"ZONE" | b"VOIC") {
            let zlen = read_u32(&payload[pos + 4..pos + 8], big_endian) as usize;
            let zstart = pos + 8;
            let zend = zstart.saturating_add(zlen).min(payload.len());
            if zend - zstart >= 12 {
                let zdata = &payload[zstart..zend];
                let sample_id = read_u16(&zdata[0..2], big_endian);
                let low_key = zdata[2].min(127);
                let high_key = zdata[3].min(127).max(low_key);
                let root_key = zdata[4].min(127);
                let low_vel = zdata[5].min(127);
                let high_vel = if zdata[6] == 0 { 127 } else { zdata[6].min(127) };
                let tune_semi = (zdata[7] as i8).clamp(-36, 36);
                let fine_cents = (zdata[8] as i8).clamp(-100, 100);
                let vol_byte = zdata[9];
                let volume = if vol_byte == 0 {
                    1.0
                } else {
                    (vol_byte as f32 / 100.0).clamp(0.1, 1.5)
                };
                let pan = ((zdata[10] as i8) as f32 / 64.0).clamp(-1.0, 1.0);
                zones.push(ExtractedE4ZoneRef {
                    sample_id,
                    low_key,
                    high_key,
                    root_key,
                    low_vel,
                    high_vel,
                    tune_semi,
                    fine_cents,
                    volume,
                    pan,
                });
            }
            let padded = zlen + (zlen & 1);
            pos = zstart.saturating_add(padded);
        } else {
            pos += 2;
        }
    }

    ExtractedE4Preset { id, name, zones }
}

// ==================== BINARY HELPERS ====================

#[inline]
fn read_u16(b: &[u8], big_endian: bool) -> u16 {
    if big_endian {
        u16::from_be_bytes([b[0], b[1]])
    } else {
        u16::from_le_bytes([b[0], b[1]])
    }
}

#[inline]
fn read_i16(b: &[u8], big_endian: bool) -> i16 {
    if big_endian {
        i16::from_be_bytes([b[0], b[1]])
    } else {
        i16::from_le_bytes([b[0], b[1]])
    }
}

#[inline]
fn read_u32(b: &[u8], big_endian: bool) -> u32 {
    if big_endian {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_clean_ascii(data: &[u8], start: usize, max_len: usize) -> Option<String> {
    if start >= data.len() {
        return None;
    }
    let end = (start + max_len).min(data.len());
    let mut s = String::new();
    for &b in &data[start..end] {
        if b == 0 {
            break;
        }
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        }
    }
    let trimmed = s.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn detect_sample_rate(header: &[u8], big_endian: bool) -> Option<f32> {
    const COMMON_RATES: &[u32] = &[
        44100, 48000, 22050, 32000, 39062, 24000, 16000, 11025, 88200, 96000,
    ];
    let mut i = 0usize;
    while i + 4 <= header.len() {
        let v = read_u32(&header[i..i + 4], big_endian);
        if COMMON_RATES.contains(&v) {
            return Some(v as f32);
        }
        i += 2;
    }
    // Also check u16 sample rates (common in compact EOS headers)
    let mut j = 0usize;
    while j + 2 <= header.len() {
        let v = read_u16(&header[j..j + 2], big_endian) as u32;
        if COMMON_RATES.contains(&v) {
            return Some(v as f32);
        }
        j += 2;
    }
    None
}

fn detect_loop_points(header: &[u8], big_endian: bool, total_frames: usize) -> (bool, usize, usize) {
    if total_frames < 128 || header.len() < 8 {
        return (false, 0, total_frames.saturating_sub(1));
    }
    let mut i = 0usize;
    while i + 8 <= header.len() {
        let a = read_u32(&header[i..i + 4], big_endian) as usize;
        let b = read_u32(&header[i + 4..i + 8], big_endian) as usize;
        if a > 0 && b > a + 64 && b < total_frames {
            return (true, a, b);
        }
        i += 4;
    }
    (false, 0, total_frames.saturating_sub(1))
}

fn slice_abs_delta(slice: &[u8], big_endian: bool) -> i64 {
    let mut sum = 0i64;
    let mut prev = 0i32;
    let count = slice.len() / 2;
    for i in 0..count {
        let v = read_i16(&slice[i * 2..i * 2 + 2], big_endian) as i32;
        if i > 0 {
            sum += (v - prev).abs() as i64;
        }
        prev = v;
    }
    if count > 1 {
        sum / ((count - 1) as i64)
    } else {
        0
    }
}

/// Real waveforms have much smaller sample-to-sample deltas in their true endianness than byte-swapped.
fn choose_pcm_endianness(pcm: &[u8], default_be: bool) -> bool {
    let probe_len = pcm.len().min(2048) & !1;
    if probe_len < 64 {
        return default_be;
    }
    let probe = &pcm[..probe_len];
    let delta_be = slice_abs_delta(probe, true);
    let delta_le = slice_abs_delta(probe, false);
    if delta_be == 0 && delta_le == 0 {
        return default_be;
    }
    // Switch only if the opposite endianness is dramatically smoother (> 2.5x smoother)
    if default_be {
        if delta_le * 5 < delta_be * 2 {
            false
        } else {
            true
        }
    } else if delta_be * 5 < delta_le * 2 {
        true
    } else {
        false
    }
}
