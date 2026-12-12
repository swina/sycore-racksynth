/**
 * Dual-Mode MIDI Service
 * - In Tauri Native Desktop mode: uses Rust `midir` directly (zero WebView audio latency)
 * - In Browser Preview mode: falls back to Web MIDI API
 */

import { EncoderKey, PartIndex, PartMixSettings } from '../types/synth';
import { ENCODER_CONFIGS } from '../data/synthPresets';
import { synthAudio } from '../audio/synthEngine';
import {
  isTauriRuntime,
  listenNativeMidi,
  nativeMidiConnect,
  nativeMidiListDevices,
  nativeMidiSetChannel,
  nativeMidiSetPartChannels,
} from '../native/tauriBridge';

export type MidiLearningTarget =
  | EncoderKey
  | 'switch1'
  | 'switch2'
  | 'partVolume'
  | 'partPan'
  | 'partSpaceSend'
  | 'part1Mute'
  | 'part2Mute'
  | 'part3Mute'
  | 'part4Mute';

export interface MidiDevice {
  id: string;
  name: string;
  manufacturer: string;
  state: string;
}

export interface MidiEventLog {
  id: string;
  timestamp: number;
  type: 'noteOn' | 'noteOff' | 'cc' | 'pitchBend' | 'programChange' | 'other';
  channel: number;
  data1?: number;
  data2?: number;
  description: string;
}

export type MidiStatus = 'unsupported' | 'disconnected' | 'connecting' | 'connected' | 'error';

export interface MidiCcMap {
  detune: number;
  cutoff: number;
  resonance: number;
  attack: number;
  decay: number;
  drive: number;
  lfoRate: number;
  reverbMix: number;
  oscMix: number;
  subLevel: number;
  noiseLevel: number;
  osc2Interval: number;
  drift: number;
  lfoDepth: number;
  shimmer: number;
  spaceDecay: number;
  switch1: number;
  switch2: number;
  sustain: number;
  partVolume: number;
  partPan: number;
  partSpaceSend: number;
  part1Mute: number;
  part2Mute: number;
  part3Mute: number;
  part4Mute: number;
}

export const DEFAULT_CC_MAP: MidiCcMap = {
  detune: 13,       // OSC Spread
  cutoff: 74,       // Filter Cutoff
  resonance: 71,    // Filter Resonance
  attack: 73,       // Attack / Swell Rise
  decay: 72,        // Release / Tail Fall
  drive: 12,        // Tape Drive
  lfoRate: 76,      // LFO Speed
  reverbMix: 91,    // Space Wet Mix
  oscMix: 14,       // OSC 1/2 Mix
  subLevel: 15,     // Sub Oscillator Level
  noiseLevel: 16,   // Noise Texture Level
  osc2Interval: 17, // OSC 2 Interval
  drift: 18,        // Analog Drift
  lfoDepth: 77,     // LFO Depth
  shimmer: 93,      // Octave Shimmer
  spaceDecay: 92,   // Space Tail Size
  switch1: 80,      // Filter Slope (24dB / 12dB)
  switch2: 81,      // Voice Mode (POLY / DRONE LATCH)
  sustain: 64,      // Damper / Sustain Pedal
  partVolume: 7,    // Part Mixer Channel Volume (MIDI Standard CC#7)
  partPan: 10,      // Part Mixer Stereo Pan (MIDI Standard CC#10)
  partSpaceSend: 94,// Part Mixer Master Space Bus Send (CC#94)
  part1Mute: 85,    // Mute Part 1 / CH 1 (0-63 Active, 64-127 Muted)
  part2Mute: 86,    // Mute Part 2 / CH 2 (0-63 Active, 64-127 Muted)
  part3Mute: 87,    // Mute Part 3 / CH 3 (0-63 Active, 64-127 Muted)
  part4Mute: 88,    // Mute Part 4 / CH 4 (0-63 Active, 64-127 Muted)
};

export type MidiPcMap = Record<number, string>; // MIDI PC 0..127 -> SynthPatch.id

export interface MidiCcExportEntry {
  cc: number | null;
  parameter: string;
  slot: string;
  name: string;
  description: string;
  group: 'Page A' | 'Page B' | 'Mixer' | 'Switch' | 'Fixed' | 'System';
  type: 'continuous' | 'toggle' | 'trigger';
  min?: number;
  max?: number;
  unit?: string;
  values?: string;
  learnable: boolean;
}

export function exportMidiCcMapJson(ccMap: MidiCcMap, channel: number): string {
  const controllers: MidiCcExportEntry[] = [
    {
      cc: 1,
      parameter: 'modWheel',
      slot: 'MW',
      name: 'MOD WHEEL',
      description: 'Routed via Modulation Matrix (0..100%)',
      group: 'Fixed',
      type: 'continuous',
      min: 0,
      max: 100,
      unit: '%',
      learnable: false,
    },
    ...ENCODER_CONFIGS.map((cfg): MidiCcExportEntry => {
      const assigned = ccMap[cfg.key];
      return {
        cc: assigned >= 0 ? assigned : null,
        parameter: cfg.key,
        slot: `${cfg.page}${cfg.index}`,
        name: cfg.label,
        description: cfg.subLabel,
        group: cfg.page === 'A' ? 'Page A' : 'Page B',
        type: 'continuous',
        min: cfg.min,
        max: cfg.max,
        unit: cfg.unit,
        learnable: true,
      };
    }),
    {
      cc: ccMap.partVolume >= 0 ? ccMap.partVolume : null,
      parameter: 'partVolume',
      slot: 'MIX1',
      name: 'PART VOLUME',
      description: 'Per-channel Part Mixer level (0..100%)',
      group: 'Mixer',
      type: 'continuous',
      min: 0,
      max: 100,
      unit: '%',
      learnable: true,
    },
    {
      cc: ccMap.partPan >= 0 ? ccMap.partPan : null,
      parameter: 'partPan',
      slot: 'MIX2',
      name: 'PART PAN',
      description: 'Per-channel Part Mixer stereo pan (64 = Center)',
      group: 'Mixer',
      type: 'continuous',
      min: -100,
      max: 100,
      unit: '',
      learnable: true,
    },
    {
      cc: ccMap.partSpaceSend >= 0 ? ccMap.partSpaceSend : null,
      parameter: 'partSpaceSend',
      slot: 'MIX3',
      name: 'PART SPACE SEND',
      description: 'Per-channel send into shared Master Space & Shimmer bus',
      group: 'Mixer',
      type: 'continuous',
      min: 0,
      max: 100,
      unit: '%',
      learnable: true,
    },
    ...(
      [
        { key: 'part1Mute', slot: 'MUTE1', label: 'MUTE CH1 (PART 1)', part: 1 },
        { key: 'part2Mute', slot: 'MUTE2', label: 'MUTE CH2 (PART 2)', part: 2 },
        { key: 'part3Mute', slot: 'MUTE3', label: 'MUTE CH3 (PART 3)', part: 3 },
        { key: 'part4Mute', slot: 'MUTE4', label: 'MUTE CH4 (PART 4)', part: 4 },
      ] as const
    ).map((m) => ({
      cc: ccMap[m.key] >= 0 ? ccMap[m.key] : null,
      parameter: m.key,
      slot: m.slot,
      name: m.label,
      description: `Direct Mute toggle for Part ${m.part} / CH ${m.part} (works from any MIDI channel)`,
      group: 'Mixer' as const,
      type: 'toggle' as const,
      values: '0-63: Active / 64-127: Muted',
      learnable: true,
    })),
    {
      cc: ccMap.switch1 >= 0 ? ccMap.switch1 : null,
      parameter: 'switch1',
      slot: 'SW1',
      name: 'SWITCH 1 (VCF SLOPE)',
      description: 'Filter Slope selector',
      group: 'Switch',
      type: 'toggle',
      values: '0-63: 24dB Ladder / 64-127: 12dB SVF',
      learnable: true,
    },
    {
      cc: ccMap.switch2 >= 0 ? ccMap.switch2 : null,
      parameter: 'switch2',
      slot: 'SW2',
      name: 'SWITCH 2 (VOICE MODE)',
      description: 'Poly Pad / Drone Latch mode toggle',
      group: 'Switch',
      type: 'toggle',
      values: '0-63: Poly Pad / 64-127: Drone Latch',
      learnable: true,
    },
    {
      cc: ccMap.sustain >= 0 ? ccMap.sustain : null,
      parameter: 'sustain',
      slot: 'SUS',
      name: 'SUSTAIN PEDAL',
      description: 'Damper / Hold pedal',
      group: 'Fixed',
      type: 'toggle',
      values: '0-63: OFF / 64-127: HOLD',
      learnable: false,
    },
    {
      cc: 120,
      parameter: 'allSoundOff',
      slot: 'AUX',
      name: 'ALL SOUND OFF',
      description: 'Immediate audio panic',
      group: 'System',
      type: 'trigger',
      learnable: false,
    },
    {
      cc: 123,
      parameter: 'allNotesOff',
      slot: 'AUX',
      name: 'ALL NOTES OFF',
      description: 'Releases all active and latched voices',
      group: 'System',
      type: 'trigger',
      learnable: false,
    },
  ];

  return JSON.stringify(
    {
      format: 'sycore-rs802-midi-cc',
      version: 1,
      device: 'SY.CORE RS-802',
      exportedAt: new Date().toISOString(),
      midiChannel: channel === 0 ? 'OMNI' : channel,
      ccMap: { ...ccMap },
      controllers,
    },
    null,
    2
  );
}

type ParamChangeHandler = (key: EncoderKey, value: number, part: PartIndex) => void;
type PartMixChangeHandler = (part: PartIndex, mix: Partial<PartMixSettings>) => void;
type SwitchChangeHandler = (which: 1 | 2, value: boolean, part: PartIndex) => void;
type PatchChangeHandler = (pcNumber: number, mappedPatchId: string | undefined, part: PartIndex) => void;
type StatusChangeHandler = (status: MidiStatus, message?: string) => void;
type DeviceChangeHandler = (devices: MidiDevice[]) => void;
type ActivityHandler = (event: MidiEventLog) => void;
type MappingChangeHandler = () => void;

class MidiService {
  private readonly nativeMode: boolean = isTauriRuntime();
  private nativeInitialized = false;
  private static readonly MIDI_IN_CONFIG_STORAGE_KEY = 'racksynth_midi_in_config';

  private midiAccess: MIDIAccess | null = null;
  private status: MidiStatus = 'disconnected';
  private selectedDeviceId: string = 'all';
  private savedDeviceName: string | null = null;
  private selectedChannel: number = 0; // 0 = Omni (respect per-part channels), 1-16 = global channel gate
  private partChannels: [number, number, number, number] = [1, 2, 3, 4]; // -1=OFF, 0=OMNI, 1..16=CH
  private devices: MidiDevice[] = [];
  private ccMap: MidiCcMap = { ...DEFAULT_CC_MAP };
  private pcMap: MidiPcMap = {};
  private learningTarget: MidiLearningTarget | null = null;
  private learningPcPatchId: string | null = null;
  private recentLogs: MidiEventLog[] = [];

  // Listeners
  private onParamChangeListeners: Set<ParamChangeHandler> = new Set();
  private onPartMixChangeListeners: Set<PartMixChangeHandler> = new Set();
  private onSwitchChangeListeners: Set<SwitchChangeHandler> = new Set();
  private onPatchChangeListeners: Set<PatchChangeHandler> = new Set();
  private onStatusChangeListeners: Set<StatusChangeHandler> = new Set();
  private onDeviceChangeListeners: Set<DeviceChangeHandler> = new Set();
  private onActivityListeners: Set<ActivityHandler> = new Set();
  private onMappingChangeListeners: Set<MappingChangeHandler> = new Set();

  constructor() {
    try {
      const savedMap = localStorage.getItem('racksynth_midi_cc_map');
      if (savedMap) {
        this.ccMap = { ...DEFAULT_CC_MAP, ...JSON.parse(savedMap) };
      }
      const savedPc = localStorage.getItem('racksynth_midi_pc_map');
      if (savedPc) {
        const parsed = JSON.parse(savedPc);
        if (parsed && typeof parsed === 'object') {
          this.pcMap = parsed;
        }
      }
      const savedMidiIn = localStorage.getItem(MidiService.MIDI_IN_CONFIG_STORAGE_KEY);
      if (savedMidiIn) {
        const parsed = JSON.parse(savedMidiIn) as {
          deviceId?: unknown;
          deviceName?: unknown;
          channel?: unknown;
        };
        if (typeof parsed.deviceId === 'string' && parsed.deviceId.length > 0) {
          this.selectedDeviceId = parsed.deviceId;
        }
        if (typeof parsed.deviceName === 'string' && parsed.deviceName.length > 0) {
          this.savedDeviceName = parsed.deviceName;
        }
        if (typeof parsed.channel === 'number' && parsed.channel >= 0 && parsed.channel <= 16) {
          this.selectedChannel = Math.round(parsed.channel);
        }
      }
    } catch {
      // Ignore localStorage errors
    }
  }

  private persistMidiInConfig() {
    try {
      localStorage.setItem(
        MidiService.MIDI_IN_CONFIG_STORAGE_KEY,
        JSON.stringify({
          deviceId: this.selectedDeviceId,
          deviceName: this.savedDeviceName,
          channel: this.selectedChannel,
        })
      );
    } catch {
      // Ignore localStorage errors
    }
  }

  public isNativeMode(): boolean {
    return this.nativeMode;
  }

  public isSupported(): boolean {
    if (this.nativeMode) return true;
    return typeof navigator !== 'undefined' && 'requestMIDIAccess' in navigator;
  }

  public async init(): Promise<boolean> {
    if (this.nativeMode) {
      if (this.nativeInitialized) return true;
      try {
        this.setStatus('connecting', 'Connecting native OS MIDI ports (midir)...');

        // Scan available native ports first so saved MIDI IN port can be matched by name
        // even if Windows USB port indices shifted after reboot
        const availableDevs = await nativeMidiListDevices();
        let targetDeviceId = this.selectedDeviceId;

        if (targetDeviceId !== 'all') {
          const matchedByName = this.savedDeviceName
            ? availableDevs.find((d) => d.name === this.savedDeviceName)
            : undefined;
          const matchedById = availableDevs.find((d) => d.id === targetDeviceId);

          if (matchedByName) {
            targetDeviceId = matchedByName.id;
            this.selectedDeviceId = matchedByName.id;
          } else if (matchedById) {
            targetDeviceId = matchedById.id;
            this.savedDeviceName = matchedById.name;
          } else {
            // Previously saved device is currently disconnected: fall back safely to 'all'
            targetDeviceId = 'all';
            this.selectedDeviceId = 'all';
          }
        }

        const devs = await nativeMidiConnect(targetDeviceId);
        this.devices = devs;
        this.onDeviceChangeListeners.forEach((cb) => cb(devs));

        await listenNativeMidi((packet) => {
          if (this.selectedDeviceId === 'all' || this.selectedDeviceId === packet.deviceId) {
            this.processMidiBytes(packet.bytes, true);
          }
        });

        this.nativeInitialized = true;
        void nativeMidiSetChannel(this.selectedChannel).catch(() => {});
        void nativeMidiSetPartChannels(this.partChannels).catch(() => {});
        this.setStatus('connected', `${devs.length} native MIDI device(s) detected`);
        return true;
      } catch (err: unknown) {
        const msg = err instanceof Error ? err.message : 'Native MIDI initialization failed';
        this.setStatus('error', msg);
        return false;
      }
    }

    // Browser preview Web MIDI disabled so standalone desktop testing has exclusive MIDI access
    this.devices = [];
    this.setStatus('disconnected', 'Browser MIDI disabled (desktop standalone active)');
    return false;
  }

  public async refreshDevices(): Promise<MidiDevice[]> {
    if (this.nativeMode) {
      const devs = await nativeMidiListDevices();
      this.devices = devs;
      this.onDeviceChangeListeners.forEach((cb) => cb(devs));
      return devs;
    }
    this.devices = [];
    return [];
  }

  private setStatus(status: MidiStatus, message?: string) {
    this.status = status;
    this.onStatusChangeListeners.forEach((cb) => cb(status, message));
  }

  private updateDeviceList() {
    if (!this.midiAccess) {
      this.devices = [];
      return;
    }

    const list: MidiDevice[] = [];
    const inputs = this.midiAccess.inputs.values();
    for (const input of inputs) {
      list.push({
        id: input.id,
        name: input.name || `MIDI Device (${input.id})`,
        manufacturer: input.manufacturer || 'Generic',
        state: input.state || 'connected',
      });
    }

    this.devices = list;
    this.onDeviceChangeListeners.forEach((cb) => cb(list));
  }

  private bindInputs() {
    if (!this.midiAccess) return;

    const inputs = this.midiAccess.inputs.values();
    for (const input of inputs) {
      input.onmidimessage = (event: MIDIMessageEvent) => {
        if (this.selectedDeviceId === 'all' || this.selectedDeviceId === input.id) {
          if (event.data) {
            this.processMidiBytes(event.data, false);
          }
        }
      };
    }
  }

  /**
   * Process incoming raw MIDI bytes.
   * When `alreadyRoutedToAudio` is true (native midir fast-path), audio note/bend/sustain
   * commands were already sent directly to the Rust cpal thread so we skip duplicating them
   * while still running CC mapping, MIDI Learn, and UI synchronization.
   */
  private processMidiBytes(data: Uint8Array | number[], alreadyRoutedToAudio: boolean) {
    if (!data || data.length < 1) return;

    const statusByte = data[0];
    const messageType = statusByte & 0xf0;
    const channel = (statusByte & 0x0f) + 1; // 1-16

    if (this.selectedChannel !== 0 && this.selectedChannel !== channel) {
      return;
    }

    const data1 = data[1] ?? 0;
    const data2 = data[2] ?? 0;

    // Matching parts for this MIDI channel (1..16)
    const matchingParts = this.getMatchingPartsForChannel(channel);
    const partTag =
      matchingParts.length > 0
        ? ` [P${matchingParts.map((p) => p + 1).join(',')}]`
        : '';

    let logType: MidiEventLog['type'] = 'other';
    let description = '';

    switch (messageType) {
      case 0x90: { // Note On
        const note = data1;
        const velocity = data2;
        if (velocity > 0) {
          logType = 'noteOn';
          description = `Note ON: ${this.midiNoteToName(note)} (${note}) Vel: ${velocity}${partTag}`;
          if (!alreadyRoutedToAudio) {
            for (const p of matchingParts) {
              synthAudio.noteOn(note, velocity / 127, p);
            }
          }
        } else {
          logType = 'noteOff';
          description = `Note OFF: ${this.midiNoteToName(note)} (${note})${partTag}`;
          if (!alreadyRoutedToAudio) {
            for (const p of matchingParts) {
              synthAudio.noteOff(note, p);
            }
          }
        }
        break;
      }

      case 0x80: { // Note Off
        const note = data1;
        logType = 'noteOff';
        description = `Note OFF: ${this.midiNoteToName(note)} (${note})${partTag}`;
        if (!alreadyRoutedToAudio) {
          for (const p of matchingParts) {
            synthAudio.noteOff(note, p);
          }
        }
        break;
      }

      case 0xB0: { // Control Change (CC)
        const ccNum = data1;
        const ccVal = data2;
        logType = 'cc';
        description = `CC ${ccNum}: ${ccVal}${partTag}`;

        // MIDI Learn always captures regardless of part channel filter
        if (this.learningTarget) {
          const learnedTarget = this.learningTarget;
          this.learningTarget = null;
          this.mapCc(learnedTarget, ccNum);
          description = `MIDI LEARN: CC ${ccNum} -> ${learnedTarget.toUpperCase()}`;
          break;
        }

        // Direct Part 1-4 Mute CCs (work across any allowed MIDI channel)
        const muteBindings: [PartIndex, number][] = [
          [0, this.ccMap.part1Mute],
          [1, this.ccMap.part2Mute],
          [2, this.ccMap.part3Mute],
          [3, this.ccMap.part4Mute],
        ];
        let handledDirectMute = false;
        for (const [partIdx, muteCc] of muteBindings) {
          if (muteCc >= 0 && ccNum === muteCc) {
            const mute = ccVal >= 64;
            this.onPartMixChangeListeners.forEach((cb) => cb(partIdx, { mute }));
            description = `Mute CH${partIdx + 1} (P${partIdx + 1}): ${mute ? 'MUTED' : 'ACTIVE'} (CC ${ccNum})`;
            handledDirectMute = true;
            break;
          }
        }
        if (handledDirectMute) break;

        if (matchingParts.length === 0) break;

        if (this.ccMap.sustain >= 0 && ccNum === this.ccMap.sustain) {
          const isDown = ccVal >= 64;
          if (!alreadyRoutedToAudio) {
            for (const p of matchingParts) {
              synthAudio.setSustainPedal(isDown, p);
            }
          }
          description = `Sustain Pedal: ${isDown ? 'DOWN' : 'UP'} (CC ${ccNum})${partTag}`;
          break;
        }

        if (ccNum === 120 || ccNum === 123) {
          if (!alreadyRoutedToAudio) {
            for (const p of matchingParts) {
              synthAudio.allNotesOff(p);
            }
          }
          description = `All Notes Off (Panic)${partTag}`;
          break;
        }

        if (ccNum === 1) {
          const norm = ccVal / 127;
          if (!alreadyRoutedToAudio) {
            for (const p of matchingParts) {
              synthAudio.setModWheel(norm, p);
            }
          }
          description = `Mod Wheel: ${Math.round(norm * 100)}% (CC 1)${partTag}`;
          break;
        }

        if (this.ccMap.partVolume >= 0 && ccNum === this.ccMap.partVolume) {
          const volume = Math.round((ccVal / 127) * 100);
          for (const p of matchingParts) {
            this.onPartMixChangeListeners.forEach((cb) => cb(p, { volume }));
          }
          description = `Part Volume: ${volume}% (CC ${ccNum})${partTag}`;
          break;
        }

        if (this.ccMap.partPan >= 0 && ccNum === this.ccMap.partPan) {
          const pan =
            ccVal === 64
              ? 0
              : ccVal < 64
              ? Math.round(((ccVal - 64) / 64) * 100)
              : Math.round(((ccVal - 64) / 63) * 100);
          for (const p of matchingParts) {
            this.onPartMixChangeListeners.forEach((cb) => cb(p, { pan }));
          }
          const panStr = pan === 0 ? 'CENTER' : pan < 0 ? `L${Math.abs(pan)}` : `R${pan}`;
          description = `Part Pan: ${panStr} (CC ${ccNum})${partTag}`;
          break;
        }

        if (this.ccMap.partSpaceSend >= 0 && ccNum === this.ccMap.partSpaceSend) {
          const spaceSend = Math.round((ccVal / 127) * 100);
          for (const p of matchingParts) {
            this.onPartMixChangeListeners.forEach((cb) => cb(p, { spaceSend }));
          }
          description = `Part Space Send: ${spaceSend}% (CC ${ccNum})${partTag}`;
          break;
        }

        if (this.ccMap.switch1 >= 0 && ccNum === this.ccMap.switch1) {
          const switchVal = ccVal >= 64;
          for (const p of matchingParts) {
            this.onSwitchChangeListeners.forEach((cb) => cb(1, switchVal, p));
          }
          description = `Switch 1: ${switchVal ? '12dB SVF' : '24dB LADDER'}${partTag}`;
          break;
        }

        if (this.ccMap.switch2 >= 0 && ccNum === this.ccMap.switch2) {
          const switchVal = ccVal >= 64;
          for (const p of matchingParts) {
            this.onSwitchChangeListeners.forEach((cb) => cb(2, switchVal, p));
          }
          description = `Switch 2: ${switchVal ? 'DRONE LATCH' : 'POLY PAD'}${partTag}`;
          break;
        }

        for (const config of ENCODER_CONFIGS) {
          const key = config.key;
          if (this.ccMap[key] >= 0 && this.ccMap[key] === ccNum) {
            const normalized = ccVal / 127;
            let calculatedVal: number;

            if (key === 'cutoff') {
              calculatedVal = Math.round(40 * Math.pow(16000 / 40, normalized));
            } else if (key === 'osc2Interval') {
              calculatedVal = Math.round(config.min + normalized * (config.max - config.min));
            } else {
              calculatedVal = +(config.min + normalized * (config.max - config.min)).toFixed(2);
            }

            for (const p of matchingParts) {
              this.onParamChangeListeners.forEach((cb) => cb(key, calculatedVal, p));
            }
            description = `${config.label}: ${config.formatValue(calculatedVal)} (CC ${ccNum})${partTag}`;
            break;
          }
        }
        break;
      }

      case 0xE0: { // Pitch Bend
        logType = 'pitchBend';
        const bendRaw = data1 | (data2 << 7);
        const semitones = ((bendRaw - 8192) / 8192) * 2;
        if (!alreadyRoutedToAudio) {
          for (const p of matchingParts) {
            synthAudio.setPitchBend(semitones, p);
          }
        }
        description = `Pitch Bend: ${semitones >= 0 ? '+' : ''}${semitones.toFixed(2)} st${partTag}`;
        break;
      }

      case 0xC0: { // Program Change
        logType = 'programChange';
        const pcNum = data1;
        if (this.learningPcPatchId) {
          const targetPatchId = this.learningPcPatchId;
          this.learningPcPatchId = null;
          this.setPcMapping(pcNum, targetPatchId);
          description = `PC LEARN: PC ${pcNum} -> Preset ${targetPatchId}`;
          break;
        }
        const mappedPatchId = this.pcMap[pcNum];
        const targets = matchingParts.length > 0 ? matchingParts : [synthAudio.getActivePart()];
        for (const p of targets) {
          this.onPatchChangeListeners.forEach((cb) => cb(pcNum, mappedPatchId, p));
        }
        description = mappedPatchId
          ? `Program Change: PC ${pcNum} (Mapped)${partTag}`
          : `Program Change: PC ${pcNum} (Slot ${pcNum + 1})${partTag}`;
        break;
      }

      default:
        description = `Status 0x${statusByte.toString(16).toUpperCase()} Data: ${data1}, ${data2}`;
    }

    const log: MidiEventLog = {
      id: Math.random().toString(36).substring(2, 8),
      timestamp: Date.now(),
      type: logType,
      channel,
      data1,
      data2,
      description,
    };

    this.recentLogs = [log, ...this.recentLogs.slice(0, 19)];
    this.onActivityListeners.forEach((cb) => cb(log));
  }

  private notifyMappingChange() {
    this.onMappingChangeListeners.forEach((cb) => cb());
  }

  // MIDI CC Learn
  public startMidiLearn(target: MidiLearningTarget) {
    this.learningPcPatchId = null;
    this.learningTarget = target;
    this.notifyMappingChange();
  }

  public cancelMidiLearn() {
    this.learningTarget = null;
    this.notifyMappingChange();
  }

  public getLearningTarget(): MidiLearningTarget | null {
    return this.learningTarget;
  }

  public mapCc(target: MidiLearningTarget, ccNumber: number) {
    const clamped = ccNumber < 0 ? -1 : Math.max(0, Math.min(127, Math.round(ccNumber)));
    this.ccMap = {
      ...this.ccMap,
      [target]: clamped,
    };
    try {
      localStorage.setItem('racksynth_midi_cc_map', JSON.stringify(this.ccMap));
    } catch {
      // ignore
    }
    this.notifyMappingChange();
  }

  public unmapCc(target: MidiLearningTarget) {
    this.mapCc(target, -1);
  }

  public resetDefaultCcMap() {
    this.ccMap = { ...DEFAULT_CC_MAP };
    this.learningTarget = null;
    try {
      localStorage.removeItem('racksynth_midi_cc_map');
    } catch {
      // ignore
    }
    this.notifyMappingChange();
  }

  // Program Change Mapping & PC Learn
  public getPcMap(): MidiPcMap {
    return { ...this.pcMap };
  }

  public getPcForPatch(patchId: string): number | null {
    for (const [pcStr, id] of Object.entries(this.pcMap)) {
      if (id === patchId) return Number(pcStr);
    }
    return null;
  }

  public setPcMapping(pcNumber: number, patchId: string) {
    const pc = Math.max(0, Math.min(127, Math.round(pcNumber)));
    const next: MidiPcMap = {};
    for (const [k, v] of Object.entries(this.pcMap)) {
      const kNum = Number(k);
      if (kNum !== pc && v !== patchId) {
        next[kNum] = v;
      }
    }
    next[pc] = patchId;
    this.pcMap = next;
    try {
      localStorage.setItem('racksynth_midi_pc_map', JSON.stringify(this.pcMap));
    } catch {
      // ignore
    }
    this.notifyMappingChange();
  }

  public removePcMappingForPatch(patchId: string) {
    const next: MidiPcMap = {};
    for (const [k, v] of Object.entries(this.pcMap)) {
      if (v !== patchId) next[Number(k)] = v;
    }
    this.pcMap = next;
    try {
      localStorage.setItem('racksynth_midi_pc_map', JSON.stringify(this.pcMap));
    } catch {
      // ignore
    }
    this.notifyMappingChange();
  }

  public resetPcMap() {
    this.pcMap = {};
    this.learningPcPatchId = null;
    try {
      localStorage.removeItem('racksynth_midi_pc_map');
    } catch {
      // ignore
    }
    this.notifyMappingChange();
  }

  public startPcLearn(patchId: string) {
    this.learningTarget = null;
    this.learningPcPatchId = patchId;
    this.notifyMappingChange();
  }

  public cancelPcLearn() {
    this.learningPcPatchId = null;
    this.notifyMappingChange();
  }

  public getLearningPcPatchId(): string | null {
    return this.learningPcPatchId;
  }

  public triggerProgramChange(pcNumber: number, part: PartIndex = synthAudio.getActivePart()) {
    const pc = Math.max(0, Math.min(127, Math.round(pcNumber)));
    const mappedPatchId = this.pcMap[pc];
    this.onPatchChangeListeners.forEach((cb) => cb(pc, mappedPatchId, part));
    const log: MidiEventLog = {
      id: Math.random().toString(36).substring(2, 8),
      timestamp: Date.now(),
      type: 'programChange',
      channel: this.partChannels[part] > 0 ? this.partChannels[part] : 1,
      data1: pc,
      data2: 0,
      description: mappedPatchId
        ? `Program Change Test: PC ${pc} (Mapped) [P${part + 1}]`
        : `Program Change Test: PC ${pc} (Slot ${pc + 1}) [P${part + 1}]`,
    };
    this.recentLogs = [log, ...this.recentLogs.slice(0, 19)];
    this.onActivityListeners.forEach((cb) => cb(log));
  }

  public getPartChannels(): [number, number, number, number] {
    return [...this.partChannels] as [number, number, number, number];
  }

  public setPartChannels(channels: [number, number, number, number]) {
    this.partChannels = [...channels] as [number, number, number, number];
    if (this.nativeMode) {
      void nativeMidiSetPartChannels(this.partChannels).catch(() => {});
    }
  }

  public getMatchingPartsForChannel(channel: number): PartIndex[] {
    const matched: PartIndex[] = [];
    for (let i = 0; i < 4; i++) {
      const ch = this.partChannels[i];
      if (ch === 0 || ch === channel) {
        matched.push(i as PartIndex);
      }
    }
    return matched;
  }

  // Getters & Setters
  public getCcMap(): MidiCcMap {
    return this.ccMap;
  }

  public getStatus(): MidiStatus {
    return this.status;
  }

  public getDevices(): MidiDevice[] {
    return this.devices;
  }

  public getSelectedDeviceId(): string {
    return this.selectedDeviceId;
  }

  public setSelectedDeviceId(id: string) {
    this.selectedDeviceId = id;
    if (id === 'all') {
      this.savedDeviceName = null;
    } else {
      const match = this.devices.find((d) => d.id === id);
      this.savedDeviceName = match ? match.name : this.savedDeviceName;
    }
    this.persistMidiInConfig();

    if (this.nativeMode) {
      nativeMidiConnect(id)
        .then((devs) => {
          this.devices = devs;
          if (id !== 'all') {
            const match = devs.find((d) => d.id === id);
            if (match && match.name !== this.savedDeviceName) {
              this.savedDeviceName = match.name;
              this.persistMidiInConfig();
            }
          }
          this.onDeviceChangeListeners.forEach((cb) => cb(devs));
        })
        .catch(() => {});
    }
  }

  public getSelectedChannel(): number {
    return this.selectedChannel;
  }

  public setSelectedChannel(channel: number) {
    this.selectedChannel = channel;
    this.persistMidiInConfig();
    if (this.nativeMode) {
      void nativeMidiSetChannel(channel).catch(() => {});
    }
  }

  public getRecentLogs(): MidiEventLog[] {
    return this.recentLogs;
  }

  // Event Subscription methods
  public onParamChange(cb: ParamChangeHandler) {
    this.onParamChangeListeners.add(cb);
    return () => this.onParamChangeListeners.delete(cb);
  }

  public onPartMixChange(cb: PartMixChangeHandler) {
    this.onPartMixChangeListeners.add(cb);
    return () => this.onPartMixChangeListeners.delete(cb);
  }

  public onSwitchChange(cb: SwitchChangeHandler) {
    this.onSwitchChangeListeners.add(cb);
    return () => this.onSwitchChangeListeners.delete(cb);
  }

  public onPatchChange(cb: PatchChangeHandler) {
    this.onPatchChangeListeners.add(cb);
    return () => this.onPatchChangeListeners.delete(cb);
  }

  public onStatusChange(cb: StatusChangeHandler) {
    this.onStatusChangeListeners.add(cb);
    return () => this.onStatusChangeListeners.delete(cb);
  }

  public onDeviceChange(cb: DeviceChangeHandler) {
    this.onDeviceChangeListeners.add(cb);
    return () => this.onDeviceChangeListeners.delete(cb);
  }

  public onActivity(cb: ActivityHandler) {
    this.onActivityListeners.add(cb);
    return () => this.onActivityListeners.delete(cb);
  }

  public onMappingChange(cb: MappingChangeHandler) {
    this.onMappingChangeListeners.add(cb);
    return () => this.onMappingChangeListeners.delete(cb);
  }

  private midiNoteToName(midi: number): string {
    const notes = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
    const name = notes[midi % 12];
    const oct = Math.floor(midi / 12) - 1;
    return `${name}${oct}`;
  }
}

export const midiService = new MidiService();
