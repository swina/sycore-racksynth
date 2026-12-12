# SY.CORE RS-802 — User Manual & Sound Design Guide

**4-Part Multitimbral · 16-Voice Polyphonic Rack Synthesizer**  
*Berlin School Sequences · Classic Analog Leads & Strings · Evolving Drones & Textures*

---

## Table of Contents

1. [Instrument Overview & Signal Flow](#1-instrument-overview--signal-flow)
2. [Front Panel Controls & Parameter Reference](#2-front-panel-controls--parameter-reference)
   - [Page A — Core & Envelope (A1–A8)](#page-a--core--envelope-a1a8)
   - [Page B — Texture, Harmonics & Space (B1–B8)](#page-b--texture-harmonics--space-b1b8)
   - [Voice Architecture Selectors](#voice-architecture-selectors)
   - [Hardware Toggle Switches](#hardware-toggle-switches)
   - [4-Slot Modulation Matrix](#4-slot-modulation-matrix)
3. [Sound Design by Category — Fundamental Shaping Parameters](#3-sound-design-by-category--fundamental-shaping-parameters)
   - [Quick Reference Matrix Across All 12 Categories](#quick-reference-matrix-across-all-12-categories)
   - [SEQ — Analog Sequencer Plucks & Arpeggios](#seq--analog-sequencer-plucks--arpeggios)
   - [BERLIN — Berlin School Cosmic & Resonant Synths](#berlin--berlin-school-cosmic--resonant-synths)
   - [BASS — Analog Sub & Octave Basses](#bass--analog-sub--octave-basses)
   - [LEAD — Expressive Solo Leads & Tape Flutes](#lead--expressive-solo-leads--tape-flutes)
   - [STRINGS — Vintage String Ensembles & Hybrids](#strings--vintage-string-ensembles--hybrids)
   - [BRASS — Polyphonic Analog Brass & Keys](#brass--polyphonic-analog-brass--keys)
   - [DRONE — Continuous Harmonic & Fifth Drones](#drone--continuous-harmonic--fifth-drones)
   - [TEXTURE — Noise Clouds, Tape Fog & Atmospheric Beds](#texture--noise-clouds-tape-fog--atmospheric-beds)
   - [PAD — Cinematic Slow-Swell & Formant Pads](#pad--cinematic-slow-swell--formant-pads)
   - [SHIMMER — Octave-Halo & Frozen Ambient Spaces](#shimmer--octave-halo--frozen-ambient-spaces)
   - [SUB — Tectonic Low-Frequency Foundations](#sub--tectonic-low-frequency-foundations)
   - [DARK — Brooding Low-Cutoff Analog Swells](#dark--brooding-low-cutoff-analog-swells)
4. [4-Part Multitimbral Workflow & Part Mixer](#4-part-multitimbral-workflow--part-mixer)
5. [Factory Bank Reference (Presets 01–24)](#5-factory-bank-reference-presets-0124)
6. [MIDI Implementation & Default CC Chart](#6-midi-implementation--default-cc-chart)

---

## 1. Instrument Overview & Signal Flow

The **SY.CORE RS-802** is a 19" 2U studio rack synthesizer built around a **4-Part Multitimbral** architecture sharing a **16-voice** polyphonic PolyBLEP DSP engine. Each of the four Parts (`P1`–`P4`) operates as an independent synthesizer with its own patch, MIDI receive channel, dual oscillators, multi-mode filter, modulation matrix, tape drive, stereo pan, volume, and send level into the shared **Master Space & Octave Shimmer** bus.

```text
[ Per-Voice Generators ]          [ Multi-Mode VCF ]            [ Per-Part Stage ]
  OSC 1 (Saw/Tri/Sin/Pls)  ──┐      Mode: LPF / BPF / HPF         Tape Drive Saturation
  OSC 2 (-12 to +24 st)    ──┼──►   Cutoff (A2) · Res (A3)  ──►   Part Volume (CC#7)
  SUB (-1 Oct Sine)        ──┤      Slope: 24dB / 12dB (Sw1)      Stereo Pan  (CC#10)
  Pink Noise Texture       ──┘               ▲                            │
         ▲                                   │                            ├──► Dry Stereo Bus
  Analog Drift (B5)                 Adaptive Mod Envelope                 │
  & Detune (A1)                     & LFO (0.04 – 12.0 Hz)                └──► Space Send (CC#94)
                                                                                    │
                                                                                    ▼
                                                                    [ Master Space & Shimmer ]
                                                                    Stereo Cross-Delay + Tank
                                                                    +1 Oct Granular Shimmer
                                                                                    │
                                                                                    ▼
                                                                    [ Master Out + Limiter ]
```

### Adaptive Dual-Behavior Envelope (Crucial for Sound Design)
Every voice uses two synchronized envelopes controlled by **A4 ATTACK** (`3 ms – 8.0 s`) and **A5 RELEASE** (`40 ms – 12.0 s`):
- **Amplitude Envelope (VCA):** Rises over `Attack`, settles smoothly to a musical `78%` sustain level while held, and decays over `Release` after Note Off.
- **Filter / Modulation Envelope (`ADSR` Mod Matrix source):** Automatically adapts its sustain floor based on **A5 RELEASE**:
  - **Short Release (`40 ms – 650 ms`):** Drops rapidly from peak (`100%`) down to a low sustain floor (`15%–35%`), delivering razor-sharp Moog-style sequencer plucks, resonant basses, and brass stabs even on sustained notes.
  - **Long Release (`1.5 s – 12.0 s`):** Holds a high sustain (`78%`), preserving smooth, uninterrupted sweeps for strings, pads, and drones.

---

## 2. Front Panel Controls & Parameter Reference

The front panel features **8 rotary encoders** organized across two switchable banks (**Page A** and **Page B**). Drag vertically or scroll to adjust; hold **Shift** for micro fine-tuning; double-click to reset to default.

### Page A — Core & Envelope (A1–A8)

| Slot | Parameter | Range | Role in Shaping Sound |
| :--- | :--- | :--- | :--- |
| **A1** | **DETUNE** | `0 – 100` (`0 – 50 ct`) | Spreads OSC 1 down and OSC 2 up. Low (`10–18`) yields tight, punchy basses and sequences; medium (`22–36`) gives warm analog brass/poly; high (`44–65`) creates wide string ensembles and beating drones. |
| **A2** | **CUTOFF** | `40 Hz – 16 kHz` | Sets the base VCF frequency. The single most important brightness control; keep low (`300–700 Hz`) when using strong `ADSR → Cutoff` plucks, or high (`2.4–4.0 kHz`) for open strings and flutes. |
| **A3** | **RESONANCE** | `0.5 – 14.0 Q` | Emphasizes frequencies right at the cutoff point. Low (`1.2–2.4`) stays smooth and natural; medium (`4.0–6.8`) adds classic Moog bite and vocal weight; high (`8.0–12.0`) creates singing Berlin School cosmic sweeps. |
| **A4** | **ATTACK** | `3 ms – 8.0 s` | Note rise time. `3–15 ms` gives percussive sequencer/bass snap; `60–150 ms` produces classic analog brass/flute articulation; `0.5–4.5 s` creates slow string, pad, and ambient drone swells. |
| **A5** | **RELEASE** | `40 ms – 12.0 s` | Controls both release tail and the decay/sustain contour of the adaptive modulation envelope. Short (`180–400 ms`) = staccato plucks/basses; medium (`0.5–1.5 s`) = leads/keys; long (`3.0–12.0 s`) = pads/drones. |
| **A6** | **DRIVE** | `0 – 100%` | Pre-mixer analog tape/tube overdrive. Low (`6–18%`) keeps crystalline bells and pads clean; medium (`26–48%`) adds vintage Moog grit, harmonic thickness, and presence to sequences, basses, and leads. |
| **A7** | **LFO RATE** | `0.04 – 12.0 Hz` | Speed of the per-part LFO. Ultra-slow (`0.08–0.30 Hz`, up to 25 s cycle) drives glacial Berlin School filter tides; mid (`0.5–2.5 Hz`) creates chorus/rhythmic pulsing; fast (`4.8–6.2 Hz`) creates expressive string/lead vibrato. |
| **A8** | **SPACE** | `0 – 100%` | Dry/wet send into the stereo cross-delay and reverb chamber. Keep low (`12–25%`) for tight basses; medium (`38–58%`) for rhythmic Berlin School echo; high (`68–95%`) for cathedrals and ambient beds. |

### Page B — Texture, Harmonics & Space (B1–B8)

| Slot | Parameter | Range | Role in Shaping Sound |
| :--- | :--- | :--- | :--- |
| **B1** | **OSC MIX** | `0/100 – 100/0` | Crossfades between OSC 1 and OSC 2. `50/50` balances both waves equally; bias toward OSC 1 (`25–40%`) when using OSC 2 as a subtle upper-octave or fifth harmonic accent. |
| **B2** | **SUB LEVEL** | `0 – 100%` | Blends a pure sine sub-oscillator tuned `-1 octave` below OSC 1. Essential for massive weight in `BASS` (`70–90%`), `SUB` (`85–100%`), and `SEQ` (`40–60%`); turn down (`0–15%`) for airy `STRINGS`, `SHIMMER`, and flutes. |
| **B3** | **NOISE TEX** | `0 – 100%` | Feeds a warm Paul Kellet pink-noise generator directly into each voice's filter. Use `0–6%` for clean synths, `18–30%` for Mellotron flute breath and vintage tape air, or `50–80%` for `TEXTURE` rain/fog clouds. |
| **B4** | **INTERVAL** | `-12 to +24 st` | Tunes OSC 2 relative to OSC 1. Key musical intervals: `-12` (sub bass doubling), `0` (unison fatness), `+7` (fifth drone / Klaus Schulze cosmic), `+12` (Solina strings / Berlin octave), `+19` (12th bell harmonics), `+24` (PPG sparkle). |
| **B5** | **DRIFT** | `0 – 100%` | Independent slow organic pitch wander per voice. Low (`10–18%`) keeps basses/sequences locked in tune; medium (`24–42%`) emulates vintage discrete VCO warmth; high (`50–75%`) recreates unstable reel-to-reel tape and Mellotron wow/flutter. |
| **B6** | **LFO DEPTH** | `0 – 100%` | Scales the active LFO modulation depth (linked with the `LFO` slot in the Modulation Matrix). |
| **B7** | **SHIMMER** | `0 – 100%` | Injects a dual-grain `+1 octave` pitch-shifted feedback halo into the Space reverb tank. Keep `0%` for pure vintage 1970s realism; dial `14–35%` for modern cosmic sparkle; push `55–95%` for celestial `SHIMMER` and `PPG` bells. |
| **B8** | **TAIL SIZE** | `0 – 100%` (`INF`) | Controls cross-delay feedback and reverb tank decay time. Short (`30–55%`) keeps rhythmic sequences uncluttered; long (`72–88%`) builds lush halls; `95–100%` (`INF`) creates near-infinite frozen ambient washes. |

### Voice Architecture Selectors

- **OSC 1 & OSC 2 Waveforms:**
  - **`SAW`** — Rich in both even and odd harmonics. The cornerstone of analog brass, strings, Moog sequences, and leads.
  - **`PULSE`** — Hollow, woody odd-harmonic bite. Essential for Berlin School octave sequences, clarinet/formant pads, and punchy basses.
  - **`TRI`** — Soft, fundamental-heavy tone with gentle odd overtones. Ideal for Mellotron flutes, glassy arpeggio plucks, and tape-fog textures.
  - **`SINE`** — Pure fundamental tone. Perfect for deep sub layers, crystalline shimmer beds, and PPG bell fundamentals.
- **VCF Filter Mode:**
  - **`LPF` (Lowpass):** Attenuates highs above cutoff. Standard for 80% of classic analog sounds (`SEQ`, `BASS`, `LEAD`, `BRASS`, `STRINGS`, `DRONE`, `DARK`).
  - **`BPF` (Bandpass):** Isolates a resonant frequency band around cutoff. Ideal for `TEXTURE` tape clouds, `VCS3` cosmic resonance, and vocal formant `PAD` choirs.
  - **`HPF` (Highpass):** Removes low frequencies below cutoff. Perfect for ethereal `SHIMMER` overtones that float above a bass or drone part without muddying the mix.

### Hardware Toggle Switches

- **`SWITCH 1` — VCF Filter Slope:**
  - **`24dB` (Ladder / Cascaded):** Steep 4-pole roll-off with automatic passband gain compensation and warm non-linear saturation. Delivers classic **Moog** authority for `SEQ`, `BASS`, `LEAD`, `BRASS`, `SUB`, and `DARK`.
  - **`12dB` (State-Variable):** Open, airy 2-pole slope with smooth resonance. Delivers classic **Oberheim / Solina / ARP / PPG** shimmer and clarity for `STRINGS`, `PAD`, `TEXTURE`, `SHIMMER`, and crisp `REAL TRAIN` plucks.
- **`SWITCH 2` — Voice Mode (`POLY PAD` / `DRONE LATCH`):**
  - **`POLY PAD` (Off):** Standard polyphonic play; notes release normally on Note Off (or Sustain pedal CC#64).
  - **`DRONE LATCH` (On):** Pressing a key toggles that note on/off in a continuous drone stack so both hands are free to sweep Cutoff, Resonance, and Space. Always controlled manually by the performer (changing presets preserves your switch state and silences non-held tails cleanly).

### 4-Slot Modulation Matrix

Each Part includes four independent modulation slots (`PITCH WHEEL`, `MOD WHEEL`, `LFO`, and `ADSR`), each routable to any of 12 destinations (`PITCH`, `VCF CUTOFF`, `FILTER Q`, `DETUNE`, `OSC MIX`, `NOISE TEX`, `TAPE DRIVE`, `LFO RATE`, `LFO DEPTH`, `SHIMMER`, `SPACE MIX`, `AMP / VCA`) with bipolar depth (`-100%` to `+100%`).

---

## 3. Sound Design by Category — Fundamental Shaping Parameters

Understanding **which 4 or 5 parameters truly define each category** lets you dial in any classic electronic or atmospheric sound in seconds—or transform an existing patch into a completely different instrument.

### Quick Reference Matrix Across All 12 Categories

| Category | OSC 1 / OSC 2 | Interval | Filter & Sw1 | Attack / Release | ADSR → Cutoff | LFO Role | Drive | Space / Shimmer |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **SEQ** | Saw + Pulse / Tri | `0` or `+12` | LPF · `24dB` (or `12dB`) | `3–6 ms` / `180–320 ms` | **`+75 to +90%`** | Slow cutoff drift (`0.15–0.35 Hz`) | `14–36%` | `40–58%` / `0–15%` |
| **BERLIN** | Pulse/Saw/Sine | `+7`, `+12`, `+19`, `+24` | LPF/BPF · High Q (`3–9`) | `4–40 ms` / `0.3–1.4 s` | `+35 to +82%` | Sweeping Cutoff (`0.11–1.9 Hz`) | `10–36%` | `54–68%` / `8–55%` |
| **BASS** | Saw + Saw / Pulse | `-12` or `+12` | LPF · **`24dB`** · Low Cut | `3–5 ms` / `220–360 ms` | **`+75 to +85%`** | Minimal (`0–10%`) | **`36–52%`** | `10–20%` / `0%` |
| **LEAD** | Saw + Pulse / Tri | `0` or `+12` | LPF · `24dB` (Flute: `12dB`) | `10–120 ms` / `550–700 ms` | `+20 to +50%` | **Vibrato (`4.8–5.8 Hz` → Pitch)** | `18–45%` | `42–55%` / `0–5%` |
| **STRINGS** | Saw + Saw / Tri | **`+12`** | LPF · **`12dB`** · Open Cut | `0.5–0.9 s` / `2.4–3.6 s` | Low (`15–25%`) | Ensemble Pitch (`5.4 Hz`) / Cut | `14–20%` | `60–70%` / `12–25%` |
| **BRASS** | Saw + Saw / Pulse | `0` | LPF · `24dB` / `12dB` | `15–100 ms` / `550–800 ms` | **`+55 to +75%`** | Subtle Cutoff / Detune chorus | `18–30%` | `35–45%` / `0%` |
| **DRONE** | Saw + Tri / Pulse | **`+7` (+5th)** | LPF · **`24dB`** | `1.8–2.5 s` / `6.0–8.0 s` | `+25 to +35%` | **Glacial (`0.08–0.16 Hz` → Cut)** | `24–60%` | `64–75%` / `20–40%` |
| **TEXTURE** | Tri/Sine + Noise | `+7` or `+12` | **BPF** · `12dB` · Mid Q | `1.8–3.5 s` / `5.0–8.0 s` | `+30%` → Cut/Noise | Pitch drift or Amp pulse | `18–35%` | `75–85%` / `28–48%` |
| **PAD** | Saw/Pulse + Sine | `0` or `+12` | LPF or BPF · **`12dB`** | `2.2–3.5 s` / `6.0–9.0 s` | `+35 to +45%` | Slow breath (`0.18–0.35 Hz`) | `12–22%` | `74–86%` / `40–70%` |
| **SHIMMER** | Sine/Tri + Pulse | `+12` or `+19` | HPF or LPF · **`12dB`** | `2.5–4.0 s` / `9.0–12.0 s` | `+30%` → Shimmer | Slow Mix / Amp motion | `6–10%` | `88–95%` / **`80–95%`** |
| **SUB** | Sine + Tri | **`-12`** | LPF · **`24dB`** (`<400 Hz`) | `1.2–2.0 s` / `5.0–6.5 s` | `+20%` → Cutoff | Ultra-slow (`0.08 Hz` → Cut) | **`45–58%`** | `25–38%` / `0%` |
| **DARK** | Saw + Saw | `-5` (-4th) | LPF · **`24dB`** (`~600 Hz`) | **`3.5–4.5 s`** / `7.5–9.0 s` | `+45%` → Cutoff | Slow dark swell (`0.12 Hz`) | `30–40%` | `68–75%` / `10–20%` |

---

### `SEQ` — Analog Sequencer Plucks & Arpeggios
*References: Tangerine Dream ("Phaedra", "Love on a Real Train"), Moog 960 Sequential Controller, Korg SQ-10*

The signature Berlin School pulse depends on a **short, razor-sharp filter transient** repeating over a stereo cross-delay tail so consecutive 16th-notes interlock rhythmically.

- **Fundamental Parameters:**
  1. **A4 ATTACK (`3–6 ms`) & A5 RELEASE (`180–260 ms`):** Triggers the adaptive modulation envelope's steep drop (`100% → 18%`), giving every note a tight percussive "plock".
  2. **A2 CUTOFF (`400–700 Hz`) + `ADSR → Cutoff` (`+78% to +88%`):** Keep the resting cutoff dark so the envelope snaps the filter open on the attack and slams it shut immediately.
  3. **A3 RESONANCE (`3.4 – 6.2 Q`):** Adds the rubbery, vocal Moog "bwow" right at the transient peak.
  4. **A1 DETUNE (`10–16`) & B5 DRIFT (`14–20%`):** Keep tight so rapid bass/mid arpeggios stay crisp and focused.
  5. **A8 SPACE (`42–56%`) & B8 TAIL SIZE (`50–65%`):** Stereo cross-delay creates the classic hypnotic 1970s polyrhythmic bounce without washing out note clarity.
- **Choice of `SWITCH 1`:** Use **`24dB`** with `Saw + Pulse` + `Sub 50%` for punchy Moog *Phaedra* bass sequences; switch to **`12dB`** with `Tri + Pulse (+12 st)` for glassy *Love on a Real Train* arpeggios.
- **Live Performance Move:** Map **Mod Wheel → VCF Cutoff (`+60% to +70%`)** and slowly open the filter over 16–32 bars to build tension while your sequencer runs.

---

### `BERLIN` — Berlin School Cosmic & Resonant Synths
*References: Tangerine Dream ("Rubycon", "Hyperborea"), Klaus Schulze ("Timewind", "Mirage"), EMS VCS3, PPG Wave 2.2*

This category bridges rhythmic electronic motion and cosmic exploration—defined by **harmonic intervals, high filter resonance, and expressive LFO filter modulation**.

- **Fundamental Parameters:**
  1. **B4 INTERVAL (`+7`, `+12`, `+19`, or `+24 st`):** Harmonic tuning turns single notes into instant cosmic motifs—`+7` for Schulze fifths, `+12` for pulsing octaves, `+19`/`+24` for VCS3 space tones and PPG bells.
  2. **A3 RESONANCE (`6.5 – 9.5 Q`):** Pushing Q high turns the filter itself into a resonant melodic voice (`TIMEWIND RESO SWEEP`, `VCS3 COSMIC RESO`).
  3. **A7 LFO RATE & `LFO → Cutoff` (`+26% to +72%`):** Use `0.10–0.20 Hz` for slow evolving filter sweeps across a sequence, or `1.5–2.5 Hz` with `BPF` for rhythmic VCS3 pulsing.
  4. **A8 SPACE (`54–68%`) & B7 SHIMMER (`8–54%`):** Adds cavernous cosmic scale; raise Shimmer on high-interval patches (`HYPERBOREA PPG BELLS`) for shimmering digital-analog sparkle.
- **Live Performance Move:** Route **Mod Wheel → Filter Q** or **LFO Rate** (`VCS3 COSMIC RESO`) to accelerate cosmic sweeps in real time.

---

### `BASS` — Analog Sub & Octave Basses
*References: Minimoog Model D, Moog Taurus, Tangerine Dream ("Ricochet", "Exit"), Kraftwerk*

Great analog bass is built on **phase-tight low end, steep 24dB filtering, saturation, and minimal reverb**.

- **Fundamental Parameters:**
  1. **`SWITCH 1 = 24dB` (`LPF`) + A2 CUTOFF (`280–460 Hz`):** Steep 4-pole filtering keeps upper harmonics controlled while our passband compensation preserves full sub weight even at `Q 4.0–5.5`.
  2. **B2 SUB LEVEL (`75–90%`) & B4 INTERVAL (`-12` or `+12 st`):** The pure `-1 Oct` sine sub anchors the fundamental; pair with `Saw + Saw (-12)` for monstrous rolling bass or `Pulse + Saw (+12)` for driving 80s octave bass.
  3. **A4 ATTACK (`3–4 ms`), A5 RELEASE (`220–350 ms`) & `ADSR → Cutoff` (`+75% to +85%`):** Delivers immediate speaker punch on the front edge of each note.
  4. **A6 DRIVE (`38–50%`):** Tape saturation thickens harmonics so the bass cuts through on studio monitors and headphones alike.
  5. **A8 SPACE (`10–18%`) & B7 SHIMMER (`0%`):** Always keep Space low and Shimmer off to avoid low-frequency mud.

---

### `LEAD` — Expressive Solo Leads & Tape Flutes
*References: Minimoog / ARP Pro Soloist ("Stratosfear"), Mellotron M400 Flute ("Rubycon")*

Solo leads need **midrange presence, expressive pitch vibrato, and musical articulation** so they soar cleanly over sequences and string pads.

- **Fundamental Parameters:**
  1. **Oscillator Character:**
     - *Classic Analog Lead:* `Saw + Pulse (Unison)` with `A1 DETUNE 16–22`, `B2 SUB 35–40%`, `24dB LPF`, and warm **`A6 DRIVE 38–48%`**.
     - *Mellotron Tape Flute:* `Tri + Sine (+12 st, B1 Mix 28%)`, `12dB LPF`, **`B3 NOISE TEX 24–28%`** (tape breath), and high **`B5 DRIFT 48–55%`** (authentic tape wow/flutter).
  2. **A4 ATTACK (`12 ms` for synth lead / `100–120 ms` for breathy flute):** Shapes the note onset without losing melodic agility.
  3. **Vibrato Routing (`A7 LFO RATE 4.8–5.8 Hz`, `LFO → Pitch 12–16%`, `Mod Wheel → LFO Depth +50% to +65%`):** Lets you hold a sustained solo note and swell in natural hand-controlled vibrato.
  4. **A8 SPACE (`45–55%`):** Medium stereo tape-style echo gives solo lines cinematic depth.

---

### `STRINGS` — Vintage String Ensembles & Hybrids
*References: ARP / Eminent Solina String Ensemble, Elka Rhapsody 610*

The lush 1970s European string machine sound—essential behind almost every Tangerine Dream sequence—relies on **open 12dB filtering, wide detuning, octave layering, and ensemble pitch modulation**.

- **Fundamental Parameters:**
  1. **`SWITCH 1 = 12dB` (`LPF`) & A2 CUTOFF (`2.6 – 4.0 kHz`), A3 RESONANCE (`1.3 – 1.8 Q`):** Bright, silky top end with zero harsh resonant peaks.
  2. **A1 DETUNE (`46–58`) + B4 INTERVAL (`+12 st`) + `Saw + Saw` (or `Saw + Tri`):** Wide pitch spread plus an upper-octave layer recreates the thick divide-down ensemble chorus.
  3. **A7 LFO RATE (`5.4 Hz`) → `Pitch` (`18%`):** Mimics the classic triple-BBD Solina ensemble shimmer (use slow `0.4 Hz → Cutoff` for calmer Elka Rhapsody organ-string pads).
  4. **A4 ATTACK (`0.55–0.85 s`) & A5 RELEASE (`2.5–3.5 s`):** Gentle bow-like swell that blooms smoothly under sequences.
  5. **B2 SUB LEVEL (`0–30%`):** Keep sub light so chords stay transparent and never clash with the bass Part.

---

### `BRASS` — Polyphonic Analog Brass & Keys
*References: Sequential Prophet-5, Oberheim OB-Xa, Tangerine Dream ("Tangram")*

Classic polyphonic analog brass and keys are defined by a **medium-speed filter swell** on fat detuned sawtooth oscillators.

- **Fundamental Parameters:**
  1. **`Saw + Saw` (or `Saw + Pulse`) in Unison (`B4 INTERVAL = 0`) with A1 DETUNE (`24–30`):** Creates natural analog phase movement across chords without sounding out of tune.
  2. **A4 ATTACK (`70–100 ms` for Brass / `15–25 ms` for Poly Keys):** The ~90 ms rise gives brass chords their unmistakable horn-section "blat" bloom.
  3. **A2 CUTOFF (`900–1400 Hz`) + `ADSR → Cutoff` (`+55% to +72%`) + A5 RELEASE (`550–750 ms`):** Sweeps harmonics open on every chord hit, then settles into a warm sustained body.
  4. **A6 DRIVE (`18–28%`) & A8 SPACE (`35–42%`):** Adds console warmth and studio room size while keeping chord rhythms articulated.

---

### `DRONE` — Continuous Harmonic & Fifth Drones
*References: Modular Analog Drones, Dark Ambient, Symphonic Pedal Points*

Drones live on **slow internal harmonic evolution** so a single sustained chord never feels static.

- **Fundamental Parameters:**
  1. **B4 INTERVAL (`+7 st`, Perfect Fifth):** Immediately creates monumental open harmonic weight with just one key.
  2. **A7 LFO RATE (`0.08 – 0.16 Hz`) → `VCF Cutoff` (`+45% to +55%`):** 10-to-25 second tidal filter cycles keep the spectrum breathing slowly.
  3. **A4 ATTACK (`1.8–2.5 s`) & A5 RELEASE (`6.5–8.0 s`):** Seamless fades when toggling notes in **`SWITCH 2: DRONE LATCH`** mode.
  4. **B5 DRIFT (`36–50%`) + B2 SUB LEVEL (`65–80%`) + A6 DRIVE (`24–58%`):** Analog instability and sub weight give the drone organic physical mass.

---

### `TEXTURE` — Noise Clouds, Tape Fog & Atmospheric Beds
*References: Reel-to-Reel Tape Loops, Generative Ambient, Electro-Acoustic Soundscapes*

Textures move focus away from pitched melody toward **filtered air, noise density, and unstable tape motion**.

- **Fundamental Parameters:**
  1. **B3 NOISE TEX (`50–78%`):** Pink noise becomes a primary sound source rather than a subtle accent.
  2. **VCF Mode = `BPF` (Bandpass) + `SWITCH 1 = 12dB` + A3 RESONANCE (`4.0 – 5.8 Q`):** Carves the pink noise and soft `Tri`/`Sine` oscillators into ghostly, resonant wind/fog bands.
  3. **B5 DRIFT (`60–75%`):** Heavy per-voice pitch wander emulates warped analog tape.
  4. **LFO Target (`Pitch` or `Amp`) + A8 SPACE (`78–85%`):** Creates drifting rain-like amplitude ripples or seasick tape pitch sway suspended inside a large reverberant chamber.

---

### `PAD` — Soft Analog Synth Pads, Slow Swells & Formant Choirs
*References: Juno-60 Warm Chorus, OB-Xa Silk Pads, Prophet Soft Sweeps, Sci-Fi Film Scores, Vocal Choirs*

Pads are designed for **multi-note chord voicings that sit smoothly in stereo space without harsh transients**.

- **Fundamental Parameters (Soft Classic Synth Pads `25–32`):**
  1. **A4 ATTACK (`0.72–1.80 s`) & A5 RELEASE (`2.8–5.5 s`):** Responsive yet silky chord swells that bloom cleanly underneath sequences or melodies.
  2. **Low Resonance (`Q 1.0–2.3`) + Low Drive (`4–16%`) + Mellow Cutoff (`780–2200 Hz`):** Keeps chords velvety and fatigue-free. Use **`SWITCH 1 = 12dB`** (`VELVET ANALOG PAD`, `OBERHEIM SILK PAD`, `CLOUD NINE SINE PAD`) for airy openness, or **`SWITCH 1 = 24dB`** (`JUNO WARM CHORUS`, `PROPHET SOFT SWEEP`, `HORIZON WARM PAD`) for lush warm analog thickness.
  3. **A1 DETUNE (`28–48`) & Slow LFO (`0.14–0.52 Hz` → `Detune`, `Cutoff`, or `OSC Mix`):** Emulates classic 1980s analog chorus and gentle evolving warmth.
  4. **Balanced Space (`52–72%`) & Restraint on Shimmer (`0–28%`):** Adds plush depth while keeping chord harmonies clear and focused.
- **Cinematic & Formant Pads (`03`, `06`):** Push **A4 ATTACK (`2.4–3.2 s`)**, **A5 RELEASE (`6.0–8.5 s`)**, **A8 SPACE (`74–85%`)**, and **B7 SHIMMER (`42–68%`)** for wide cathedral swells, or switch to **`BPF`** with `Q 6.0+` (`ABYSSAL CHOIR`) for vocal choir formants.

---

### `SHIMMER` — Octave-Halo & Frozen Ambient Spaces
*References: Brian Eno / Daniel Lanois Shimmer Reverb, Granular Ambient*

Shimmer patches transform notes into **weightless crystalline clouds** where the Space tank becomes the main instrument.

- **Fundamental Parameters:**
  1. **B7 SHIMMER (`80–95%`) + A8 SPACE (`88–95%`) + B8 TAIL SIZE (`95–98% / INF`):** Feeds pitch-shifted `+1 octave` grains back into the near-infinite reverb tank.
  2. **B2 SUB LEVEL (`0–30%`) & Optional `HPF` Filter (`GLASS HORIZON`):** Removing low-end mud ensures stacked octave harmonics stay pure and glassy rather than boomy.
  3. **Pure Oscillators (`Sine`, `Tri`, or `Sine + Pulse` at `+12` / `+19 st`) + Low Drive (`6–8%`):** Clean source waveforms keep pitch-shifted overtones sparkling and free of harsh aliasing.
  4. **A4 ATTACK (`2.6–4.0 s`) & A5 RELEASE (`9.0–12.0 s`):** Eliminates percussive transients so notes melt directly into the shimmer cloud.

---

### `SUB` — Tectonic Low-Frequency Foundations
*References: Sub-Bass Drones, Cinematic LFE Beds, Sound System Foundations*

Pure subsonic pressure engineered to anchor an entire multitimbral arrangement without competing with mid/high parts.

- **Fundamental Parameters:**
  1. **B2 SUB LEVEL (`90–100%`) + B4 INTERVAL (`-12 st`) + `Sine + Tri`:** Maximizes clean fundamental energy one octave below played notes.
  2. **`SWITCH 1 = 24dB` (`LPF`) + A2 CUTOFF (`280–400 Hz`):** Strips away upper harmonics completely.
  3. **A6 DRIVE (`48–58%`):** Adds gentle 2nd/3rd-order warm harmonics so the sub remains audible even on smaller speakers.
  4. **B7 SHIMMER (`0%`) & Moderate SPACE (`25–35%`):** Preserves phase coherence and punch.

---

### `DARK` — Brooding Low-Cutoff Analog Swells
*References: Noir Sci-Fi, Analog Horror/Dystopian Scores, Deep Berlin Intros*

Somber, tension-filled analog tones defined by **low-pitched intervals, heavy 24dB filtering, and dramatic multi-second swells**.

- **Fundamental Parameters:**
  1. **B4 INTERVAL (`-5 st`, Inverted Fourth) + `Saw + Saw`:** Creates a heavy, ominous harmonic weight beneath the root note.
  2. **`SWITCH 1 = 24dB` (`LPF`) + A2 CUTOFF (`550–700 Hz`) + `ADSR → Cutoff` (`+45%`):** Starts muffled and shadowy, slowly revealing dark sawtooth grit over the 4-second attack.
  3. **A4 ATTACK (`3.8–4.5 s`) + B3 NOISE TEX (`20–25%`) + A6 DRIVE (`30–36%`):** Adds subtle vintage vinyl/tape darkness.

---

## 4. 4-Part Multitimbral Workflow & Part Mixer

Press **`P1`**, **`P2`**, **`P3`**, or **`P4`** in the Part Selector strip below the LED display to edit any Part's patch and parameters. By default, the four Parts listen on **MIDI Channels 1–4** and boot into a complete ready-to-play **Berlin School performance rig**:

| Part | Default MIDI CH | Startup Patch | Musical Role |
| :--- | :--- | :--- | :--- |
| **P1** | `CH 1` | `11 PHAEDRA SEQ 960` | Rhythmic 16th-note Moog sequencer arpeggio |
| **P2** | `CH 2` | `13 SOLINA COSMIC STRINGS` | Lush 1970s stereo string ensemble backdrop |
| **P3** | `CH 3` | `15 STRATOSFEAR LEAD` | Expressive melodic solo lead with vibrato |
| **P4** | `CH 4` | `01 OBLIVION DRONE` | Deep fifth-interval atmospheric drone foundation |

Open the **`PART MIXER`** drawer to configure each Part independently:
- **MIDI Channel (`OFF`, `OMNI`, `CH 1–16`):** Set multiple Parts to the **same channel** to create massive layered patches (e.g., `SOLINA STRINGS` + `HYPERBOREA PPG BELLS` both on CH 1), or assign separate channels for DAW / hardware sequencer multitracking.
- **Volume (`CC#7`), Stereo Pan (`CC#10`), Space Send (`CC#94`), Mute, and Solo:** All mixer levels respond in real time to incoming MIDI CC messages on each Part's assigned channel.
- **Voice Allocation:** All 4 Parts dynamically share the **16-voice** engine with automatic oldest-voice stealing when polyphony exceeds 16 notes.

---

## 5. Factory Bank Reference (Presets 01–32)

| Slot | PC# | Patch Name | Category | Filter / Sw1 | Key Sonic Signature |
| :--- | :---: | :--- | :--- | :--- | :--- |
| `01` | `000` | **OBLIVION DRONE** | `DRONE` | 24dB LPF | Fifth-interval drone, glacial 0.14 Hz filter, shimmer |
| `02` | `001` | **TAPE FOG TEXTURE** | `TEXTURE` | 12dB BPF | Pink noise cloud, worn triangle tape pitch drift |
| `03` | `002` | **SOLARIS CATHEDRAL** | `PAD` | 12dB LPF | Cinematic 3.1 s swell pad with octave shimmer halo |
| `04` | `003` | **SUBTERRANEAN HUM** | `SUB` | 24dB LPF | -1 Oct sub foundation with 52% warm tape drive |
| `05` | `004` | **GLASS HORIZON** | `SHIMMER` | 12dB HPF | Highpass crystalline +19 st overtones, 95% infinite tail |
| `06` | `005` | **ABYSSAL CHOIR** | `PAD` | 12dB BPF | High-Q vocal formant choir pad (Pulse + Saw) |
| `07` | `006` | **STATIC RAIN** | `TEXTURE` | 12dB BPF | 76% pink noise atmospheric bed with LFO amp ripple |
| `08` | `007` | **MONOLITH FIFTHS** | `DRONE` | 24dB LPF | Driven power-fifth ladder drone with tidal filter sweep |
| `09` | `008` | **VOID FREEZE** | `SHIMMER` | 12dB LPF | 98% frozen shimmer wash with slow tremolo |
| `10` | `009` | **NOCTURNE SWELL** | `DARK` | 24dB LPF | 4.2 s dark analog swell with -5 st fourth weight |
| `11` | `010` | **PHAEDRA SEQ 960** | `SEQ` | 24dB LPF | 1974 Berlin School Moog 960 snappy sequencer pluck |
| `12` | `011` | **RUBYCON PULSE ARP** | `BERLIN` | 24dB LPF | Hypnotic +12 st pulse sequence with slow LFO tide |
| `13` | `012` | **SOLINA COSMIC STRINGS** | `STRINGS` | 12dB LPF | Lush 70s string ensemble with 5.4 Hz pitch shimmer |
| `14` | `013` | **RICOCHET MOOG BASS** | `BASS` | 24dB LPF | Rolling -12 st analog bass with heavy sub & punch |
| `15` | `014` | **STRATOSFEAR LEAD** | `LEAD` | 24dB LPF | Singing Saw/Pulse Berlin lead + Mod Wheel vibrato |
| `16` | `015` | **TIMEWIND RESO SWEEP** | `BERLIN` | 24dB LPF | High-Q (8.6) fifth-harmonic Klaus Schulze sweep |
| `17` | `016` | **TANGRAM ANALOG BRASS** | `BRASS` | 24dB LPF | Early-80s polyphonic brass with 90 ms filter bloom |
| `18` | `017` | **MELLOTRON FLUTE M400** | `LEAD` | 12dB LPF | Vintage tape flute with airy pink breath & pitch drift |
| `19` | `018` | **REAL TRAIN PLUCK** | `SEQ` | 12dB LPF | Crisp 3 ms rhythmic arpeggio pluck with stereo echo |
| `20` | `019` | **PROPHET POLY KEYS** | `BRASS` | 12dB LPF | Classic Saw/Pulse poly keys with chorus detune LFO |
| `21` | `020` | **VCS3 COSMIC RESO** | `BERLIN` | 12dB BPF | Resonant (Q 9.2) bandpass space synth + MW LFO rate |
| `22` | `021` | **BERLIN OCTAVE BASS** | `BASS` | 24dB LPF | Tight 3 ms driving +12 st octave synth bass |
| `23` | `022` | **HYPERBOREA PPG BELLS** | `BERLIN` | 12dB LPF | Sparkling +24 st hybrid bell keys with shimmer halo |
| `24` | `023` | **ELKA RHAPSODY PAD** | `STRINGS` | 12dB LPF | Warm vintage string/organ hybrid backdrop |
| `25` | `024` | **VELVET ANALOG PAD** | `PAD` | 12dB LPF | Plush Saw/Tri soft synth pad with gentle detune chorus |
| `26` | `025` | **JUNO WARM CHORUS** | `PAD` | 24dB LPF | Mellow 80s Pulse/Saw chorus pad with warm stereo motion |
| `27` | `026` | **CLOUD NINE SINE PAD** | `PAD` | 12dB LPF | Feather-light pillowy Sine/+12 Tri pad with warm air |
| `28` | `027` | **OBERHEIM SILK PAD** | `PAD` | 12dB LPF | Lush 12dB dual-saw soft poly pad with gentle filter bloom |
| `29` | `028` | **MIDNIGHT GLASS PAD** | `PAD` | 12dB LPF | Dreamy Tri/+12 Sine crystalline pad with LFO mix motion |
| `30` | `029` | **PROPHET SOFT SWEEP** | `PAD` | 24dB LPF | Slow-breathing 24dB Ladder Saw/Pulse analog chord pad |
| `31` | `030` | **AIRY BREATH PAD** | `PAD` | 12dB LPF | Soft breathy Tri/+7 Pulse pad with gentle pink-noise air |
| `32` | `031` | **HORIZON WARM PAD** | `PAD` | 24dB LPF | Deep enveloping soft pad with subtle -12 st sub warmth |

### Preset Management & Export
- Click **`SAVE`** in the top bar to store custom patches into your persistent **User Bank (`U01+`)**.
- Open **`BANK`** or **`MIDI → PROGRAM CHANGE`** to export your full preset catalog as **CSV** (`Name, Category, Factory/User, Bank, PC`) or **JSON** (with complete parameters), or export your **MIDI CC Map** as structured **JSON**. In the standalone desktop app, all exports open the native OS **Save As** dialog.

---

## 6. MIDI Implementation & Default CC Chart

All continuous controls and switches support **Direct Faceplate MIDI Learn** (click **`MIDI LEARN`** on the top bar, click any encoder or switch, then move your hardware controller) and **per-channel routing** to matching Parts.

### Standard Fixed MIDI Messages
- **Note On / Note Off:** Velocity-sensitive expressive curve (`0.45 – 1.00` scaling for musical pad & sequence playability).
- **Pitch Bend:** Routed via Mod Matrix `PITCH WHEEL` slot (default `±2 semitones`).
- **Modulation Wheel (`CC#1`):** Routed via Mod Matrix `MOD WHEEL` slot.
- **Program Change (`PC 0–127`):** Recalls mapped Factory or User presets on the receiving MIDI channel's Part(s), silencing released/non-held tails cleanly so preset switches never trigger stale notes.
- **All Sound Off (`CC#120`) / All Notes Off (`CC#123`):** Releases all active notes on matching Part(s).

### Default Learnable MIDI CC Map

| Default CC | Control | Slot | Range / Behavior |
| :---: | :--- | :---: | :--- |
| **CC 07** | **Part Volume** | `MIX` | `0 – 100%` (Per-Channel Part Mixer) |
| **CC 10** | **Part Stereo Pan** | `MIX` | `0 = L100`, `64 = Center`, `127 = R100` |
| **CC 12** | **Drive (Tape Warmth)** | `A6` | `0 – 100%` |
| **CC 13** | **Detune (OSC Spread)** | `A1` | `0 – 100` (`0 – 50 ct`) |
| **CC 14** | **OSC 1/2 Mix** | `B1` | `0 – 100%` |
| **CC 15** | **Sub Level** | `B2` | `0 – 100%` |
| **CC 16** | **Noise Texture** | `B3` | `0 – 100%` |
| **CC 17** | **OSC 2 Interval** | `B4` | `-12 to +24 semitones` |
| **CC 18** | **Analog Drift** | `B5` | `0 – 100%` |
| **CC 64** | **Sustain / Damper Pedal** | `PEDAL` | `0–63 Off`, `64–127 Hold` |
| **CC 71** | **Filter Resonance (Q)** | `A3` | `0.5 – 14.0 Q` |
| **CC 72** | **Release / Tail Fall** | `A5` | `40 ms – 12.0 s` |
| **CC 73** | **Attack / Swell Rise** | `A4` | `3 ms – 8.0 s` |
| **CC 74** | **Filter Cutoff** | `A2` | `40 Hz – 16 kHz` (Logarithmic) |
| **CC 76** | **LFO Rate** | `A7` | `0.04 – 12.0 Hz` (Logarithmic) |
| **CC 77** | **LFO Depth** | `B6` | `0 – 100%` |
| **CC 80** | **Switch 1 (VCF Slope)** | `SW1` | `0–63 = 24dB Ladder`, `64–127 = 12dB SVF` |
| **CC 81** | **Switch 2 (Voice Mode)** | `SW2` | `0–63 = POLY PAD`, `64–127 = DRONE LATCH` |
| **CC 85** | **Mute CH1 (Part 1)** | `MUTE1` | `0–63 = Active`, `64–127 = Muted` (Any MIDI CH) |
| **CC 86** | **Mute CH2 (Part 2)** | `MUTE2` | `0–63 = Active`, `64–127 = Muted` (Any MIDI CH) |
| **CC 87** | **Mute CH3 (Part 3)** | `MUTE3` | `0–63 = Active`, `64–127 = Muted` (Any MIDI CH) |
| **CC 88** | **Mute CH4 (Part 4)** | `MUTE4` | `0–63 = Active`, `64–127 = Muted` (Any MIDI CH) |
| **CC 91** | **Space (Wet Mix)** | `A8` | `0 – 100%` |
| **CC 92** | **Space Tail Size** | `B8` | `0 – 100%` (`INF` at `≥95%`) |
| **CC 93** | **Octave Shimmer** | `B7` | `0 – 100%` |
| **CC 94** | **Part Space Send** | `MIX` | `0 – 100%` (Per-Channel Master Space Bus Send) |
