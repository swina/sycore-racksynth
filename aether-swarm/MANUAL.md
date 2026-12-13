# AETHER-SWARM × KINETIC-PERC — User Manual

**Unified Physical Particle Synthesizer & Polymetric Physical-Modeling Drum Suite**

---

## Table of Contents

1. [Architecture & Signal Flow](#1-architecture--signal-flow)
2. [Master Top Bar & Hardware I/O](#2-master-top-bar--hardware-io)
3. [KINETIC-PERC — Polymetric Drum Machine](#3-kinetic-perc--polymetric-drum-machine)
4. [BRIDGE — Physical Cross-Coupling](#4-bridge--physical-cross-coupling)
5. [AETHER-SWARM — Physical Particle Synthesizer](#5-aether-swarm--physical-particle-synthesizer)
6. [MIDI Implementation Chart](#6-midi-implementation-chart)
7. [Sound Design Recipes](#7-sound-design-recipes)
8. [Troubleshooting & Performance Tips](#8-troubleshooting--performance-tips)

---

## 1. Architecture & Signal Flow

**AETHER-SWARM × KINETIC-PERC** runs two physically modeled sound engines inside a single sample-accurate Rust audio callback (`cpal`), eliminating driver conflicts and allowing sample-level physical interaction between rhythm and harmony:

```text
                       ┌─────────────────────────────┐
                       │    MASTER SAMPLE CLOCK      │
                       │   BPM · Play/Stop · 24PPQN  │
                       └──────┬───────────────┬──────┘
                              │               │ (MIDI Clock 0xF8 Out)
                              ▼               ▼
┌────────────────────────────────────┐   ┌──────────────────────────────────────────┐
│           KINETIC-PERC             │   │              AETHER-SWARM                │
│ 5 Polymetric Euclidean Rings       │   │ 32 Physical Agents (Boids + Gravity)     │
│ [Kick · Snare · Rim · Hat · Metal] │   │ 32 Stereo 2-Op FM Micro-Voices           │
└───────┬─────────────┬───────────┬──┘   └───────────────┬──────────────────────────┘
        │ Dry Stereo  │ Shockwave │ Resonator Send       │ Swarm Bus + Waveshaper
        │             │  Impulse  │                      ▼
        │             └───────────┼──────► Forces + Temp/Grav Surge on 32 Agents
        │                         │                      │
        │                         └──────────────────────┼──► 3-Band Acoustic Body
        │                                                │    (Wood → Membrane → Glass)
        ▼                                                ▼
        └────────────────────► MASTER SUM + SOFT LIMITER ◄──────────────────────────┘
                                          │
                                          ▼
                                 Hardware Audio Out
                         (WASAPI / ASIO / CoreAudio / ALSA / JACK)
```

---

## 2. Master Top Bar & Hardware I/O

### Top Master Bar
- **Play / Stop**: Starts or stops the master sample-accurate clock, resets all 5 polymetric playheads to step `0` on start, and transmits MIDI Transport Start (`0xFA`) / Stop (`0xFC`) when a MIDI Out port is active.
- **BPM (`40–240`)**: Direct numeric entry or `−` / `+` fine stepping. Drives all 5 KINETIC-PERC rings, MIDI Clock Out (`24 PPQN`), and AETHER-SWARM's `Sync Quantize` orbital modulation.
- **Master (`0–100%`)**: Controls overall output level feeding the master soft-clipping `tanh` saturator/limiter.
- **CPU · Voices · Peak Meter**: Real-time audio callback utilization percentage (atomic lock-free measurement), combined active voice count (up to 32 Swarm micro-voices + 5 drum voices), and live output peak bar.
- **View Switcher**:
  - **`Split View`**: Displays KINETIC-PERC, BRIDGE, and AETHER-SWARM side-by-side.
  - **`Perc Focus`**: Expands KINETIC-PERC to full workspace width alongside the BRIDGE column.
  - **`Swarm Focus`**: Expands AETHER-SWARM to full workspace width alongside the BRIDGE column.

### Hardware Audio & MIDI Ribbon
- **Audio Out**: Selects any hardware output device reported by the active OS backend (`WASAPI`, `ASIO`, `CoreAudio`, `ALSA`, or `JACK`).
- **Rate (`44.1 / 48.0 / 96.0 kHz`)**: Requests a hardware sample rate (automatically falls back to the device default if unsupported by the driver).
- **Buffer (`Auto / 128 / 256 / 512 / 1024`)**: Requests a fixed hardware buffer size in samples (`Auto` lets the OS driver select its optimal default; `128` or `256` provides lowest latency under ASIO/CoreAudio/JACK).
- **MIDI In**: Selects `All Inputs`, `None`, or a specific hardware/virtual MIDI controller.
- **MIDI Out**: Selects `None` or an output port to send GM Drum Notes (Channel 10) and synchronized 24 PPQN MIDI Clock from KINETIC-PERC to external gear or a DAW.
- **Automatic Persistence**: Audio device, sample rate, buffer size, and MIDI In/Out selections (matched by port name for USB stability) are saved automatically in `localStorage` and restored on next launch.

---

## 3. KINETIC-PERC — Polymetric Drum Machine

### Interactive Concentric Ring Canvas
The left stage renders **5 concentric rotating rings** from innermost (`Ring 1: KICK`) to outermost (`Ring 5: METAL`):
- **Click any step node** to manually toggle a hit on/off (activating a node auditions the voice immediately).
- **Click anywhere along a ring track** to select that ring in the Ring Inspector below.
- **Geometric polygons** connect active Euclidean hits so you can visually read polyrhythmic symmetries.
- **Rotating playhead arms** visually accelerate and decelerate according to `Gravity Groove`.

### Built-In Pattern Presets
- **`5/7 Poly`**: Asymmetric polymetric studio groove (`16/5`, `12/3`, `11/4`, `14/9`, `9/3`).
- **`Euclid 4/4`**: Tight 16-step driving Euclidean techno framework with a 12-step metallic counter-cycle.
- **`IDM Prime`**: Prime-length polyrhythms (`13`, `17`, `15`, `19`, `7` steps) that evolve continuously without repeating for hundreds of bars.
- **`Clear`**: Clears all pulses across all 5 rings for blank-slate programming.

### Global Percussion Macros
| Control | Range | Description |
| :--- | :--- | :--- |
| **Gravity Groove** | `0–100%` | Warps each ring's phase with a sinusoidal gravitational well (`φ - g · 0.135 · sin(2πφ)`), creating organic push-pull micro-timing without breaking master tempo sync. |
| **Tension** | `0–100%` | Globally tightens skin/membrane pitch, snare wire tension, and FM modulation depth across all 5 drum models. |
| **Mutation** | `0–100%` | Introduces live generative variations: probabilistic **2× / 3× micro-ratchets** on active hits and soft **ghost notes** on rest steps. |
| **Drum Level** | `0–100%` | Master dry output balance for KINETIC-PERC. |

### Ring Selector & Euclidean Sequencer
Click any of the 5 ring tabs (`KICK`, `SNARE`, `RIM`, `HI-HAT`, `METAL`) to inspect and edit it. Each tab has dedicated **`M` (Mute)** and **`S` (Solo)** toggles.
- **Steps (`3–32`)**: Independent cycle length for this ring (enables true polymeters such as `11` against `16`).
- **Pulses (`0–Steps`)**: Automatically distributes hits as evenly as possible around the ring using the Bjorklund Euclidean algorithm.
- **Rotate (`0–Steps-1`)**: Offsets the pattern clockwise around the ring.
- **Rate (`0.25×` – `4.0×`)**: Independent playback speed multiplier relative to 16th-note resolution (`1.0×`).
- **`Trig Hit`**: Auditions the currently selected voice immediately and fires its physical shockwave into AETHER-SWARM.

### Physical Percussion Models (Per-Ring Controls)
Every ring provides four physical voice shapers: **Pitch**, **Decay**, **Material**, and **Resonator Send** (individual send level into AETHER-SWARM's 3-band Acoustic Body).

| Ring | Voice | GM Note | Physical Synthesis Model | `Material` Parameter Effect |
| :--- | :--- | :---: | :--- | :--- |
| **1** | **KICK** | `36` | Exponential pitch-envelope sine + click transient + soft waveshaper | Sweep intensity, beater click & saturation drive |
| **2** | **SNARE** | `38` | Dual coupled membrane modes (`1.0×`, `1.52–1.74×`) + SVF bandpass wire noise | Wire rattle brightness, mode spread & snare mix |
| **3** | **RIM / WOOD** | `37` | Fixed-buffer Karplus-Strong struck delay line + narrow modal bandpass | Damping brightness from warm wood block to crisp ceramic/rimshot |
| **4** | **HI-HAT** | `42` | 6 inharmonic square oscillators (`1.0` to `2.663`) + dual HP/BP SVF filters | Metallic sheen, harmonic spread & high-pass cutoff |
| **5** | **METAL / FM** | `49` | 2-operator non-integer FM percussion (`1.414×` to `3.732×`) with modulator feedback | Inharmonic bell/gong ratio, feedback grit & FM index |

---

## 4. BRIDGE — Physical Cross-Coupling

The center **BRIDGE** column links the kinetic energy and audio of **KINETIC-PERC** directly into **AETHER-SWARM**:

- **Shockwave Amount (`0–100%`)**: Scales how strongly drum impacts physically disturb the 32 swarm agents. Every Kick, Snare, Rim, Hat, or Metal hit (weighted strongest for Kick and Snare) launches a **radial blast wave** outward from the XY attractor and injects a decaying transient boost into Swarm **Temperature**, **Gravity**, and **FM Collision Energy**. The live meter bar and expanding violet ring in the Swarm canvas visualize real-time shockwave energy.
- **Drum → Resonator (`0–100%`)**: Master send multiplier routing KINETIC-PERC's per-ring `Resonator Send` mix straight into AETHER-SWARM's 3-band parallel comb/bandpass Acoustic Body Resonator. Tune AETHER-SWARM's **Material Morph** and play notes on the keyboard to make your drums ring through the exact same pitched wooden chamber, drum membrane, or glass/metal resonator as the synth!
- **Sync Quantize (`On / Off`)**: Couples a subtle beat-phase-locked gravitational pulse (`cos(2π · beatPhase)`) into the 32 Swarm agents so their orbital breathing locks tightly to the master BPM.
- **Live Oscilloscope**: Displays the summed real-time audio waveform.
- **Quick Performance Actions**:
  - **`Swarm Impulse`**: Fires a manual kinetic velocity burst into all 32 agents.
  - **`Drone / Hold`** (or **`Space`**): Latches active notes (or spawns a root + fifth + ninth chord if no keys are held) for hands-free evolving textures.
  - **`All Notes Off`**: Instant panic command that releases all held/latched Swarm notes and resets resonator delay buffers cleanly.

---

## 5. AETHER-SWARM — Physical Particle Synthesizer

### Interactive XY Attractor Field
- **Click and drag** anywhere inside the right canvas to move the gravitational **Attractor** (`X: -0.95..+0.95`, `Y: -0.95..+0.95`).
- **Double-click** the canvas to re-center the attractor at `(0.00, 0.00)`.
- **Visual Encoding**:
  - **Cyan & Violet particles**: The 32 physical agents (opposite electrical charges orbit in counter-rotating swirls; particle radius reflects mass and active FM energy).
  - **Glowing cyan lines**: Drawn whenever two agents pass closer than the collision threshold, visualizing real-time inter-agent **Collision FM** modulation.
  - **Stereo Panning**: Each agent's horizontal `X` position maps directly to equal-power stereo panning (`-1.0` Left to `+1.0` Right).
  - **Micro-Detune & Pitch Drift**: Each agent's distance from the attractor and vertical velocity (`vy`) continuously detune its pitch in real time.

### Swarm Macro Controls
| Control | Range | Physical & Sonic Role |
| :--- | :--- | :--- |
| **Gravity** | `0–100%` | Pulls the swarm tightly toward the XY attractor. High values focus pitch and increase collision density; low values let agents drift into wide, detuned clouds. |
| **Temperature** | `0–100%` | Adds continuous Brownian thermal agitation, increasing orbital chaos, velocity pitch drift, and shimmer. |
| **Friction** | `0–100%` | Controls spatial damping and voice release inertia. Low friction yields long, floating tails; high friction yields tight, crisp articulation. |
| **Collision FM** | `0–100%` | Scales the FM modulation index exchanged whenever agents cross paths, shifting timbre from pure sine/triangle clouds to metallic transient harmonics. |
| **Material Morph** | `0–100%` | Continuously morphs the 3 parallel comb/bandpass resonator ratios, Q, feedback, damping, and FM modulator ratio: **0% Wood** `[1.0, 2.0, 3.93]` → **50% Membrane** `[1.0, 1.59, 2.14]` → **100% Glass/Metal** `[1.0, 1.50, 2.76]`. |
| **Body Mix** | `0–100%` | Wet/dry blend between the raw 32-agent FM swarm bus and the 3-band Acoustic Body Resonator. |
| **Swarm Level** | `0–100%` | Output level of AETHER-SWARM before the master bus. |

### Keyboard & Shortcuts
- **Playable Notes**: `A W S E D F T G Y H U J K` (1 octave chromatic, polyphonic up to 12 simultaneous notes distributed across the 32 agents), or click/touch the on-screen keys.
- **Octave Shift**: `Z` (down) / `X` (up) across octaves `C1–C7`.
- **Drone / Hold**: `Spacebar`.

---

## 6. MIDI Implementation Chart

### MIDI Input (Hardware Controllers & Sequencers)
| Message | Channel | Target Engine | Function |
| :--- | :---: | :--- | :--- |
| **Note On / Note Off** (`0x9n` / `0x8n`) | `1–9, 11–16` | AETHER-SWARM | Polyphonic pitch & velocity assignment across all 32 agents; lowest active note tunes the 3-band Resonator root |
| **Note On** (`0x99`) | `10` (GM Drums) | KINETIC-PERC | Direct voice triggers: `35/36` Kick · `38/40` Snare · `37/39/75/76` Rim/Wood · `42/44/46` Hi-Hat · `49/51/52/55/57` Metal/FM |
| **CC 01** (Mod Wheel) | Any | AETHER-SWARM | Modulates **Temperature** (`0–100%`) |
| **CC 74** (Brightness / MPE Slide) | Any | AETHER-SWARM | Modulates **Material Morph** (`0% Wood → 100% Glass/Metal`) |
| **CC 64** (Sustain Pedal) | Any | AETHER-SWARM | Sustains released notes until pedal release (`>= 64` On, `< 64` Off) |
| **CC 120 / CC 123** | Any | AETHER-SWARM | All Sound Off / All Notes Off |
| **Pitch Bend** (`0xEn`) | Any | AETHER-SWARM | Bipolar offset on **Gravity** (`-48%` to `+48%`) |

### MIDI Output (From KINETIC-PERC to External Gear / DAW)
| Message | Channel | Trigger Condition |
| :--- | :---: | :--- |
| **Note On + Note Off** (`0x99` / `0x89`) | `10` | Sent for every KINETIC-PERC step, mutation ghost note, ratchet, or manual trigger using GM notes `[36, 38, 37, 42, 49]` |
| **MIDI Clock** (`0xF8`) | System Realtime | 24 PPQN sample-accurate master clock while Transport is playing |
| **MIDI Start / Stop** (`0xFA` / `0xFC`) | System Realtime | Sent on Transport Play / Stop transitions |

---

## 7. Sound Design Recipes

### 1. Sub-Bass Shockwave Drone
1. Set **BPM** to `96` and load KINETIC-PERC preset **`5/7 Poly`**. Mute `HI-HAT` and `METAL` so only deep `KICK`, `SNARE`, and `RIM` drive the groove.
2. In **BRIDGE**, raise **Shockwave Amount** to `85%`, **Drum → Resonator** to `45%`, and turn **Sync Quantize** `On`.
3. In **AETHER-SWARM**, set **Gravity** `35%`, **Temperature** `18%`, **Friction** `20%`, **Collision FM** `62%`, **Material Morph** `22% (Wood)`, **Body Mix** `65%`.
4. Press **`Space`** (Drone / Hold) and **`Play`**. Every Kick expands the swarm outward in a physical wave and triggers metallic/woody FM ripples as the agents snap back together.

### 2. Tuned Glass Percussion Chamber
1. Mute AETHER-SWARM's direct notes (keep **Swarm Level** at `75%`, **Body Mix** `85%`, **Material Morph** `88% Glass/Metal`).
2. Tap a single low key (e.g., `A` on `C2` or `D2`) briefly to tune the 3-band resonator root frequency.
3. Raise **BRIDGE → Drum → Resonator** to `90%` and boost per-ring **Resonator Send** on `RIM` and `METAL` to `85%`.
4. Load **`IDM Prime`**, raise **Gravity Groove** to `45%` and **Mutation** to `35%`, and hit **`Play`**. The polymetric drums excite pitched crystalline glass modes tuned to your last played note.

### 3. Chaotic Metallic Cloud (Swarm Solo)
1. Switch to **`Swarm Focus`**.
2. Set **Gravity** `78%`, **Temperature** `68%`, **Friction** `15%`, **Collision FM** `82%`, **Material Morph** `95% Metal`, **Body Mix** `55%`.
3. Play a minor 9th chord on MIDI or QWERTY and drag the XY Attractor slowly in circles to whip the agents into high-velocity stereo FM collisions.

---

## 8. Troubleshooting & Performance Tips

- **Audio dropouts or clicks on Windows**: Select a dedicated audio interface in **Audio Out**, increase **Buffer** to `256` or `512`, or compile with `--features asio` for native Steinberg ASIO low-latency streaming.
- **No sound when playing in Browser mode**: Web browsers suspend `AudioContext` until the first user gesture—click **Play**, press a key on the keyboard, or click any drum node to unlock audio.
- **Hardware MIDI controller not listed**: Connect the USB-MIDI device before launching the desktop app (or switch `MIDI In` after plugging in); Windows WinMM enumerates hardware ports cleanly on refresh.
- **External synth not syncing to KINETIC-PERC**: Choose your hardware MIDI interface or virtual loopback port (e.g., `loopMIDI` on Windows, `IAC Driver` on macOS) in the **MIDI Out** dropdown and press **Play** to transmit `0xFA` Start and `0xF8` 24 PPQN Clock.
