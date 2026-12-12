import React, { useEffect, useRef, useState } from 'react';
import { Power } from 'lucide-react';
import splashBackdrop from '../assets/images/sycore_splash_backdrop_1797005879750.jpg';

interface SplashScreenProps {
  isNative: boolean;
  onEnter: (skipNextTime: boolean) => void;
  initialSkipPreference: boolean;
}

const CALIBRATION_STAGES = [
  'Oscillator Bank',
  '24dB / 12dB Filter Stage',
  'Granular Shimmer Tank',
  '4-Slot Mod Matrix',
  'MIDI Router Ready',
];



export const SplashScreen: React.FC<SplashScreenProps> = ({
  isNative,
  onEnter,
  initialSkipPreference,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [imageFailed, setImageFailed] = useState(false);
  const [isExiting, setIsExiting] = useState(false);
  const [skipOnStartup, setSkipOnStartup] = useState(initialSkipPreference);
  const [stageIndex, setStageIndex] = useState(0);
  const [calibrationPct, setCalibrationPct] = useState(18);

  const handlePowerOn = () => {
    if (isExiting) return;
    setIsExiting(true);
    window.setTimeout(() => {
      onEnter(skipOnStartup);
    }, 360);
  };

  // Keyboard shortcut: Enter or Space powers on immediately
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Enter' || e.key === ' ') {
        const tag = (e.target as HTMLElement | null)?.tagName;
        if (tag === 'INPUT') return;
        e.preventDefault();
        handlePowerOn();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  });

  // Smooth non-blocking hardware calibration progression (~1.2s)
  useEffect(() => {
    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    if (reduced) {
      setStageIndex(CALIBRATION_STAGES.length - 1);
      setCalibrationPct(100);
      return;
    }

    const start = performance.now();
    const duration = 1250;
    let rafId = 0;

    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3);
      setCalibrationPct(Math.round(12 + eased * 88));
      const idx = Math.min(
        CALIBRATION_STAGES.length - 1,
        Math.floor(eased * CALIBRATION_STAGES.length)
      );
      setStageIndex(idx);
      if (t < 1) {
        rafId = requestAnimationFrame(tick);
      }
    };

    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, []);

  // Live 60fps Phosphor Oscilloscope Canvas
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    let rafId = 0;
    let phase = 0;

    const renderFrame = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const rect = canvas.getBoundingClientRect();
      const width = Math.max(260, Math.round(rect.width));
      const height = Math.max(150, Math.round(rect.height));

      if (canvas.width !== width * dpr || canvas.height !== height * dpr) {
        canvas.width = width * dpr;
        canvas.height = height * dpr;
      }

      ctx.save();
      ctx.scale(dpr, dpr);

      // Deep phosphor OLED obsidian background
      ctx.fillStyle = '#05070a';
      ctx.fillRect(0, 0, width, height);

      // Precision calibrated oscilloscope graticule
      const cols = 8;
      const rows = 4;
      ctx.strokeStyle = 'rgba(255, 158, 0, 0.08)';
      ctx.lineWidth = 1;

      for (let i = 1; i < cols; i++) {
        const x = Math.round((width / cols) * i) + 0.5;
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, height);
        ctx.stroke();
      }
      for (let j = 1; j < rows; j++) {
        const y = Math.round((height / rows) * j) + 0.5;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(width, y);
        ctx.stroke();
      }

      // Center zero-crossing axis with tick marks
      const midY = height / 2;
      ctx.strokeStyle = 'rgba(255, 158, 0, 0.16)';
      ctx.beginPath();
      ctx.moveTo(0, midY);
      ctx.lineTo(width, midY);
      ctx.stroke();

      for (let t = 0; t <= 32; t++) {
        const x = (width / 32) * t;
        ctx.beginPath();
        ctx.moveTo(x, midY - 3);
        ctx.lineTo(x, midY + 3);
        ctx.stroke();
      }

      // Secondary ghost harmonic trace (shimmer +1 octave layer)
      ctx.beginPath();
      ctx.strokeStyle = 'rgba(255, 158, 0, 0.28)';
      ctx.lineWidth = 1.25;
      const shimmerAmp = height * 0.19;
      for (let x = 0; x <= width; x += 2) {
        const nx = x / width;
        const env = Math.sin(nx * Math.PI);
        const y =
          midY +
          Math.sin(nx * Math.PI * 6 + phase * 1.45) * shimmerAmp * 0.6 * env +
          Math.sin(nx * Math.PI * 11 - phase * 0.85) * shimmerAmp * 0.4 * env;
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();

      // Primary warm phosphor amber drone waveform
      ctx.save();
      ctx.shadowColor = 'rgba(255, 158, 0, 0.72)';
      ctx.shadowBlur = 12;
      ctx.strokeStyle = '#ff9e00';
      ctx.lineWidth = 2;
      ctx.beginPath();

      const amp = height * 0.31;
      for (let x = 0; x <= width; x += 1.5) {
        const nx = x / width;
        const windowEnv = 0.25 + 0.75 * Math.sin(nx * Math.PI);
        const fundamental = Math.sin(nx * Math.PI * 3.5 + phase);
        const fifth = 0.45 * Math.sin(nx * Math.PI * 5.25 + phase * 1.52 + 0.6);
        const drift = 0.18 * Math.sin(nx * Math.PI * 9.0 - phase * 0.65);
        const y = midY + (fundamental + fifth + drift) * amp * 0.66 * windowEnv;
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();

      // Subtle hot core highlight
      ctx.shadowBlur = 0;
      ctx.strokeStyle = 'rgba(255, 224, 155, 0.8)';
      ctx.lineWidth = 0.8;
      ctx.stroke();
      ctx.restore();

      ctx.restore();

      if (!reduced) {
        phase += 0.024;
        rafId = requestAnimationFrame(renderFrame);
      }
    };

    renderFrame();
    return () => cancelAnimationFrame(rafId);
  }, []);

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="SY.CORE RS-802 Hardware Synthesizer Welcome"
      className={`fixed inset-0 z-[100] bg-[#06080b] text-zinc-100 flex items-center justify-center p-4 sm:p-8 overflow-y-auto transition-all duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] ${
        isExiting ? 'opacity-0 scale-[1.015] pointer-events-none' : 'opacity-100 scale-100'
      }`}
    >
      {/* Full-bleed studio hardware photography backdrop with fallback */}
      <div className="absolute inset-0 overflow-hidden bg-gradient-to-br from-[#12151b] via-[#090b0f] to-[#050608]">
        {!imageFailed && (
          <img
            src={splashBackdrop}
            alt="SY.CORE RS-802 matte black brushed aluminum hardware synthesizer faceplate"
            referrerPolicy="no-referrer"
            onError={() => setImageFailed(true)}
            className="w-full h-full object-cover object-center opacity-55 scale-[1.02] transition-transform duration-1000"
          />
        )}
        {/* Measured multi-directional contrast scrim */}
        <div className="absolute inset-0 bg-gradient-to-r from-[#06080b]/92 via-[#06080b]/80 to-[#06080b]/58" />
        <div className="absolute inset-0 bg-gradient-to-t from-[#06080b]/95 via-transparent to-[#06080b]/75" />
      </div>

      {/* Central Precision Hardware Chassis Plate */}
      <div className="relative z-10 w-full max-w-5xl rounded-xl border border-zinc-700/70 bg-[#0b0d12]/84 backdrop-blur-md shadow-[0_32px_90px_rgba(0,0,0,0.85)] overflow-hidden">
        {/* Corner rack-mount hex screws */}
        <div className="hidden sm:flex hex-screw absolute top-3.5 left-3.5 opacity-85" aria-hidden="true" />
        <div className="hidden sm:flex hex-screw absolute top-3.5 right-3.5 opacity-85" aria-hidden="true" />
        <div className="hidden sm:flex hex-screw absolute bottom-3.5 left-3.5 opacity-85" aria-hidden="true" />
        <div className="hidden sm:flex hex-screw absolute bottom-3.5 right-3.5 opacity-85" aria-hidden="true" />

        {/* Subtle top hairline specification bar (zero pills, zero decorative dots) */}
        <div className="flex flex-wrap items-center justify-between gap-2 px-6 sm:px-11 py-3.5 border-b border-zinc-800/90 text-[11px] font-mono text-zinc-400">
          <span>19&quot; 2U Studio Rack Synthesizer</span>
          <div className="flex items-center gap-2 text-zinc-400">
            <span>{isNative ? 'Native Rust cpal / midir' : 'Web Audio / Web MIDI'}</span>
            <span aria-hidden="true">·</span>
            <span className="text-zinc-300 tabular-nums">48 kHz / 32-bit DSP</span>
          </div>
        </div>

        {/* Main Split Stage */}
        <div className="grid grid-cols-1 lg:grid-cols-[1.15fr_0.85fr] gap-8 lg:gap-10 px-6 sm:px-11 py-8 sm:py-10 items-center">
          {/* Left Column: Monumental Brand Lockup & Primary CTA */}
          <div className="space-y-6">
            <div className="space-y-3">
              <p className="text-xs font-mono tracking-[0.22em] text-zinc-400">
                SY.CORE Audio Instruments
              </p>

              <h1 className="font-[family-name:var(--font-display)] text-[clamp(2.75rem,6vw,4.75rem)] font-bold tracking-tight leading-[0.94] text-balance">
                <span className="text-white">SY.CORE</span>{' '}
                <span className="text-amber-400 drop-shadow-[0_0_24px_rgba(255,158,0,0.35)]">
                  RS-802
                </span>
              </h1>

              <p className="text-sm sm:text-base text-zinc-300 leading-relaxed max-w-xl">
                A 4-part multitimbral hardware-modeled synthesizer for Berlin School sequences,
                classic analog leads and strings, and evolving cosmic drones.
              </p>
            </div>

            {/* Clean unboxed technical summary with hairline dividers */}
            <div className="grid grid-cols-3 gap-4 py-4 border-y border-zinc-800/90 font-mono">
              <div>
                <div className="text-[10px] text-zinc-500 tracking-wider">MULTITIMBRAL</div>
                <div className="text-xs sm:text-sm font-semibold text-zinc-100 mt-1 tabular-nums">
                  4 Parts · 16 Voices
                </div>
              </div>
              <div>
                <div className="text-[10px] text-zinc-500 tracking-wider">ARCHITECTURE</div>
                <div className="text-xs sm:text-sm font-semibold text-zinc-100 mt-1">
                  24dB Ladder + Space
                </div>
              </div>
              <div>
                <div className="text-[10px] text-zinc-500 tracking-wider">CONTROL</div>
                <div className="text-xs sm:text-sm font-semibold text-zinc-100 mt-1">
                  Mod Matrix · MIDI
                </div>
              </div>
            </div>

            {/* Primary Power On Action + Quiet Startup Preference */}
            <div className="flex flex-wrap items-center gap-5 pt-1">
              <button
                type="button"
                onClick={handlePowerOn}
                className="group inline-flex items-center gap-3 px-7 py-3 min-h-[44px] rounded-lg bg-amber-500 hover:bg-amber-400 active:scale-[0.99] text-[#090a0c] font-mono text-xs sm:text-sm font-bold tracking-wider transition-all shadow-[0_0_28px_rgba(245,158,11,0.28)] hover:shadow-[0_0_36px_rgba(245,158,11,0.45)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300 focus-visible:ring-offset-2 focus-visible:ring-offset-[#0b0d12] whitespace-nowrap shrink-0 cursor-pointer"
              >
                <Power className="w-4 h-4 stroke-[2.5]" />
                <span>POWER ON</span>
                <span className="text-[10px] font-semibold opacity-70 pl-1 border-l border-black/20">
                  ENTER
                </span>
              </button>

              <label className="inline-flex items-center gap-2 text-xs font-mono text-zinc-400 hover:text-zinc-200 cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={skipOnStartup}
                  onChange={(e) => setSkipOnStartup(e.target.checked)}
                  className="w-3.5 h-3.5 rounded border-zinc-600 bg-zinc-900 accent-amber-500 cursor-pointer"
                />
                <span>Skip intro on startup</span>
              </label>
            </div>
          </div>

          {/* Right Column: Recessed Phosphor Oscilloscope & Calibration Strip */}
          <div className="space-y-4">
            <div className="led-screen-bezel rounded-lg border border-zinc-800 overflow-hidden relative">
              <div className="relative aspect-[16/10] w-full">
                <canvas
                  ref={canvasRef}
                  className="w-full h-full block"
                  aria-label="Live phosphor harmonic drone oscilloscope preview"
                />
                <div className="scanlines pointer-events-none absolute inset-0 opacity-60" />

                {/* Subtle recessed bezel telemetry labels */}
                <div className="pointer-events-none absolute top-2.5 left-3 right-3 flex items-center justify-between text-[10px] font-mono text-amber-400/80 tabular-nums">
                  <span>HARMONIC SCOPE</span>
                  <span>+1 OCT SHIMMER</span>
                </div>
                <div className="pointer-events-none absolute bottom-2 left-3 right-3 flex items-center justify-between text-[10px] font-mono text-zinc-400 tabular-nums">
                  <span>OSC 1+2 · +7 ST</span>
                  <span>VCF 24dB LADDER</span>
                </div>
              </div>
            </div>

            {/* Calibration Progress Strip */}
            <div className="space-y-2 font-mono">
              <div className="flex items-center justify-between text-[11px]">
                <span className="text-zinc-300">{CALIBRATION_STAGES[stageIndex]}</span>
                <span className="text-amber-400 font-semibold tabular-nums">
                  {calibrationPct}%
                </span>
              </div>
              <div className="h-1.5 w-full rounded-full bg-zinc-900 overflow-hidden border border-zinc-800/80">
                <svg
                  viewBox="0 0 100 4"
                  preserveAspectRatio="none"
                  className="w-full h-full block"
                  aria-hidden="true"
                >
                  <rect
                    x="0"
                    y="0"
                    width={calibrationPct}
                    height="4"
                    fill="#fbbf24"
                  />
                </svg>
              </div>
              <div className="flex items-center justify-between text-[10px] text-zinc-500">
                <span>32 Factory Presets · User Bank</span>
                <span>MIDI Learn · CC &amp; PC Export</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
