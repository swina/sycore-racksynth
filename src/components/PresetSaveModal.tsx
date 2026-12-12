import React, { useEffect, useState } from 'react';
import { LedTheme, PatchCategory, SynthParameters, SynthPatch } from '../types/synth';
import { PATCH_CATEGORIES } from '../data/synthPresets';
import { RotateCcw, Save, X } from 'lucide-react';

interface PresetSaveModalProps {
  isOpen: boolean;
  onClose: () => void;
  theme: LedTheme;
  currentPatch: SynthPatch;
  params: SynthParameters;
  mode: 'create' | 'edit';
  onSaveNew: (meta: {
    name: string;
    category: PatchCategory;
    author: string;
    description: string;
  }) => void;
  onOverwrite: (meta: {
    id: string;
    name: string;
    category: PatchCategory;
    author: string;
    description: string;
  }) => void;
  onRestoreFactory?: (patchId: string) => void;
}

export const PresetSaveModal: React.FC<PresetSaveModalProps> = ({
  isOpen,
  onClose,
  theme,
  currentPatch,
  params,
  mode,
  onSaveNew,
  onOverwrite,
  onRestoreFactory,
}) => {
  const [name, setName] = useState('');
  const [category, setCategory] = useState<PatchCategory>('DRONE');
  const [author, setAuthor] = useState('USER');
  const [description, setDescription] = useState('');

  useEffect(() => {
    if (!isOpen) return;
    setName(currentPatch.name);
    setCategory(currentPatch.category);
    setAuthor(currentPatch.author || 'USER');
    setDescription(currentPatch.description || '');
  }, [isOpen, mode, currentPatch]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  const trimmedName = name.trim().toUpperCase();
  const canSubmit = trimmedName.length > 0;

  const themeAccent = {
    amber: {
      text: 'text-amber-400',
      activeBtn: 'bg-amber-500 text-black hover:bg-amber-400',
      activeCat: 'bg-amber-500/20 text-amber-300 border-amber-500/50',
    },
    cyan: {
      text: 'text-sky-400',
      activeBtn: 'bg-sky-500 text-black hover:bg-sky-400',
      activeCat: 'bg-sky-500/20 text-sky-300 border-sky-500/50',
    },
    green: {
      text: 'text-emerald-400',
      activeBtn: 'bg-emerald-500 text-black hover:bg-emerald-400',
      activeCat: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/50',
    },
  }[theme];

  const handleSubmitNew = (e: React.FormEvent) => {
    e.preventDefault();
    if (!canSubmit) return;
    onSaveNew({
      name: trimmedName.slice(0, 24),
      category,
      author: (author.trim() || 'USER').toUpperCase().slice(0, 16),
      description: description.trim().slice(0, 140) || 'Custom atmospheric preset.',
    });
    onClose();
  };

  const handleSubmitOverwrite = () => {
    if (!canSubmit) return;
    onOverwrite({
      id: currentPatch.id,
      name: trimmedName.slice(0, 24),
      category,
      author: (author.trim() || (currentPatch.isUser ? 'USER' : 'FACTORY')).toUpperCase().slice(0, 16),
      description: description.trim().slice(0, 140) || 'Custom atmospheric preset.',
    });
    onClose();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs">
      <form
        onSubmit={handleSubmitNew}
        className="w-full max-w-lg rounded-xl bg-[#0c0e12] border border-zinc-700/80 shadow-2xl overflow-hidden font-mono text-xs"
      >
        {/* Header */}
        <div className="flex items-center justify-between px-5 py-3.5 border-b border-zinc-800 bg-[#090b0e]">
          <div className="flex items-center gap-2.5">
            <Save className={`w-4 h-4 ${themeAccent.text}`} />
            <div>
              <h2 className="text-sm font-bold tracking-wider text-zinc-100">
                {mode === 'edit'
                  ? `EDIT / OVERWRITE SLOT ${currentPatch.number}`
                  : `SAVE PRESET (SLOT ${currentPatch.number})`}
              </h2>
              <p className="text-[10px] text-zinc-400">
                Overwrite slot {currentPatch.number} directly or store as a new User Bank preset.
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded text-zinc-400 hover:text-white hover:bg-zinc-800 transition-colors"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Form Body */}
        <div className="p-5 space-y-4">
          {/* Patch Name */}
          <div className="space-y-1.5">
            <label className="block text-[10px] font-bold tracking-wider text-zinc-400">
              PRESET NAME
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              maxLength={24}
              placeholder="e.g. CATHEDRAL SUB DRONE"
              autoFocus
              className="w-full px-3 py-2 rounded bg-[#07090c] border border-zinc-700 text-zinc-100 text-sm uppercase tracking-wider focus:outline-none focus:border-zinc-400"
            />
          </div>

          {/* Category Selector */}
          <div className="space-y-1.5">
            <label className="block text-[10px] font-bold tracking-wider text-zinc-400">
              CATEGORY
            </label>
            <div className="grid grid-cols-3 sm:grid-cols-6 gap-1.5">
              {PATCH_CATEGORIES.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setCategory(cat)}
                  className={`py-1.5 rounded border text-[10px] font-semibold transition-colors whitespace-nowrap ${
                    category === cat
                      ? themeAccent.activeCat
                      : 'bg-[#090b0f] border-zinc-800 text-zinc-400 hover:text-zinc-200 hover:border-zinc-700'
                  }`}
                >
                  {cat}
                </button>
              ))}
            </div>
          </div>

          {/* Author & Notes */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div className="space-y-1.5">
              <label className="block text-[10px] font-bold tracking-wider text-zinc-400">
                AUTHOR
              </label>
              <input
                type="text"
                value={author}
                onChange={(e) => setAuthor(e.target.value)}
                maxLength={16}
                placeholder="USER"
                className="w-full px-3 py-2 rounded bg-[#07090c] border border-zinc-700 text-zinc-200 text-xs uppercase focus:outline-none focus:border-zinc-400"
              />
            </div>

            <div className="sm:col-span-2 space-y-1.5">
              <label className="block text-[10px] font-bold tracking-wider text-zinc-400">
                SONIC NOTES
              </label>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                maxLength={140}
                placeholder="Describe texture, interval, or mood..."
                className="w-full px-3 py-2 rounded bg-[#07090c] border border-zinc-700 text-zinc-200 text-xs focus:outline-none focus:border-zinc-400"
              />
            </div>
          </div>

          {/* Captured Engine Snapshot Summary (unboxed clean metadata) */}
          <div className="pt-2 border-t border-zinc-800/80 text-[10px] text-zinc-400 flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="text-zinc-500">SNAPSHOT:</span>
            <span className="text-zinc-200">
              {params.osc1Wave.toUpperCase()} + {params.osc2Wave.toUpperCase()} ({params.osc2Interval >= 0 ? `+${params.osc2Interval}` : params.osc2Interval}st)
            </span>
            <span aria-hidden="true">·</span>
            <span>{params.switch1 ? '12dB' : '24dB'} {params.filterType.toUpperCase()}</span>
            <span aria-hidden="true">·</span>
            <span>ATK {params.attack.toFixed(2)}s / REL {params.decay.toFixed(1)}s</span>
            <span aria-hidden="true">·</span>
            <span>NOISE {Math.round(params.noiseLevel)}%</span>
            <span aria-hidden="true">·</span>
            <span>SHIMMER {Math.round(params.shimmer)}%</span>
          </div>
        </div>

        {/* Footer Actions */}
        <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-3 border-t border-zinc-800 bg-[#090b0e]">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="px-3.5 py-1.5 rounded bg-zinc-900 border border-zinc-800 hover:bg-zinc-800 text-zinc-300 text-xs transition-colors"
            >
              Cancel
            </button>
            {!currentPatch.isUser && currentPatch.isFactoryModified && onRestoreFactory && (
              <button
                type="button"
                onClick={() => {
                  onRestoreFactory(currentPatch.id);
                  onClose();
                }}
                className="flex items-center gap-1.5 px-3 py-1.5 rounded bg-zinc-900 border border-zinc-800 hover:border-amber-500/50 hover:text-amber-300 text-zinc-400 text-xs transition-colors"
                title="Restore Original Factory Preset"
              >
                <RotateCcw className="w-3 h-3" />
                <span>Restore Factory</span>
              </button>
            )}
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={!canSubmit}
              onClick={handleSubmitOverwrite}
              className="px-3.5 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 disabled:opacity-40 text-zinc-100 font-semibold text-xs transition-colors"
            >
              Overwrite {currentPatch.number}
            </button>
            <button
              type="submit"
              disabled={!canSubmit}
              className={`px-4 py-1.5 rounded font-bold text-xs disabled:opacity-40 transition-colors ${themeAccent.activeBtn}`}
            >
              Save as New Preset
            </button>
          </div>
        </div>
      </form>
    </div>
  );
};
