/**
 * Synth Data Structures & Parameter Definitions
 * Specialized for Atmospheric Drones, Textures & Cinematic Pads
 */

export type LedTheme = 'amber' | 'cyan' | 'green';

export type OscWaveform = 'saw' | 'tri' | 'sine' | 'pulse';
export type FilterType = 'lowpass' | 'bandpass' | 'highpass';
export type LfoTarget = 'cutoff' | 'pitch' | 'amp' | 'mix';
export type EncoderPage = 'A' | 'B';
export type PatchCategory =
  | 'BERLIN'
  | 'SEQ'
  | 'BASS'
  | 'LEAD'
  | 'STRINGS'
  | 'BRASS'
  | 'DRONE'
  | 'TEXTURE'
  | 'PAD'
  | 'SHIMMER'
  | 'SUB'
  | 'DARK';

export type ModSource = 'pitchWheel' | 'modWheel' | 'lfo' | 'adsr';

export type ModDestination =
  | 'none'
  | 'pitch'
  | 'cutoff'
  | 'resonance'
  | 'detune'
  | 'oscMix'
  | 'noiseLevel'
  | 'drive'
  | 'lfoRate'
  | 'lfoDepth'
  | 'shimmer'
  | 'reverbMix'
  | 'amp';

export interface ModSlot {
  dest: ModDestination;
  amount: number; // -100 to +100 (%)
}

export interface ModMatrix {
  pitchWheel: ModSlot;
  modWheel: ModSlot;
  lfo: ModSlot;
  adsr: ModSlot;
}

export interface SynthParameters {
  // Page A — Core & Envelope
  detune: number;       // 0 - 100 (maps to 0 to 50 cents spread)
  cutoff: number;       // 40 - 16000 Hz
  resonance: number;    // 0.5 - 14.0 Q
  attack: number;       // 0.003 - 8.0 seconds
  decay: number;        // 0.04 - 12.0 seconds (Release / Decay tail)
  drive: number;        // 0 - 100 % warm tape/tube saturation
  lfoRate: number;      // 0.04 - 12.0 Hz (supports 25s glacial sweeps)
  reverbMix: number;    // 0 - 100 % Space wet mix

  // Page B — Texture, Harmonics & Space
  oscMix: number;       // 0 - 100 % (0 = OSC 1 only, 50 = balanced, 100 = OSC 2 only)
  subLevel: number;     // 0 - 100 % Sub-octave oscillator level
  noiseLevel: number;   // 0 - 100 % Filtered pink/air noise texture generator
  osc2Interval: number; // -12 to +24 semitones (harmonic drone interval for OSC 2)
  drift: number;        // 0 - 100 % organic analog pitch & phase drift
  lfoDepth: number;     // 0 - 100 % modulation amount
  shimmer: number;      // 0 - 100 % octave-up crystalline shimmer feedback
  spaceDecay: number;   // 0 - 100 % space tail length (room -> near-infinite)

  // Discrete Voice Architecture Selectors
  osc1Wave: OscWaveform;
  osc2Wave: OscWaveform;
  filterType: FilterType;
  lfoTarget: LfoTarget;

  // 4-Source Real-Time Modulation Matrix
  modMatrix: ModMatrix;

  // 2 Heavy-Duty Hardware Switches
  switch1: boolean;     // false = 24dB Ladder, true = 12dB State Variable
  switch2: boolean;     // false = POLY PAD, true = DRONE LATCH
}

export type EncoderKey =
  | 'detune'
  | 'cutoff'
  | 'resonance'
  | 'attack'
  | 'decay'
  | 'drive'
  | 'lfoRate'
  | 'reverbMix'
  | 'oscMix'
  | 'subLevel'
  | 'noiseLevel'
  | 'osc2Interval'
  | 'drift'
  | 'lfoDepth'
  | 'shimmer'
  | 'spaceDecay';

export interface EncoderConfig {
  key: EncoderKey;
  page: EncoderPage;
  index: number; // 1..8 physical encoder slot on its page
  label: string;
  subLabel: string;
  min: number;
  max: number;
  step: number;
  defaultValue: number;
  unit: string;
  formatValue: (val: number) => string;
}

export interface SynthPatch {
  id: string;
  number: string;
  name: string;
  category: PatchCategory;
  author: string;
  description: string;
  isUser?: boolean;
  isFactoryModified?: boolean;
  createdAt?: number;
  params: SynthParameters;
}

export interface ActiveParamInfo {
  key: EncoderKey | 'voice';
  label: string;
  valueStr: string;
  rawPercent: number;
  unit: string;
  timestamp: number;
}

export type PartIndex = 0 | 1 | 2 | 3;

export const NUM_PARTS = 4;

export interface PartMixSettings {
  midiChannel: number; // -1 = OFF, 0 = OMNI, 1..16 = specific MIDI channel
  volume: number;      // 0..100 %
  pan: number;         // -100..+100 (L..C..R)
  spaceSend: number;   // 0..100 % send into shared Master Space/Shimmer bus
  mute: boolean;
  solo: boolean;
}

export interface SynthPartState {
  index: PartIndex;
  patch: SynthPatch;
  params: SynthParameters;
  mix: PartMixSettings;
}

export function createDefaultPartMix(partIndex: PartIndex): PartMixSettings {
  return {
    midiChannel: partIndex + 1, // Default: Part 1 -> CH 1, Part 2 -> CH 2, Part 3 -> CH 3, Part 4 -> CH 4
    volume: 85,
    pan: 0,
    spaceSend: 100,
    mute: false,
    solo: false,
  };
}
