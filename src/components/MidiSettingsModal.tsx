import React, { useState, useEffect } from 'react';
import {
  midiService,
  MidiDevice,
  MidiEventLog,
  MidiLearningTarget,
  MidiCcMap,
  MidiPcMap,
  exportMidiCcMapJson,
} from '../services/midiService';
import { LedTheme, SynthPatch } from '../types/synth';
import { ENCODER_CONFIGS } from '../data/synthPresets';
import { exportPresetListCsv, exportPresetListJson } from '../services/presetStorage';
import { synthAudio } from '../audio/synthEngine';
import { saveTextFileExport } from '../native/tauriBridge';
import {
  Activity,
  AlertCircle,
  Check,
  Copy,
  Disc,
  Download,
  FileText,
  ListMusic,
  Play,
  RefreshCw,
  Sliders,
  X,
} from 'lucide-react';

interface MidiSettingsModalProps {
  isOpen: boolean;
  onClose: () => void;
  theme: LedTheme;
  patches: SynthPatch[];
  currentPatch: SynthPatch;
  onSelectPatch: (patch: SynthPatch) => void;
}

type ModalTab = 'cc' | 'pc' | 'chart';

export const MidiSettingsModal: React.FC<MidiSettingsModalProps> = ({
  isOpen,
  onClose,
  theme,
  patches,
  currentPatch,
  onSelectPatch,
}) => {
  const [activeTab, setActiveTab] = useState<ModalTab>('cc');
  const [devices, setDevices] = useState<MidiDevice[]>(midiService.getDevices());
  const [selectedDevice, setSelectedDevice] = useState<string>(midiService.getSelectedDeviceId());
  const [selectedChannel, setSelectedChannel] = useState<number>(midiService.getSelectedChannel());
  const [ccMap, setCcMap] = useState<MidiCcMap>(midiService.getCcMap());
  const [pcMap, setPcMap] = useState<MidiPcMap>(midiService.getPcMap());
  const [learningTarget, setLearningTarget] = useState<MidiLearningTarget | null>(
    midiService.getLearningTarget()
  );
  const [learningPcPatchId, setLearningPcPatchId] = useState<string | null>(
    midiService.getLearningPcPatchId()
  );
  const [logs, setLogs] = useState<MidiEventLog[]>(midiService.getRecentLogs());
  const [chartCopied, setChartCopied] = useState<boolean>(false);
  const [exportNotice, setExportNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(
    null
  );

  useEffect(() => {
    if (!isOpen) return;

    setDevices(midiService.getDevices());
    setSelectedDevice(midiService.getSelectedDeviceId());
    setSelectedChannel(midiService.getSelectedChannel());
    setCcMap(midiService.getCcMap());
    setPcMap(midiService.getPcMap());
    setLearningTarget(midiService.getLearningTarget());
    setLearningPcPatchId(midiService.getLearningPcPatchId());

    const unsubDevice = midiService.onDeviceChange((d) => {
      setDevices(d);
      setSelectedDevice(midiService.getSelectedDeviceId());
    });
    const unsubMapping = midiService.onMappingChange(() => {
      setCcMap(midiService.getCcMap());
      setPcMap(midiService.getPcMap());
      setLearningTarget(midiService.getLearningTarget());
      setLearningPcPatchId(midiService.getLearningPcPatchId());
    });
    const unsubAct = midiService.onActivity((ev: MidiEventLog) => {
      setLogs((prev) => [ev, ...prev.slice(0, 15)]);
    });

    return () => {
      unsubDevice();
      unsubMapping();
      unsubAct();
    };
  }, [isOpen]);

  if (!isOpen) return null;

  const handleDeviceSelect = (id: string) => {
    setSelectedDevice(id);
    midiService.setSelectedDeviceId(id);
  };

  const handleChannelSelect = (ch: number) => {
    setSelectedChannel(ch);
    midiService.setSelectedChannel(ch);
  };

  const handleStartLearn = (target: MidiLearningTarget) => {
    if (learningTarget === target) {
      midiService.cancelMidiLearn();
    } else {
      midiService.startMidiLearn(target);
    }
  };

  const handleManualCcChange = (target: MidiLearningTarget, raw: string) => {
    if (raw.trim() === '') {
      midiService.unmapCc(target);
      return;
    }
    const parsed = Number(raw);
    if (!Number.isNaN(parsed)) {
      midiService.mapCc(target, Math.max(0, Math.min(127, Math.round(parsed))));
    }
  };

  const handleStartPcLearn = (patchId: string) => {
    if (learningPcPatchId === patchId) {
      midiService.cancelPcLearn();
    } else {
      midiService.startPcLearn(patchId);
    }
  };

  const handleAutoAssignPc = () => {
    patches.slice(0, 128).forEach((patch, idx) => {
      midiService.setPcMapping(idx, patch.id);
    });
  };

  const showExportNotice = (kind: 'ok' | 'err', text: string) => {
    setExportNotice({ kind, text });
    window.setTimeout(() => {
      setExportNotice((prev) => (prev?.text === text ? null : prev));
    }, 4500);
  };

  const handleExportPresetCsv = async () => {
    try {
      const csv = exportPresetListCsv(patches, pcMap);
      const saved = await saveTextFileExport({
        defaultName: 'sycore-rs802-preset-list.csv',
        content: csv,
        mimeType: 'text/csv;charset=utf-8;',
        filterName: 'CSV Spreadsheet',
        extension: 'csv',
      });
      if (saved) {
        showExportNotice('ok', `Exported CSV: ${saved}`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      showExportNotice('err', `CSV export failed: ${msg}`);
    }
  };

  const handleExportPresetJson = async () => {
    try {
      const json = exportPresetListJson(patches, pcMap);
      const saved = await saveTextFileExport({
        defaultName: 'sycore-rs802-presets.json',
        content: json,
        mimeType: 'application/json',
        filterName: 'JSON Preset Bank',
        extension: 'json',
      });
      if (saved) {
        showExportNotice('ok', `Exported JSON: ${saved}`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      showExportNotice('err', `JSON export failed: ${msg}`);
    }
  };

  const handleExportCcJson = async () => {
    try {
      const json = exportMidiCcMapJson(ccMap, selectedChannel);
      const saved = await saveTextFileExport({
        defaultName: 'sycore-rs802-midi-cc.json',
        content: json,
        mimeType: 'application/json',
        filterName: 'JSON MIDI CC Map',
        extension: 'json',
      });
      if (saved) {
        showExportNotice('ok', `Exported MIDI CC JSON: ${saved}`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      showExportNotice('err', `MIDI CC export failed: ${msg}`);
    }
  };

  const getEffectivePcForPatch = (patchId: string): number | null => {
    for (const [pcStr, id] of Object.entries(pcMap)) {
      if (id === patchId) return Number(pcStr);
    }
    return null;
  };

  const handleTestNote = () => {
    synthAudio.resume();
    synthAudio.noteOn(60, 0.85);
    setTimeout(() => {
      synthAudio.noteOff(60);
    }, 450);
  };

  const handlePanic = () => {
    synthAudio.allNotesOff();
  };

  const buildPlainTextChart = (): string => {
    const lines: string[] = [
      '========================================================================',
      '  SY.CORE RS-802 — MIDI IMPLEMENTATION CHART (REV 2.1)',
      '  Engine: 4-Part Multitimbral Drone / Texture / Pad Synth (16-Voice Shared Pool)',
      '========================================================================',
      'FUNCTION                  | TRANSMITTED | RECOGNIZED | REMARKS',
      '--------------------------+-------------+------------+------------------',
      'Basic Channel (Default)   | X           | CH 1-4     | 4 Parts (Configurable)',
      'Basic Channel (Changed)   | X           | 1-16 / OMNI| Per-Part MIDI RX',
      'Mode (Default)            | X           | Mode 3     | 4-Part Multi / Latch',
      'Note Number               | X           | 0 - 127    | C-1 to G9',
      'Velocity: Note ON         | X           | O (1-127)  | 9nH v=1..127',
      'Velocity: Note OFF        | X           | X          | 8nH / 9nH v=0',
      'After Touch (Key / Ch)    | X           | X / X      | -',
      'Pitch Bend                | X           | O (14-bit) | Routed via Mod Matrix',
      'Program Change            | X           | O (0-127)  | Custom Preset Map',
      'System Exclusive          | X           | X          | Ignored',
      'Aux: All Sound Off (120)  | X           | O          | Immediate panic',
      'Aux: All Notes Off (123)  | X           | O          | Releases voices',
      '--------------------------+-------------+------------+------------------',
      'CONTROL CHANGE (CC) MAPPINGS:',
      '  CC 001 | MOD WHEEL            | Routed via Modulation Matrix (0..100%)',
      `  CC ${ccMap.partVolume >= 0 ? String(ccMap.partVolume).padStart(3, '0') : 'OFF'} | MIX1 PART VOLUME     | Per-Channel Mixer Level (0..100%)`,
      `  CC ${ccMap.partPan >= 0 ? String(ccMap.partPan).padStart(3, '0') : 'OFF'} | MIX2 PART PAN        | Per-Channel Stereo Pan (64 = Center)`,
      `  CC ${ccMap.partSpaceSend >= 0 ? String(ccMap.partSpaceSend).padStart(3, '0') : 'OFF'} | MIX3 SPACE BUS SEND  | Per-Channel Master Space & Shimmer Send`,
      `  CC ${ccMap.part1Mute >= 0 ? String(ccMap.part1Mute).padStart(3, '0') : 'OFF'} | MUTE CH1 (PART 1)    | 0-63 Active, 64-127 Muted (Any Channel)`,
      `  CC ${ccMap.part2Mute >= 0 ? String(ccMap.part2Mute).padStart(3, '0') : 'OFF'} | MUTE CH2 (PART 2)    | 0-63 Active, 64-127 Muted (Any Channel)`,
      `  CC ${ccMap.part3Mute >= 0 ? String(ccMap.part3Mute).padStart(3, '0') : 'OFF'} | MUTE CH3 (PART 3)    | 0-63 Active, 64-127 Muted (Any Channel)`,
      `  CC ${ccMap.part4Mute >= 0 ? String(ccMap.part4Mute).padStart(3, '0') : 'OFF'} | MUTE CH4 (PART 4)    | 0-63 Active, 64-127 Muted (Any Channel)`,
      `  CC ${String(ccMap.sustain).padStart(3, '0')} | SUSTAIN PEDAL        | 0-63 OFF, 64-127 HOLD`,
      `  CC ${ccMap.switch1 >= 0 ? String(ccMap.switch1).padStart(3, '0') : 'OFF'} | SWITCH 1 (VCF SLOPE) | 0-63 24dB Ladder, 64-127 12dB SVF`,
      `  CC ${ccMap.switch2 >= 0 ? String(ccMap.switch2).padStart(3, '0') : 'OFF'} | SWITCH 2 (VOICE MODE)| 0-63 Poly Pad, 64-127 Drone Latch`,
    ];
    for (const cfg of ENCODER_CONFIGS) {
      const cc = ccMap[cfg.key];
      const ccStr = cc >= 0 ? String(cc).padStart(3, '0') : 'OFF';
      lines.push(
        `  CC ${ccStr} | ${cfg.page}${cfg.index} ${cfg.label.padEnd(17, ' ')} | ${cfg.subLabel} (${cfg.min}..${cfg.max}${cfg.unit})`
      );
    }
    lines.push('========================================================================');
    lines.push('Legend: O = Yes / Supported, X = No / Not Transmitted');
    return lines.join('\n');
  };

  const handleCopyChart = async () => {
    try {
      await navigator.clipboard.writeText(buildPlainTextChart());
      setChartCopied(true);
      setTimeout(() => setChartCopied(false), 1800);
    } catch {
      // Clipboard fallback not needed
    }
  };

  const themeAccent = {
    amber: {
      tabActive: 'bg-amber-500/20 text-amber-300 border-amber-500/50',
      text: 'text-amber-400',
    },
    cyan: {
      tabActive: 'bg-sky-500/20 text-sky-300 border-sky-500/50',
      text: 'text-sky-400',
    },
    green: {
      tabActive: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/50',
      text: 'text-emerald-400',
    },
  }[theme];

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-3 bg-black/75 backdrop-blur-xs select-none">
      <div className="relative w-full max-w-4xl rounded-xl bg-[#0c0e12] border border-zinc-700/80 shadow-2xl overflow-hidden font-mono text-xs flex flex-col max-h-[90vh]">
        {/* Top Header */}
        <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 border-b border-zinc-800 bg-[#090b0e]">
          <div className="flex items-center gap-3">
            {/* 5-Pin DIN MIDI port icon */}
            <div className="w-6 h-6 rounded-full border border-zinc-600 bg-zinc-900 flex items-center justify-center shrink-0">
              <div className="grid grid-cols-3 gap-0.5 w-3 h-3 items-center justify-center">
                <div className="w-1 h-1 rounded-full bg-zinc-400 mx-auto" />
                <div className="w-1 h-1 rounded-full bg-zinc-400 mx-auto" />
                <div className="w-1 h-1 rounded-full bg-zinc-400 mx-auto" />
                <div className="w-1 h-1 rounded-full bg-zinc-400 mx-auto" />
                <div className="w-1 h-1 rounded-full bg-zinc-400 mx-auto" />
              </div>
            </div>
            <div>
              <h2 className="text-sm font-bold tracking-wider text-zinc-100">
                HARDWARE MIDI CENTER ·{' '}
                <span className={themeAccent.text}>
                  {midiService.isNativeMode() ? 'NATIVE MIDIR' : 'WEB MIDI API'}
                </span>
              </h2>
              <p className="text-[10px] text-zinc-400">
                {midiService.isNativeMode()
                  ? 'Direct OS MIDI input routed to Rust cpal audio thread · CC Learn · Program Change · MIDI Chart'
                  : 'USB/MIDI keyboards, CC Learn mapping, Preset Program Change, and MIDI Implementation Chart'}
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-lg text-zinc-400 hover:text-white hover:bg-zinc-800 transition-colors"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Navigation Tabs */}
        <div className="flex items-center gap-1.5 px-5 py-2.5 border-b border-zinc-800 bg-[#0a0c10]">
          <button
            type="button"
            onClick={() => setActiveTab('cc')}
            className={`flex items-center gap-1.5 px-3 py-1.5 rounded text-[11px] font-bold border transition-colors ${
              activeTab === 'cc'
                ? themeAccent.tabActive
                : 'border-transparent text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900'
            }`}
          >
            <Sliders className="w-3.5 h-3.5" />
            <span>CC & MIDI LEARN</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveTab('pc')}
            className={`flex items-center gap-1.5 px-3 py-1.5 rounded text-[11px] font-bold border transition-colors ${
              activeTab === 'pc'
                ? themeAccent.tabActive
                : 'border-transparent text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900'
            }`}
          >
            <ListMusic className="w-3.5 h-3.5" />
            <span>PROGRAM CHANGE</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveTab('chart')}
            className={`flex items-center gap-1.5 px-3 py-1.5 rounded text-[11px] font-bold border transition-colors ${
              activeTab === 'chart'
                ? themeAccent.tabActive
                : 'border-transparent text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900'
            }`}
          >
            <FileText className="w-3.5 h-3.5" />
            <span>MIDI IMPLEMENTATION CHART</span>
          </button>
        </div>

        {/* Scrollable Tab Body */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          {exportNotice && (
            <div
              className={`px-3 py-2 rounded-lg border text-[11px] flex items-center justify-between gap-2 ${
                exportNotice.kind === 'ok'
                  ? 'bg-emerald-500/10 border-emerald-500/40 text-emerald-300'
                  : 'bg-red-500/10 border-red-500/40 text-red-300'
              }`}
            >
              <span className="truncate">{exportNotice.text}</span>
              <button
                type="button"
                onClick={() => setExportNotice(null)}
                className="text-xs opacity-70 hover:opacity-100 shrink-0"
              >
                ×
              </button>
            </div>
          )}
          {/* ============================================================== */}
          {/* TAB 1: CC PARAMETER MAPPING & MIDI LEARN                       */}
          {/* ============================================================== */}
          {activeTab === 'cc' && (
            <>
              {/* Device Selection & Channel */}
              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div className="space-y-2 p-3 rounded-lg bg-[#08090c] border border-zinc-800">
                  <div className="flex items-center justify-between">
                    <label className="text-[11px] font-bold text-zinc-300">MIDI INPUT DEVICE</label>
                    <div className="flex items-center gap-2">
                      <span className="text-[10px] text-zinc-400">{devices.length} detected</span>
                      <button
                        type="button"
                        onClick={() => {
                          void midiService.refreshDevices().then(setDevices);
                        }}
                        className="p-1 rounded bg-zinc-900 hover:bg-zinc-800 text-zinc-400 hover:text-zinc-200 transition-colors"
                        title="Rescan MIDI Ports"
                      >
                        <RefreshCw className="w-3 h-3" />
                      </button>
                    </div>
                  </div>

                  <select
                    value={selectedDevice}
                    onChange={(e) => handleDeviceSelect(e.target.value)}
                    className="w-full px-3 py-2 rounded bg-zinc-900 border border-zinc-700 text-zinc-200 text-xs focus:outline-none focus:border-zinc-500"
                  >
                    <option value="all">All MIDI Devices (Omni)</option>
                    {devices.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name} ({d.manufacturer})
                      </option>
                    ))}
                  </select>

                  {devices.length === 0 ? (
                    <div className="flex items-start gap-1.5 text-[10px] text-zinc-400 pt-1">
                      <AlertCircle className="w-3.5 h-3.5 text-amber-400 shrink-0 mt-0.5" />
                      <span>No USB/MIDI controllers detected. Connect a device and refresh.</span>
                    </div>
                  ) : (
                    <div className="flex items-center gap-1.5 text-[10px] text-emerald-400 pt-1">
                      <Check className="w-3 h-3" />
                      <span>Device connected and listening.</span>
                    </div>
                  )}
                </div>

                <div className="space-y-2 p-3 rounded-lg bg-[#08090c] border border-zinc-800">
                  <div className="flex items-center justify-between">
                    <label className="text-[11px] font-bold text-zinc-300">MIDI CHANNEL</label>
                    <span className="text-[10px] text-zinc-400">
                      {selectedChannel === 0 ? 'OMNI' : `CH ${selectedChannel}`}
                    </span>
                  </div>

                  <select
                    value={selectedChannel}
                    onChange={(e) => handleChannelSelect(Number(e.target.value))}
                    className="w-full px-3 py-2 rounded bg-zinc-900 border border-zinc-700 text-zinc-200 text-xs focus:outline-none focus:border-zinc-500"
                  >
                    <option value={0}>Omni (All Channels 1-16)</option>
                    {Array.from({ length: 16 }).map((_, i) => (
                      <option key={i + 1} value={i + 1}>
                        Channel {i + 1}
                      </option>
                    ))}
                  </select>

                  <div className="text-[10px] text-zinc-400 pt-1">
                    Filter incoming Notes, CC, Pitch Bend, and Program Change by channel.
                  </div>
                </div>
              </div>

              {/* CC Mapping Grid */}
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-800 pb-2">
                  <div className="flex items-center gap-2">
                    <Sliders className="w-4 h-4 text-zinc-400" />
                    <span className="font-bold text-zinc-200">
                      PARAMETER CC MAPPING & MIDI LEARN
                    </span>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={handleExportCcJson}
                      className="flex items-center gap-1 px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-[10px] font-semibold transition-colors"
                      title="Export active MIDI CC mapping as JSON"
                    >
                      <Download className="w-3 h-3" />
                      <span>EXPORT CC JSON</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => midiService.resetDefaultCcMap()}
                      className="flex items-center gap-1 px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-[10px] transition-colors"
                    >
                      <RefreshCw className="w-3 h-3" />
                      <span>RESET DEFAULT CC</span>
                    </button>
                  </div>
                </div>

                {learningTarget && (
                  <div className="p-2.5 rounded bg-amber-500/10 border border-amber-500/40 text-amber-300 flex items-center justify-between animate-pulse">
                    <span className="flex items-center gap-2">
                      <Disc className="w-4 h-4 animate-spin" />
                      <span>
                        MIDI LEARN ACTIVE: Move a knob or slider on your controller to assign{' '}
                        <strong>{learningTarget.toUpperCase()}</strong>...
                      </span>
                    </span>
                    <button
                      type="button"
                      onClick={() => midiService.cancelMidiLearn()}
                      className="px-2 py-0.5 rounded bg-zinc-800 hover:bg-zinc-700 text-white text-[10px]"
                    >
                      CANCEL
                    </button>
                  </div>
                )}

                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                  {ENCODER_CONFIGS.map((config) => {
                    const assignedCc = ccMap[config.key];
                    const isLearning = learningTarget === config.key;

                    return (
                      <div
                        key={config.key}
                        className={`p-2.5 rounded-lg border flex items-center justify-between gap-2 transition-all ${
                          isLearning
                            ? 'border-amber-400 bg-amber-500/10'
                            : 'bg-[#090b0e] border-zinc-800 hover:border-zinc-700'
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="font-bold text-zinc-200 text-[11px] truncate">
                            {config.page}{config.index} · {config.label}
                          </div>
                          <div className="text-[9px] text-zinc-500 truncate">{config.subLabel}</div>
                        </div>

                        <div className="flex items-center gap-1 shrink-0">
                          <input
                            type="number"
                            min={0}
                            max={127}
                            placeholder="OFF"
                            value={assignedCc >= 0 ? assignedCc : ''}
                            onChange={(e) => handleManualCcChange(config.key, e.target.value)}
                            className="w-12 px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-700 text-zinc-200 text-[10px] font-bold text-center tabular-nums focus:outline-none focus:border-zinc-500"
                            title="MIDI CC number (0-127, clear to unmap)"
                          />
                          <button
                            type="button"
                            onClick={() => handleStartLearn(config.key)}
                            className={`px-2 py-0.5 rounded text-[10px] font-semibold transition-colors ${
                              isLearning
                                ? 'bg-amber-500 text-black animate-pulse'
                                : 'bg-zinc-800 hover:bg-zinc-700 text-zinc-300'
                            }`}
                          >
                            {isLearning ? 'WAIT' : 'LEARN'}
                          </button>
                          {assignedCc >= 0 && (
                            <button
                              type="button"
                              onClick={() => midiService.unmapCc(config.key)}
                              className="px-1.5 py-0.5 rounded bg-zinc-900 hover:bg-zinc-800 text-zinc-500 hover:text-zinc-200 text-[9px]"
                              title="Unmap CC"
                            >
                              ×
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}

                  {/* Switch 1 */}
                  <div
                    className={`p-2.5 rounded-lg border flex items-center justify-between gap-2 transition-all ${
                      learningTarget === 'switch1'
                        ? 'border-amber-400 bg-amber-500/10'
                        : 'bg-[#090b0e] border-zinc-800 hover:border-zinc-700'
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="font-bold text-zinc-200 text-[11px]">SWITCH 1</div>
                      <div className="text-[9px] text-zinc-500 truncate">VCF SLOPE (24dB/12dB)</div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <input
                        type="number"
                        min={0}
                        max={127}
                        placeholder="OFF"
                        value={ccMap.switch1 >= 0 ? ccMap.switch1 : ''}
                        onChange={(e) => handleManualCcChange('switch1', e.target.value)}
                        className="w-12 px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-700 text-zinc-200 text-[10px] font-bold text-center tabular-nums focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => handleStartLearn('switch1')}
                        className={`px-2 py-0.5 rounded text-[10px] font-semibold transition-colors ${
                          learningTarget === 'switch1'
                            ? 'bg-amber-500 text-black animate-pulse'
                            : 'bg-zinc-800 hover:bg-zinc-700 text-zinc-300'
                        }`}
                      >
                        {learningTarget === 'switch1' ? 'WAIT' : 'LEARN'}
                      </button>
                    </div>
                  </div>

                  {/* Switch 2 */}
                  <div
                    className={`p-2.5 rounded-lg border flex items-center justify-between gap-2 transition-all ${
                      learningTarget === 'switch2'
                        ? 'border-amber-400 bg-amber-500/10'
                        : 'bg-[#090b0e] border-zinc-800 hover:border-zinc-700'
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="font-bold text-zinc-200 text-[11px]">SWITCH 2</div>
                      <div className="text-[9px] text-zinc-500 truncate">POLY PAD / DRONE LATCH</div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <input
                        type="number"
                        min={0}
                        max={127}
                        placeholder="OFF"
                        value={ccMap.switch2 >= 0 ? ccMap.switch2 : ''}
                        onChange={(e) => handleManualCcChange('switch2', e.target.value)}
                        className="w-12 px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-700 text-zinc-200 text-[10px] font-bold text-center tabular-nums focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => handleStartLearn('switch2')}
                        className={`px-2 py-0.5 rounded text-[10px] font-semibold transition-colors ${
                          learningTarget === 'switch2'
                            ? 'bg-amber-500 text-black animate-pulse'
                            : 'bg-zinc-800 hover:bg-zinc-700 text-zinc-300'
                        }`}
                      >
                        {learningTarget === 'switch2' ? 'WAIT' : 'LEARN'}
                      </button>
                    </div>
                  </div>

                  {/* 4-Part Mixer CCs (Per-Channel) */}
                  {(
                    [
                      {
                        key: 'partVolume' as const,
                        title: 'MIX1 · PART VOLUME',
                        sub: 'Per-Channel Level (Def CC 07)',
                      },
                      {
                        key: 'partPan' as const,
                        title: 'MIX2 · PART PAN',
                        sub: 'Per-Channel Stereo Pan (Def CC 10)',
                      },
                      {
                        key: 'partSpaceSend' as const,
                        title: 'MIX3 · SPACE SEND',
                        sub: 'Master Space Bus Send (Def CC 94)',
                      },
                      {
                        key: 'part1Mute' as const,
                        title: 'MUTE CH1 · PART 1',
                        sub: '0-63 Active / 64-127 Mute (Def CC 85)',
                      },
                      {
                        key: 'part2Mute' as const,
                        title: 'MUTE CH2 · PART 2',
                        sub: '0-63 Active / 64-127 Mute (Def CC 86)',
                      },
                      {
                        key: 'part3Mute' as const,
                        title: 'MUTE CH3 · PART 3',
                        sub: '0-63 Active / 64-127 Mute (Def CC 87)',
                      },
                      {
                        key: 'part4Mute' as const,
                        title: 'MUTE CH4 · PART 4',
                        sub: '0-63 Active / 64-127 Mute (Def CC 88)',
                      },
                    ] as const
                  ).map((item) => {
                    const assignedCc = ccMap[item.key];
                    const isLearning = learningTarget === item.key;
                    return (
                      <div
                        key={item.key}
                        className={`p-2.5 rounded-lg border flex items-center justify-between gap-2 transition-all ${
                          isLearning
                            ? 'border-amber-400 bg-amber-500/10'
                            : 'bg-[#090b0e] border-zinc-800 hover:border-zinc-700'
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="font-bold text-zinc-200 text-[11px] truncate">
                            {item.title}
                          </div>
                          <div className="text-[9px] text-zinc-500 truncate">{item.sub}</div>
                        </div>
                        <div className="flex items-center gap-1 shrink-0">
                          <input
                            type="number"
                            min={0}
                            max={127}
                            placeholder="OFF"
                            value={assignedCc >= 0 ? assignedCc : ''}
                            onChange={(e) => handleManualCcChange(item.key, e.target.value)}
                            className="w-12 px-1.5 py-0.5 rounded bg-zinc-950 border border-zinc-700 text-zinc-200 text-[10px] font-bold text-center tabular-nums focus:outline-none focus:border-zinc-500"
                            title="MIDI CC number (0-127, clear to unmap)"
                          />
                          <button
                            type="button"
                            onClick={() => handleStartLearn(item.key)}
                            className={`px-2 py-0.5 rounded text-[10px] font-semibold transition-colors ${
                              isLearning
                                ? 'bg-amber-500 text-black animate-pulse'
                                : 'bg-zinc-800 hover:bg-zinc-700 text-zinc-300'
                            }`}
                          >
                            {isLearning ? 'WAIT' : 'LEARN'}
                          </button>
                          {assignedCc >= 0 && (
                            <button
                              type="button"
                              onClick={() => midiService.unmapCc(item.key)}
                              className="px-1.5 py-0.5 rounded bg-zinc-900 hover:bg-zinc-800 text-zinc-500 hover:text-zinc-200 text-[9px]"
                              title="Unmap CC"
                            >
                              ×
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}

                  {/* Standard Fixed Controllers */}
                  <div className="p-2.5 rounded-lg border bg-[#090b0e] border-zinc-800 flex items-center justify-between">
                    <div>
                      <div className="font-bold text-zinc-200 text-[11px]">MOD WHEEL & SUSTAIN</div>
                      <div className="text-[9px] text-zinc-500">CC 01 MATRIX · CC 64 HOLD</div>
                    </div>
                    <span className="text-[9px] text-zinc-400 font-bold">FIXED</span>
                  </div>
                </div>
              </div>

              {/* Real-Time MIDI Traffic Monitor */}
              <div className="space-y-2">
                <div className="flex items-center justify-between text-zinc-300">
                  <div className="flex items-center gap-2">
                    <Activity className="w-3.5 h-3.5 text-zinc-400" />
                    <span className="font-bold">REAL-TIME MIDI TRAFFIC MONITOR</span>
                  </div>
                  <span className="text-[10px] text-zinc-500">Recent incoming events</span>
                </div>

                <div className="p-2.5 rounded bg-[#060709] border border-zinc-800/90 h-28 overflow-y-auto space-y-1 font-mono text-[10px]">
                  {logs.length === 0 ? (
                    <div className="text-zinc-600 italic py-2 text-center">
                      Awaiting MIDI events... Play a note, move a CC knob, or send a Program Change.
                    </div>
                  ) : (
                    logs.map((log) => (
                      <div
                        key={log.id}
                        className="flex items-center justify-between py-0.5 border-b border-zinc-900/60"
                      >
                        <div className="flex items-center gap-2">
                          <span className="text-zinc-600 tabular-nums">
                            {new Date(log.timestamp).toLocaleTimeString().slice(3)}
                          </span>
                          <span
                            className={`font-semibold ${
                              log.type === 'noteOn'
                                ? 'text-emerald-400'
                                : log.type === 'noteOff'
                                ? 'text-zinc-500'
                                : log.type === 'cc'
                                ? 'text-amber-400'
                                : log.type === 'pitchBend'
                                ? 'text-sky-400'
                                : 'text-purple-400'
                            }`}
                          >
                            [{log.type.toUpperCase()}]
                          </span>
                          <span className="text-zinc-300">{log.description}</span>
                        </div>
                        <span className="text-zinc-500">CH {log.channel}</span>
                      </div>
                    ))
                  )}
                </div>
              </div>
            </>
          )}

          {/* ============================================================== */}
          {/* TAB 2: PRESET MIDI PROGRAM CHANGE MAPPER                       */}
          {/* ============================================================== */}
          {activeTab === 'pc' && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-zinc-800">
                <div>
                  <h3 className="font-bold text-zinc-100 text-xs">
                    PRESET MIDI PROGRAM CHANGE MAP (0xC0 · PC 0–127)
                  </h3>
                  <p className="text-[10px] text-zinc-400 mt-0.5">
                    Assign any MIDI Program Change number (0–127) to recall a Factory or User preset. Unmapped PC numbers fall back to bank slot order.
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={handleExportPresetCsv}
                    className="flex items-center gap-1 px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-[10px] font-semibold transition-colors"
                    title="Export Name, Category, Factory/User, Bank, PC as CSV"
                  >
                    <Download className="w-3 h-3" />
                    <span>EXPORT CSV</span>
                  </button>
                  <button
                    type="button"
                    onClick={handleExportPresetJson}
                    className="flex items-center gap-1 px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-[10px] font-semibold transition-colors"
                    title="Export Name, Category, Factory/User, Bank, PC + Parameters as JSON"
                  >
                    <Download className="w-3 h-3" />
                    <span>EXPORT JSON</span>
                  </button>
                  <button
                    type="button"
                    onClick={handleAutoAssignPc}
                    className="px-2.5 py-1 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-[10px] font-semibold transition-colors"
                  >
                    AUTO-MAP 0..{patches.length - 1}
                  </button>
                  <button
                    type="button"
                    onClick={() => midiService.resetPcMap()}
                    className="flex items-center gap-1 px-2.5 py-1 rounded bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-zinc-400 hover:text-zinc-200 text-[10px] transition-colors"
                  >
                    <RefreshCw className="w-3 h-3" />
                    <span>RESET MAP</span>
                  </button>
                </div>
              </div>

              {learningPcPatchId && (
                <div className="p-2.5 rounded bg-amber-500/10 border border-amber-500/40 text-amber-300 flex items-center justify-between animate-pulse">
                  <span className="flex items-center gap-2">
                    <Disc className="w-4 h-4 animate-spin" />
                    <span>
                      PC LEARN ACTIVE: Send a MIDI Program Change (0–127) from your controller or DAW to bind preset{' '}
                      <strong>{patches.find((p) => p.id === learningPcPatchId)?.name}</strong>...
                    </span>
                  </span>
                  <button
                    type="button"
                    onClick={() => midiService.cancelPcLearn()}
                    className="px-2 py-0.5 rounded bg-zinc-800 hover:bg-zinc-700 text-white text-[10px]"
                  >
                    CANCEL
                  </button>
                </div>
              )}

              <div className="border border-zinc-800 rounded-lg overflow-hidden">
                <div className="grid grid-cols-[64px_1fr_84px_110px_130px] gap-2 px-3 py-2 bg-[#08090c] border-b border-zinc-800 text-[10px] font-bold text-zinc-500 uppercase">
                  <span>SLOT</span>
                  <span>PRESET NAME</span>
                  <span>TYPE</span>
                  <span className="text-center">MIDI PC (0–127)</span>
                  <span className="text-right">ACTIONS</span>
                </div>

                <div className="divide-y divide-zinc-800/70 max-h-[380px] overflow-y-auto bg-[#0a0c10]">
                  {patches.map((patch, idx) => {
                    const customPc = getEffectivePcForPatch(patch.id);
                    const isLearningThis = learningPcPatchId === patch.id;
                    const isActivePatch = currentPatch.id === patch.id;

                    return (
                      <div
                        key={patch.id}
                        className={`grid grid-cols-[64px_1fr_84px_110px_130px] gap-2 items-center px-3 py-2 text-[11px] transition-colors ${
                          isLearningThis
                            ? 'bg-amber-500/10'
                            : isActivePatch
                            ? 'bg-zinc-900/80'
                            : 'hover:bg-zinc-900/40'
                        }`}
                      >
                        <span className={`font-bold tabular-nums ${isActivePatch ? themeAccent.text : 'text-zinc-400'}`}>
                          {patch.number}
                        </span>

                        <div className="min-w-0">
                          <div className="font-semibold text-zinc-200 truncate">
                            {patch.name}
                          </div>
                          <div className="text-[9px] text-zinc-500">
                            {patch.category} · {patch.isUser ? 'USER' : 'FACTORY'}
                          </div>
                        </div>

                        <span className="text-[10px] text-zinc-500">
                          {customPc !== null ? 'CUSTOM' : `DEF #${idx}`}
                        </span>

                        <div className="flex items-center justify-center gap-1">
                          <input
                            type="number"
                            min={0}
                            max={127}
                            placeholder={String(idx)}
                            value={customPc !== null ? customPc : ''}
                            onChange={(e) => {
                              const raw = e.target.value.trim();
                              if (raw === '') {
                                midiService.removePcMappingForPatch(patch.id);
                              } else {
                                const num = Number(raw);
                                if (!Number.isNaN(num)) {
                                  midiService.setPcMapping(num, patch.id);
                                }
                              }
                            }}
                            className="w-16 px-2 py-1 rounded bg-zinc-950 border border-zinc-700 text-zinc-100 text-[11px] font-bold text-center tabular-nums focus:outline-none focus:border-zinc-500"
                            title="MIDI Program Change number (0-127)"
                          />
                        </div>

                        <div className="flex items-center justify-end gap-1">
                          <button
                            type="button"
                            onClick={() => handleStartPcLearn(patch.id)}
                            className={`px-2 py-1 rounded text-[10px] font-semibold transition-colors ${
                              isLearningThis
                                ? 'bg-amber-500 text-black animate-pulse'
                                : 'bg-zinc-800 hover:bg-zinc-700 text-zinc-300'
                            }`}
                          >
                            {isLearningThis ? 'WAIT' : 'LEARN'}
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              if (customPc !== null) {
                                midiService.triggerProgramChange(customPc);
                              } else {
                                onSelectPatch(patch);
                              }
                            }}
                            className="px-2 py-1 rounded bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-zinc-300 hover:text-white text-[10px]"
                            title="Test recall this preset"
                          >
                            TEST
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>
          )}

          {/* ============================================================== */}
          {/* TAB 3: AUTHENTIC HARDWARE MIDI IMPLEMENTATION CHART            */}
          {/* ============================================================== */}
          {activeTab === 'chart' && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-zinc-800">
                <div>
                  <h3 className="font-bold text-zinc-100 text-xs">
                    SY.CORE RS-802 · MIDI IMPLEMENTATION CHART (REV 2.0)
                  </h3>
                  <p className="text-[10px] text-zinc-400 mt-0.5">
                    Live specification reflecting your active CC mappings, Modulation Matrix, and Program Change capabilities.
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={handleExportCcJson}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-100 text-[10px] font-bold transition-colors"
                    title="Export active MIDI CC mapping as JSON"
                  >
                    <Download className="w-3.5 h-3.5" />
                    <span>EXPORT CC JSON</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      void handleCopyChart();
                    }}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-[10px] font-bold transition-colors"
                  >
                    {chartCopied ? (
                      <>
                        <Check className="w-3.5 h-3.5 text-emerald-400" />
                        <span className="text-emerald-300">COPIED CHART (.TXT)</span>
                      </>
                    ) : (
                      <>
                        <Copy className="w-3.5 h-3.5" />
                        <span>COPY CHART (.TXT)</span>
                      </>
                    )}
                  </button>
                </div>
              </div>

              {/* Standard MIDI Implementation Table */}
              <div className="border border-zinc-800 rounded-lg overflow-hidden">
                <table className="w-full text-left border-collapse text-[11px]">
                  <thead>
                    <tr className="bg-[#08090c] border-b border-zinc-800 text-zinc-400 text-[10px] uppercase">
                      <th className="py-2 px-3 border-r border-zinc-800">Function</th>
                      <th className="py-2 px-3 border-r border-zinc-800 text-center w-24">Transmitted</th>
                      <th className="py-2 px-3 border-r border-zinc-800 text-center w-28">Recognized</th>
                      <th className="py-2 px-3">Remarks</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-zinc-800/70 bg-[#0a0c10] text-zinc-300">
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Basic Channel (Default / Changed)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X / X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        OMNI / 1–16
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        Active: {selectedChannel === 0 ? 'Omni (All Channels)' : `Channel ${selectedChannel}`}
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Mode (Default / Messages)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        Mode 3
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        4-Part Multitimbral (Default CH 1–4) · 16-Voice Pool / Drone Latch
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Note Number (True Voice)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        0 – 127
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">Full MIDI range (C-1 to G9)</td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Velocity (Note ON / Note OFF)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X / X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        O / X
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">9nH v=1–127 (v=0 treated as Note OFF)</td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        After Touch (Poly / Channel)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X / X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X / X</td>
                      <td className="py-1.5 px-3 text-zinc-500">Not implemented</td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Pitch Bend
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        O
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        14-bit (EnH) · Routed via Modulation Matrix (default ±2 semitones)
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Control Change (Mod Wheel)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        CC 01
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        Routed via Modulation Matrix (any synth/FX destination)
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Control Change (Sustain / Switches)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        CC {ccMap.sustain}, {ccMap.switch1 >= 0 ? ccMap.switch1 : '—'},{' '}
                        {ccMap.switch2 >= 0 ? ccMap.switch2 : '—'}
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        Sustain Hold (64), Switch 1 VCF Slope, Switch 2 Poly/Drone Latch
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Control Change (Part Mixer: Vol / Pan / Space)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        CC {ccMap.partVolume >= 0 ? String(ccMap.partVolume).padStart(2, '0') : '—'},{' '}
                        {ccMap.partPan >= 0 ? String(ccMap.partPan).padStart(2, '0') : '—'},{' '}
                        {ccMap.partSpaceSend >= 0 ? String(ccMap.partSpaceSend).padStart(2, '0') : '—'}
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        Per-channel Volume (07), Pan (10, 64=C), Master Space Bus Send (94) · Learnable
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Control Change (Part Mute CH1–CH4)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        CC {ccMap.part1Mute >= 0 ? String(ccMap.part1Mute).padStart(2, '0') : '—'},{' '}
                        {ccMap.part2Mute >= 0 ? String(ccMap.part2Mute).padStart(2, '0') : '—'},{' '}
                        {ccMap.part3Mute >= 0 ? String(ccMap.part3Mute).padStart(2, '0') : '—'},{' '}
                        {ccMap.part4Mute >= 0 ? String(ccMap.part4Mute).padStart(2, '0') : '—'}
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        Direct Mute for Part 1–4 (0-63 Active, 64-127 Muted) · Any MIDI Channel · Learnable
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Control Change (16 Synth Encoders)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        O (Learnable)
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">See active CC parameter map below</td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Program Change
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        O (0 – 127)
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">
                        CnH · Custom PC-to-Preset table + default bank slot order
                      </td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        System Exclusive / Real Time
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 text-zinc-500">Filtered at driver / Web MIDI layer</td>
                    </tr>
                    <tr>
                      <td className="py-1.5 px-3 border-r border-zinc-800 font-semibold text-zinc-200">
                        Aux Messages (All Sound / Notes Off)
                      </td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center text-zinc-500">X</td>
                      <td className="py-1.5 px-3 border-r border-zinc-800 text-center font-bold text-emerald-400">
                        CC 120 / 123
                      </td>
                      <td className="py-1.5 px-3 text-zinc-400">Silences latched drones & active voices</td>
                    </tr>
                  </tbody>
                </table>
              </div>

              {/* Active CC Table Summary */}
              <div>
                <div className="text-[10px] font-bold text-zinc-400 uppercase mb-2">
                  ACTIVE CONTROL CHANGE (CC) REFERENCE TABLE
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-1.5 text-[10px]">
                  {(
                    [
                      { id: 'partVolume', label: 'MIX1 PART VOLUME', cc: ccMap.partVolume },
                      { id: 'partPan', label: 'MIX2 PART PAN', cc: ccMap.partPan },
                      { id: 'partSpaceSend', label: 'MIX3 SPACE SEND', cc: ccMap.partSpaceSend },
                      { id: 'part1Mute', label: 'MUTE CH1 (PART 1)', cc: ccMap.part1Mute },
                      { id: 'part2Mute', label: 'MUTE CH2 (PART 2)', cc: ccMap.part2Mute },
                      { id: 'part3Mute', label: 'MUTE CH3 (PART 3)', cc: ccMap.part3Mute },
                      { id: 'part4Mute', label: 'MUTE CH4 (PART 4)', cc: ccMap.part4Mute },
                    ] as const
                  ).map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between px-2.5 py-1.5 rounded bg-[#08090c] border border-zinc-800/80"
                    >
                      <span className="text-zinc-300 truncate">{item.label}</span>
                      <span
                        className={`font-bold tabular-nums ml-2 ${
                          item.cc >= 0 ? themeAccent.text : 'text-zinc-600'
                        }`}
                      >
                        {item.cc >= 0 ? `CC ${String(item.cc).padStart(2, '0')}` : 'OFF'}
                      </span>
                    </div>
                  ))}
                  {ENCODER_CONFIGS.map((cfg) => {
                    const cc = ccMap[cfg.key];
                    return (
                      <div
                        key={cfg.key}
                        className="flex items-center justify-between px-2.5 py-1.5 rounded bg-[#08090c] border border-zinc-800/80"
                      >
                        <span className="text-zinc-300 truncate">
                          {cfg.page}{cfg.index} {cfg.label}
                        </span>
                        <span
                          className={`font-bold tabular-nums ml-2 ${
                            cc >= 0 ? themeAccent.text : 'text-zinc-600'
                          }`}
                        >
                          {cc >= 0 ? `CC ${String(cc).padStart(2, '0')}` : 'OFF'}
                        </span>
                      </div>
                    );
                  })}
                </div>
              </div>

              <div className="text-[10px] text-zinc-500">
                Legend: <strong className="text-emerald-400">O</strong> = Supported / Recognized ·{' '}
                <strong className="text-zinc-400">X</strong> = Not Supported / Not Transmitted
              </div>
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div className="flex items-center justify-between px-5 py-3 border-t border-zinc-800 bg-[#090b0e]">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleTestNote}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-xs transition-colors"
              title="Send test note (C4)"
            >
              <Play className="w-3 h-3" />
              <span>TEST NOTE (C4)</span>
            </button>
            <button
              type="button"
              onClick={handlePanic}
              className="flex items-center gap-1.5 px-3 py-1.5 rounded bg-red-950/40 hover:bg-red-900/50 text-red-300 border border-red-900/60 text-xs transition-colors"
              title="All Notes Off"
            >
              <span>PANIC (ALL OFF)</span>
            </button>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="px-4 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 text-white font-semibold text-xs transition-colors"
          >
            CLOSE
          </button>
        </div>
      </div>
    </div>
  );
};
