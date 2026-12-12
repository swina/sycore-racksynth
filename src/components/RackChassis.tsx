import React, { useState, useEffect, useMemo, useRef } from 'react';
import {
  ActiveParamInfo,
  createDefaultPartMix,
  EncoderKey,
  EncoderPage,
  FilterType,
  LedTheme,
  LfoTarget,
  ModDestination,
  ModMatrix,
  ModSource,
  OscWaveform,
  PartIndex,
  PartMixSettings,
  PatchCategory,
  SynthParameters,
  SynthPartState,
  SynthPatch,
} from '../types/synth';
import {
  DEFAULT_INIT_PARAMS,
  DEFAULT_MOD_MATRIX,
  ENCODER_CONFIGS,
  PAGE_A_ENCODERS,
  PAGE_B_ENCODERS,
} from '../data/synthPresets';
import {
  exportPresetListCsv,
  exportPresetListJson,
  loadAllPatches,
  loadFactoryPatches,
  paramsEqual,
  parseImportedPresetsJson,
  restoreFactoryPatch,
  saveFactoryOverride,
  saveUserPresets,
} from '../services/presetStorage';
import { synthAudio } from '../audio/synthEngine';
import { EncoderKnob } from './EncoderKnob';
import { ToggleSwitch } from './ToggleSwitch';
import { LedDisplay } from './LedDisplay';
import { PatchBrowser } from './PatchBrowser';
import { PresetSaveModal } from './PresetSaveModal';
import { KeyboardController } from './KeyboardController';
import { MidiSettingsModal } from './MidiSettingsModal';
import { ModMatrixPanel } from './ModMatrixPanel';
import { formatMidiChannelShort, PartMixerPanel } from './PartMixerPanel';
import {
  midiService,
  MidiCcMap,
  MidiEventLog,
  MidiLearningTarget,
} from '../services/midiService';
import { NativeAudioInfo, saveTextFileExport } from '../native/tauriBridge';
import { Disc, Layers, Power, Radio, SlidersHorizontal, Target, Volume2 } from 'lucide-react';

const WAVE_OPTIONS: { value: OscWaveform; label: string }[] = [
  { value: 'saw', label: 'SAW' },
  { value: 'tri', label: 'TRI' },
  { value: 'sine', label: 'SIN' },
  { value: 'pulse', label: 'PLS' },
];

const FILTER_OPTIONS: { value: FilterType; label: string }[] = [
  { value: 'lowpass', label: 'LPF' },
  { value: 'bandpass', label: 'BPF' },
  { value: 'highpass', label: 'HPF' },
];

const LFO_TARGET_OPTIONS: { value: LfoTarget; label: string }[] = [
  { value: 'cutoff', label: 'CUT' },
  { value: 'pitch', label: 'PIT' },
  { value: 'amp', label: 'AMP' },
  { value: 'mix', label: 'MIX' },
];

function cloneParams(p: SynthParameters): SynthParameters {
  return {
    ...p,
    modMatrix: {
      pitchWheel: { ...p.modMatrix.pitchWheel },
      modWheel: { ...p.modMatrix.modWheel },
      lfo: { ...p.modMatrix.lfo },
      adsr: { ...p.modMatrix.adsr },
    },
  };
}

function buildInitialParts(allPatches: SynthPatch[]): SynthPartState[] {
  const preferredIds = ['f-11', 'f-13', 'f-15', 'f-01'];
  return ([0, 1, 2, 3] as PartIndex[]).map((index) => {
    const patch =
      allPatches.find((p) => p.id === preferredIds[index]) ||
      allPatches[index] ||
      allPatches[0];
    return {
      index,
      patch,
      params: cloneParams(patch.params),
      mix: createDefaultPartMix(index),
    };
  });
}

interface RackChassisProps {
  onOpenSystemInfo?: () => void;
}

export const RackChassis: React.FC<RackChassisProps> = ({ onOpenSystemInfo }) => {
  // Patches & 4-Part Multitimbral State
  const [patches, setPatches] = useState<SynthPatch[]>(() => loadAllPatches());
  const [parts, setParts] = useState<SynthPartState[]>(() => buildInitialParts(loadAllPatches()));
  const [activePart, setActivePart] = useState<PartIndex>(0);
  const [partVoiceCounts, setPartVoiceCounts] = useState<[number, number, number, number]>([0, 0, 0, 0]);

  const activePartRef = useRef<PartIndex>(activePart);
  activePartRef.current = activePart;
  const partsRef = useRef<SynthPartState[]>(parts);
  partsRef.current = parts;

  const activePartState = parts[activePart];
  const currentPatch = activePartState.patch;
  const params = activePartState.params;

  // Hardware UI States
  const [encoderPage, setEncoderPage] = useState<EncoderPage>('A');
  const [theme, setTheme] = useState<LedTheme>('amber');
  const [activeParam, setActiveParam] = useState<ActiveParamInfo | null>(null);
  const [activeEncoderKey, setActiveEncoderKey] = useState<EncoderKey | null>(null);
  const [voiceCount, setVoiceCount] = useState<number>(0);
  const [isPowerOn, setIsPowerOn] = useState<boolean>(true);
  const [masterVolume, setMasterVolume] = useState<number>(85);
  const [clearTimer, setClearTimer] = useState<number | null>(null);

  // Preset Creator Modal State
  const [saveModalMode, setSaveModalMode] = useState<'create' | 'edit' | null>(null);

  // Drawers & Direct Faceplate MIDI Learn States
  const [isPartMixerOpen, setIsPartMixerOpen] = useState<boolean>(false);
  const [isModMatrixOpen, setIsModMatrixOpen] = useState<boolean>(false);
  const [isFaceplateMidiLearn, setIsFaceplateMidiLearn] = useState<boolean>(false);
  const [midiCcMap, setMidiCcMap] = useState<MidiCcMap>(() => midiService.getCcMap());
  const [midiLearningTarget, setMidiLearningTarget] = useState<MidiLearningTarget | null>(() =>
    midiService.getLearningTarget()
  );

  // MIDI Controller States
  const [isMidiModalOpen, setIsMidiModalOpen] = useState<boolean>(false);
  const [isMidiConnected, setIsMidiConnected] = useState<boolean>(false);
  const [midiChannel, setMidiChannel] = useState<number>(midiService.getSelectedChannel());
  const [lastMidiEventStr, setLastMidiEventStr] = useState<string | null>(null);
  const [isMidiBlink, setIsMidiBlink] = useState<boolean>(false);
  const [nativeAudioInfo, setNativeAudioInfo] = useState<NativeAudioInfo | null>(
    synthAudio.getNativeInfo()
  );

  const isDirty = useMemo(() => !paramsEqual(params, currentPatch.params), [params, currentPatch]);

  const showHudMessage = (label: string, valueStr: string, rawPercent = 100) => {
    setActiveParam({
      key: 'voice',
      label,
      valueStr,
      rawPercent,
      unit: '',
      timestamp: Date.now(),
    });
    if (clearTimer) clearTimeout(clearTimer);
    const timer = window.setTimeout(() => {
      setActiveParam(null);
      setActiveEncoderKey(null);
    }, 2800);
    setClearTimer(timer);
  };

  // Sync initial 4-part state to SynthAudio & MidiService on mount
  useEffect(() => {
    synthAudio.init();
    synthAudio.setActivePart(0);
    parts.forEach((p) => {
      synthAudio.updateParameters(p.params, p.index);
      synthAudio.updatePartMix(p.index, p.mix);
    });
    midiService.setPartChannels([
      parts[0].mix.midiChannel,
      parts[1].mix.midiChannel,
      parts[2].mix.midiChannel,
      parts[3].mix.midiChannel,
    ]);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Live voice count polling across all 4 parts (handles external multi-channel MIDI & native cpal)
  useEffect(() => {
    const timer = window.setInterval(() => {
      const counts = synthAudio.getPartVoiceCounts();
      const total = synthAudio.getTotalActiveVoiceCount();
      setPartVoiceCounts((prev) =>
        prev[0] === counts[0] &&
        prev[1] === counts[1] &&
        prev[2] === counts[2] &&
        prev[3] === counts[3]
          ? prev
          : counts
      );
      setVoiceCount((prev) => (prev === total ? prev : total));
    }, 120);
    return () => window.clearInterval(timer);
  }, []);

  // Subscribe to Native Audio & MIDI Services
  useEffect(() => {
    const unsubAudioInfo = synthAudio.onNativeInfoChange((info) => {
      setNativeAudioInfo(info);
    });

    midiService.init().then((success) => {
      setIsMidiConnected(success && midiService.getDevices().length > 0);
    });

    const unsubDevice = midiService.onDeviceChange((devs) => {
      setIsMidiConnected(devs.length > 0);
    });

    const unsubParam = midiService.onParamChange((key, val, targetPart) => {
      handleParamChange(key, val, targetPart);
    });

    const unsubPartMix = midiService.onPartMixChange((targetPart, mixPatch) => {
      if (!isPowerOn) return;
      handleUpdatePartMix(targetPart, mixPatch);
      if (mixPatch.volume !== undefined) {
        showHudMessage(`P${targetPart + 1} LEVEL`, `${Math.round(mixPatch.volume)}%`, mixPatch.volume);
      } else if (mixPatch.pan !== undefined) {
        const panStr =
          mixPatch.pan === 0
            ? 'CENTER'
            : mixPatch.pan < 0
            ? `L${Math.abs(Math.round(mixPatch.pan))}`
            : `R${Math.round(mixPatch.pan)}`;
        showHudMessage(`P${targetPart + 1} PAN`, panStr, (mixPatch.pan + 100) / 2);
      } else if (mixPatch.spaceSend !== undefined) {
        showHudMessage(
          `P${targetPart + 1} SPACE SEND`,
          `${Math.round(mixPatch.spaceSend)}%`,
          mixPatch.spaceSend
        );
      } else if (mixPatch.mute !== undefined) {
        showHudMessage(
          `P${targetPart + 1} MUTE`,
          mixPatch.mute ? 'MUTED' : 'ACTIVE',
          mixPatch.mute ? 0 : 100
        );
      }
    });

    const unsubSwitch = midiService.onSwitchChange((which, val, targetPart) => {
      if (which === 1) {
        handleSwitch1Change(val, targetPart);
      } else {
        handleSwitch2Change(val, targetPart);
      }
    });

    const unsubPatch = midiService.onPatchChange((pcNumber, mappedPatchId, targetPart) => {
      if (mappedPatchId) {
        const mapped = patches.find((p) => p.id === mappedPatchId);
        if (mapped) {
          handleSelectPatchForPart(targetPart, mapped);
          return;
        }
      }
      if (patches[pcNumber]) {
        handleSelectPatchForPart(targetPart, patches[pcNumber]);
      }
    });

    const unsubMapping = midiService.onMappingChange(() => {
      setMidiCcMap(midiService.getCcMap());
      setMidiLearningTarget(midiService.getLearningTarget());
    });

    let blinkTimeout: number | undefined;
    const unsubAct = midiService.onActivity((ev: MidiEventLog) => {
      setLastMidiEventStr(ev.description);
      setIsMidiBlink(true);
      if (blinkTimeout) clearTimeout(blinkTimeout);
      blinkTimeout = window.setTimeout(() => {
        setIsMidiBlink(false);
      }, 150);
    });

    return () => {
      unsubAudioInfo();
      unsubDevice();
      unsubParam();
      unsubPartMix();
      unsubSwitch();
      unsubPatch();
      unsubMapping();
      unsubAct();
      if (blinkTimeout) clearTimeout(blinkTimeout);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [patches, isPowerOn]);

  // Helper to update a single part's parameters & sync to audio engine
  const mutatePartParams = (
    targetPart: PartIndex,
    updater: (prev: SynthParameters) => SynthParameters
  ) => {
    setParts((prevParts) =>
      prevParts.map((part) => {
        if (part.index !== targetPart) return part;
        const nextParams = updater(part.params);
        synthAudio.updateParameters(nextParams, targetPart);
        return { ...part, params: nextParams };
      })
    );
  };

  // Switch active edited Part (1..4)
  const handleSelectActivePart = (partIdx: PartIndex) => {
    setActivePart(partIdx);
    synthAudio.setActivePart(partIdx);
    const target = parts[partIdx];
    showHudMessage(
      `PART ${partIdx + 1} · ${formatMidiChannelShort(target.mix.midiChannel)}`,
      target.patch.name,
      100
    );
  };

  // Update per-part Mix settings (MIDI channel, Volume, Pan, Space Send, Mute, Solo)
  const handleUpdatePartMix = (partIdx: PartIndex, patchMix: Partial<PartMixSettings>) => {
    setParts((prevParts) => {
      const nextParts = prevParts.map((part) => {
        if (part.index !== partIdx) return part;
        const nextMix: PartMixSettings = { ...part.mix, ...patchMix };
        synthAudio.updatePartMix(partIdx, nextMix);
        return { ...part, mix: nextMix };
      });
      if (patchMix.midiChannel !== undefined) {
        midiService.setPartChannels([
          nextParts[0].mix.midiChannel,
          nextParts[1].mix.midiChannel,
          nextParts[2].mix.midiChannel,
          nextParts[3].mix.midiChannel,
        ]);
      }
      return nextParts;
    });
  };

  // Quick Multitimbral MIDI Channel Routing Presets
  const handleQuickRouting = (mode: 'split1to4' | 'layerCh1') => {
    const channels: [number, number, number, number] =
      mode === 'split1to4' ? [1, 2, 3, 4] : [1, 1, 1, 1];
    setParts((prevParts) =>
      prevParts.map((part, idx) => {
        const nextMix: PartMixSettings = { ...part.mix, midiChannel: channels[idx] };
        synthAudio.updatePartMix(part.index, nextMix);
        return { ...part, mix: nextMix };
      })
    );
    midiService.setPartChannels(channels);
    showHudMessage(
      'MULTI ROUTING',
      mode === 'split1to4' ? 'CH 1 / 2 / 3 / 4' : '4-LAYER STACK CH1',
      100
    );
  };

  // Update Continuous Encoder Parameter
  const handleParamChange = (
    key: EncoderKey,
    value: number,
    targetPart: PartIndex = activePartRef.current
  ) => {
    if (!isPowerOn) return;

    mutatePartParams(targetPart, (prev) => {
      let next: SynthParameters = { ...prev, [key]: value };
      if (key === 'lfoDepth') {
        const sign = prev.modMatrix.lfo.amount < 0 ? -1 : 1;
        next = {
          ...next,
          modMatrix: {
            ...prev.modMatrix,
            lfo: { ...prev.modMatrix.lfo, amount: sign * Math.round(value) },
          },
        };
      }
      return next;
    });

    if (targetPart === activePartRef.current) {
      const config = ENCODER_CONFIGS.find((c) => c.key === key);
      if (config) {
        const rawPercent = Math.max(
          0,
          Math.min(100, ((value - config.min) / (config.max - config.min)) * 100)
        );
        setActiveParam({
          key,
          label: config.label,
          valueStr: config.formatValue(value),
          rawPercent,
          unit: config.unit,
          timestamp: Date.now(),
        });
        setActiveEncoderKey(key);

        if (clearTimer) clearTimeout(clearTimer);
        const timer = window.setTimeout(() => {
          setActiveParam(null);
          setActiveEncoderKey(null);
        }, 3500);
        setClearTimer(timer);
      }
    }
  };

  // Update Discrete Voice Architecture Selectors
  const updateVoiceSelector = <K extends 'osc1Wave' | 'osc2Wave' | 'filterType' | 'lfoTarget'>(
    key: K,
    value: SynthParameters[K],
    hudLabel: string,
    hudValue: string
  ) => {
    if (!isPowerOn) return;
    mutatePartParams(activePart, (prev) => {
      let next: SynthParameters = { ...prev, [key]: value };
      if (key === 'lfoTarget') {
        const mappedDest: ModDestination =
          value === 'mix' ? 'oscMix' : (value as ModDestination);
        next = {
          ...next,
          modMatrix: {
            ...prev.modMatrix,
            lfo: { ...prev.modMatrix.lfo, dest: mappedDest },
          },
        };
      }
      return next;
    });
    showHudMessage(hudLabel, hudValue, 100);
  };

  // Update Modulation Matrix Slot
  const handleUpdateModSlot = (source: ModSource, dest: ModDestination, amount: number) => {
    if (!isPowerOn) return;
    mutatePartParams(activePart, (prev) => {
      const nextMatrix: ModMatrix = {
        ...prev.modMatrix,
        [source]: { dest, amount },
      };
      const next: SynthParameters = { ...prev, modMatrix: nextMatrix };
      if (source === 'lfo') {
        next.lfoDepth = Math.abs(Math.round(amount));
        if (dest === 'cutoff' || dest === 'pitch' || dest === 'amp') {
          next.lfoTarget = dest;
        } else if (dest === 'oscMix') {
          next.lfoTarget = 'mix';
        }
      }
      return next;
    });
    const sourceLabel =
      source === 'pitchWheel'
        ? 'PITCH WHL'
        : source === 'modWheel'
        ? 'MOD WHL'
        : source.toUpperCase();
    const amtStr = amount > 0 ? `+${Math.round(amount)}%` : `${Math.round(amount)}%`;
    showHudMessage(`MOD ${sourceLabel}`, `${dest.toUpperCase()} ${amtStr}`, Math.abs(amount));
  };

  const handleResetModMatrix = () => {
    if (!isPowerOn) return;
    mutatePartParams(activePart, (prev) => ({
      ...prev,
      lfoTarget: 'cutoff',
      lfoDepth: Math.abs(DEFAULT_MOD_MATRIX.lfo.amount),
      modMatrix: {
        pitchWheel: { ...DEFAULT_MOD_MATRIX.pitchWheel },
        modWheel: { ...DEFAULT_MOD_MATRIX.modWheel },
        lfo: { ...DEFAULT_MOD_MATRIX.lfo },
        adsr: { ...DEFAULT_MOD_MATRIX.adsr },
      },
    }));
    showHudMessage('MOD MATRIX', `P${activePart + 1} RESET`, 50);
  };

  // Toggle Direct Faceplate MIDI Learn Mode
  const handleToggleFaceplateMidiLearn = () => {
    setIsFaceplateMidiLearn((prev) => {
      const next = !prev;
      if (!next) {
        midiService.cancelMidiLearn();
        showHudMessage('MIDI LEARN', 'EXITED', 0);
      } else {
        showHudMessage('MIDI LEARN', 'CLICK KNOB/SW', 100);
      }
      return next;
    });
  };

  const handleFaceplateLearnSelect = (target: MidiLearningTarget, label: string) => {
    if (midiLearningTarget === target) {
      midiService.cancelMidiLearn();
      showHudMessage('MIDI LEARN', 'CANCELLED', 0);
    } else {
      midiService.startMidiLearn(target);
      showHudMessage('LEARN WAIT CC', label, 100);
    }
  };

  // Switch 1 Toggle (Filter Slope: 24dB Ladder vs 12dB SVF)
  const handleSwitch1Change = (val: boolean, targetPart: PartIndex = activePartRef.current) => {
    if (!isPowerOn) return;
    mutatePartParams(targetPart, (prev) => ({ ...prev, switch1: val }));
    if (targetPart === activePartRef.current) {
      showHudMessage('VCF SLOPE', val ? '12dB SVF' : '24dB LADDER', val ? 100 : 50);
    }
  };

  // Switch 2 Toggle (Voice Mode: Poly Pad vs Drone Latch)
  const handleSwitch2Change = (val: boolean, targetPart: PartIndex = activePartRef.current) => {
    if (!isPowerOn) return;
    mutatePartParams(targetPart, (prev) => ({ ...prev, switch2: val }));
    if (targetPart === activePartRef.current) {
      showHudMessage('VOICE MODE', val ? 'DRONE LATCH' : 'POLY PAD', val ? 100 : 50);
    }
  };

  // Patch Select for any Part (preserves user's Latch toggle & silences non-held/released voices)
  const handleSelectPatchForPart = (targetPart: PartIndex, patch: SynthPatch) => {
    const keepLatch = partsRef.current[targetPart]?.params.switch2 ?? false;
    synthAudio.preparePresetChange(targetPart);
    const cloned: SynthParameters = {
      ...cloneParams(patch.params),
      switch2: keepLatch,
    };
    setParts((prevParts) =>
      prevParts.map((part) =>
        part.index === targetPart ? { ...part, patch, params: cloned } : part
      )
    );
    synthAudio.updateParameters(cloned, targetPart);
    showHudMessage(`P${targetPart + 1} · ${patch.number}`, patch.name, 100);
  };

  const handleSelectPatch = (patch: SynthPatch) => {
    handleSelectPatchForPart(activePart, patch);
  };

  // Save as New User Preset
  const handleSaveNewPreset = (meta: {
    name: string;
    category: PatchCategory;
    author: string;
    description: string;
  }) => {
    const existingUsers = patches.filter((p) => p.isUser);
    const newPreset: SynthPatch = {
      id: `u-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      number: `U${String(existingUsers.length + 1).padStart(2, '0')}`,
      name: meta.name,
      category: meta.category,
      author: meta.author,
      description: meta.description,
      isUser: true,
      createdAt: Date.now(),
      params: cloneParams(params),
    };
    const savedUsers = saveUserPresets([...existingUsers, newPreset]);
    const finalPatch = savedUsers[savedUsers.length - 1];
    setPatches([...loadFactoryPatches(), ...savedUsers]);
    setParts((prev) =>
      prev.map((part) => (part.index === activePart ? { ...part, patch: finalPatch } : part))
    );
    showHudMessage(`SAVED ${finalPatch.number}`, finalPatch.name, 100);
  };

  // Overwrite Existing Preset (supports both Factory slots 01–32 and User slots U01+)
  const handleOverwritePreset = (meta: {
    id: string;
    name: string;
    category: PatchCategory;
    author: string;
    description: string;
  }) => {
    const targetPatch = patches.find((p) => p.id === meta.id);
    const existingUsers = patches.filter((p) => p.isUser);

    if (targetPatch && !targetPatch.isUser) {
      const updatedFactory = saveFactoryOverride(meta.id, {
        name: meta.name,
        category: meta.category,
        author: meta.author,
        description: meta.description,
        params: cloneParams(params),
      });
      const updatedPatch = updatedFactory.find((p) => p.id === meta.id) || currentPatch;
      setPatches([...updatedFactory, ...existingUsers]);
      setParts((prev) =>
        prev.map((part) => (part.patch.id === meta.id ? { ...part, patch: updatedPatch } : part))
      );
      showHudMessage(`SAVED ${updatedPatch.number}`, updatedPatch.name, 100);
      return;
    }

    const updatedUsers = existingUsers.map((p) =>
      p.id === meta.id
        ? {
            ...p,
            name: meta.name,
            category: meta.category,
            author: meta.author,
            description: meta.description,
            params: cloneParams(params),
          }
        : p
    );
    const savedUsers = saveUserPresets(updatedUsers);
    const updatedPatch = savedUsers.find((p) => p.id === meta.id) || currentPatch;
    setPatches([...loadFactoryPatches(), ...savedUsers]);
    setParts((prev) =>
      prev.map((part) => (part.patch.id === meta.id ? { ...part, patch: updatedPatch } : part))
    );
    showHudMessage(`UPDATED ${updatedPatch.number}`, updatedPatch.name, 100);
  };

  // Restore Overwritten Factory Preset to Original Default
  const handleRestoreFactoryPatch = (patchId: string) => {
    const existingUsers = patches.filter((p) => p.isUser);
    const restoredFactory = restoreFactoryPatch(patchId);
    const restored = restoredFactory.find((p) => p.id === patchId);
    setPatches([...restoredFactory, ...existingUsers]);
    if (restored) {
      setParts((prev) =>
        prev.map((part) => {
          if (part.patch.id !== patchId) return part;
          const cloned = cloneParams(restored.params);
          synthAudio.updateParameters(cloned, part.index);
          return { ...part, patch: restored, params: cloned };
        })
      );
      showHudMessage(`RESTORED ${restored.number}`, restored.name, 100);
    }
  };

  // Duplicate Any Patch into User Bank
  const handleDuplicatePatch = (patch: SynthPatch) => {
    const existingUsers = patches.filter((p) => p.isUser);
    const copy: SynthPatch = {
      id: `u-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      number: `U${String(existingUsers.length + 1).padStart(2, '0')}`,
      name: `${patch.name.slice(0, 19)} COPY`,
      category: patch.category,
      author: 'USER',
      description: patch.description,
      isUser: true,
      createdAt: Date.now(),
      params: cloneParams(patch.params),
    };
    const savedUsers = saveUserPresets([...existingUsers, copy]);
    const created = savedUsers[savedUsers.length - 1];
    setPatches([...loadFactoryPatches(), ...savedUsers]);
    handleSelectPatchForPart(activePart, created);
    showHudMessage(`DUPLICATED ${created.number}`, created.name, 100);
  };

  // Delete User Preset
  const handleDeletePatch = (patchId: string) => {
    const remainingUsers = patches.filter((p) => p.isUser && p.id !== patchId);
    const savedUsers = saveUserPresets(remainingUsers);
    const allNext = [...loadFactoryPatches(), ...savedUsers];
    setPatches(allNext);
    setParts((prev) =>
      prev.map((part) => {
        if (part.patch.id !== patchId) return part;
        const fallback = allNext[0];
        const cloned = cloneParams(fallback.params);
        synthAudio.updateParameters(cloned, part.index);
        return { ...part, patch: fallback, params: cloned };
      })
    );
    showHudMessage('PRESET DELETED', 'USER BANK', 0);
  };

  // Export Complete Preset List & Parameters JSON
  const handleExportUserBank = () => {
    const json = exportPresetListJson(patches, midiService.getPcMap());
    void saveTextFileExport({
      defaultName: 'sycore-rs802-presets.json',
      content: json,
      mimeType: 'application/json',
      filterName: 'JSON Preset Bank',
      extension: 'json',
    })
      .then((saved) => {
        if (saved) showHudMessage('EXPORTED JSON', `${patches.length} PRESETS`, 100);
      })
      .catch(() => {
        showHudMessage('EXPORT ERROR', 'WRITE FAILED', 0);
      });
  };

  // Export Complete Preset List CSV
  const handleExportPresetCsv = () => {
    const csv = exportPresetListCsv(patches, midiService.getPcMap());
    void saveTextFileExport({
      defaultName: 'sycore-rs802-preset-list.csv',
      content: csv,
      mimeType: 'text/csv;charset=utf-8;',
      filterName: 'CSV Spreadsheet',
      extension: 'csv',
    })
      .then((saved) => {
        if (saved) showHudMessage('EXPORTED CSV', `${patches.length} PRESETS`, 100);
      })
      .catch(() => {
        showHudMessage('EXPORT ERROR', 'WRITE FAILED', 0);
      });
  };

  // Import Preset Bank JSON
  const handleImportBankFile = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      try {
        const imported = parseImportedPresetsJson(String(reader.result || ''));
        if (imported.length === 0) {
          showHudMessage('IMPORT FAILED', 'NO VALID PRESETS', 0);
          return;
        }
        const existingUsers = patches.filter((p) => p.isUser);
        const savedUsers = saveUserPresets([...existingUsers, ...imported]);
        setPatches([...loadFactoryPatches(), ...savedUsers]);
        const firstNew = savedUsers[savedUsers.length - imported.length];
        if (firstNew) {
          handleSelectPatchForPart(activePart, firstNew);
        }
        showHudMessage('IMPORTED BANK', `+${imported.length} PRESETS`, 100);
      } catch {
        showHudMessage('IMPORT ERROR', 'INVALID JSON', 0);
      }
    };
    reader.readAsText(file);
  };

  // Musical Drone / Texture / Pad Randomizer (for active Part)
  const handleRandomize = () => {
    if (!isPowerOn) return;
    const waves: OscWaveform[] = ['saw', 'tri', 'sine', 'pulse'];
    const filters: FilterType[] = ['lowpass', 'lowpass', 'bandpass', 'highpass'];
    const targets: LfoTarget[] = ['cutoff', 'cutoff', 'pitch', 'amp', 'mix'];
    const modWheelDests: ModDestination[] = ['cutoff', 'shimmer', 'resonance', 'lfoRate', 'drive', 'noiseLevel'];
    const adsrDests: ModDestination[] = ['cutoff', 'cutoff', 'resonance', 'detune', 'shimmer', 'noiseLevel'];
    const droneIntervals = [-12, -7, -5, 0, 0, 5, 7, 7, 12, 19];

    const pick = <T,>(arr: T[]): T => arr[Math.floor(Math.random() * arr.length)];
    const chosenFilter = pick(filters);
    const chosenLfoTarget = pick(targets);
    const chosenLfoDepth = Math.floor(20 + Math.random() * 55);

    const isBerlinSeed = Math.random() < 0.55;
    const berlinIntervals = [-12, 0, 0, 7, 12, 12];
    const randomized: SynthParameters = isBerlinSeed
      ? {
          detune: Math.floor(8 + Math.random() * 28),
          cutoff: Math.floor(320 + Math.random() * 2100),
          resonance: +(2.0 + Math.random() * 6.5).toFixed(1),
          attack: +(0.003 + Math.random() * 0.08).toFixed(3),
          decay: +(0.18 + Math.random() * 1.1).toFixed(2),
          drive: Math.floor(14 + Math.random() * 38),
          lfoRate: +(0.12 + Math.random() * 4.8).toFixed(2),
          reverbMix: Math.floor(24 + Math.random() * 44),
          oscMix: Math.floor(30 + Math.random() * 42),
          subLevel: Math.floor(25 + Math.random() * 60),
          noiseLevel: Math.floor(Math.random() * 16),
          osc2Interval: pick(berlinIntervals),
          drift: Math.floor(10 + Math.random() * 32),
          lfoDepth: Math.floor(10 + Math.random() * 42),
          shimmer: Math.random() > 0.65 ? Math.floor(10 + Math.random() * 36) : 0,
          spaceDecay: Math.floor(42 + Math.random() * 36),
          osc1Wave: pick(['saw', 'pulse', 'tri']),
          osc2Wave: pick(['saw', 'pulse', 'tri', 'sine']),
          filterType: Math.random() > 0.2 ? 'lowpass' : 'bandpass',
          lfoTarget: chosenLfoTarget,
          switch1: Math.random() > 0.6,
          switch2: params.switch2,
          modMatrix: {
            pitchWheel: { dest: 'pitch', amount: 100 },
            modWheel: { dest: 'cutoff', amount: Math.floor(45 + Math.random() * 30) },
            lfo: {
              dest: chosenLfoTarget === 'mix' ? 'oscMix' : chosenLfoTarget,
              amount: Math.floor(10 + Math.random() * 40),
            },
            adsr: { dest: 'cutoff', amount: Math.floor(48 + Math.random() * 42) },
          },
        }
      : {
          detune: Math.floor(20 + Math.random() * 60),
          cutoff:
            chosenFilter === 'highpass'
              ? Math.floor(180 + Math.random() * 900)
              : Math.floor(420 + Math.random() * 3400),
          resonance: +(1.2 + Math.random() * 6.5).toFixed(1),
          attack: +(0.6 + Math.random() * 4.2).toFixed(2),
          decay: +(3.0 + Math.random() * 7.5).toFixed(2),
          drive: Math.floor(Math.random() * 50),
          lfoRate: +(0.06 + Math.random() * 0.75).toFixed(2),
          reverbMix: Math.floor(55 + Math.random() * 40),
          oscMix: Math.floor(30 + Math.random() * 40),
          subLevel: chosenFilter === 'highpass' ? 10 : Math.floor(20 + Math.random() * 70),
          noiseLevel: Math.floor(5 + Math.random() * 55),
          osc2Interval: pick(droneIntervals),
          drift: Math.floor(20 + Math.random() * 65),
          lfoDepth: chosenLfoDepth,
          shimmer: Math.floor(10 + Math.random() * 80),
          spaceDecay: Math.floor(65 + Math.random() * 33),
          osc1Wave: pick(waves),
          osc2Wave: pick(waves),
          filterType: chosenFilter,
          lfoTarget: chosenLfoTarget,
          switch1: Math.random() > 0.45,
          switch2: params.switch2,
          modMatrix: {
            pitchWheel: { dest: 'pitch', amount: 100 },
            modWheel: { dest: pick(modWheelDests), amount: Math.floor(35 + Math.random() * 45) },
            lfo: {
              dest: chosenLfoTarget === 'mix' ? 'oscMix' : chosenLfoTarget,
              amount: chosenLfoDepth,
            },
            adsr: { dest: pick(adsrDests), amount: Math.floor(15 + Math.random() * 45) },
          },
        };

    mutatePartParams(activePart, () => randomized);
    showHudMessage(
      `P${activePart + 1} ${isBerlinSeed ? 'BERLIN SEED' : 'DRONE SEED'}`,
      `${randomized.osc1Wave.toUpperCase()}/${randomized.osc2Wave.toUpperCase()}`,
      100
    );
  };

  // Initialize Clean Analog Patch (for active Part)
  const handleInit = () => {
    const initParams: SynthParameters = {
      ...cloneParams(DEFAULT_INIT_PARAMS),
      switch2: params.switch2,
    };
    mutatePartParams(activePart, () => initParams);
    showHudMessage(`P${activePart + 1} INIT`, 'CLEAN ANALOG', 50);
  };

  const handleMasterVolumeChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const vol = Number(e.target.value);
    setMasterVolume(vol);
    synthAudio.setMasterVolume(vol / 100);
  };

  const visibleEncoders = encoderPage === 'A' ? PAGE_A_ENCODERS : PAGE_B_ENCODERS;

  const activeSegmentClass = {
    amber: 'bg-amber-500/20 text-amber-300 border-amber-500/50',
    cyan: 'bg-sky-500/20 text-sky-300 border-sky-500/50',
    green: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/50',
  }[theme];

  const activeTextClass = {
    amber: 'text-amber-400',
    cyan: 'text-sky-400',
    green: 'text-emerald-400',
  }[theme];

  const anySolo = parts.some((p) => p.mix.solo);

  return (
    <div className="w-full max-w-7xl mx-auto flex flex-col gap-5">
      {/* ============================================================== */}
      {/* 19" STANDARD HARDWARE RACK CHASSIS (4-PART MULTITIMBRAL)       */}
      {/* ============================================================== */}
      <div className="relative rounded-lg overflow-hidden rack-metal border border-zinc-800 shadow-2xl">
        <div className="h-0.5 w-full bg-gradient-to-r from-zinc-700 via-zinc-400 to-zinc-700 opacity-60" />

        <div className="flex w-full">
          {/* LEFT RACK EAR */}
          <div className="w-10 sm:w-12 shrink-0 rack-ear border-r border-black/80 flex flex-col justify-between items-center py-6 px-1">
            <div className="flex flex-col items-center gap-1">
              <div className="w-5 h-8 rounded-full border border-zinc-700/80 bg-[#0d0f12] flex items-center justify-center p-0.5 shadow-inner">
                <div className="hex-screw" />
              </div>
              <span className="text-[7px] font-mono text-zinc-600 tracking-tighter">19" RACK</span>
            </div>

            <div className="flex flex-col items-center gap-4 text-[8px] font-mono text-zinc-600 rotate-180 [writing-mode:vertical-rl]">
              <span>MULTI-4P</span>
              <span className="tracking-widest">········</span>
            </div>

            <div className="w-5 h-8 rounded-full border border-zinc-700/80 bg-[#0d0f12] flex items-center justify-center p-0.5 shadow-inner">
              <div className="hex-screw" />
            </div>
          </div>

          {/* MAIN CHASSIS FRONT FACEPLATE */}
          <div className="flex-1 flex flex-col p-4 sm:p-6 min-w-0">
            {/* 1. TOP STRIP: Model Branding, Preset Bank & Power, MIDI, Right-Aligned Master Volume & Part Mixer */}
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2 pb-4 border-b border-zinc-800/80">
              <button
                type="button"
                onClick={onOpenSystemInfo}
                className="text-sm font-bold tracking-widest text-zinc-100 hover:text-amber-400 transition-colors font-mono whitespace-nowrap shrink-0 cursor-pointer"
                title="SY.CORE RS-802 — Open System Status, Signal Architecture, Encoder Matrix & Splash Screen"
              >
                SY.CORE RS-802
              </button>

              <div className="h-4 w-px bg-zinc-800 hidden sm:block" />

              {/* Preset Bank Navigation + Save + Randomize + Init + Power (Icon-Only) */}
              <div className="flex items-center gap-1.5">
                <PatchBrowser
                  patches={patches}
                  currentPatch={currentPatch}
                  isDirty={isDirty}
                  theme={theme}
                  onSelectPatch={handleSelectPatch}
                  onOpenSaveModal={(mode) => setSaveModalMode(mode)}
                  onDuplicatePatch={handleDuplicatePatch}
                  onDeletePatch={handleDeletePatch}
                  onRestoreFactoryPatch={handleRestoreFactoryPatch}
                  onExportUserBank={handleExportUserBank}
                  onExportPresetCsv={handleExportPresetCsv}
                  onImportBankFile={handleImportBankFile}
                  onRandomize={handleRandomize}
                  onInit={handleInit}
                />

                <button
                  type="button"
                  onClick={() => setIsPowerOn(!isPowerOn)}
                  aria-label={isPowerOn ? 'Power Standby' : 'Power On'}
                  aria-pressed={isPowerOn}
                  className={`p-1.5 rounded border transition-all shrink-0 cursor-pointer ${
                    isPowerOn
                      ? 'bg-zinc-800 border-zinc-700 text-emerald-400 hover:bg-zinc-700/80 shadow-[0_0_8px_rgba(16,185,129,0.18)]'
                      : 'bg-[#101216] border-zinc-800 text-zinc-500 hover:text-zinc-300 hover:border-zinc-700'
                  }`}
                  title={isPowerOn ? 'Power: ON (Click for Standby)' : 'Power: STANDBY (Click to Power On)'}
                >
                  <Power className="w-3.5 h-3.5" />
                </button>
              </div>

              {/* Faceplate MIDI Learn & MIDI Config */}
              <div className="flex items-center gap-1.5 font-mono">
                <button
                  type="button"
                  onClick={handleToggleFaceplateMidiLearn}
                  className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded border transition-all text-[11px] font-semibold whitespace-nowrap cursor-pointer ${
                    isFaceplateMidiLearn
                      ? 'bg-amber-500/20 border-amber-400 text-amber-300'
                      : 'bg-[#101216] border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white'
                  }`}
                  title="Direct Faceplate MIDI Learn: click any encoder or switch to map hardware CC"
                >
                  <Target className={`w-3.5 h-3.5 ${isFaceplateMidiLearn ? 'text-amber-400' : 'text-zinc-400'}`} />
                  <span className="hidden md:inline">{isFaceplateMidiLearn ? 'LEARNING' : 'MIDI LEARN'}</span>
                </button>

                <button
                  type="button"
                  onClick={() => setIsMidiModalOpen(true)}
                  className="flex items-center gap-2 px-2.5 py-1.5 rounded bg-[#101216] border border-zinc-800 hover:border-zinc-700 text-zinc-300 hover:text-white transition-all text-[11px] whitespace-nowrap cursor-pointer"
                  title="MIDI Configuration, CC Learn, Program Change & Implementation Chart"
                >
                  <Radio
                    className={`w-3.5 h-3.5 ${
                      isMidiBlink
                        ? 'text-emerald-300'
                        : isMidiConnected
                        ? 'text-emerald-400'
                        : 'text-zinc-500'
                    }`}
                  />
                  <span className="hidden sm:inline">MIDI</span>
                </button>
              </div>

              {/* Right-Aligned: Master Volume + PART MIXER */}
              <div className="flex items-center gap-2.5 ml-auto font-mono">
                <div className="flex items-center gap-2">
                  <Volume2 className="w-3.5 h-3.5 text-zinc-400 shrink-0" />
                  <input
                    type="range"
                    min="0"
                    max="100"
                    value={masterVolume}
                    onChange={handleMasterVolumeChange}
                    className="w-16 sm:w-20 accent-zinc-300 cursor-pointer h-1.5 bg-zinc-800 rounded"
                    title={`Master Output: ${masterVolume}%`}
                  />
                  <span className="text-[10px] text-zinc-400 w-7 tabular-nums">{masterVolume}%</span>
                </div>

                <div className="h-4 w-px bg-zinc-800" />

                <button
                  type="button"
                  onClick={() => setIsPartMixerOpen((v) => !v)}
                  className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded border text-[11px] font-bold transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                    isPartMixerOpen
                      ? activeSegmentClass
                      : 'bg-[#101216] border-zinc-800 text-zinc-300 hover:text-white hover:border-zinc-700'
                  }`}
                  title="Open 4-Part Multitimbral Mixer (MIDI Channels, Volume, Pan, Space Send, Mute/Solo)"
                >
                  <Layers className="w-3.5 h-3.5" />
                  <span>PART MIXER</span>
                </button>
              </div>
            </div>

            {/* 2. CENTER UPPER DECK: High-Resolution Real-time LED Display */}
            <div className="my-4">
              <LedDisplay
                currentPatch={currentPatch}
                isDirty={isDirty}
                params={params}
                encoderPage={encoderPage}
                activeParam={activeParam}
                theme={theme}
                onThemeChange={setTheme}
                voiceCount={voiceCount}
                activePart={activePart}
                partMidiChannel={activePartState.mix.midiChannel}
                midiChannel={midiChannel}
                lastMidiEvent={lastMidiEventStr}
                isMidiConnected={isMidiConnected}
                onOpenMidiSettings={() => setIsMidiModalOpen(true)}
              />
            </div>

            {/* 2.5. 4-PART MULTITIMBRAL SELECTOR STRIP */}
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2 p-2 rounded-lg bg-[#090b0f] border border-zinc-800/90 font-mono text-[10px]">
              <div className="flex-1 grid grid-cols-2 lg:grid-cols-4 gap-1.5 min-w-0">
                {parts.map((part) => {
                  const isSelected = part.index === activePart;
                  const voices = partVoiceCounts[part.index];
                  const isMuted = part.mix.mute;
                  const mutedBySolo = anySolo && !part.mix.solo;
                  const isEffectivelySilent = isMuted || mutedBySolo;
                  const stateTag = part.mix.solo
                    ? 'SOLO'
                    : part.params.switch2
                    ? 'LATCH'
                    : '';

                  return (
                    <div
                      key={part.index}
                      className={`flex items-stretch rounded border transition-colors min-w-0 overflow-hidden ${
                        isSelected
                          ? activeSegmentClass
                          : isMuted
                          ? 'bg-[#0c0e13] border-red-900/50 text-zinc-400 hover:border-red-800/70'
                          : 'bg-[#0c0e13] border-zinc-800/80 text-zinc-400 hover:text-zinc-200 hover:border-zinc-700'
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => handleSelectActivePart(part.index)}
                        className="flex-1 flex items-center justify-between gap-2 px-2.5 py-1.5 text-left min-w-0 cursor-pointer"
                        title={`Select Part ${part.index + 1} (${formatMidiChannelShort(part.mix.midiChannel)}) · ${part.patch.name}`}
                      >
                        <div className={`min-w-0 flex-1 ${isEffectivelySilent ? 'opacity-60' : ''}`}>
                          <div className="flex items-center gap-1.5 whitespace-nowrap">
                            <span className="font-bold">P{part.index + 1}</span>
                            <span className="text-[9px] opacity-75 tabular-nums">
                              {formatMidiChannelShort(part.mix.midiChannel)}
                            </span>
                            {stateTag && (
                              <span
                                className={`text-[9px] font-bold ${
                                  stateTag === 'SOLO' ? 'text-amber-300' : activeTextClass
                                }`}
                              >
                                · {stateTag}
                              </span>
                            )}
                          </div>
                          <div className="text-[9px] text-zinc-400 truncate mt-0.5">
                            {part.patch.name}
                          </div>
                        </div>
                        <span
                          className={`text-[10px] font-bold tabular-nums shrink-0 ${
                            voices > 0 && !isEffectivelySilent ? activeTextClass : 'text-zinc-600'
                          }`}
                        >
                          {voices}v
                        </span>
                      </button>

                      {(() => {
                        const muteTarget = (
                          ['part1Mute', 'part2Mute', 'part3Mute', 'part4Mute'] as const
                        )[part.index];
                        const muteCc = midiCcMap[muteTarget];
                        const isLearningMute = midiLearningTarget === muteTarget;

                        return (
                          <button
                            type="button"
                            aria-pressed={isMuted}
                            aria-label={`${isMuted ? 'Unmute' : 'Mute'} Part ${part.index + 1}`}
                            onClick={() => {
                              if (isFaceplateMidiLearn) {
                                handleFaceplateLearnSelect(
                                  muteTarget,
                                  `MUTE CH${part.index + 1} (P${part.index + 1})`
                                );
                                return;
                              }
                              const nextMute = !isMuted;
                              handleUpdatePartMix(part.index, { mute: nextMute });
                              showHudMessage(
                                `P${part.index + 1} MUTE`,
                                nextMute ? 'MUTED' : 'ACTIVE',
                                nextMute ? 0 : 100
                              );
                            }}
                            className={`px-2 border-l text-[10px] font-bold tracking-wider transition-colors shrink-0 cursor-pointer flex items-center justify-center ${
                              isLearningMute
                                ? 'bg-amber-400 border-amber-300 text-black animate-pulse'
                                : isFaceplateMidiLearn
                                ? 'bg-amber-500/15 border-amber-500/40 text-amber-300 hover:bg-amber-500/25'
                                : isMuted
                                ? 'bg-red-500/20 border-red-500/40 text-red-400 hover:bg-red-500/30'
                                : mutedBySolo
                                ? 'bg-zinc-900/60 border-zinc-800/80 text-red-400/50 hover:text-red-300 hover:bg-red-500/10'
                                : 'bg-zinc-900/40 border-zinc-800/80 text-zinc-500 hover:text-red-300 hover:bg-red-500/10'
                            }`}
                            title={
                              isFaceplateMidiLearn
                                ? `MIDI Learn: Click to assign CC# for Mute CH${part.index + 1} (P${part.index + 1})`
                                : isMuted
                                ? `Unmute Part ${part.index + 1} (${muteCc >= 0 ? `CC ${muteCc}` : 'Unmapped'})`
                                : mutedBySolo
                                ? `Part ${part.index + 1} muted by Solo · Click to toggle Mute (${muteCc >= 0 ? `CC ${muteCc}` : 'Unmapped'})`
                                : `Mute Part ${part.index + 1} (${muteCc >= 0 ? `CC ${muteCc}` : 'Unmapped'})`
                            }
                          >
                            {isLearningMute
                              ? 'WAIT'
                              : isFaceplateMidiLearn
                              ? muteCc >= 0
                                ? `CC${muteCc}`
                                : 'M'
                              : 'M'}
                          </button>
                        );
                      })()}
                    </div>
                  );
                })}
              </div>
            </div>

            {/* OPTIONAL EXPANDABLE 4-PART MIXER DRAWER */}
            {isPartMixerOpen && (
              <div className="mb-3">
                <PartMixerPanel
                  parts={parts}
                  activePart={activePart}
                  partVoiceCounts={partVoiceCounts}
                  patches={patches}
                  ccMap={midiCcMap}
                  theme={theme}
                  onSelectActivePart={handleSelectActivePart}
                  onSelectPatchForPart={handleSelectPatchForPart}
                  onUpdatePartMix={handleUpdatePartMix}
                  onTogglePartLatch={(partIdx) =>
                    handleSwitch2Change(!parts[partIdx].params.switch2, partIdx)
                  }
                  onSilencePart={(partIdx) => synthAudio.allNotesOff(partIdx)}
                  onQuickRouting={handleQuickRouting}
                  onPanicAll={() => {
                    synthAudio.allNotesOff();
                    showHudMessage('ALL PARTS', 'SILENCED', 0);
                  }}
                />
              </div>
            )}

            {/* 3. SOUND GENERATION MATRIX STRIP: Page A/B + OSC Waves + Filter Type + LFO Target */}
            <div className="flex flex-wrap items-center justify-between gap-2.5 py-2.5 px-3 rounded-lg bg-[#0a0c10] border border-zinc-800/90 font-mono text-[10px]">
              {/* Dual-Page Encoder Matrix Switch */}
              <div className="flex items-center gap-1.5">
                <span className="text-zinc-500 tracking-wider mr-1">ENCODERS:</span>
                <div className="flex items-center rounded bg-[#07080b] border border-zinc-800 p-0.5">
                  <button
                    type="button"
                    onClick={() => setEncoderPage('A')}
                    className={`px-2.5 py-1 rounded text-[10px] font-bold border transition-colors whitespace-nowrap ${
                      encoderPage === 'A'
                        ? activeSegmentClass
                        : 'border-transparent text-zinc-400 hover:text-zinc-200'
                    }`}
                  >
                    PAGE A · CORE
                  </button>
                  <button
                    type="button"
                    onClick={() => setEncoderPage('B')}
                    className={`px-2.5 py-1 rounded text-[10px] font-bold border transition-colors whitespace-nowrap ${
                      encoderPage === 'B'
                        ? activeSegmentClass
                        : 'border-transparent text-zinc-400 hover:text-zinc-200'
                    }`}
                  >
                    PAGE B · TEXTURE
                  </button>
                </div>
              </div>

              {/* Voice Shaping Selectors: OSC 1, OSC 2, VCF Mode, LFO Routing */}
              <div className="flex flex-wrap items-center gap-3">
                {/* OSC 1 Wave */}
                <div className="flex items-center gap-1">
                  <span className="text-zinc-500">OSC 1</span>
                  <div className="flex items-center rounded bg-[#07080b] border border-zinc-800 p-0.5">
                    {WAVE_OPTIONS.map((w) => (
                      <button
                        key={w.value}
                        type="button"
                        onClick={() =>
                          updateVoiceSelector('osc1Wave', w.value, 'OSC 1 WAVE', w.label)
                        }
                        className={`px-1.5 py-0.5 rounded text-[10px] font-semibold border transition-colors ${
                          params.osc1Wave === w.value
                            ? activeSegmentClass
                            : 'border-transparent text-zinc-500 hover:text-zinc-200'
                        }`}
                      >
                        {w.label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* OSC 2 Wave */}
                <div className="flex items-center gap-1">
                  <span className="text-zinc-500">OSC 2</span>
                  <div className="flex items-center rounded bg-[#07080b] border border-zinc-800 p-0.5">
                    {WAVE_OPTIONS.map((w) => (
                      <button
                        key={w.value}
                        type="button"
                        onClick={() =>
                          updateVoiceSelector('osc2Wave', w.value, 'OSC 2 WAVE', w.label)
                        }
                        className={`px-1.5 py-0.5 rounded text-[10px] font-semibold border transition-colors ${
                          params.osc2Wave === w.value
                            ? activeSegmentClass
                            : 'border-transparent text-zinc-500 hover:text-zinc-200'
                        }`}
                      >
                        {w.label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Filter Type */}
                <div className="flex items-center gap-1">
                  <span className="text-zinc-500">VCF</span>
                  <div className="flex items-center rounded bg-[#07080b] border border-zinc-800 p-0.5">
                    {FILTER_OPTIONS.map((f) => (
                      <button
                        key={f.value}
                        type="button"
                        onClick={() =>
                          updateVoiceSelector('filterType', f.value, 'FILTER TYPE', f.label)
                        }
                        className={`px-1.5 py-0.5 rounded text-[10px] font-semibold border transition-colors ${
                          params.filterType === f.value
                            ? activeSegmentClass
                            : 'border-transparent text-zinc-500 hover:text-zinc-200'
                        }`}
                      >
                        {f.label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* LFO Destination */}
                <div className="flex items-center gap-1">
                  <span className="text-zinc-500">LFO→</span>
                  <div className="flex items-center rounded bg-[#07080b] border border-zinc-800 p-0.5">
                    {LFO_TARGET_OPTIONS.map((t) => (
                      <button
                        key={t.value}
                        type="button"
                        onClick={() =>
                          updateVoiceSelector('lfoTarget', t.value, 'LFO TARGET', t.value.toUpperCase())
                        }
                        className={`px-1.5 py-0.5 rounded text-[10px] font-semibold border transition-colors ${
                          params.lfoTarget === t.value
                            ? activeSegmentClass
                            : 'border-transparent text-zinc-500 hover:text-zinc-200'
                        }`}
                      >
                        {t.label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Modulation Matrix Drawer Toggle */}
                <button
                  type="button"
                  onClick={() => setIsModMatrixOpen((v) => !v)}
                  className={`flex items-center gap-1.5 px-2.5 py-1 rounded text-[10px] font-bold border transition-colors whitespace-nowrap ${
                    isModMatrixOpen
                      ? activeSegmentClass
                      : 'bg-[#07080b] border-zinc-800 text-zinc-300 hover:text-white hover:border-zinc-700'
                  }`}
                  title="Open Modulation Matrix (Pitch Wheel, Mod Wheel, LFO, ADSR)"
                >
                  <SlidersHorizontal className="w-3 h-3" />
                  <span>MOD MATRIX</span>
                </button>
              </div>
            </div>

            {/* OPTIONAL EXPANDABLE MODULATION MATRIX DRAWER */}
            {isModMatrixOpen && (
              <ModMatrixPanel
                modMatrix={params.modMatrix}
                theme={theme}
                onUpdateSlot={handleUpdateModSlot}
                onResetMatrix={handleResetModMatrix}
              />
            )}

            {/* DIRECT FACEPLATE MIDI LEARN BANNER */}
            {isFaceplateMidiLearn && (
              <div className="mt-3 px-3 py-2 rounded-lg bg-amber-500/10 border border-amber-500/40 font-mono text-[10px] text-amber-200 flex flex-wrap items-center justify-between gap-2">
                <span>
                  {midiLearningTarget
                    ? `WAITING FOR HARDWARE MIDI CC -> Move a knob or button on your controller to bind ${midiLearningTarget.toUpperCase()}`
                    : 'FACEPLATE MIDI LEARN ACTIVE · Click any encoder (Page A or Page B) or toggle switch below to bind a hardware MIDI CC.'}
                </span>
                <button
                  type="button"
                  onClick={handleToggleFaceplateMidiLearn}
                  className="px-2 py-0.5 rounded bg-zinc-900 hover:bg-zinc-800 border border-amber-500/40 text-amber-300 font-bold"
                >
                  DONE
                </button>
              </div>
            )}

            {/* 4. LOWER CONTROL DECK: 8 Encoders (Page A or B) + 2 Heavy Duty Switches */}
            <div className="mt-3">
              <div className="flex flex-col lg:flex-row items-stretch gap-4">
                {/* LEFT SWITCH: SWITCH 1 (FILTER SLOPE) */}
                <div className="flex items-center justify-center shrink-0">
                  <ToggleSwitch
                    id="switch-1"
                    label="SWITCH 1"
                    topLabel="24dB"
                    topSub="LADDER"
                    bottomLabel="12dB"
                    bottomSub="STATE-VAR"
                    value={params.switch1}
                    theme={theme}
                    onChange={(v) => handleSwitch1Change(v, activePart)}
                    midiLearnMode={isFaceplateMidiLearn}
                    assignedCc={midiCcMap.switch1}
                    isMidiLearning={midiLearningTarget === 'switch1'}
                    onMidiLearnSelect={() => handleFaceplateLearnSelect('switch1', 'SWITCH 1')}
                  />
                </div>

                {/* CENTER: THE 8 PRECISION ROTARY ENCODERS (ACTIVE PAGE) */}
                <div className="flex-1 grid grid-cols-2 sm:grid-cols-4 lg:grid-cols-8 gap-2 bg-[#0c0e12]/80 p-2.5 rounded-lg border border-zinc-800/80 shadow-inner">
                  {visibleEncoders.map((config) => (
                    <EncoderKnob
                      key={config.key}
                      config={config}
                      value={params[config.key]}
                      theme={theme}
                      isActive={activeEncoderKey === config.key}
                      onChange={(newVal) => handleParamChange(config.key, newVal, activePart)}
                      onActiveChange={(active) => {
                        if (active) {
                          handleParamChange(config.key, params[config.key], activePart);
                        }
                      }}
                      midiLearnMode={isFaceplateMidiLearn}
                      assignedCc={midiCcMap[config.key]}
                      isMidiLearning={midiLearningTarget === config.key}
                      onMidiLearnSelect={() => handleFaceplateLearnSelect(config.key, config.label)}
                    />
                  ))}
                </div>

                {/* RIGHT SWITCH: SWITCH 2 (VOICE HOLD / DRONE LATCH) */}
                <div className="flex items-center justify-center shrink-0">
                  <ToggleSwitch
                    id="switch-2"
                    label="SWITCH 2"
                    topLabel="POLY"
                    topSub="PAD"
                    bottomLabel="DRONE"
                    bottomSub="LATCH"
                    value={params.switch2}
                    theme={theme}
                    onChange={(v) => handleSwitch2Change(v, activePart)}
                    midiLearnMode={isFaceplateMidiLearn}
                    assignedCc={midiCcMap.switch2}
                    isMidiLearning={midiLearningTarget === 'switch2'}
                    onMidiLearnSelect={() => handleFaceplateLearnSelect('switch2', 'SWITCH 2')}
                  />
                </div>
              </div>
            </div>

            {/* 5. BOTTOM HARDWARE CHASSIS FOOTER */}
            <div className="mt-4 pt-3 border-t border-zinc-800/60 flex flex-wrap items-center justify-between gap-3 text-[10px] font-mono text-zinc-500">
              <div className="flex flex-wrap items-center gap-3">
                <span className="flex items-center gap-1.5">
                  <Disc className="w-3 h-3 text-zinc-400" />
                  {nativeAudioInfo ? (
                    <span className="text-zinc-300">
                      NATIVE {nativeAudioInfo.backend.toUpperCase()} ·{' '}
                      {(nativeAudioInfo.sampleRate / 1000).toFixed(1)}kHz ·{' '}
                      {nativeAudioInfo.bufferSize} SMP (~{nativeAudioInfo.estimatedLatencyMs.toFixed(2)}ms)
                    </span>
                  ) : (
                    <span>DSP: 4-PART MULTITIMBRAL · 16 VOICES · SHARED SHIMMER SPACE</span>
                  )}
                </span>
                {nativeAudioInfo && nativeAudioInfo.availableDevices.length > 0 && (
                  <select
                    value={nativeAudioInfo.deviceName}
                    onChange={(e) => {
                      void synthAudio.setNativeOutputDevice(e.target.value);
                    }}
                    className="bg-[#0c0e12] border border-zinc-800 rounded px-2 py-0.5 text-[10px] text-zinc-300 focus:outline-none focus:border-zinc-600 max-w-[220px] truncate"
                    title="Select Native Audio Output Interface"
                  >
                    {nativeAudioInfo.availableDevices.map((dev) => (
                      <option key={dev} value={dev}>
                        OUT: {dev}
                      </option>
                    ))}
                  </select>
                )}
              </div>

              <div className="flex items-center gap-4">
                <div className="flex items-center gap-1.5">
                  <div className="w-3.5 h-3.5 rounded-full border-2 border-zinc-700 bg-black flex items-center justify-center">
                    <div className="w-1.5 h-1.5 rounded-full bg-zinc-900 border border-zinc-800" />
                  </div>
                  <span>PHONES</span>
                </div>
                <div className="flex items-center gap-1.5">
                  <div className="w-3.5 h-3.5 rounded-full border-2 border-zinc-700 bg-black flex items-center justify-center">
                    <div className="w-1.5 h-1.5 rounded-full bg-zinc-900 border border-zinc-800" />
                  </div>
                  <span>BAL OUT L/R</span>
                </div>
              </div>
            </div>
          </div>

          {/* RIGHT RACK EAR */}
          <div className="w-10 sm:w-12 shrink-0 rack-ear border-l border-black/80 flex flex-col justify-between items-center py-6 px-1">
            <div className="w-5 h-8 rounded-full border border-zinc-700/80 bg-[#0d0f12] flex items-center justify-center p-0.5 shadow-inner">
              <div className="hex-screw" />
            </div>

            <div className="flex flex-col items-center gap-4 text-[8px] font-mono text-zinc-600 rotate-180 [writing-mode:vertical-rl]">
              <span className="tracking-widest">········</span>
              <span>19-INCH</span>
            </div>

            <div className="w-5 h-8 rounded-full border border-zinc-700/80 bg-[#0d0f12] flex items-center justify-center p-0.5 shadow-inner">
              <div className="hex-screw" />
            </div>
          </div>
        </div>

        <div className="h-1 w-full bg-gradient-to-b from-transparent to-black/80" />
      </div>

      {/* INTEGRATED PLAYABLE KEYBOARD CONTROLLER DOCK */}
      <KeyboardController
        theme={theme}
        onVoiceCountChange={setVoiceCount}
        isDroneLatch={params.switch2}
        activePart={activePart}
        partMidiChannel={activePartState.mix.midiChannel}
      />

      {/* PRESET CREATOR / SAVE MODAL */}
      <PresetSaveModal
        isOpen={saveModalMode !== null}
        onClose={() => setSaveModalMode(null)}
        theme={theme}
        currentPatch={currentPatch}
        params={params}
        mode={saveModalMode || 'create'}
        onSaveNew={handleSaveNewPreset}
        onOverwrite={handleOverwritePreset}
        onRestoreFactory={handleRestoreFactoryPatch}
      />

      {/* MIDI HARDWARE CONFIGURATION, PROGRAM CHANGE & IMPLEMENTATION CHART MODAL */}
      <MidiSettingsModal
        isOpen={isMidiModalOpen}
        onClose={() => {
          setIsMidiModalOpen(false);
          setMidiChannel(midiService.getSelectedChannel());
        }}
        theme={theme}
        patches={patches}
        currentPatch={currentPatch}
        onSelectPatch={handleSelectPatch}
      />
    </div>
  );
};
