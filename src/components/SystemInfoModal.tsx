import React, { useEffect, useState } from 'react';
import {
  Cpu,
  Disc,
  Info,
  Radio,
  Sliders,
  Sparkles,
  Terminal,
  Volume2,
  X,
  Zap,
} from 'lucide-react';
import { NativeAudioInfo } from '../native/tauriBridge';
import { synthAudio } from '../audio/synthEngine';

export type SystemInfoTab = 'overview' | 'signalFlow' | 'guide' | 'desktop';

interface SystemInfoModalProps {
  isOpen: boolean;
  onClose: () => void;
  isNative: boolean;
  audioStarted: boolean;
  onStartAudio: () => void;
  onShowSplash: () => void;
  nativeAudioInfo: NativeAudioInfo | null;
}

export const SystemInfoModal: React.FC<SystemInfoModalProps> = ({
  isOpen,
  onClose,
  isNative,
  audioStarted,
  onStartAudio,
  onShowSplash,
  nativeAudioInfo,
}) => {
  const [activeTab, setActiveTab] = useState<SystemInfoTab>('overview');

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  const tabs: { id: SystemInfoTab; label: string }[] = [
    { id: 'overview', label: 'OVERVIEW & STATUS' },
    { id: 'signalFlow', label: 'SIGNAL ARCHITECTURE' },
    { id: 'guide', label: 'ENCODER MATRIX' },
    { id: 'desktop', label: 'NATIVE DESKTOP' },
  ];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="SY.CORE RS-802 System & Reference"
      className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-6 bg-black/80 backdrop-blur-xs"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-5xl max-h-[88vh] flex flex-col rounded-xl bg-[#0b0d12] border border-zinc-700/80 shadow-2xl overflow-hidden font-mono text-xs text-zinc-300"
      >
        {/* Top Modal Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 border-b border-zinc-800 bg-[#080a0e]">
          <div className="flex items-center gap-3 min-w-0">
            <span className="text-sm font-bold tracking-widest text-white whitespace-nowrap">
              SY.CORE RS-802
            </span>
            <span className="text-[10px] text-zinc-500 border-l border-zinc-800 pl-3 hidden sm:inline whitespace-nowrap">
              4-PART MULTITIMBRAL · BERLIN SCHOOL · ANALOG · DRONE
            </span>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => {
                onClose();
                onShowSplash();
              }}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded bg-[#11141b] border border-zinc-800 hover:border-amber-500/50 text-zinc-300 hover:text-amber-300 text-[11px] transition-colors cursor-pointer whitespace-nowrap"
              title="Re-open SY.CORE RS-802 Intro Splash Screen"
            >
              <Sparkles className="w-3.5 h-3.5 text-amber-400" />
              <span>Splash Screen</span>
            </button>

            <button
              type="button"
              onClick={onClose}
              className="p-1.5 rounded text-zinc-400 hover:text-white hover:bg-zinc-800 transition-colors cursor-pointer"
              title="Close (Esc)"
              aria-label="Close System & Reference"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Internal Section Tabs */}
        <div className="flex items-center gap-1 px-5 pt-2.5 border-b border-zinc-800 bg-[#090b0f] overflow-x-auto">
          {tabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => setActiveTab(tab.id)}
              className={`px-3 py-2 text-[11px] font-bold tracking-wider border-b-2 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                activeTab === tab.id
                  ? 'border-amber-400 text-white'
                  : 'border-transparent text-zinc-500 hover:text-zinc-200'
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>

        {/* Scrollable Content Body */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          {activeTab === 'overview' && (
            <>
              {/* Audio Engine & Hardware Runtime Status */}
              <div className="flex flex-wrap items-center justify-between gap-4 p-4 rounded-lg bg-[#080a0d] border border-zinc-800">
                <div className="space-y-1">
                  <div className="text-[10px] text-zinc-500 tracking-wider">AUDIO ENGINE RUNTIME</div>
                  <div className="flex items-center gap-2 text-xs text-zinc-100 font-bold">
                    {isNative ? (
                      <Cpu className="w-4 h-4 text-emerald-400 shrink-0" />
                    ) : (
                      <Volume2 className="w-4 h-4 text-amber-400 shrink-0" />
                    )}
                    <span>
                      {isNative
                        ? 'NATIVE RUST CPAL + MIDIR DSP'
                        : 'BROWSER PREVIEW MODE (AUDIO & WEB MIDI DISABLED)'}
                    </span>
                  </div>
                  {nativeAudioInfo && (
                    <div className="flex flex-wrap items-center gap-2 text-[11px] text-zinc-400 pt-1">
                      <Disc className="w-3.5 h-3.5 text-zinc-400" />
                      <span>
                        {nativeAudioInfo.backend.toUpperCase()} ·{' '}
                        {(nativeAudioInfo.sampleRate / 1000).toFixed(1)} kHz ·{' '}
                        {nativeAudioInfo.bufferSize} samples (~
                        {nativeAudioInfo.estimatedLatencyMs.toFixed(2)} ms)
                      </span>
                    </div>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {nativeAudioInfo && nativeAudioInfo.availableDevices.length > 0 && (
                    <select
                      value={nativeAudioInfo.deviceName}
                      onChange={(e) => {
                        void synthAudio.setNativeOutputDevice(e.target.value);
                      }}
                      className="bg-[#0c0e12] border border-zinc-700 rounded px-2.5 py-1.5 text-[11px] text-zinc-200 focus:outline-none focus:border-zinc-500 max-w-[260px] truncate"
                      title="Select Native Audio Output Interface"
                    >
                      {nativeAudioInfo.availableDevices.map((dev) => (
                        <option key={dev} value={dev}>
                          OUT: {dev}
                        </option>
                      ))}
                    </select>
                  )}

                  {!isNative && (
                    <button
                      type="button"
                      onClick={onStartAudio}
                      className={`px-3 py-1.5 rounded text-[11px] font-semibold border transition-colors cursor-pointer ${
                        audioStarted
                          ? 'bg-zinc-900 border-zinc-700 text-zinc-300'
                          : 'bg-amber-500 border-amber-400 text-black hover:bg-amber-400'
                      }`}
                    >
                      {audioStarted ? 'PREVIEW READY' : 'INITIALIZE PREVIEW'}
                    </button>
                  )}
                </div>
              </div>

              {/* 4-Column Quick Architecture & Feature Descriptions */}
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 text-xs text-zinc-400">
                <div className="p-3.5 rounded-lg bg-[#080a0d] border border-zinc-800/90 flex items-start gap-2.5">
                  <Sliders className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
                  <div>
                    <div className="text-zinc-100 font-bold mb-1">Dual-Page Encoders</div>
                    <p className="text-[11px] leading-relaxed">
                      Switch between Page A (Core, Envelope &amp; Space) and Page B (OSC Mix, Sub,
                      Noise, Interval, Drift &amp; Shimmer).
                    </p>
                  </div>
                </div>

                <div className="p-3.5 rounded-lg bg-[#080a0d] border border-zinc-800/90 flex items-start gap-2.5">
                  <Zap className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
                  <div>
                    <div className="text-zinc-100 font-bold mb-1">4-Part &amp; Drone Latch</div>
                    <p className="text-[11px] leading-relaxed">
                      Run 4 independent MIDI parts across 16 voices, mute/solo per part, or flip
                      Switch 2 to stack sustained chord drones hands-free.
                    </p>
                  </div>
                </div>

                <div className="p-3.5 rounded-lg bg-[#080a0d] border border-zinc-800/90 flex items-start gap-2.5">
                  <Info className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
                  <div>
                    <div className="text-zinc-100 font-bold mb-1">32 Factory + User Bank</div>
                    <p className="text-[11px] leading-relaxed">
                      Covers Berlin School sequences, soft analog synth pads, classic leads/strings/bass, and drones.
                      Save, import, and export Presets (CSV/JSON) and MIDI CC maps.
                    </p>
                  </div>
                </div>

                <div className="p-3.5 rounded-lg bg-[#080a0d] border border-zinc-800/90 flex items-start gap-2.5">
                  <Radio className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
                  <div>
                    <div className="text-zinc-100 font-bold mb-1">Native Rust DSP</div>
                    <p className="text-[11px] leading-relaxed">
                      Standalone Rust <span className="text-zinc-200">cpal + midir</span> engine in{' '}
                      <span className="text-zinc-200">src-tauri/</span> executes all voices, filters,
                      mod matrix, and shimmer space natively.
                    </p>
                  </div>
                </div>
              </div>
            </>
          )}

          {activeTab === 'signalFlow' && (
            <div className="space-y-4">
              <h2 className="text-sm font-bold tracking-wider text-white border-b border-zinc-800 pb-2">
                SIGNAL ARCHITECTURE (SY.CORE RS-802 · BERLIN SCHOOL, ANALOG &amp; DRONE ENGINE)
              </h2>
              <div className="p-4 rounded bg-[#07090b] border border-zinc-800/80 font-mono text-xs leading-relaxed text-zinc-300 overflow-x-auto whitespace-pre">
{`+-------------------------+     +----------------------+     +------------------------+
| SOUND GENERATORS        | --> | MULTI-MODE VCF       | --> | TAPE SATURATION DRIVE  |
| Osc 1: Saw/Tri/Sin/Pls  |     | Mode: LPF / BPF /HPF |     | Warm Harmonic Overdrive|
| Osc 2: Interval -12/+24 |     | Cutoff (A2) Res (A3) |     +-----------+------------+
| Sub: -1 Oct Sine (B2)   |     | 24dB / 12dB (Sw 1)   |                 |
| Pink Noise Texture (B3) |     +----------+-----------+                 v
+------------+------------+                ^                 +------------------------+
             ^                             |                 | CAVERN SPACE + SHIMMER |
   Analog Drift (B5)             Routable LFO (0.04-12Hz)    | Cross-Delay + Reverb   |
   & Detune (A1)                 & Adaptive Mod Envelope     | +1 Oct Granular Halo   |
                                                             | Tail Size -> INF (B8)  |
                                                             +-----------+------------+
                                                                         |
                                                                         v
+-------------------------+     +----------------------+     +------------------------+
| 60fps LED DISPLAY       | <-- | LOCK-FREE TELEMETRY  | <-- | 4-PART MIXER / CPAL    |
| Oscilloscope & FFT      |     | Real-time VU Meter   |     | Attack 3ms - 8.0s (A4) |
| Voice Matrix Readout    |     | Active Voice Counter |     | Release 40ms-12s (A5)  |
+-------------------------+     +----------------------+     +------------------------+`}
              </div>
              <p className="text-zinc-400 leading-relaxed">
                In standalone desktop builds (Tauri + Rust), the 4-part multitimbral 16-voice PolyBLEP
                synthesis engine, snappy dual filter/amp envelopes, Paul Kellet pink noise generator,
                organic per-voice analog drift, multi-mode 24dB Ladder / 12dB SVF VCF, and stereo
                delay/reverb shimmer bus execute directly on your OS audio driver via{' '}
                <span className="text-zinc-200">cpal</span> with direct hardware MIDI from{' '}
                <span className="text-zinc-200">midir</span>.
              </p>
            </div>
          )}

          {activeTab === 'guide' && (
            <div className="space-y-5">
              <h2 className="text-sm font-bold tracking-wider text-white border-b border-zinc-800 pb-2">
                DUAL-PAGE 16-PARAMETER ENCODER MATRIX &amp; SWITCHES
              </h2>

              <div className="space-y-3">
                <div className="text-amber-400 font-bold tracking-wider">
                  PAGE A · CORE &amp; ENVELOPE
                </div>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">
                      A1 DETUNE · A2 CUTOFF · A3 RESONANCE
                    </span>
                    <p className="text-zinc-400 mt-1">
                      Detunes dual oscillators up to 50 cents and sweeps the LPF/BPF/HPF filter from
                      40 Hz to 16 kHz with resonant formant peaks.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">
                      A4 ATTACK (3ms–8s) · A5 RELEASE (40ms–12s)
                    </span>
                    <p className="text-zinc-400 mt-1">
                      Spans razor-sharp 3 ms Berlin School sequencer plucks and Moog bass transients
                      all the way to multi-second ambient swells.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">
                      A6 DRIVE · A7 LFO RATE (0.04–12 Hz)
                    </span>
                    <p className="text-zinc-400 mt-1">
                      Warm tape saturation combined with an ultra-slow LFO capable of 25-second tidal
                      modulation cycles or expressive 5 Hz vibrato.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">A8 SPACE (WET MIX)</span>
                    <p className="text-zinc-400 mt-1">
                      Blends dry voices into the stereo cross-delay, cathedral reverb chamber, and
                      octave shimmer halo.
                    </p>
                  </div>
                </div>
              </div>

              <div className="space-y-3">
                <div className="text-sky-400 font-bold tracking-wider">
                  PAGE B · TEXTURE, HARMONICS &amp; SPACE
                </div>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">
                      B1 OSC MIX · B2 SUB LEVEL · B3 NOISE TEX
                    </span>
                    <p className="text-zinc-400 mt-1">
                      Crossfade OSC 1 and OSC 2, add deep -1 octave sub weight, and weave filtered
                      pink noise beds directly into each voice filter.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">B4 INTERVAL (-12 to +24 st)</span>
                    <p className="text-zinc-400 mt-1">
                      Tunes OSC 2 to fifths (+7st), fourths (+5st), octaves (-12/+12/+24st), or
                      custom harmonic intervals for Berlin sequences and drone chords.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">B5 DRIFT · B6 LFO DEPTH</span>
                    <p className="text-zinc-400 mt-1">
                      Introduces independent slow pitch wander per voice for organic tape instability
                      and scales the active LFO target depth.
                    </p>
                  </div>
                  <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                    <span className="text-zinc-100 font-bold">B7 SHIMMER · B8 TAIL SIZE</span>
                    <p className="text-zinc-400 mt-1">
                      Feeds +1 octave crystalline harmonics into the space tank and stretches decay
                      time up to near-infinite ambient freeze.
                    </p>
                  </div>
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                  <span className="text-emerald-400 font-bold">
                    SWITCH 1: FILTER SLOPE (24dB / 12dB)
                  </span>
                  <p className="text-zinc-400 mt-1">
                    Switches between steep 24dB passband-compensated analog ladder filtering and
                    open, resonant 12dB state-variable filtering.
                  </p>
                </div>
                <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded">
                  <span className="text-emerald-400 font-bold">
                    SWITCH 2: POLY PAD / DRONE LATCH
                  </span>
                  <p className="text-zinc-400 mt-1">
                    In Drone Latch mode, pressing keys toggles notes in and out of a sustained chord
                    stack so you can sculpt sounds hands-free.
                  </p>
                </div>
              </div>
            </div>
          )}

          {activeTab === 'desktop' && (
            <div className="space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-800 pb-3">
                <h2 className="text-sm font-bold tracking-wider text-white flex items-center gap-2">
                  <Terminal className="w-4 h-4 text-amber-400" />
                  <span>NATIVE DESKTOP BUILD (TAURI v2 + RUST CPAL / MIDIR)</span>
                </h2>
                <span className="text-[11px] text-zinc-400">
                  Current Runtime:{' '}
                  <strong className={isNative ? 'text-emerald-400' : 'text-amber-400'}>
                    {isNative ? 'Native Desktop (Rust cpal)' : 'Browser Preview'}
                  </strong>
                </span>
              </div>

              <p className="text-zinc-400 leading-relaxed">
                This project includes a complete native Rust backend in{' '}
                <code className="text-zinc-200">src-tauri/</code>. When compiled as a desktop app,
                all 4 multitimbral parts (16 shared voices), 24dB Ladder / 12dB SVF filters, stereo
                delay/reverb shimmer bus, and native Save As exports run directly on your OS audio
                driver, with hardware MIDI routed directly from{' '}
                <code className="text-zinc-200">midir</code> to the audio thread.
              </p>

              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded space-y-1">
                  <div className="text-amber-400 font-bold">macOS</div>
                  <div className="text-zinc-400">CoreAudio + CoreMIDI</div>
                  <div className="text-[10px] text-zinc-500">
                    Native OS period buffers out of the box.
                  </div>
                </div>
                <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded space-y-1">
                  <div className="text-amber-400 font-bold">Windows</div>
                  <div className="text-zinc-400">WASAPI / Optional ASIO + WinMM</div>
                  <div className="text-[10px] text-zinc-500">
                    Compile with <code className="text-zinc-300">--features asio</code> for ASIO
                    drivers.
                  </div>
                </div>
                <div className="p-3 bg-[#080a0d] border border-zinc-800 rounded space-y-1">
                  <div className="text-amber-400 font-bold">Linux</div>
                  <div className="text-zinc-400">ALSA / PipeWire / Optional JACK</div>
                  <div className="text-[10px] text-zinc-500">
                    Compile with <code className="text-zinc-300">--features jack</code> for JACK
                    server.
                  </div>
                </div>
              </div>

              <div className="space-y-2">
                <div className="text-zinc-200 font-bold">
                  Build &amp; Run Commands (Local Machine with Rust + Node.js):
                </div>
                <pre className="p-4 rounded bg-[#07090b] border border-zinc-800 text-zinc-200 overflow-x-auto leading-relaxed">
{`# 1. Install frontend dependencies
npm install

# 2. Run native desktop app in development mode
npm run tauri:dev

# 3. Build standalone release binary (.app / .dmg / .exe / .msi / .AppImage)
npm run tauri:build

# Windows ultra-low-latency ASIO release build:
npx @tauri-apps/cli@2 build --features asio

# Linux JACK release build:
npx @tauri-apps/cli@2 build --features jack`}
                </pre>
              </div>
            </div>
          )}
        </div>

        {/* Status Bar Footer (Moved from Main Home Screen) */}
        <div className="border-t border-zinc-800 bg-[#07090c] px-5 py-3 flex flex-wrap items-center justify-between gap-2 text-[10px] text-zinc-500">
          <span>SY.CORE RS-802 · Studio Hardware Model</span>
          <span>
            {isNative
              ? 'Native Rust cpal + midir DSP · 4 Parts · 16 Voices · Real-Time LED HUD'
              : 'Dual-Mode DSP (Tauri Rust cpal / Browser Preview) · 4 Parts · 16 Voices'}
          </span>
          <div className="flex items-center gap-3">
            <span>© 2026 Audio Engineering Labs</span>
            <button
              type="button"
              onClick={onClose}
              className="px-3 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 font-semibold transition-colors cursor-pointer"
            >
              Return to Rack Synth
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
