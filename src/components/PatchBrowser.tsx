import React, { useEffect, useRef, useState } from 'react';
import { SynthPatch, LedTheme } from '../types/synth';
import { PATCH_CATEGORIES } from '../data/synthPresets';
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  Folder,
  Pencil,
  RefreshCw,
  RotateCcw,
  Save,
  Shuffle,
  Trash2,
  Upload,
} from 'lucide-react';

interface PatchBrowserProps {
  patches: SynthPatch[];
  currentPatch: SynthPatch;
  isDirty: boolean;
  theme: LedTheme;
  onSelectPatch: (patch: SynthPatch) => void;
  onOpenSaveModal: (mode: 'create' | 'edit') => void;
  onDuplicatePatch: (patch: SynthPatch) => void;
  onDeletePatch: (patchId: string) => void;
  onRestoreFactoryPatch: (patchId: string) => void;
  onExportUserBank: () => void;
  onExportPresetCsv: () => void;
  onImportBankFile: (file: File) => void;
  onRandomize: () => void;
  onInit: () => void;
}

export const PatchBrowser: React.FC<PatchBrowserProps> = ({
  patches,
  currentPatch,
  isDirty,
  theme,
  onSelectPatch,
  onOpenSaveModal,
  onDuplicatePatch,
  onDeletePatch,
  onRestoreFactoryPatch,
  onExportUserBank,
  onExportPresetCsv,
  onImportBankFile,
  onRandomize,
  onInit,
}) => {
  const [isOpen, setIsOpen] = useState(false);
  const [filterCategory, setFilterCategory] = useState<string>('ALL');
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setIsOpen(false);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen]);

  const currentIndex = patches.findIndex((p) => p.id === currentPatch.id);

  const handlePrev = () => {
    const safeIdx = currentIndex >= 0 ? currentIndex : 0;
    const prevIdx = (safeIdx - 1 + patches.length) % patches.length;
    onSelectPatch(patches[prevIdx]);
  };

  const handleNext = () => {
    const safeIdx = currentIndex >= 0 ? currentIndex : 0;
    const nextIdx = (safeIdx + 1) % patches.length;
    onSelectPatch(patches[nextIdx]);
  };

  const categories = ['ALL', 'USER', ...PATCH_CATEGORIES];
  const userCount = patches.filter((p) => p.isUser).length;

  const filteredPatches =
    filterCategory === 'ALL'
      ? patches
      : filterCategory === 'USER'
      ? patches.filter((p) => p.isUser)
      : patches.filter((p) => p.category === filterCategory);

  const themeAccent = {
    amber: {
      border: 'border-amber-500/40 text-amber-400',
      saveActive: 'border-amber-500/60 bg-amber-500/15 text-amber-300 hover:bg-amber-500/25',
    },
    cyan: {
      border: 'border-sky-500/40 text-sky-400',
      saveActive: 'border-sky-500/60 bg-sky-500/15 text-sky-300 hover:bg-sky-500/25',
    },
    green: {
      border: 'border-emerald-500/40 text-emerald-400',
      saveActive: 'border-emerald-500/60 bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25',
    },
  }[theme];

  return (
    <div className="relative flex items-center gap-1.5">
      {/* Stepper Buttons (PREV / NEXT) */}
      <div className="flex items-center rounded bg-[#101216] border border-zinc-800 p-0.5 shadow-sm">
        <button
          type="button"
          onClick={handlePrev}
          title="Previous Patch"
          className="p-1.5 rounded hover:bg-zinc-800 text-zinc-300 hover:text-white transition-colors"
        >
          <ChevronLeft className="w-3.5 h-3.5" />
        </button>
        <div className="w-px h-4 bg-zinc-800" />
        <button
          type="button"
          onClick={handleNext}
          title="Next Patch"
          className="p-1.5 rounded hover:bg-zinc-800 text-zinc-300 hover:text-white transition-colors"
        >
          <ChevronRight className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Browse Library Modal Trigger */}
      <button
        type="button"
        onClick={() => {
          setIsOpen(!isOpen);
          setConfirmDeleteId(null);
        }}
        className="flex items-center gap-1.5 px-2.5 py-1.5 rounded bg-[#101216] border border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white text-xs font-mono transition-all whitespace-nowrap shrink-0"
        title="Open Preset Bank Archive"
      >
        <Folder className="w-3.5 h-3.5" />
        <span>BANK ({patches.length})</span>
      </button>

      {/* Save / Create New Preset Button */}
      <button
        type="button"
        onClick={() => onOpenSaveModal('create')}
        className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded border text-xs font-mono transition-all whitespace-nowrap shrink-0 ${
          isDirty
            ? themeAccent.saveActive
            : 'bg-[#101216] border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white'
        }`}
        title="Save Current Sound as New Preset"
      >
        <Save className="w-3.5 h-3.5" />
        <span>{isDirty ? 'SAVE*' : 'SAVE'}</span>
      </button>

      {/* Randomize Synth / Texture Seed */}
      <button
        type="button"
        onClick={onRandomize}
        className="p-1.5 rounded bg-[#101216] border border-zinc-800 hover:border-zinc-700 text-zinc-400 hover:text-zinc-200 transition-colors"
        title="Generate Analog / Berlin School / Texture Seed"
      >
        <Shuffle className="w-3.5 h-3.5" />
      </button>

      {/* Init Patch */}
      <button
        type="button"
        onClick={onInit}
        className="p-1.5 rounded bg-[#101216] border border-zinc-800 hover:border-zinc-700 text-zinc-400 hover:text-zinc-200 transition-colors"
        title="Initialize Clean Analog Patch"
      >
        <RefreshCw className="w-3.5 h-3.5" />
      </button>

      {/* Hidden File Input for JSON Bank Import */}
      <input
        ref={fileInputRef}
        type="file"
        accept="application/json,.json"
        className="hidden"
        onChange={(e) => {
          const file = e.target.files?.[0];
          if (file) {
            onImportBankFile(file);
            e.target.value = '';
          }
        }}
      />

      {/* Patch Library Centered Modal */}
      {isOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Preset Bank Archive"
          className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/75 backdrop-blur-xs"
          onClick={() => setIsOpen(false)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-xl max-h-[82vh] flex flex-col rounded-xl bg-[#0e1116] border border-zinc-700/80 shadow-2xl p-4 font-mono"
          >
            <div className="flex items-center justify-between border-b border-zinc-800 pb-2.5 mb-2.5 shrink-0">
              <div className="flex items-center gap-2 text-xs">
                <span className="font-bold tracking-wider text-zinc-100">PRESET ARCHIVE</span>
                <span className="text-[10px] text-zinc-500">
                  {patches.length - userCount} Factory · {userCount} User
                </span>
              </div>
              <button
                type="button"
                onClick={() => setIsOpen(false)}
                className="text-[10px] text-zinc-400 hover:text-zinc-200 cursor-pointer"
              >
                Close
              </button>
            </div>

            {/* Category filter tabs */}
            <div className="flex flex-wrap items-center gap-1 pb-2.5 mb-2.5 border-b border-zinc-800/60 text-[10px] shrink-0">
              {categories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setFilterCategory(cat)}
                  className={`px-2 py-1 rounded transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                    filterCategory === cat
                      ? 'bg-zinc-800 text-white font-bold'
                      : 'text-zinc-500 hover:text-zinc-300'
                  }`}
                >
                  {cat}
                </button>
              ))}
            </div>

            {/* Patch List */}
            <div className="flex-1 min-h-0 overflow-y-auto space-y-1 pr-1">
              {filteredPatches.length === 0 ? (
                <div className="py-6 text-center text-[11px] text-zinc-500">
                  No presets in this category yet. Click Save to store your first custom patch.
                </div>
              ) : (
                filteredPatches.map((patch) => {
                  const isSelected = patch.id === currentPatch.id;
                  const isConfirmingDelete = confirmDeleteId === patch.id;

                  return (
                    <div
                      key={patch.id}
                      className={`w-full rounded flex items-center justify-between gap-2 p-2 transition-all border ${
                        isSelected
                          ? `bg-zinc-800/80 ${themeAccent.border}`
                          : 'bg-[#12151b] hover:bg-[#161a22] border-transparent'
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => {
                          onSelectPatch(patch);
                          setIsOpen(false);
                        }}
                        className="flex-1 text-left min-w-0"
                      >
                        <div className="flex items-center justify-between gap-2 text-xs">
                          <span className="font-bold text-zinc-100 truncate">
                            {patch.number} {patch.name}
                          </span>
                          <span className="text-[10px] text-zinc-400 shrink-0">
                            {patch.category} ·{' '}
                            {patch.isUser
                              ? 'USER'
                              : patch.isFactoryModified
                              ? 'FACTORY*'
                              : 'FACTORY'}
                          </span>
                        </div>
                        <p className="text-[10px] text-zinc-400 truncate mt-0.5">
                          {patch.description}
                        </p>
                      </button>

                      {/* Row Actions: Duplicate / Edit / Restore or Delete */}
                      <div className="flex items-center gap-1 shrink-0">
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onDuplicatePatch(patch);
                          }}
                          className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-zinc-800 transition-colors"
                          title="Duplicate into User Bank"
                        >
                          <Copy className="w-3 h-3" />
                        </button>

                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            onSelectPatch(patch);
                            setIsOpen(false);
                            onOpenSaveModal('edit');
                          }}
                          className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-zinc-800 transition-colors"
                          title={patch.isUser ? 'Rename / Edit User Preset' : 'Edit / Overwrite Factory Preset'}
                        >
                          <Pencil className="w-3 h-3" />
                        </button>

                        {!patch.isUser && patch.isFactoryModified && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onRestoreFactoryPatch(patch.id);
                            }}
                            className="p-1 rounded text-amber-400/80 hover:text-amber-300 hover:bg-zinc-800 transition-colors"
                            title="Restore Original Factory Preset"
                          >
                            <RotateCcw className="w-3 h-3" />
                          </button>
                        )}

                        {patch.isUser && (
                          <>
                            {isConfirmingDelete ? (
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onDeletePatch(patch.id);
                                  setConfirmDeleteId(null);
                                }}
                                className="px-1.5 py-0.5 rounded bg-red-600 hover:bg-red-500 text-white text-[9px] font-bold"
                                title="Confirm Delete"
                              >
                                DEL?
                              </button>
                            ) : (
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  setConfirmDeleteId(patch.id);
                                }}
                                className="p-1 rounded text-zinc-500 hover:text-red-400 hover:bg-zinc-800 transition-colors"
                                title="Delete User Preset"
                              >
                                <Trash2 className="w-3 h-3" />
                              </button>
                            )}
                          </>
                        )}
                      </div>
                    </div>
                  );
                })
              )}
            </div>

            {/* Footer: Create / Import / Export Bank */}
            <div className="flex items-center justify-between gap-2 border-t border-zinc-800 pt-2.5 mt-2.5 text-[10px]">
              <button
                type="button"
                onClick={() => {
                  setIsOpen(false);
                  onOpenSaveModal('create');
                }}
                className="flex items-center gap-1.5 px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 font-semibold transition-colors"
              >
                <Save className="w-3 h-3" />
                <span>Save Current</span>
              </button>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => fileInputRef.current?.click()}
                  className="flex items-center gap-1 px-2 py-1 rounded bg-[#14171f] border border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white transition-colors"
                  title="Import Preset Bank JSON"
                >
                  <Upload className="w-3 h-3" />
                  <span>Import</span>
                </button>
                <button
                  type="button"
                  onClick={onExportPresetCsv}
                  className="flex items-center gap-1 px-2 py-1 rounded bg-[#14171f] border border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white transition-colors"
                  title="Export Preset List CSV (Name, Category, Factory/User, Bank, PC)"
                >
                  <Download className="w-3 h-3" />
                  <span>CSV</span>
                </button>
                <button
                  type="button"
                  onClick={onExportUserBank}
                  className="flex items-center gap-1 px-2 py-1 rounded bg-[#14171f] border border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white transition-colors"
                  title="Export All Presets as JSON (Name, Category, Factory/User, Bank, PC + Parameters)"
                >
                  <Download className="w-3 h-3" />
                  <span>JSON</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
