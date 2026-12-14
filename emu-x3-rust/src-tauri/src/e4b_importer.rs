use crate::voice_engine::{
    build_auto_keyzones, parse_note_from_filename, ChannelProgram, KeyZone, SampleBuffer,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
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
    pub detected_chunks: String,
    pub presets: Vec<E4bPresetInfo>,
}

#[derive(Debug, Clone)]
pub struct ParsedE4bBank {
    pub summary: E4bBankSummary,
    pub programs: Vec<ChannelProgram>,
    /// Extracted PCM sample buffers keyed by E-MU sample ID (used for direct rehydration).
    pub samples_by_id: HashMap<u16, Arc<SampleBuffer>>,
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

struct ParseCtx<'a> {
    path: &'a Path,
    chunk_be: bool,
    bank_name: String,
    toc_names: HashMap<(String, u16), String>,
    samples: HashMap<u16, ExtractedE4Sample>,
    sample_order: Vec<u16>,
    presets: Vec<ExtractedE4Preset>,
    fallback_sample_id: u16,
    fallback_preset_id: u16,
    chunk_counts: BTreeMap<String, usize>,
}

impl<'a> ParseCtx<'a> {
    fn record_chunk(&mut self, tag: &[u8]) {
        let label: String = tag
            .iter()
            .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { '.' })
            .collect();
        *self.chunk_counts.entry(label).or_insert(0) += 1;
    }

    fn insert_sample(&mut self, mut s: ExtractedE4Sample) {
        for tag in ["E3S1", "E4S1", "E3S2", "E4S2", "SMPL"] {
            if let Some(toc_n) = self.toc_names.get(&(tag.to_string(), s.id)) {
                if s.buffer.name.starts_with("Sample_") {
                    if let Some(buf) = Arc::get_mut(&mut s.buffer) {
                        buf.name = toc_n.clone();
                    }
                }
                break;
            }
        }
        self.fallback_sample_id = s.id.saturating_add(1).max(self.fallback_sample_id + 1);
        if !self.samples.contains_key(&s.id) {
            self.sample_order.push(s.id);
        }
        self.samples.insert(s.id, s);
    }

    fn insert_preset(&mut self, mut preset: ExtractedE4Preset) {
        for tag in ["E4P1", "E4P2", "E4P0"] {
            if let Some(toc_n) = self.toc_names.get(&(tag.to_string(), preset.id)) {
                if preset.name.starts_with("Preset ") {
                    preset.name = toc_n.clone();
                }
                break;
            }
        }
        self.fallback_preset_id = preset.id.saturating_add(1).max(self.fallback_preset_id + 1);
        self.presets.push(preset);
    }
}

/// Parses an E-MU E4 / EOS `.e4b` bank file (`FORM`/`RIFF` + `E4B0`/`E4B1`/`E4B2` IFF hierarchy).
/// Handles both big-endian hardware EOS banks and little-endian EOS/Ultra/Emulator X banks,
/// direct chunks (`E3S1`, `E4S1`, `E4P1`, `TOC1`, `E4Ma`, `SMPL`, `SAMP`) AND nested `FORM <len> E3S1` / `FORM <len> E4P1` objects.
pub fn parse_e4b_bank(path: &Path) -> Result<ParsedE4bBank, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Failed to read E4B file '{}': {}", path.display(), e))?;
    if bytes.len() < 16 {
        return Err("File is too small to be a valid E-MU .e4b bank".to_string());
    }

    // Locate FORM or RIFF container (allowing small leading SCSI/disk headers up to 4096 bytes)
    let (container, magic) = if &bytes[0..4] == b"FORM" || &bytes[0..4] == b"RIFF" {
        (&bytes[..], &bytes[0..4])
    } else if let Some(off) = find_subslice(&bytes[..bytes.len().min(4096)], b"FORM") {
        (&bytes[off..], b"FORM".as_slice())
    } else if let Some(off) = find_subslice(&bytes[..bytes.len().min(4096)], b"RIFF") {
        (&bytes[off..], b"RIFF".as_slice())
    } else {
        return Err(format!(
            "Invalid E4B header (expected 'FORM' or 'RIFF', found '{}')",
            String::from_utf8_lossy(&bytes[0..4])
        ));
    };

    if container.len() < 12 {
        return Err("Truncated E4B container".to_string());
    }

    // Auto-detect chunk-size endianness (real E-MU .e4b files use `FORM` with either BE or LE 32-bit sizes!)
    let size_be = u32::from_be_bytes([container[4], container[5], container[6], container[7]]) as usize;
    let size_le = u32::from_le_bytes([container[4], container[5], container[6], container[7]]) as usize;
    let expected = container.len().saturating_sub(8);
    let chunk_be = choose_size_endianness(magic == b"FORM", size_be, size_le, expected, &container[12..]);

    let form_type = &container[8..12];
    let form_label = String::from_utf8_lossy(form_type).to_string();
    let valid_form = form_type.starts_with(b"E4B")
        || form_type.starts_with(b"E4b")
        || form_type.starts_with(b"EMU")
        || form_type.starts_with(b"E3B")
        || form_type == b"EXB ";
    if !valid_form {
        return Err(format!(
            "Unsupported IFF form type '{}' (expected 'E4B0' / 'E4B*')",
            form_label
        ));
    }

    let declared_len = if chunk_be { size_be } else { size_le };
    let container_end = if declared_len >= 16 && declared_len <= container.len() {
        (8usize.saturating_add(declared_len)).min(container.len())
    } else {
        container.len()
    };

    let bank_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("E4B Bank")
        .to_string();

    let mut ctx = ParseCtx {
        path,
        chunk_be,
        bank_name,
        toc_names: HashMap::new(),
        samples: HashMap::new(),
        sample_order: Vec::new(),
        presets: Vec::new(),
        fallback_sample_id: 1,
        fallback_preset_id: 0,
        chunk_counts: BTreeMap::new(),
    };

    // Pass 1: Structured IFF tree walk
    walk_iff_chunks(&container[12..container_end], &mut ctx, 0);

    // Pass 2: If structured walk found 0 samples, retry with opposite chunk endianness
    if ctx.samples.is_empty() {
        let mut alt_ctx = ParseCtx {
            path,
            chunk_be: !chunk_be,
            bank_name: ctx.bank_name.clone(),
            toc_names: HashMap::new(),
            samples: HashMap::new(),
            sample_order: Vec::new(),
            presets: Vec::new(),
            fallback_sample_id: 1,
            fallback_preset_id: 0,
            chunk_counts: BTreeMap::new(),
        };
        walk_iff_chunks(&container[12..], &mut alt_ctx, 0);
        if alt_ctx.samples.len() > ctx.samples.len()
            || (alt_ctx.samples.len() == ctx.samples.len() && alt_ctx.presets.len() > ctx.presets.len())
        {
            ctx = alt_ctx;
        }
    }

    // Pass 3: Deep signature scanner fallback for non-standard EOS block/sector alignment
    if ctx.samples.is_empty() {
        deep_scan_e4b_chunks(container, &mut ctx);
    }

    if ctx.samples.is_empty() && ctx.presets.is_empty() {
        return Err(format!(
            "No E3S1/E4S1 samples or E4P1 presets could be decoded from '{}'",
            path.display()
        ));
    }

    // Build diagnostic chunk string
    let endian_tag = if ctx.chunk_be { "BE" } else { "LE" };
    let chunk_parts: Vec<String> = ctx
        .chunk_counts
        .iter()
        .map(|(k, v)| format!("{}:{}", k, v))
        .collect();
    let detected_chunks = format!(
        "{}/{} ({}) | {}",
        String::from_utf8_lossy(magic),
        form_label,
        endian_tag,
        if chunk_parts.is_empty() {
            "scanned".to_string()
        } else {
            chunk_parts.join(", ")
        }
    );

    // Build playable ChannelPrograms from extracted presets & samples
    let mut programs: Vec<ChannelProgram> = Vec::new();
    let mut preset_infos: Vec<E4bPresetInfo> = Vec::new();

    let mut all_samples_sorted: Vec<(u8, &ExtractedE4Sample)> = ctx
        .sample_order
        .iter()
        .filter_map(|id| ctx.samples.get(id).map(|s| (s.root_key, s)))
        .collect();
    all_samples_sorted.sort_by_key(|(rk, _)| *rk);

    if ctx.presets.is_empty() {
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
        let mut prog = make_e4b_program(&ctx.bank_name, zones);
        prog.category = "E4B Bank".to_string();
        preset_infos.push(E4bPresetInfo {
            index: 0,
            preset_id: 0,
            name: prog.name.clone(),
            zone_count: prog.zones.len(),
        });
        programs.push(prog);
    } else {
        for (p_idx, preset) in ctx.presets.iter().enumerate() {
            let mut zones: Vec<KeyZone> = Vec::new();
            let mut next_zid = 1u32;

            for zref in &preset.zones {
                if let Some(es) = ctx.samples.get(&zref.sample_id) {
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

            // If preset voices used an EOS layout without explicit 1:1 zone refs, map bank samples cleanly
            if zones.is_empty() && !all_samples_sorted.is_empty() {
                if all_samples_sorted.len() >= ctx.presets.len() && ctx.presets.len() > 1 {
                    let per_p = (all_samples_sorted.len() / ctx.presets.len()).max(1);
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

    let samples_by_id: HashMap<u16, Arc<SampleBuffer>> = ctx
        .samples
        .iter()
        .map(|(&id, s)| (id, Arc::clone(&s.buffer)))
        .collect();

    let summary = E4bBankSummary {
        bank_name: ctx.bank_name,
        file_path: path.to_string_lossy().to_string(),
        sample_count: ctx.samples.len(),
        detected_chunks,
        presets: preset_infos,
    };

    Ok(ParsedE4bBank {
        summary,
        programs,
        samples_by_id,
    })
}

fn choose_size_endianness(
    is_form: bool,
    size_be: usize,
    size_le: usize,
    expected: usize,
    first_sub: &[u8],
) -> bool {
    let diff_be = size_be.abs_diff(expected);
    let diff_le = size_le.abs_diff(expected);
    let be_plausible = size_be >= 16 && size_be <= expected.saturating_add(64);
    let le_plausible = size_le >= 16 && size_le <= expected.saturating_add(64);

    if be_plausible && !le_plausible {
        return true;
    }
    if le_plausible && !be_plausible {
        return false;
    }
    if be_plausible && le_plausible && diff_be != diff_le {
        return diff_be < diff_le;
    }
    // Check first inner chunk size plausibility if top-level size is ambiguous
    if first_sub.len() >= 8 {
        let sub_be = u32::from_be_bytes([first_sub[4], first_sub[5], first_sub[6], first_sub[7]]) as usize;
        let sub_le = u32::from_le_bytes([first_sub[4], first_sub[5], first_sub[6], first_sub[7]]) as usize;
        let sub_be_ok = sub_be > 0 && sub_be < first_sub.len();
        let sub_le_ok = sub_le > 0 && sub_le < first_sub.len();
        if sub_be_ok && !sub_le_ok {
            return true;
        }
        if sub_le_ok && !sub_be_ok {
            return false;
        }
    }
    is_form
}

fn is_sample_tag(tag: &[u8]) -> bool {
    matches!(
        tag,
        b"E3S1" | b"E3S0" | b"E3S2" | b"E4S1" | b"E4S0" | b"E4S2" | b"SMPL" | b"SAMP"
    )
}

fn is_preset_tag(tag: &[u8]) -> bool {
    matches!(tag, b"E4P1" | b"E4P0" | b"E4P2" | b"PRES")
}

fn is_printable_fourcc(tag: &[u8]) -> bool {
    tag.len() == 4 && tag.iter().all(|&b| (0x20..=0x7E).contains(&b))
}

fn walk_iff_chunks(bytes: &[u8], ctx: &mut ParseCtx<'_>, depth: usize) {
    if depth > 4 {
        return;
    }
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        // Skip occasional 1-2 byte alignment padding between chunks
        if !is_printable_fourcc(&bytes[pos..pos + 4]) {
            if pos + 10 <= bytes.len() && is_printable_fourcc(&bytes[pos + 2..pos + 6]) {
                pos += 2;
            } else {
                break;
            }
        }
        let fourcc = &bytes[pos..pos + 4];
        let raw_len = read_u32(&bytes[pos + 4..pos + 8], ctx.chunk_be) as usize;
        let data_start = pos + 8;

        // Guard against corrupt/unaligned length
        if raw_len > bytes.len().saturating_sub(data_start).saturating_add(4) {
            break;
        }
        let data_end = data_start.saturating_add(raw_len).min(bytes.len());
        let payload = &bytes[data_start..data_end];
        ctx.record_chunk(fourcc);

        if matches!(fourcc, b"TOC1" | b"TOC0") {
            parse_toc_chunk(payload, ctx.chunk_be, &mut ctx.toc_names);
        } else if matches!(fourcc, b"E4Ma" | b"NAME") {
            if let Some(name) = extract_clean_ascii(payload, 0, payload.len().min(32)) {
                if name.len() >= 2 {
                    ctx.bank_name = name;
                }
            }
        } else if is_sample_tag(fourcc) {
            if let Some(s) = parse_sample_payload(payload, ctx.chunk_be, ctx.fallback_sample_id, ctx.path) {
                ctx.insert_sample(s);
            }
        } else if is_preset_tag(fourcc) {
            let p = parse_e4p1_preset(payload, ctx.chunk_be, ctx.fallback_preset_id);
            ctx.insert_preset(p);
        } else if matches!(fourcc, b"FORM" | b"LIST" | b"CAT " | b"RIFF") && payload.len() >= 4 {
            // CRITICAL: In real E-MU EOS .e4b banks, objects are frequently nested as:
            //   `FORM <len> E3S1 <sample_data>` or `FORM <len> E4P1 <preset_data>`!
            let inner_type = &payload[0..4];
            let inner_body = &payload[4..];
            ctx.record_chunk(inner_type);
            if is_sample_tag(inner_type) {
                if let Some(s) =
                    parse_sample_payload(inner_body, ctx.chunk_be, ctx.fallback_sample_id, ctx.path)
                {
                    ctx.insert_sample(s);
                }
            } else if is_preset_tag(inner_type) {
                let p = parse_e4p1_preset(inner_body, ctx.chunk_be, ctx.fallback_preset_id);
                ctx.insert_preset(p);
            } else if matches!(inner_type, b"E4Ma") {
                if let Some(name) = extract_clean_ascii(inner_body, 0, inner_body.len().min(32)) {
                    if name.len() >= 2 {
                        ctx.bank_name = name;
                    }
                }
            } else {
                walk_iff_chunks(inner_body, ctx, depth + 1);
            }
        }

        // Advance with IFF even-byte word alignment
        let padded = raw_len + (raw_len & 1);
        let next_pos = data_start.saturating_add(padded);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }
}

/// Deep scanner fallback: locates `E3S1` / `E4S1` / `E4P1` markers directly in the byte stream
/// when an EOS bank uses sector padding or non-standard outer container lengths.
fn deep_scan_e4b_chunks(bytes: &[u8], ctx: &mut ParseCtx<'_>) {
    let mut pos = 12usize;
    while pos + 12 <= bytes.len() {
        let tag = &bytes[pos..pos + 4];
        if is_sample_tag(tag) || is_preset_tag(tag) {
            // Pattern A: preceded by `FORM <len>` (8 bytes before tag)
            let form_wrapped = pos >= 8 && (&bytes[pos - 8..pos - 4] == b"FORM" || &bytes[pos - 8..pos - 4] == b"RIFF");
            let (payload_start, payload_len) = if form_wrapped {
                let len_be = u32::from_be_bytes([bytes[pos - 4], bytes[pos - 3], bytes[pos - 2], bytes[pos - 1]]) as usize;
                let len_le = u32::from_le_bytes([bytes[pos - 4], bytes[pos - 3], bytes[pos - 2], bytes[pos - 1]]) as usize;
                let max_rem = bytes.len() - pos;
                let chosen = pick_valid_len(len_be, len_le, ctx.chunk_be, max_rem);
                (pos + 4, chosen.saturating_sub(4))
            } else {
                let len_be = u32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
                let len_le = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
                let max_rem = bytes.len() - (pos + 8);
                let chosen = pick_valid_len(len_be, len_le, ctx.chunk_be, max_rem);
                (pos + 8, chosen)
            };

            if payload_len >= 24 && payload_start + payload_len <= bytes.len() {
                let payload = &bytes[payload_start..payload_start + payload_len];
                ctx.record_chunk(tag);
                if is_sample_tag(tag) {
                    if let Some(s) = parse_sample_payload(payload, ctx.chunk_be, ctx.fallback_sample_id, ctx.path) {
                        ctx.insert_sample(s);
                    }
                } else if is_preset_tag(tag) && ctx.presets.is_empty() {
                    let p = parse_e4p1_preset(payload, ctx.chunk_be, ctx.fallback_preset_id);
                    ctx.insert_preset(p);
                }
                pos = payload_start + payload_len;
                continue;
            }
        }
        pos += 2;
    }
}

fn pick_valid_len(len_be: usize, len_le: usize, prefer_be: bool, max_rem: usize) -> usize {
    let be_ok = len_be >= 24 && len_be <= max_rem;
    let le_ok = len_le >= 24 && len_le <= max_rem;
    match (be_ok, le_ok) {
        (true, false) => len_be,
        (false, true) => len_le,
        (true, true) => {
            if prefer_be {
                len_be
            } else {
                len_le
            }
        }
        (false, false) => 0,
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
    let mut i = 0usize;
    while i + 24 <= payload.len() {
        let tag = &payload[i..i + 4];
        if is_preset_tag(tag) || is_sample_tag(tag) {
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

/// Decodes an E-MU `E3S1` / `E4S1` / `SMPL` sample chunk into a playable mono/stereo `SampleBuffer`.
fn parse_sample_payload(
    payload: &[u8],
    big_endian: bool,
    fallback_id: u16,
    bank_path: &Path,
) -> Option<ExtractedE4Sample> {
    if payload.len() < 32 {
        return None;
    }

    // Some E-MU E3S1/E4S1 chunks start with `[u16 id][16-byte name]`, while others start directly with sub-chunks (`SAMP`/`DATA`/`SSND`/`NAME`)
    let id_raw = read_u16(&payload[0..2], big_endian);
    let sample_id = if id_raw == 0 || id_raw > 9999 {
        fallback_id
    } else {
        id_raw
    };

    let mut name = extract_clean_ascii(payload, 2, 16)
        .filter(|s| s.len() >= 2 && !matches!(s.as_str(), "DATA" | "SSND" | "SAMP" | "SMPL"))
        .unwrap_or_else(|| format!("Sample_{:03}", sample_id));

    // Check if an explicit `NAME` sub-chunk exists inside the first 256 bytes
    if let Some(noff) = find_subslice(&payload[..payload.len().min(256)], b"NAME") {
        if noff + 8 < payload.len() {
            let nlen = read_u32(&payload[noff + 4..noff + 8], big_endian) as usize;
            if nlen >= 2 && nlen <= 64 && noff + 8 + nlen <= payload.len() {
                if let Some(n) = extract_clean_ascii(payload, noff + 8, nlen) {
                    name = n;
                }
            }
        }
    }

    // Check for nested audio payload sub-chunk (`SAMP`, `DATA`, `SSND`, `PCM `, `SMPL`)
    let probe_end = payload.len().min(512);
    let sub_tag_off = find_subslice(&payload[4..probe_end], b"SAMP")
        .or_else(|| find_subslice(&payload[4..probe_end], b"DATA"))
        .or_else(|| find_subslice(&payload[4..probe_end], b"SSND"))
        .or_else(|| find_subslice(&payload[4..probe_end], b"PCM "))
        .or_else(|| find_subslice(&payload[4..probe_end], b"SMPL"))
        .map(|o| o + 4);

    let (pcm_slice, detected_sr, is_stereo, non_interleaved, loop_start, loop_end, loop_enabled, root_key) =
        if let Some(abs) = sub_tag_off {
            let sub_hdr = &payload[..abs];
            let declared = if abs + 8 <= payload.len() {
                let lb = u32::from_be_bytes([payload[abs + 4], payload[abs + 5], payload[abs + 6], payload[abs + 7]]) as usize;
                let ll = u32::from_le_bytes([payload[abs + 4], payload[abs + 5], payload[abs + 6], payload[abs + 7]]) as usize;
                let rem = payload.len().saturating_sub(abs + 8);
                let picked = pick_valid_len(lb, ll, big_endian, rem);
                if picked > 0 { picked } else { rem }
            } else {
                0
            };
            let start = (abs + 8).min(payload.len());
            let end = start.saturating_add(declared).min(payload.len());
            let sr = detect_sample_rate(sub_hdr, big_endian).unwrap_or(44100.0);
            let rk = parse_note_from_filename(&name).unwrap_or(60);
            let total_f = (end - start) / 2;
            let (l_en, l_st, l_nd) = detect_loop_points(sub_hdr, big_endian, total_f);
            (&payload[start..end], sr, false, false, l_st, l_nd, l_en, rk)
        } else {
            // Direct E-MU E3S1 / E4S1 binary header followed by 16-bit PCM waveform
            let header_probe = payload.len().min(160);
            let sr = detect_sample_rate(&payload[..header_probe], big_endian).unwrap_or(44100.0);

            // Detect PCM offset: EOS E3S1/E4S1 headers are commonly 64, 72, 80, 96, or 112 bytes
            let mut pcm_offset = 64usize.min(payload.len());
            if payload.len() > 144 {
                let e64 = slice_abs_delta(&payload[64..80], big_endian);
                let e80 = slice_abs_delta(&payload[80..96], big_endian);
                let e96 = slice_abs_delta(&payload[96..112], big_endian);
                let e112 = slice_abs_delta(&payload[112..128], big_endian);
                if e64 < 8 && e80 > 48 {
                    pcm_offset = 80;
                } else if e64 < 8 && e80 < 8 && e96 > 48 {
                    pcm_offset = 96;
                } else if e64 < 8 && e80 < 8 && e96 < 8 && e112 > 48 {
                    pcm_offset = 112;
                }
            } else if payload.len() <= 64 {
                pcm_offset = 24usize.min(payload.len());
            }

            // Detect stereo flag in EOS/E3S1 header (bytes 22..24 or 56..60 often store 2 = stereo)
            let stereo_flag = payload.len() > 60
                && (payload[22] == 2 || payload[23] == 2 || payload[56] == 2 || payload[57] == 2)
                && ((payload.len() - pcm_offset) % 4 == 0);

            // E-MU E3S1 stereo samples are commonly non-interleaved (all L samples, then all R samples)
            let non_interleaved = stereo_flag;
            let total_frames = if stereo_flag {
                (payload.len() - pcm_offset) / 4
            } else {
                (payload.len() - pcm_offset) / 2
            };

            let (l_en, l_st, l_nd) =
                detect_loop_points(&payload[18.min(pcm_offset)..pcm_offset], big_endian, total_frames);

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
                stereo_flag,
                non_interleaved,
                l_st,
                l_nd,
                l_en,
                rk,
            )
        };

    if pcm_slice.len() < 16 {
        return None;
    }

    // Auto-verify 16-bit PCM endianness via smoothness heuristic (prevents byte-swapped static!)
    let pcm_be = choose_pcm_endianness(pcm_slice, big_endian);

    let (left, right) = if is_stereo {
        let frames = pcm_slice.len() / 4;
        let mut l = Vec::with_capacity(frames);
        let mut r = Vec::with_capacity(frames);
        if non_interleaved {
            let half_bytes = frames * 2;
            for f in 0..frames {
                let bl = f * 2;
                let br = half_bytes + f * 2;
                l.push(read_i16(&pcm_slice[bl..bl + 2], pcm_be) as f32 / 32768.0);
                r.push(read_i16(&pcm_slice[br..br + 2], pcm_be) as f32 / 32768.0);
            }
        } else {
            for f in 0..frames {
                let base = f * 4;
                l.push(read_i16(&pcm_slice[base..base + 2], pcm_be) as f32 / 32768.0);
                r.push(read_i16(&pcm_slice[base + 2..base + 4], pcm_be) as f32 / 32768.0);
            }
        }
        (l, r)
    } else {
        let frames = pcm_slice.len() / 2;
        let mut l = Vec::with_capacity(frames);
        for f in 0..frames {
            let base = f * 2;
            l.push(read_i16(&pcm_slice[base..base + 2], pcm_be) as f32 / 32768.0);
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

    // Look for nested `E4Z1` / `ZONE` / `VOIC` sub-chunks inside `E4P1`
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
    for be in [big_endian, !big_endian] {
        let mut i = 0usize;
        while i + 4 <= header.len() {
            let v = read_u32(&header[i..i + 4], be);
            if COMMON_RATES.contains(&v) {
                return Some(v as f32);
            }
            i += 2;
        }
        let mut j = 0usize;
        while j + 2 <= header.len() {
            let v = read_u16(&header[j..j + 2], be) as u32;
            if COMMON_RATES.contains(&v) {
                return Some(v as f32);
            }
            j += 2;
        }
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
