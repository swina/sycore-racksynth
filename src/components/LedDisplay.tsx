import React, { useEffect, useRef, useState } from 'react';
import { ActiveParamInfo, EncoderPage, LedTheme, PartIndex, SynthParameters, SynthPatch } from '../types/synth';
import { synthAudio } from '../audio/synthEngine';
import { Activity, BarChart2, Radio } from 'lucide-react';

interface LedDisplayProps {
  currentPatch: SynthPatch;
  isDirty: boolean;
  params: SynthParameters;
  encoderPage: EncoderPage;
  activeParam: ActiveParamInfo | null;
  theme: LedTheme;
  onThemeChange: (theme: LedTheme) => void;
  voiceCount: number;
  activePart?: PartIndex;
  partMidiChannel?: number;
  midiChannel?: number;
  lastMidiEvent?: string | null;
  isMidiConnected?: boolean;
  onOpenMidiSettings?: () => void;
}

const FILTER_LABELS: Record<SynthParameters['filterType'], string> = {
  lowpass: 'LPF',
  bandpass: 'BPF',
  highpass: 'HPF',
};

export const LedDisplay: React.FC<LedDisplayProps> = ({
  currentPatch,
  isDirty,
  params,
  encoderPage,
  activeParam,
  theme,
  onThemeChange,
  voiceCount,
  activePart = 0,
  partMidiChannel = 1,
  midiChannel = 0,
  lastMidiEvent,
  isMidiConnected = false,
  onOpenMidiSettings,
}) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [displayMode, setDisplayMode] = useState<'wave' | 'fft'>('wave');
  const [vuLevel, setVuLevel] = useState<number>(0);

  // Setup live audio visualizer
  useEffect(() => {
    let animId: number;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const isNative = synthAudio.getBackendMode() === 'native';
    const analyser = synthAudio.getAnalyser();
    const bufferLength = analyser ? analyser.frequencyBinCount : 256;
    const timeData = new Uint8Array(bufferLength);
    const freqData = new Uint8Array(bufferLength);

    const render = () => {
      animId = requestAnimationFrame(render);
      const width = canvas.width;
      const height = canvas.height;

      // Dark background with phosphor persistence
      ctx.fillStyle = 'rgba(6, 8, 10, 0.45)';
      ctx.fillRect(0, 0, width, height);

      let strokeColor = '#f59e0b';
      let glowColor = 'rgba(245, 158, 11, 0.4)';
      let gridColor = 'rgba(245, 158, 11, 0.08)';

      if (theme === 'cyan') {
        strokeColor = '#38bdf8';
        glowColor = 'rgba(56, 189, 248, 0.4)';
        gridColor = 'rgba(56, 189, 248, 0.08)';
      } else if (theme === 'green') {
        strokeColor = '#22c55e';
        glowColor = 'rgba(34, 197, 94, 0.4)';
        gridColor = 'rgba(34, 197, 94, 0.08)';
      }

      // Subtle phosphor matrix grid
      ctx.lineWidth = 1;
      ctx.strokeStyle = gridColor;
      const gridStep = 20;
      for (let x = 0; x < width; x += gridStep) {
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, height);
        ctx.stroke();
      }
      for (let y = 0; y < height; y += gridStep) {
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(width, y);
        ctx.stroke();
      }

      // Center zero-line
      ctx.strokeStyle = glowColor;
      ctx.beginPath();
      ctx.moveTo(0, height / 2);
      ctx.lineTo(width, height / 2);
      ctx.stroke();

      if (isNative) {
        const snap = synthAudio.getNativeTelemetry();
        const wave = snap.waveform;
        setVuLevel(snap.vuLevel);

        if (displayMode === 'wave' && wave.length > 0) {
          ctx.beginPath();
          ctx.lineWidth = 2.0;
          ctx.strokeStyle = strokeColor;
          ctx.shadowBlur = 8;
          ctx.shadowColor = strokeColor;

          const sliceWidth = width / wave.length;
          let x = 0;
          for (let i = 0; i < wave.length; i++) {
            const y = height / 2 - wave[i] * (height * 0.44);
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
            x += sliceWidth;
          }
          ctx.stroke();
          ctx.shadowBlur = 0;
        } else if (wave.length > 0) {
          const barCount = 36;
          const barWidth = width / barCount - 2;
          const N = wave.length;
          for (let b = 0; b < barCount; b++) {
            const k = b + 1;
            let re = 0;
            let im = 0;
            const omega = (2 * Math.PI * k) / N;
            for (let n = 0; n < N; n += 2) {
              const angle = omega * n;
              re += wave[n] * Math.cos(angle);
              im -= wave[n] * Math.sin(angle);
            }
            const mag = Math.min(1, Math.sqrt(re * re + im * im) / (N * 0.14));
            const barHeight = mag * (height - 10);

            ctx.fillStyle = strokeColor;
            ctx.shadowBlur = 6;
            ctx.shadowColor = glowColor;
            ctx.fillRect(b * (barWidth + 2) + 2, height - barHeight - 2, barWidth, barHeight);
          }
          ctx.shadowBlur = 0;
        }
      } else if (analyser && synthAudio.isAudioActive()) {
        if (displayMode === 'wave') {
          analyser.getByteTimeDomainData(timeData);

          let sumSquares = 0;
          for (let i = 0; i < timeData.length; i++) {
            const val = (timeData[i] - 128) / 128;
            sumSquares += val * val;
          }
          const rms = Math.sqrt(sumSquares / timeData.length);
          setVuLevel(Math.min(1, rms * 3.5));

          ctx.beginPath();
          ctx.lineWidth = 2.0;
          ctx.strokeStyle = strokeColor;
          ctx.shadowBlur = 8;
          ctx.shadowColor = strokeColor;

          const sliceWidth = width / bufferLength;
          let x = 0;

          for (let i = 0; i < bufferLength; i++) {
            const v = timeData[i] / 128.0;
            const y = (v * height) / 2;
            if (i === 0) ctx.moveTo(x, y);
            else ctx.lineTo(x, y);
            x += sliceWidth;
          }

          ctx.stroke();
          ctx.shadowBlur = 0;
        } else {
          analyser.getByteFrequencyData(freqData);

          let maxF = 0;
          for (let i = 0; i < 64; i++) {
            if (freqData[i] > maxF) maxF = freqData[i];
          }
          setVuLevel(maxF / 255);

          const barCount = 36;
          const barWidth = width / barCount - 2;

          for (let i = 0; i < barCount; i++) {
            const dataIndex = Math.floor((i / barCount) * (freqData.length * 0.6));
            const barHeight = ((freqData[dataIndex] || 0) / 255) * (height - 10);

            ctx.fillStyle = strokeColor;
            ctx.shadowBlur = 6;
            ctx.shadowColor = glowColor;
            ctx.fillRect(i * (barWidth + 2) + 2, height - barHeight - 2, barWidth, barHeight);
          }
          ctx.shadowBlur = 0;
        }
      } else {
        setVuLevel(0.04);
        ctx.beginPath();
        ctx.lineWidth = 1.5;
        ctx.strokeStyle = strokeColor;
        ctx.shadowBlur = 5;
        ctx.shadowColor = glowColor;

        const time = Date.now() * 0.002;
        for (let x = 0; x < width; x += 3) {
          const y = height / 2 + Math.sin(x * 0.035 + time) * 5 * Math.cos(time * 0.4);
          if (x === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
        ctx.shadowBlur = 0;
      }
    };

    render();
    return () => cancelAnimationFrame(animId);
  }, [theme, displayMode]);

  const themeClasses = {
    amber: {
      text: 'text-amber-400',
      border: 'border-amber-500/30',
      glow: 'shadow-[0_0_15px_rgba(245,158,11,0.15)]',
      barFill: 'bg-amber-400 shadow-[0_0_8px_#f59e0b]',
      barEmpty: 'bg-amber-950/40',
      activeBtn: 'text-amber-300 border-amber-500/40 bg-amber-500/10',
    },
    cyan: {
      text: 'text-sky-400',
      border: 'border-sky-500/30',
      glow: 'shadow-[0_0_15px_rgba(56,189,248,0.15)]',
      barFill: 'bg-sky-400 shadow-[0_0_8px_#38bdf8]',
      barEmpty: 'bg-sky-950/40',
      activeBtn: 'text-sky-300 border-sky-500/40 bg-sky-500/10',
    },
    green: {
      text: 'text-emerald-400',
      border: 'border-emerald-500/30',
      glow: 'shadow-[0_0_15px_rgba(34,197,94,0.15)]',
      barFill: 'bg-emerald-400 shadow-[0_0_8px_#22c55e]',
      barEmpty: 'bg-emerald-950/40',
      activeBtn: 'text-emerald-300 border-emerald-500/40 bg-emerald-500/10',
    },
  }[theme];

  const vuSegments = 8;
  const activeVuSegments = Math.round(vuLevel * vuSegments);

  const intervalLabel =
    params.osc2Interval === 0
      ? 'UNI'
      : `${params.osc2Interval > 0 ? '+' : ''}${Math.round(params.osc2Interval)}st`;

  return (
    <div
      className={`relative w-full rounded-md border ${themeClasses.border} ${themeClasses.glow} bg-[#040608] led-screen-bezel p-3 flex flex-col justify-between overflow-hidden`}
      style={{ minHeight: '196px' }}
    >
      {/* Phosphor Scanlines Glass Reflection */}
      <div className="absolute inset-0 pointer-events-none scanlines z-20 opacity-40" />
      <div className="absolute inset-0 pointer-events-none bg-gradient-to-tr from-transparent via-white/[0.02] to-transparent z-20" />

      {/* TOP HEADER: Patch identity & voice summary */}
      <div className="relative z-30 flex flex-wrap items-center justify-between gap-2 border-b border-white/10 pb-2 mb-2 font-mono text-xs">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="font-bold text-xs tracking-wider text-zinc-300 border-r border-white/15 pr-2 whitespace-nowrap tabular-nums">
            P{activePart + 1} ·{' '}
            {partMidiChannel < 0
              ? 'OFF'
              : partMidiChannel === 0
              ? 'OMNI'
              : `CH${String(partMidiChannel).padStart(2, '0')}`}
          </span>
          <span className={`font-bold text-sm tracking-wider tabular-nums ${themeClasses.text}`}>
            {currentPatch.number}
          </span>
          <span className="font-bold tracking-wider text-zinc-100 text-sm truncate">
            {currentPatch.name}
            {isDirty ? '*' : ''}
          </span>
          <span className="text-[10px] text-zinc-400 hidden sm:inline whitespace-nowrap">
            {currentPatch.category} · {currentPatch.isUser ? 'USER' : 'FACTORY'}
          </span>
        </div>

        {/* Right side: Voice engine readout & Theme selector */}
        <div className="flex items-center gap-3 text-[10px] text-zinc-400">
          <span className="hidden md:inline whitespace-nowrap">
            {!params.switch1 ? '24dB' : '12dB'} {FILTER_LABELS[params.filterType]}
          </span>
          <span className="hidden md:inline text-white/20" aria-hidden="true">·</span>
          <span className={`font-semibold whitespace-nowrap ${themeClasses.text}`}>
            {!params.switch2 ? 'POLY PAD' : 'DRONE LATCH'}
          </span>
          <span className="text-white/20" aria-hidden="true">·</span>
          <span className="whitespace-nowrap">
            PAGE {encoderPage}: {encoderPage === 'A' ? 'CORE' : 'TEXTURE'}
          </span>

          {/* Theme selector */}
          <div className="flex items-center gap-1 pl-1">
            {(['amber', 'cyan', 'green'] as LedTheme[]).map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => onThemeChange(t)}
                className={`w-3 h-3 rounded-full transition-transform ${
                  theme === t ? 'scale-125 ring-1 ring-white' : 'opacity-40 hover:opacity-80'
                }`}
                style={{
                  backgroundColor: t === 'amber' ? '#f59e0b' : t === 'cyan' ? '#38bdf8' : '#22c55e',
                }}
                title={`Switch LED theme to ${t}`}
              />
            ))}
          </div>
        </div>
      </div>

      {/* CENTER STAGE: Parameter HUD & Real-time Oscilloscope */}
      <div className="relative z-30 grid grid-cols-1 md:grid-cols-12 gap-3 flex-1 items-center">
        {/* LEFT / HUD: Active Parameter Real-Time Feedback or Voice Matrix Summary */}
        <div className="md:col-span-5 flex flex-col justify-center pr-2 font-mono border-r border-white/10">
          {activeParam ? (
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-[10px] text-zinc-400">
                <span>PARAMETER EDIT</span>
                <span className={`font-bold tabular-nums ${themeClasses.text}`}>
                  {Math.round(activeParam.rawPercent)}%
                </span>
              </div>

              <div className="flex items-baseline justify-between gap-2">
                <span className={`text-sm font-bold tracking-wider truncate ${themeClasses.text}`}>
                  {activeParam.label}
                </span>
                <span className="text-xl font-bold text-white tracking-wide tabular-nums shrink-0">
                  {activeParam.valueStr}
                </span>
              </div>

              {/* Segmented LED Bar Graph */}
              <div className="grid grid-cols-20 gap-0.5 w-full pt-1">
                {Array.from({ length: 20 }).map((_, i) => {
                  const percentVal = (i + 1) * 5;
                  const isFilled = percentVal <= activeParam.rawPercent;
                  return (
                    <div
                      key={i}
                      className={`h-3 rounded-xs transition-colors duration-75 ${
                        isFilled ? themeClasses.barFill : themeClasses.barEmpty
                      }`}
                    />
                  );
                })}
              </div>

              <div className="flex justify-between text-[9px] text-zinc-500 pt-0.5">
                <span>MIN</span>
                <span>50%</span>
                <span>MAX</span>
              </div>
            </div>
          ) : (
            <div className="space-y-2 text-[10px]">
              <div className="flex items-center justify-between text-zinc-400">
                <span>VOICE ARCHITECTURE</span>
                <span className={`font-bold ${themeClasses.text}`}>
                  {params.osc1Wave.toUpperCase()} + {params.osc2Wave.toUpperCase()} ({intervalLabel})
                </span>
              </div>

              <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-[10px] text-zinc-400 tabular-nums">
                <div className="flex justify-between">
                  <span>NOISE TEX</span>
                  <span className="text-zinc-200">{Math.round(params.noiseLevel)}%</span>
                </div>
                <div className="flex justify-between">
                  <span>SHIMMER</span>
                  <span className="text-zinc-200">{Math.round(params.shimmer)}%</span>
                </div>
                <div className="flex justify-between">
                  <span>DRIFT</span>
                  <span className="text-zinc-200">{Math.round(params.drift)}%</span>
                </div>
                <div className="flex justify-between">
                  <span>TAIL SIZE</span>
                  <span className="text-zinc-200">
                    {params.spaceDecay >= 95 ? 'INF' : `${Math.round(params.spaceDecay)}%`}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span>LFO TARGET</span>
                  <span className={themeClasses.text}>{params.lfoTarget.toUpperCase()}</span>
                </div>
                <div className="flex justify-between">
                  <span>SWELL / REL</span>
                  <span className="text-zinc-200">
                    {params.attack.toFixed(1)}s / {params.decay.toFixed(1)}s
                  </span>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* RIGHT: Real-time Oscilloscope & Spectrum Canvas */}
        <div className="md:col-span-7 relative h-28 flex flex-col justify-center">
          <canvas
            ref={canvasRef}
            width={380}
            height={110}
            className="w-full h-full rounded border border-white/5"
          />

          {/* Mode Switch Overlay Buttons */}
          <div className="absolute top-1 right-1 flex items-center gap-1 z-30">
            <button
              type="button"
              onClick={() => setDisplayMode('wave')}
              className={`px-1.5 py-0.5 text-[9px] font-mono rounded border flex items-center gap-1 ${
                displayMode === 'wave'
                  ? `${themeClasses.activeBtn} font-bold`
                  : 'border-transparent text-zinc-500 hover:text-zinc-300'
              }`}
            >
              <Activity className="w-2.5 h-2.5" />
              <span>OSC</span>
            </button>
            <button
              type="button"
              onClick={() => setDisplayMode('fft')}
              className={`px-1.5 py-0.5 text-[9px] font-mono rounded border flex items-center gap-1 ${
                displayMode === 'fft'
                  ? `${themeClasses.activeBtn} font-bold`
                  : 'border-transparent text-zinc-500 hover:text-zinc-300'
              }`}
            >
              <BarChart2 className="w-2.5 h-2.5" />
              <span>FFT</span>
            </button>
          </div>
        </div>
      </div>

      {/* BOTTOM FOOTER: Voices, MIDI telemetry, VU meter */}
      <div className="relative z-30 flex items-center justify-between border-t border-white/10 pt-1.5 mt-2 font-mono text-[10px] text-zinc-400">
        <div className="flex items-center gap-4">
          <div className="flex items-center gap-1.5">
            <span>VOICES:</span>
            <span className={`font-semibold tabular-nums ${themeClasses.text}`}>{voiceCount}/16</span>
          </div>

          <button
            type="button"
            onClick={onOpenMidiSettings}
            className="flex items-center gap-1.5 hover:text-white transition-colors cursor-pointer"
            title="Open MIDI settings"
          >
            <Radio className={`w-3 h-3 ${isMidiConnected ? themeClasses.text : 'text-zinc-500'}`} />
            <span>MIDI:</span>
            <span className={`font-semibold ${isMidiConnected ? 'text-zinc-100' : 'text-zinc-400'}`}>
              {midiChannel === 0 ? 'OMNI' : `CH ${String(midiChannel).padStart(2, '0')}`}
            </span>
          </button>

          {lastMidiEvent && (
            <span className="hidden sm:inline text-[9px] text-zinc-300 truncate max-w-[210px]">
              RX: <strong className={themeClasses.text}>{lastMidiEvent}</strong>
            </span>
          )}
        </div>

        {/* Hardware VU Meter */}
        <div className="flex items-center gap-2">
          <span className="text-[9px] tracking-wider text-zinc-500">OUT VU</span>
          <div className="flex items-center gap-0.5">
            {Array.from({ length: vuSegments }).map((_, i) => {
              const isLit = i <= activeVuSegments;
              let segColor = 'bg-emerald-500 shadow-[0_0_4px_#10b981]';
              if (i >= 5) segColor = 'bg-amber-400 shadow-[0_0_4px_#f59e0b]';
              if (i >= 7) segColor = 'bg-red-500 shadow-[0_0_4px_#ef4444]';

              return (
                <div
                  key={i}
                  className={`w-1.5 h-3 rounded-xs transition-colors duration-75 ${
                    isLit ? segColor : 'bg-zinc-800/80'
                  }`}
                />
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
};
