import React from 'react';
import { LedTheme, ModDestination, ModMatrix, ModSource } from '../types/synth';
import { DEFAULT_MOD_MATRIX, MOD_DESTINATION_OPTIONS } from '../data/synthPresets';
import { RotateCcw, SlidersHorizontal } from 'lucide-react';

interface ModMatrixPanelProps {
  modMatrix: ModMatrix;
  theme: LedTheme;
  onUpdateSlot: (source: ModSource, dest: ModDestination, amount: number) => void;
  onResetMatrix: () => void;
}

const SOURCE_ROWS: {
  source: ModSource;
  label: string;
  spec: string;
}[] = [
  { source: 'pitchWheel', label: 'PITCH WHEEL', spec: 'BIPOLAR · -1..+1' },
  { source: 'modWheel', label: 'MOD WHEEL', spec: 'MIDI CC 01 · 0..+1' },
  { source: 'lfo', label: 'LFO', spec: 'SINE · -1..+1' },
  { source: 'adsr', label: 'ADSR ENV', spec: 'PER-VOICE · 0..+1' },
];

export const ModMatrixPanel: React.FC<ModMatrixPanelProps> = ({
  modMatrix,
  theme,
  onUpdateSlot,
  onResetMatrix,
}) => {
  const accentText = {
    amber: 'text-amber-400',
    cyan: 'text-sky-400',
    green: 'text-emerald-400',
  }[theme];

  const accentSlider = {
    amber: 'accent-amber-400',
    cyan: 'accent-sky-400',
    green: 'accent-emerald-400',
  }[theme];

  const activeBarColor = {
    amber: 'bg-amber-400',
    cyan: 'bg-sky-400',
    green: 'bg-emerald-400',
  }[theme];

  const isDefault =
    modMatrix.pitchWheel.dest === DEFAULT_MOD_MATRIX.pitchWheel.dest &&
    modMatrix.pitchWheel.amount === DEFAULT_MOD_MATRIX.pitchWheel.amount &&
    modMatrix.modWheel.dest === DEFAULT_MOD_MATRIX.modWheel.dest &&
    modMatrix.modWheel.amount === DEFAULT_MOD_MATRIX.modWheel.amount &&
    modMatrix.lfo.dest === DEFAULT_MOD_MATRIX.lfo.dest &&
    modMatrix.lfo.amount === DEFAULT_MOD_MATRIX.lfo.amount &&
    modMatrix.adsr.dest === DEFAULT_MOD_MATRIX.adsr.dest &&
    modMatrix.adsr.amount === DEFAULT_MOD_MATRIX.adsr.amount;

  return (
    <div className="mt-3 rounded-lg bg-[#090b0f] border border-zinc-800/90 p-3 font-mono text-[11px] shadow-inner">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5 mb-2.5 border-b border-zinc-800/80">
        <div className="flex items-center gap-2">
          <SlidersHorizontal className={`w-3.5 h-3.5 ${accentText}`} />
          <span className="font-bold tracking-wider text-zinc-200">
            MODULATION MATRIX
          </span>
          <span className="text-[10px] text-zinc-500 hidden sm:inline">
            SOURCE &gt; DESTINATION · BIPOLAR DEPTH (-100% TO +100%)
          </span>
        </div>

        <button
          type="button"
          onClick={onResetMatrix}
          disabled={isDefault}
          className="flex items-center gap-1 px-2 py-0.5 rounded bg-[#12151b] hover:bg-zinc-800 disabled:opacity-35 text-zinc-300 border border-zinc-800 text-[10px] transition-colors"
          title="Restore default Modulation Matrix routing"
        >
          <RotateCcw className="w-3 h-3" />
          <span>RESET MATRIX</span>
        </button>
      </div>

      {/* 4 Modulation Rows */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-2">
        {SOURCE_ROWS.map((row) => {
          const slot = modMatrix[row.source];
          const isActive = slot.dest !== 'none' && slot.amount !== 0;
          const pct = Math.round(slot.amount);

          return (
            <div
              key={row.source}
              className="flex flex-wrap sm:flex-nowrap items-center justify-between gap-2.5 px-2.5 py-2 rounded bg-[#0d1016] border border-zinc-800/80"
            >
              {/* Source Label */}
              <div className="w-28 shrink-0">
                <div className="flex items-center gap-1.5">
                  <span
                    className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                      isActive ? activeBarColor : 'bg-zinc-700'
                    }`}
                  />
                  <span className="font-bold text-zinc-200 text-[10px] tracking-wider">
                    {row.label}
                  </span>
                </div>
                <div className="text-[8px] text-zinc-500 pl-3">{row.spec}</div>
              </div>

              {/* Arrow + Destination Select */}
              <div className="flex items-center gap-1.5 shrink-0">
                <span className="text-zinc-600 text-[10px]">&gt;</span>
                <select
                  value={slot.dest}
                  onChange={(e) =>
                    onUpdateSlot(row.source, e.target.value as ModDestination, slot.amount)
                  }
                  className="bg-[#07080b] border border-zinc-700/80 hover:border-zinc-600 rounded px-2 py-1 text-[10px] font-semibold text-zinc-200 focus:outline-none focus:border-zinc-500 w-32"
                  aria-label={`${row.label} destination`}
                >
                  {MOD_DESTINATION_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Bipolar Amount Slider + Readout */}
              <div className="flex items-center gap-2 flex-1 min-w-[130px]">
                <input
                  type="range"
                  min={-100}
                  max={100}
                  step={1}
                  value={pct}
                  disabled={slot.dest === 'none'}
                  onChange={(e) =>
                    onUpdateSlot(row.source, slot.dest, Number(e.target.value))
                  }
                  onDoubleClick={() => onUpdateSlot(row.source, slot.dest, 0)}
                  className={`flex-1 h-1.5 bg-zinc-800 rounded cursor-pointer disabled:opacity-30 ${accentSlider}`}
                  title="Bipolar modulation depth (-100% to +100%). Double-click to zero."
                />
                <button
                  type="button"
                  onClick={() => onUpdateSlot(row.source, slot.dest, 0)}
                  disabled={slot.dest === 'none' || pct === 0}
                  className={`w-11 text-right text-[10px] font-bold tabular-nums transition-colors disabled:cursor-default ${
                    isActive ? accentText : 'text-zinc-500'
                  }`}
                  title="Click to reset depth to 0%"
                >
                  {pct > 0 ? `+${pct}%` : `${pct}%`}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
