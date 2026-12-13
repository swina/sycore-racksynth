# HYBRID-12

**HYBRID-12** is a standalone 12-track hybrid drum machine built with **Tauri v2** and a lock-free native **Rust** real-time audio & MIDI engine (`cpal`, `midir`, `crossbeam-channel`, `hound`). Each of the 12 tracks runs an internal zero-dependency percussion synthesizer, a stereo/mono `.wav` sample player, or both layered together (`SYNTH` / `SAMPLE` / `HYBRID`), paired with a sample-accurate 64-step sequencer, hot-swappable user Drum Kits, and full Master & Slave MIDI Clock/Transport sync.

---

## Architecture Overview

```text
hybrid-12/
├── src-tauri/
│   ├── Cargo.toml                  # Tauri v2, cpal, midir, crossbeam-channel, hound, dialog plugin
│   ├── tauri.conf.json             # Desktop window configuration & frontendDist ("../web")
│   ├── capabilities/default.json   # Tauri v2 core + native file dialog permissions
│   └── src/
│       ├── lib.rs                  # Tauri v2 command bindings, async WAV loaders & native dialogs
│       ├── main.rs                 # Desktop binary entrypoint
│       ├── audio_engine.rs         # Lock-free cpal stream, sample-accurate 64-step clock & 60fps telemetry
│       ├── voice_engine.rs         # 12 hybrid voices (8 synth engines + WAV player), LP/HP biquad, choke & limiter
│       ├── kit_manager.rs          # DrumKit / Project JSON persistence, factory kits & self-contained WAV bundling
│       └── midi_sync.rs            # midir MIDI In/Out, 24 PPQN Master/Slave clock, GM drum triggers & MIDI Learn
└── web/
    └── index.html                  # Hardware-inspired 12-track sequencer, waveform rack & kit manager UI
```

### Real-Time Design Guarantees
- **Zero allocations & zero blocking locks in the `cpal` audio callback**: Parameters, pattern edits, transport commands, and decoded `Arc<SampleBuffer>` handles arrive via `crossbeam-channel::try_recv()`. Replaced sample buffers are sent to a background drop thread so deallocation never occurs on the audio thread.
- **Sample-accurate sequencer & MIDI Clock**: Step timing, swing (50%–75%), and 24 PPQN MIDI Clock (`0xF8`) pulses are derived directly from audio frame counters in the hardware callback.
- **Hot-swappable audio hardware**: Switching driver, output device, sample rate, or buffer size preserves the active Drum Kit, loaded `.wav` buffers, and all 8 pattern slots via an off-thread shadow state.
- **Non-destructive kit switching**: Loading a new Drum Kit swaps all 12 track synth parameters and decodes `.wav` files asynchronously on a background worker without stopping playback or altering active patterns.

---

## Building & Running (Desktop / Tauri v2)

### Prerequisites
- **Rust toolchain** (1.77+ via [rustup.rs](https://rustup.rs))
- **Node.js** (18+, for running the Tauri CLI)
- **Platform dependencies**:
  - **Windows**: WebView2 + Visual Studio C++ Build Tools (WASAPI works out of the box)
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`, CoreAudio works out of the box)
  - **Linux**: `libasound2-dev`, `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`

### Development Mode
```bash
cd hybrid-12
npx @tauri-apps/cli@2 dev
```

### Production Release Build
```bash
cd hybrid-12
npx @tauri-apps/cli@2 build
```

### Optional Low-Latency Drivers (`ASIO` / `JACK`)
- **Windows ASIO** (requires the Steinberg ASIO SDK and `CPAL_ASIO_DIR` environment variable):
  ```bash
  cd hybrid-12
  npx @tauri-apps/cli@2 build -- --features asio
  ```
- **Linux / macOS JACK** (requires `libjack-jackd2-dev` or `jack2`):
  ```bash
  cd hybrid-12
  npx @tauri-apps/cli@2 build -- --features jack
  ```

---

## Standalone Browser Preview
`web/index.html` includes a built-in Web Audio API fallback synthesizer and `.wav` loader (`AudioContext.decodeAudioData`), allowing you to open `web/index.html` (or `/hybrid-12.html` in the dev server) directly in any modern browser for quick testing without native MIDI hardware.

---

## User Kits & File Storage
- **User Kit Library**: Automatically stored in the OS application data folder (`<app_data_dir>/kits/`). On first launch, two factory kits (`01_Analog_Synth_Kit` and `02_Hybrid_Electro_Kit`) are seeded automatically.
- **Self-Contained Kits**: Enable **Collect Samples** when saving or exporting a kit to copy all referenced `.wav` files into a `<kit_name>_samples/` folder and rewrite paths relative to the kit JSON, preventing broken sample links across machines.
- **Projects**: Save and load full `.h12.json` projects containing all 8 pattern slots (up to 64 steps per track), BPM, Swing, and the active Drum Kit.
