# SY.CORE RS-802

**4-Part Multitimbral 19" 2U Hardware Rack-Mount Synthesizer** — built with **React + TypeScript + Tailwind CSS** and a real-time allocation-free **Rust DSP engine (`Tauri v2` + `cpal` + `midir`)**.

Designed for **Berlin School sequences**, **classic analog leads, strings, brass & bass**, **soft polyphonic synth pads**, and **evolving atmospheric drones & shimmer textures**.

![SY.CORE RS-802 Faceplate](docs/rs802-screenshot.jpg)

---

## Highlights

- **4-Part Multitimbral Architecture (16 Shared Voices)** — Assign independent patches and MIDI channels (`OFF`, `OMNI`, `CH 1–16`) across **P1–P4**, with per-part **Volume (`CC 07`)**, **Pan (`CC 10`)**, **Space Send (`CC 94`)**, **Solo**, and one-click **Mute** buttons right on the main faceplate (plus MIDI-learnable **Mute CH1–CH4** on `CC 85–88`).
- **Native Real-Time Rust DSP (`src-tauri/`)** — Band-limited PolyBLEP dual oscillators (`Saw`, `Tri`, `Sine`, `Pulse`), `-1 Oct` sub oscillator, pink-noise texture generator, per-voice analog drift, adaptive filter/modulation envelope, tape drive preamp, and stereo Space/Shimmer reverb running directly on the OS audio callback thread via `cpal` (WASAPI / ASIO / CoreAudio / ALSA / JACK) with lock-free hardware MIDI via `midir`.
- **Dual Filter Topology (`SWITCH 1`) & Drone Latch (`SWITCH 2`)** — Switch instantaneously between a passband-compensated **24dB Analog Ladder** filter and an airy **12dB State Variable Filter** (`LPF` / `BPF` / `HPF`), or flip **Drone Latch** to stack hands-free chords.
- **16 Dual-Page Hardware Encoders + 4-Source Mod Matrix** — Dedicated **Page A** (Core & Envelope) and **Page B** (Harmonics, Drift & Space) rotary encoders, plus a 4-source Modulation Matrix (`Pitch Wheel`, `Mod Wheel`, `LFO`, `ADSR` → 12 destinations).
- **32 Factory Presets + User Bank + Factory Overwrite** — Covers 12 categories (`BERLIN`, `SEQ`, `BASS`, `LEAD`, `STRINGS`, `BRASS`, `PAD`, `DRONE`, `TEXTURE`, `SHIMMER`, `SUB`, `DARK`) including 10 soft & cinematic pads. Overwrite any User or Factory slot directly (with one-click **Restore Factory**), and export presets (**CSV** / **JSON**) or MIDI CC maps (**JSON**) via native OS Save dialogs.
- **Direct Faceplate MIDI Learn & Persistent Studio State** — Click **`MIDI LEARN`** and touch any encoder, switch, or Part Mute button to map hardware CCs. **AUDIO OUT**, **MIDI IN** (matched by port name for USB stability), CC/PC maps, User presets, and Factory overrides persist automatically across restarts and rebuilds.

---

## Documentation

- **[User Manual & Sound Design Guide (`MANUAL.md`)](MANUAL.md)** — Full parameter reference, category-by-category sound design blueprints, Factory Bank index (`01–32`), and MIDI CC Implementation Chart.
- **[Native Desktop Build Guide (`DESKTOP_BUILD.md`)](DESKTOP_BUILD.md)** — Detailed Windows (WASAPI / ASIO), macOS (CoreAudio), and Linux (ALSA / JACK) build instructions.

---

## Prerequisites

- **Node.js 18+**
- **Rust toolchain** (`rustup` / `cargo` 1.75+)
- **Tauri v2 OS dependencies** (Windows: Visual Studio C++ Build Tools + WebView2; macOS: Xcode Command Line Tools; Linux: WebKitGTK + ALSA dev headers).

---

## Quick Start

```bash
# 1. Install frontend dependencies
npm install

# 2. Run the native desktop synthesizer in development mode
npm run tauri:dev

# 3. Build a standalone release executable / installer
npm run tauri:build
```

### Low-Latency Driver Builds

```bash
# Windows with Steinberg ASIO support
npm run tauri:build:asio

# Linux with JACK Audio Connection Kit
npm run tauri:build:jack
```

---

## Repository Structure

```text
.
├── src/                  # React + TypeScript faceplate UI, MIDI & preset services
├── src-tauri/            # Native Rust DSP engine (cpal audio, midir MIDI, rfd export)
├── docs/                 # Documentation media assets
├── aether-swarm/         # Companion single-file physical swarm synth + Tauri v2 shell
├── MANUAL.md             # Complete English synthesizer manual & MIDI CC reference
├── DESKTOP_BUILD.md      # Platform-specific native compilation instructions
└── LICENSE               # MIT License
```

---

## License

This project is licensed under the **MIT License** — see the [LICENSE](LICENSE) file for details.
