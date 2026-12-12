import React from 'react';
import {
  LedTheme,
  PartIndex,
  PartMixSettings,
  SynthPartState,
  SynthPatch,
} from '../types/synth';
import { Layers, Sliders, VolumeX } from 'lucide-react';
import { MidiCcMap } from '../services/midiService';

interface PartMixerPanelProps {
  parts: SynthPartState[];
  activePart: PartIndex;
  partVoiceCounts: [number, number, number, number];
  patches: SynthPatch[];
  ccMap: MidiCcMap;
  theme: LedTheme;
  onSelectActivePart: (part: PartIndex) => void;
  onSelectPatchForPart: (part: PartIndex, patch: SynthPatch) => void;
  onUpdatePartMix: (part: PartIndex, patch: Partial<PartMixSettings>) => void;
  onTogglePartLatch: (part: PartIndex) => void;
  onSilencePart: (part: PartIndex) => void;
  onQuickRouting: (mode: 'split1to4' | 'layerCh1') => void;
  onPanicAll: () => void;
}

export function formatMidiChannelShort(ch: number): string {
  if (ch < 0) return 'OFF';
  if (ch === 0) return 'OMNI';
  return `CH ${String(ch).padStart(2, '0')}`;
}

export const PartMixerPanel: React.FC<PartMixerPanelProps> = ({
  parts,
  activePart,
  partVoiceCounts,
  patches,
  ccMap,
  theme,
  onSelectActivePart,
  onSelectPatchForPart,
  onUpdatePartMix,
  onTogglePartLatch,
  onSilencePart,
  onQuickRouting,
  onPanicAll,
}) => {
  const accent = {
    amber: {
      activeCard: 'border-amber-500/50 bg-[#0d0f14]',
      text: 'text-amber-400',
      slider: 'accent-amber-400',
      activeBtn: 'bg-amber-500/20 text-amber-300 border-amber-500/50',
    },
    cyan: {
      activeCard: 'border-sky-500/50 bg-[#0d0f14]',
      text: 'text-sky-400',
      slider: 'accent-sky-400',
      activeBtn: 'bg-sky-500/20 text-sky-300 border-sky-500/50',
    },
    green: {
      activeCard: 'border-emerald-500/50 bg-[#0d0f14]',
      text: 'text-emerald-400',
      slider: 'accent-emerald-400',
      activeBtn: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/50',
    },
  }[theme];

  const anySolo = parts.some((p) => p.mix.solo);

  return (
    <div className="mt-3 p-3.5 rounded-lg bg-[#080a0e] border border-zinc-800/90 font-mono text-[10px] space-y-3">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 border-b border-zinc-800/80">
        <div className="flex items-center gap-2">
          <Layers className={`w-3.5 h-3.5 ${accent.text}`} />
          <span className="font-bold text-zinc-200 tracking-wider">
            4-PART MULTITIMBRAL MIXER
          </span>
          <span className="text-zinc-500 hidden sm:inline">
            · 16-Voice Shared Pool · Master Space &amp; Shimmer Bus
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => onQuickRouting('split1to4')}
            className="px-2 py-1 rounded bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-zinc-300 hover:text-white font-semibold transition-colors whitespace-nowrap"
            title="Assign Parts 1–4 to MIDI Channels 1, 2, 3, and 4"
          >
            MULTI CH 1–4
          </button>
          <button
            type="button"
            onClick={() => onQuickRouting('layerCh1')}
            className="px-2 py-1 rounded bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-zinc-300 hover:text-white font-semibold transition-colors whitespace-nowrap"
            title="Stack all 4 Parts onto MIDI Channel 1 for layered drones and pads"
          >
            LAYER ALL CH 1
          </button>
          <button
            type="button"
            onClick={onPanicAll}
            className="px-2 py-1 rounded bg-red-950/40 hover:bg-red-900/50 border border-red-900/60 text-red-300 font-semibold transition-colors whitespace-nowrap"
            title="Release all voices across all 4 parts"
          >
            SILENCE ALL
          </button>
        </div>
      </div>

      {/* 4 Channel Strips */}
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-2.5">
        {parts.map((part) => {
          const isSelected = part.index === activePart;
          const voices = partVoiceCounts[part.index];
          const isSilencedBySolo = anySolo && !part.mix.solo;
          const isMutedVisual = part.mix.mute || isSilencedBySolo;
          const panLabel =
            part.mix.pan === 0
              ? 'C'
              : part.mix.pan < 0
              ? `L${Math.abs(Math.round(part.mix.pan))}`
              : `R${Math.round(part.mix.pan)}`;

          return (
            <div
              key={part.index}
              className={`rounded-lg border p-2.5 space-y-2.5 transition-colors ${
                isSelected ? accent.activeCard : 'border-zinc-800/80 bg-[#0b0d11]'
              } ${isMutedVisual ? 'opacity-70' : ''}`}
            >
              {/* Strip Header */}
              <div className="flex items-center justify-between gap-1.5">
                <button
                  type="button"
                  onClick={() => onSelectActivePart(part.index)}
                  className="flex items-center gap-1.5 text-left min-w-0 group cursor-pointer"
                  title={`Edit Part ${part.index + 1} on main faceplate`}
                >
                  <span
                    className={`font-bold tracking-wider ${
                      isSelected ? accent.text : 'text-zinc-200 group-hover:text-white'
                    }`}
                  >
                    PART {part.index + 1}
                  </span>
                  <span className="text-zinc-500 tabular-nums">
                    · {voices}v
                  </span>
                </button>

                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={() => onSelectActivePart(part.index)}
                    className={`px-1.5 py-0.5 rounded border text-[9px] font-bold transition-colors ${
                      isSelected
                        ? accent.activeBtn
                        : 'border-zinc-800 bg-zinc-900 text-zinc-400 hover:text-zinc-200'
                    }`}
                  >
                    <Sliders className="w-2.5 h-2.5 inline mr-0.5" />
                    {isSelected ? 'EDITING' : 'EDIT'}
                  </button>
                </div>
              </div>

              {/* Preset & MIDI Channel Selectors */}
              <div className="space-y-1.5">
                <select
                  value={part.patch.id}
                  onChange={(e) => {
                    const found = patches.find((p) => p.id === e.target.value);
                    if (found) onSelectPatchForPart(part.index, found);
                  }}
                  className="w-full px-2 py-1 rounded bg-[#07080b] border border-zinc-800 text-zinc-200 text-[10px] font-semibold focus:outline-none focus:border-zinc-600 truncate"
                  title={`Preset loaded in Part ${part.index + 1}`}
                >
                  {patches.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.number} · {p.name}
                    </option>
                  ))}
                </select>

                <div className="flex items-center justify-between gap-2">
                  <span className="text-zinc-500">MIDI RX</span>
                  <select
                    value={part.mix.midiChannel}
                    onChange={(e) =>
                      onUpdatePartMix(part.index, { midiChannel: Number(e.target.value) })
                    }
                    className="px-2 py-0.5 rounded bg-[#07080b] border border-zinc-800 text-zinc-200 text-[10px] font-bold tabular-nums focus:outline-none focus:border-zinc-600"
                    title={`MIDI receive channel for Part ${part.index + 1}`}
                  >
                    <option value={-1}>OFF</option>
                    <option value={0}>OMNI</option>
                    {Array.from({ length: 16 }).map((_, chIdx) => (
                      <option key={chIdx + 1} value={chIdx + 1}>
                        CH {String(chIdx + 1).padStart(2, '0')}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* Mix Sliders: Volume, Pan, Space Send */}
              <div className="space-y-1.5 pt-1 border-t border-zinc-800/70">
                <div
                  className="flex items-center gap-2"
                  title={
                    ccMap.partVolume >= 0
                      ? `Part Level · MIDI CC#${ccMap.partVolume} on ${formatMidiChannelShort(part.mix.midiChannel)}`
                      : 'Part Level'
                  }
                >
                  <span className="w-10 text-zinc-500">
                    LEVEL
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={100}
                    value={part.mix.volume}
                    onChange={(e) =>
                      onUpdatePartMix(part.index, { volume: Number(e.target.value) })
                    }
                    className={`flex-1 h-1 bg-zinc-800 rounded cursor-pointer ${accent.slider}`}
                  />
                  <span className="w-8 text-right text-zinc-300 tabular-nums">
                    {Math.round(part.mix.volume)}%
                  </span>
                </div>

                <div
                  className="flex items-center gap-2"
                  title={
                    ccMap.partPan >= 0
                      ? `Stereo Pan · MIDI CC#${ccMap.partPan} on ${formatMidiChannelShort(part.mix.midiChannel)} (Double-click to center)`
                      : 'Stereo Pan (Double-click to center)'
                  }
                >
                  <span className="w-10 text-zinc-500">PAN</span>
                  <input
                    type="range"
                    min={-100}
                    max={100}
                    value={part.mix.pan}
                    onDoubleClick={() => onUpdatePartMix(part.index, { pan: 0 })}
                    onChange={(e) =>
                      onUpdatePartMix(part.index, { pan: Number(e.target.value) })
                    }
                    className={`flex-1 h-1 bg-zinc-800 rounded cursor-pointer ${accent.slider}`}
                  />
                  <span className="w-8 text-right text-zinc-300 tabular-nums">{panLabel}</span>
                </div>

                <div
                  className="flex items-center gap-2"
                  title={
                    ccMap.partSpaceSend >= 0
                      ? `Master Space Bus Send · MIDI CC#${ccMap.partSpaceSend} on ${formatMidiChannelShort(part.mix.midiChannel)}`
                      : 'Send level into shared Master Space & Shimmer bus'
                  }
                >
                  <span className="w-10 text-zinc-500">SPACE</span>
                  <input
                    type="range"
                    min={0}
                    max={100}
                    value={part.mix.spaceSend}
                    onChange={(e) =>
                      onUpdatePartMix(part.index, { spaceSend: Number(e.target.value) })
                    }
                    className={`flex-1 h-1 bg-zinc-800 rounded cursor-pointer ${accent.slider}`}
                  />
                  <span className="w-8 text-right text-zinc-300 tabular-nums">
                    {Math.round(part.mix.spaceSend)}%
                  </span>
                </div>

                <div className="flex items-center justify-between text-[8px] text-zinc-600 pt-0.5 tabular-nums">
                  <span>VOL {ccMap.partVolume >= 0 ? `CC${ccMap.partVolume}` : 'OFF'}</span>
                  <span>PAN {ccMap.partPan >= 0 ? `CC${ccMap.partPan}` : 'OFF'}</span>
                  <span>SPC {ccMap.partSpaceSend >= 0 ? `CC${ccMap.partSpaceSend}` : 'OFF'}</span>
                </div>
              </div>

              {/* Mute / Solo / Latch / Silence Row */}
              <div className="flex items-center justify-between gap-1 pt-1.5 border-t border-zinc-800/70">
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => onUpdatePartMix(part.index, { mute: !part.mix.mute })}
                    className={`px-2 py-0.5 rounded border text-[9px] font-bold transition-colors ${
                      part.mix.mute
                        ? 'bg-red-500/20 border-red-500/60 text-red-300'
                        : 'bg-zinc-900 border-zinc-800 text-zinc-400 hover:text-zinc-200'
                    }`}
                    title="Mute Part"
                  >
                    M
                  </button>
                  <button
                    type="button"
                    onClick={() => onUpdatePartMix(part.index, { solo: !part.mix.solo })}
                    className={`px-2 py-0.5 rounded border text-[9px] font-bold transition-colors ${
                      part.mix.solo
                        ? 'bg-amber-500/25 border-amber-400 text-amber-200'
                        : 'bg-zinc-900 border-zinc-800 text-zinc-400 hover:text-zinc-200'
                    }`}
                    title="Solo Part"
                  >
                    S
                  </button>
                  <button
                    type="button"
                    onClick={() => onTogglePartLatch(part.index)}
                    className={`px-2 py-0.5 rounded border text-[9px] font-bold transition-colors ${
                      part.params.switch2
                        ? accent.activeBtn
                        : 'bg-zinc-900 border-zinc-800 text-zinc-400 hover:text-zinc-200'
                    }`}
                    title="Toggle Drone Latch mode for this Part"
                  >
                    LATCH
                  </button>
                </div>

                {voices > 0 && (
                  <button
                    type="button"
                    onClick={() => onSilencePart(part.index)}
                    className="flex items-center gap-1 px-1.5 py-0.5 rounded bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-zinc-400 hover:text-white text-[9px]"
                    title={`Release all notes on Part ${part.index + 1}`}
                  >
                    <VolumeX className="w-2.5 h-2.5" />
                    <span>CLR</span>
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
