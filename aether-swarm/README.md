# AETHER-SWARM × KINETIC-PERC

**Unified Physical Particle Synthesizer & Polymetric Physical-Modeling Drum Machine** — built as a zero-dependency **HTML5 / CSS3 / Canvas 2D** desktop instrument powered by an allocation-free, lock-free **Native Rust DSP & MIDI Engine (`Tauri v2` + `cpal` + `midir` + `crossbeam-channel`)**.

Two distinct physical instruments share one sample-accurate master clock, one low-latency hardware audio stream, and a real-time **Cross-Coupling Bridge** directly inside the Rust audio thread.

---

## Highlights

- **Single Lock-Free Native Audio Stream (`engine.rs`)** — Avoids ASIO/WASAPI Exclusive conflicts by mixing both engines inside a single `cpal` callback with zero `Mutex` locks and zero heap allocations, streaming 60fps Canvas telemetry to the UI via `tauri::ipc::Channel` and exposing atomic CPU/Voice/Peak meters.
- **KINETIC-PERC — 5-Ring Polymetric Physical Drum Machine (`kinetic_perc.rs`)** — Sample-accurate concentric Euclidean sequencer (3–32 steps, rotation, speed dividers `0.25×`–`4×`), gravitational micro-timing (`Gravity Groove`), probabilistic ratchets & ghost notes (`Mutation`), and 5 pure physical-modeling percussion voices:
  1. **KICK** — Exponential pitch-envelope sine + transient impulse + waveshaper drive
  2. **SNARE** — Dual-membrane modal oscillators + bandpass snare-wire noise
  3. **RIM / WOOD** — Karplus-Strong struck delay line + narrow modal resonator
  4. **HI-HAT** — 6 inharmonic square oscillators + dual high-pass/band-pass SVF filters
  5. **METAL / FM** — 2-operator non-integer FM percussion with modulator self-feedback
- **AETHER-SWARM — 32-Agent Physical Swarm Synthesizer (`aether_swarm.rs`)** — 32 Newtonian/Boids sound agents driving 32 stereo-panned 2-operator FM micro-voices with velocity/distance pitch drift, collision-triggered FM harmonics, and a unit-gain normalized 3-band parallel comb/bandpass **Acoustic Body Resonator** morphing continuously from **Wood (0%) → Membrane (50%) → Glass/Metal (100%)**.
- **Direct Audio-Thread Physical Cross-Coupling (`BRIDGE`)** —
  - **Kinetic Shockwave**: Drum impacts launch radial force waves plus transient `Temperature` & `Gravity` surges into all 32 Swarm agents.
  - **Drum → Resonator Send**: Routes any balance of KINETIC-PERC directly through AETHER-SWARM's 3-band Wood/Membrane/Glass acoustic body.
  - **Sync Quantize**: Phase-locks Swarm orbital modulation to the master beat clock.
- **Full Hardware MIDI In & MIDI Out (`midi.rs`)** — Plays AETHER-SWARM polyphonically (Note On/Off, `CC 1` Temperature, `CC 74` Material Morph, `CC 64` Sustain, Pitch Bend → Gravity), triggers KINETIC-PERC rings via MIDI Channel 10 GM Drum notes, and transmits **GM Drum Note Out** + **24 PPQN MIDI Clock (`0xF8` / `0xFA` / `0xFC`)** from a dedicated lock-free MIDI output thread.
- **Unified Workspace & Dual-Mode Execution** — Switch instantaneously between **Split View**, **Perc Focus**, and **Swarm Focus**. Hardware Audio device, Sample Rate, Buffer Size, MIDI In, and MIDI Out persist automatically in `localStorage`. Opening `web/index.html` directly in a browser falls back automatically to a complete Web Audio + WebMIDI implementation.

---

## Documentation

- **[Complete User Manual & Sound Design Guide (`MANUAL.md`)](MANUAL.md)** — Full control reference for KINETIC-PERC, BRIDGE Coupling, AETHER-SWARM, MIDI Implementation Chart, and curated sound design recipes.

---

## Prerequisites

- **Rust toolchain** (`rustup` / `cargo` 1.75+)
- **Node.js 18+** (only needed to invoke `@tauri-apps/cli@2` via `npx`; the frontend itself has zero npm packages or bundler steps)
- **OS Build Tools**:
  - **Windows**: Visual Studio C++ Build Tools (MSVC) + Microsoft WebView2 Runtime
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Linux**: `libwebkit2gtk-4.1-dev`, `libasound2-dev`, `libssl-dev`, `pkg-config` (plus `libjack-jackd2-dev` for JACK builds)

---

## Build & Run Instructions

All commands below must be executed **inside the `aether-swarm/` directory**:

```bash
cd aether-swarm
```

### 1. Development Mode (Live Native Window)

```bash
npx @tauri-apps/cli@2 dev
```

### 2. Release Build (Native Standalone Binary & Installer)

- **Windows (WASAPI default)** / **macOS (CoreAudio)** / **Linux (ALSA)**:

```bash
npx @tauri-apps/cli@2 build
```

- **Windows with Steinberg ASIO Low-Latency Driver**:

> Requires LLVM/Clang (`LIBCLANG_PATH`) and the Steinberg ASIO SDK (`CPAL_ASIO_DIR`) configured in your environment per `cpal` ASIO documentation.

```bash
npx @tauri-apps/cli@2 build --features asio
```

- **Linux with JACK Audio Connection Kit**:

```bash
npx @tauri-apps/cli@2 build --features jack
```

Compiled binaries and installers are generated in:
`aether-swarm/src-tauri/target/release/` and `aether-swarm/src-tauri/target/release/bundle/`.

### 3. Standalone Browser Mode (No Build Required)

Simply open `aether-swarm/web/index.html` in any modern Chromium/Edge/Firefox/Safari browser to run both engines via the built-in Web Audio API + WebMIDI fallback.

---

## Directory Structure

```text
aether-swarm/
├── README.md                     # Overview & native build instructions
├── MANUAL.md                     # Complete user manual & MIDI reference
├── web/
│   └── index.html                # Unified single-file HTML5 / CSS3 / Canvas 2D UI + Web Audio fallback
└── src-tauri/
    ├── Cargo.toml                # Rust crate manifest (tauri v2, cpal, midir, crossbeam-channel)
    ├── tauri.conf.json           # Tauri v2 window & bundle config (frontendDist: "../web")
    ├── capabilities/default.json # Tauri v2 IPC capability permissions
    ├── icons/                    # Application icon bundle
    └── src/
        ├── main.rs               # Desktop binary entrypoint
        ├── lib.rs                # Tauri v2 AppState & 24 IPC commands
        ├── engine.rs             # Master cpal callback, sample clock, limiter & 60fps IPC telemetry
        ├── kinetic_perc.rs       # 5-ring polymetric Euclidean sequencer & 5 physical drum models
        ├── aether_swarm.rs       # 32-agent Boids/Newtonian FM synth & 3-band Acoustic Body Resonator
        └── midi.rs               # Hardware midir MIDI In router & dedicated MIDI Out/Clock thread
```

---

## License

Released under the **MIT License** (see repository root `LICENSE`).
