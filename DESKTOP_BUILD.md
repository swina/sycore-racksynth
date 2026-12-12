# RackSynth RS-802 — Native Desktop App (Tauri v2 + Rust `cpal` / `midir`)

This project runs in **dual mode**:
- **Browser preview:** Uses the Web Audio API + Web MIDI API fallback so you can audition the UI directly in a browser.
- **Standalone native desktop app:** Completely bypasses the Web Audio API. All 8 polyphonic voices, band-limited PolyBLEP oscillators, 24dB Ladder / 12dB SVF filters, ADSR envelopes, stereo delay/reverb, and sample-accurate arpeggiator execute directly in Rust on your OS real-time audio callback thread via `cpal`, with hardware MIDI routed straight from `midir` over a lock-free channel.

## Prerequisites

1. **Node.js 18+**
2. **Rust toolchain** (`rustup` / `cargo` 1.75+)
3. **Platform system dependencies for Tauri v2:**
   - **macOS:** Xcode Command Line Tools (`xcode-select --install`) — uses **CoreAudio + CoreMIDI** out of the box.
   - **Windows:** Visual Studio C++ Build Tools + WebView2 — uses **WASAPI + WinMM** (optional **ASIO** via `--features asio` with the Steinberg ASIO SDK).
   - **Linux:** `libwebkit2gtk-4.1-dev`, `libasound2-dev`, `libssl-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev` — uses **ALSA / PipeWire** (optional **JACK** via `--features jack` with `libjack-dev`).

## Run & Build

```bash
# Install frontend packages
npm install

# Launch the native desktop app in development mode
npm run tauri:dev

# Compile a standalone release application (.app/.dmg, .exe/.msi, .AppImage/.deb)
npm run tauri:build
```

### Ultra-Low-Latency Driver Flags

```bash
# Windows with ASIO support (fixes upstream asio-sys missing SDK root include path)
# PowerShell:
#   $env:CL="/I$env:TEMP\asio_sdk"
#   $env:BINDGEN_EXTRA_CLANG_ARGS="-I$env:TEMP\asio_sdk"
npm run tauri:build:asio
# (equivalent to: npx @tauri-apps/cli@2 build --features asio)

# Linux with JACK audio server support
npm run tauri:build:jack
# (equivalent to: npx @tauri-apps/cli@2 build --features jack)
```

## Native Backend Architecture (`src-tauri/`)

- `src-tauri/src/dsp.rs` — Real-time, allocation-free 8-voice polyphonic synth DSP (PolyBLEP sawtooths, sub triangle, 24dB ladder & 12dB SVF filters, ADSR, drive, Schroeder stereo reverb + delay, sample-accurate arpeggiator, waveform & VU capture).
- `src-tauri/src/audio.rs` — `cpal` native output stream manager (requests 128-sample hardware buffers, lock-free `crossbeam-channel` command queue, runtime device switching).
- `src-tauri/src/midi.rs` — `midir` native OS MIDI scanner and input router (sends Note On/Off, Pitch Bend, and Sustain directly to the `cpal` audio thread while emitting events to the UI).
- `src-tauri/src/lib.rs` — Tauri v2 IPC commands bridged by `src/native/tauriBridge.ts`.
