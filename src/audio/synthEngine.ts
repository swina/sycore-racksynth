import {
  createDefaultPartMix,
  FilterType,
  ModDestination,
  NUM_PARTS,
  OscWaveform,
  PartIndex,
  PartMixSettings,
  SynthParameters,
} from '../types/synth';
import { DEFAULT_INIT_PARAMS } from '../data/synthPresets';
import {
  isTauriRuntime,
  NativeAudioInfo,
  NativeTelemetry,
  nativeAudioGetInfo,
  nativeAudioSetDevice,
  nativeSynthAllNotesOff,
  nativeSynthGetTelemetry,
  nativeSynthNoteOff,
  nativeSynthNoteOn,
  nativeSynthPlaySwitchClick,
  nativeSynthSetMasterVolume,
  nativeSynthSetModWheel,
  nativeSynthSetPitchBend,
  nativeSynthSetSustain,
  nativeSynthSilenceNonHeld,
  nativeSynthUpdateParams,
  nativeSynthUpdatePartMix,
} from '../native/tauriBridge';

export type AudioBackendMode = 'native' | 'webaudio';

export const MAX_TOTAL_VOICES = 16;

function mapWaveform(wave: OscWaveform): OscillatorType {
  switch (wave) {
    case 'saw':
      return 'sawtooth';
    case 'tri':
      return 'triangle';
    case 'sine':
      return 'sine';
    case 'pulse':
      return 'square';
  }
}

function cloneSynthParams(p: SynthParameters): SynthParameters {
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

interface ActiveVoice {
  part: PartIndex;
  note: number;
  frequency: number;
  startedAt: number;
  osc1: OscillatorNode;
  osc2: OscillatorNode;
  subOsc: OscillatorNode;
  shimmerOsc: OscillatorNode;
  noiseSource: AudioBufferSourceNode;
  osc1Gain: GainNode;
  osc2Gain: GainNode;
  subGain: GainNode;
  shimmerOscGain: GainNode;
  noiseGain: GainNode;
  driftLfo: OscillatorNode;
  driftGain: GainNode;
  adsrSource: ConstantSourceNode;
  adsrEnvGain: GainNode;
  adsrCutoffGain: GainNode;
  adsrResGain: GainNode;
  adsrPitchGain: GainNode;
  adsrDetuneGain: GainNode;
  adsrMixPos: GainNode;
  adsrMixNeg: GainNode;
  adsrNoiseGain: GainNode;
  adsrShimmerGain: GainNode;
  filter1: BiquadFilterNode;
  filter2: BiquadFilterNode;
  vca: GainNode;
  envGain: GainNode;
  releaseTimer?: number;
}

interface EffectiveModValues {
  pitchSemitones: number;
  cutoff: number;
  resonance: number;
  detune: number;
  oscMix: number;
  noiseLevel: number;
  drive: number;
  lfoRate: number;
  lfoAmountNorm: number; // -1..1
  shimmer: number;
  reverbMix: number;
  ampScale: number;
}

interface PartChannelNodes {
  driveNode: WaveShaperNode;
  partGain: GainNode;
  partPanner: StereoPannerNode;
  drySendGain: GainNode;
  spaceSendGain: GainNode;
  shimmerSendGain: GainNode;
  lfo: OscillatorNode;
  lfoCutoffGain: GainNode;
  lfoResGain: GainNode;
  lfoPitchGain: GainNode;
  lfoDetuneGain: GainNode;
  lfoAmpGain: GainNode;
  lfoMixGainPos: GainNode;
  lfoMixGainNeg: GainNode;
  lfoNoiseGain: GainNode;
  lfoShimmerGain: GainNode;
  lfoReverbGain: GainNode;
}

interface PartChannel {
  index: PartIndex;
  params: SynthParameters;
  mix: PartMixSettings;
  modWheelVal: number;
  pitchWheelNorm: number;
  isSustainActive: boolean;
  heldNotes: number[];
  latchedNotes: Set<number>;
  sustainedNotes: Set<number>;
  activeVoices: Map<number, ActiveVoice>;
  nodes: PartChannelNodes | null;
}

export class SynthEngine {
  private readonly nativeMode: boolean = isTauriRuntime();
  private nativeInfo: NativeAudioInfo | null = null;
  private nativeTelemetry: NativeTelemetry = {
    waveform: new Array(256).fill(0),
    vuLevel: 0,
    activeVoices: 0,
    partVoices: [0, 0, 0, 0],
  };
  private nativePollTimer: number | null = null;
  private nativeInfoListeners: Set<(info: NativeAudioInfo) => void> = new Set();

  private ctx: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private analyser: AnalyserNode | null = null;

  // Shared Master Space / Delay / Shimmer Tank (1 shared FX bus for all 4 parts)
  private spaceInputBus: GainNode | null = null;
  private masterSpaceReturn: GainNode | null = null;
  private convolver: ConvolverNode | null = null;
  private delayNodeL: DelayNode | null = null;
  private delayNodeR: DelayNode | null = null;
  private delayFeedbackL: GainNode | null = null;
  private delayFeedbackR: GainNode | null = null;
  private shimmerBusFilter: BiquadFilterNode | null = null;
  private pinkNoiseBuffer: AudioBuffer | null = null;

  private parts: PartChannel[];
  private activePart: PartIndex = 0;
  private masterVolume = 0.85;
  private isInitialized = false;

  constructor() {
    this.parts = ([0, 1, 2, 3] as PartIndex[]).map((index) => ({
      index,
      params: cloneSynthParams(DEFAULT_INIT_PARAMS),
      mix: createDefaultPartMix(index),
      modWheelVal: 0,
      pitchWheelNorm: 0,
      isSustainActive: false,
      heldNotes: [],
      latchedNotes: new Set(),
      sustainedNotes: new Set(),
      activeVoices: new Map(),
      nodes: null,
    }));
  }

  public getBackendMode(): AudioBackendMode {
    return this.nativeMode ? 'native' : 'webaudio';
  }

  public getNativeInfo(): NativeAudioInfo | null {
    return this.nativeInfo;
  }

  public getNativeTelemetry(): NativeTelemetry {
    return this.nativeTelemetry;
  }

  public setActivePart(part: PartIndex) {
    this.activePart = part;
  }

  public getActivePart(): PartIndex {
    return this.activePart;
  }

  public getPartVoiceCounts(): [number, number, number, number] {
    if (this.nativeMode && this.nativeTelemetry.partVoices && this.nativeTelemetry.partVoices.length === 4) {
      return [
        this.nativeTelemetry.partVoices[0] || 0,
        this.nativeTelemetry.partVoices[1] || 0,
        this.nativeTelemetry.partVoices[2] || 0,
        this.nativeTelemetry.partVoices[3] || 0,
      ];
    }
    return [
      this.parts[0].activeVoices.size,
      this.parts[1].activeVoices.size,
      this.parts[2].activeVoices.size,
      this.parts[3].activeVoices.size,
    ];
  }

  public getTotalActiveVoiceCount(): number {
    if (this.nativeMode) {
      return this.nativeTelemetry.activeVoices;
    }
    return this.parts.reduce((acc, p) => acc + p.activeVoices.size, 0);
  }

  public getLatchedNotes(part: PartIndex = this.activePart): number[] {
    return Array.from(this.parts[part].latchedNotes).sort((a, b) => a - b);
  }

  public onNativeInfoChange(cb: (info: NativeAudioInfo) => void) {
    this.nativeInfoListeners.add(cb);
    if (this.nativeInfo) cb(this.nativeInfo);
    return () => this.nativeInfoListeners.delete(cb);
  }

  private static readonly AUDIO_DEVICE_STORAGE_KEY = 'racksynth_audio_out_device';

  public async setNativeOutputDevice(
    deviceName: string,
    persist = true
  ): Promise<NativeAudioInfo | null> {
    if (!this.nativeMode) return null;
    try {
      const info = await nativeAudioSetDevice(deviceName);
      this.nativeInfo = info;
      if (persist) {
        try {
          localStorage.setItem(SynthEngine.AUDIO_DEVICE_STORAGE_KEY, info.deviceName);
        } catch {
          // Ignore localStorage errors
        }
      }
      this.nativeInfoListeners.forEach((cb) => cb(info));
      this.parts.forEach((p) => {
        nativeSynthUpdateParams(p.params, p.index);
        nativeSynthUpdatePartMix(p.index, p.mix);
      });
      nativeSynthSetMasterVolume(this.masterVolume);
      return info;
    } catch (e) {
      console.warn('Failed to switch native audio device:', e);
      return null;
    }
  }

  private startNativeTelemetryLoop() {
    if (this.nativePollTimer !== null) return;
    let inFlight = false;
    this.nativePollTimer = window.setInterval(() => {
      if (inFlight) return;
      inFlight = true;
      nativeSynthGetTelemetry()
        .then((snap) => {
          this.nativeTelemetry = snap;
        })
        .catch(() => {})
        .finally(() => {
          inFlight = false;
        });
    }, 16);
  }

  private buildPartNodes(part: PartChannel): PartChannelNodes {
    const ctx = this.ctx!;
    const t = ctx.currentTime;

    const driveNode = ctx.createWaveShaper();
    driveNode.curve = this.createDistortionCurve(part.params.drive);
    driveNode.oversample = '2x';

    const partGain = ctx.createGain();
    partGain.gain.setValueAtTime(0.85, t);

    const partPanner = ctx.createStereoPanner();
    partPanner.pan.setValueAtTime(0, t);

    const drySendGain = ctx.createGain();
    drySendGain.gain.setValueAtTime(0.75, t);

    const spaceSendGain = ctx.createGain();
    spaceSendGain.gain.setValueAtTime(0.55, t);

    const shimmerSendGain = ctx.createGain();
    shimmerSendGain.gain.setValueAtTime(0.2, t);

    driveNode.connect(partGain);
    partGain.connect(partPanner);

    partPanner.connect(drySendGain);
    drySendGain.connect(this.masterGain!);

    partPanner.connect(spaceSendGain);
    spaceSendGain.connect(this.spaceInputBus!);

    shimmerSendGain.connect(this.shimmerBusFilter!);

    const lfo = ctx.createOscillator();
    lfo.type = 'sine';
    lfo.frequency.setValueAtTime(part.params.lfoRate, t);

    const lfoCutoffGain = ctx.createGain();
    const lfoResGain = ctx.createGain();
    const lfoPitchGain = ctx.createGain();
    const lfoDetuneGain = ctx.createGain();
    const lfoAmpGain = ctx.createGain();
    const lfoMixGainPos = ctx.createGain();
    const lfoMixGainNeg = ctx.createGain();
    const lfoNoiseGain = ctx.createGain();
    const lfoShimmerGain = ctx.createGain();
    const lfoReverbGain = ctx.createGain();

    lfo.connect(lfoCutoffGain);
    lfo.connect(lfoResGain);
    lfo.connect(lfoPitchGain);
    lfo.connect(lfoDetuneGain);
    lfo.connect(lfoAmpGain);
    lfo.connect(lfoMixGainPos);
    lfo.connect(lfoMixGainNeg);
    lfo.connect(lfoNoiseGain);
    lfo.connect(lfoShimmerGain);
    lfo.connect(lfoReverbGain);

    lfoShimmerGain.connect(shimmerSendGain.gain);
    lfoReverbGain.connect(spaceSendGain.gain);
    lfo.start();

    return {
      driveNode,
      partGain,
      partPanner,
      drySendGain,
      spaceSendGain,
      shimmerSendGain,
      lfo,
      lfoCutoffGain,
      lfoResGain,
      lfoPitchGain,
      lfoDetuneGain,
      lfoAmpGain,
      lfoMixGainPos,
      lfoMixGainNeg,
      lfoNoiseGain,
      lfoShimmerGain,
      lfoReverbGain,
    };
  }

  public init() {
    if (this.nativeMode) {
      if (!this.isInitialized) {
        this.isInitialized = true;
        nativeSynthSetMasterVolume(this.masterVolume);
        this.parts.forEach((p) => {
          nativeSynthUpdateParams(p.params, p.index);
          nativeSynthUpdatePartMix(p.index, p.mix);
        });
        nativeAudioGetInfo()
          .then((info) => {
            this.nativeInfo = info;
            this.nativeInfoListeners.forEach((cb) => cb(info));

            // Restore previously selected native AUDIO OUT device if present
            try {
              const savedDevice = localStorage.getItem(SynthEngine.AUDIO_DEVICE_STORAGE_KEY);
              if (
                savedDevice &&
                savedDevice !== info.deviceName &&
                info.availableDevices.includes(savedDevice)
              ) {
                void this.setNativeOutputDevice(savedDevice, false);
              }
            } catch {
              // Ignore localStorage errors
            }
          })
          .catch(() => {});
        this.startNativeTelemetryLoop();
      }
      return;
    }

    if (!this.nativeMode) {
      // Browser preview audio disabled so standalone desktop testing has exclusive audio
      return;
    }

    if (this.isInitialized && this.ctx) {
      if (this.ctx.state === 'suspended') {
        void this.ctx.resume();
      }
      return;
    }

    try {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      this.ctx = new AudioCtx({ latencyHint: 'interactive' });
      const t = this.ctx.currentTime;

      this.pinkNoiseBuffer = this.createPinkNoiseBuffer(4.0);

      // Master Gain & Analyser
      this.masterGain = this.ctx.createGain();
      this.masterGain.gain.setValueAtTime(this.masterVolume * 0.82, t);

      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 512;
      this.analyser.smoothingTimeConstant = 0.78;

      // Shared Master Space Bus (1 Convolver + 1 Stereo Cross-Delay + 1 Shimmer HPF for all 4 parts)
      this.spaceInputBus = this.ctx.createGain();
      this.spaceInputBus.gain.setValueAtTime(1.0, t);

      this.convolver = this.ctx.createConvolver();
      this.convolver.buffer = this.createSyntheticImpulse(5.5, 1.85);

      this.delayNodeL = this.ctx.createDelay(2.0);
      this.delayNodeR = this.ctx.createDelay(2.0);
      this.delayNodeL.delayTime.setValueAtTime(0.41, t);
      this.delayNodeR.delayTime.setValueAtTime(0.57, t);

      this.delayFeedbackL = this.ctx.createGain();
      this.delayFeedbackR = this.ctx.createGain();
      this.delayFeedbackL.gain.setValueAtTime(0.48, t);
      this.delayFeedbackR.gain.setValueAtTime(0.48, t);

      this.delayNodeL.connect(this.delayFeedbackL);
      this.delayFeedbackL.connect(this.delayNodeR);
      this.delayNodeR.connect(this.delayFeedbackR);
      this.delayFeedbackR.connect(this.delayNodeL);

      this.shimmerBusFilter = this.ctx.createBiquadFilter();
      this.shimmerBusFilter.type = 'highpass';
      this.shimmerBusFilter.frequency.setValueAtTime(1400, t);
      this.shimmerBusFilter.connect(this.convolver);

      this.masterSpaceReturn = this.ctx.createGain();
      this.masterSpaceReturn.gain.setValueAtTime(1.0, t);

      this.spaceInputBus.connect(this.convolver);
      this.spaceInputBus.connect(this.delayNodeL);
      this.spaceInputBus.connect(this.delayNodeR);

      this.convolver.connect(this.masterSpaceReturn);
      this.delayNodeL.connect(this.masterSpaceReturn);
      this.delayNodeR.connect(this.masterSpaceReturn);

      this.masterSpaceReturn.connect(this.masterGain);
      this.masterGain.connect(this.analyser);
      this.analyser.connect(this.ctx.destination);

      // Build independent channel strips & LFOs for all 4 parts
      for (const part of this.parts) {
        part.nodes = this.buildPartNodes(part);
      }

      this.isInitialized = true;
      for (const part of this.parts) {
        this.applyParamsToPartWebAudio(part);
      }
      this.applyAllPartMixGains();
      this.updateSharedSpaceDecay();
    } catch (e) {
      console.warn('AudioContext initialization deferred:', e);
    }
  }

  public getAnalyser(): AnalyserNode | null {
    return this.nativeMode ? null : this.analyser;
  }

  public isAudioActive(): boolean {
    if (this.nativeMode) return true;
    return !!this.ctx && this.ctx.state === 'running';
  }

  public resume() {
    if (this.nativeMode) {
      this.init();
      return;
    }
    // Browser preview audio disabled
  }

  public setMasterVolume(normalizedVolume: number) {
    this.masterVolume = Math.max(0, Math.min(1, normalizedVolume));
    if (this.nativeMode) {
      nativeSynthSetMasterVolume(this.masterVolume);
      return;
    }
    if (this.ctx && this.masterGain) {
      this.masterGain.gain.setTargetAtTime(this.masterVolume * 0.82, this.ctx.currentTime, 0.02);
    }
  }

  private computeEffectiveMod(part: PartChannel): EffectiveModValues {
    const params = part.params;
    const mm = params.modMatrix;
    const pwMod = part.pitchWheelNorm * (mm.pitchWheel.amount / 100);
    const mwMod = part.modWheelVal * (mm.modWheel.amount / 100);

    let pitchSemitones = 0;
    let cutoffOct = 0;
    let resAdd = 0;
    let detuneAdd = 0;
    let mixAdd = 0;
    let noiseAdd = 0;
    let driveAdd = 0;
    let lfoRateOct = 0;
    let lfoDepthAdd = 0;
    let shimmerAdd = 0;
    let reverbAdd = 0;
    let ampAdd = 0;

    const slots: Array<[ModDestination, number]> = [
      [mm.pitchWheel.dest, pwMod],
      [mm.modWheel.dest, mwMod],
    ];

    for (const [dest, val] of slots) {
      switch (dest) {
        case 'pitch':
          pitchSemitones += val * 2.0;
          break;
        case 'cutoff':
          cutoffOct += val * 2.5;
          break;
        case 'resonance':
          resAdd += val * 8.0;
          break;
        case 'detune':
          detuneAdd += val * 50;
          break;
        case 'oscMix':
          mixAdd += val * 50;
          break;
        case 'noiseLevel':
          noiseAdd += val * 60;
          break;
        case 'drive':
          driveAdd += val * 60;
          break;
        case 'lfoRate':
          lfoRateOct += val * 2.5;
          break;
        case 'lfoDepth':
          lfoDepthAdd += val * 0.75;
          break;
        case 'shimmer':
          shimmerAdd += val * 70;
          break;
        case 'reverbMix':
          reverbAdd += val * 60;
          break;
        case 'amp':
          ampAdd += val * 0.55;
          break;
        default:
          break;
      }
    }

    return {
      pitchSemitones,
      cutoff: Math.max(35, Math.min(18000, params.cutoff * Math.pow(2, cutoffOct))),
      resonance: Math.max(0.5, Math.min(14, params.resonance + resAdd)),
      detune: Math.max(0, Math.min(100, params.detune + detuneAdd)),
      oscMix: Math.max(0, Math.min(100, params.oscMix + mixAdd)),
      noiseLevel: Math.max(0, Math.min(100, params.noiseLevel + noiseAdd)),
      drive: Math.max(0, Math.min(100, params.drive + driveAdd)),
      lfoRate: Math.max(0.04, Math.min(24, params.lfoRate * Math.pow(2, lfoRateOct))),
      lfoAmountNorm: Math.max(-1, Math.min(1, mm.lfo.amount / 100 + lfoDepthAdd)),
      shimmer: Math.max(0, Math.min(100, params.shimmer + shimmerAdd)),
      reverbMix: Math.max(0, Math.min(100, params.reverbMix + reverbAdd)),
      ampScale: Math.max(0.08, Math.min(1.6, 1 + ampAdd)),
    };
  }

  public setModWheel(val: number, part: PartIndex = this.activePart) {
    const p = this.parts[part];
    p.modWheelVal = Math.max(0, Math.min(1, val));
    if (this.nativeMode) {
      nativeSynthSetModWheel(p.modWheelVal, part);
      return;
    }
    if (this.ctx) {
      this.applyParamsToPartWebAudio(p);
    }
  }

  public updatePartMix(part: PartIndex, mix: PartMixSettings) {
    const p = this.parts[part];
    p.mix = { ...mix };
    if (this.nativeMode) {
      nativeSynthUpdatePartMix(part, p.mix);
      return;
    }
    if (!this.ctx) return;
    this.applyAllPartMixGains();
    this.applyParamsToPartWebAudio(p);
  }

  private applyAllPartMixGains() {
    if (!this.ctx) return;
    const t = this.ctx.currentTime;
    const anySolo = this.parts.some((p) => p.mix.solo);

    for (const part of this.parts) {
      if (!part.nodes) continue;
      const audible = anySolo ? part.mix.solo : !part.mix.mute;
      const vol = audible ? Math.max(0, Math.min(1, part.mix.volume / 100)) : 0;
      const pan = Math.max(-1, Math.min(1, part.mix.pan / 100));
      part.nodes.partGain.gain.setTargetAtTime(vol, t, 0.025);
      part.nodes.partPanner.pan.setTargetAtTime(pan, t, 0.025);
    }
  }

  private updateSharedSpaceDecay() {
    if (!this.ctx || !this.delayFeedbackL || !this.delayFeedbackR) return;
    const t = this.ctx.currentTime;
    // Use the active part's spaceDecay (or max among sounding parts)
    const activeDecay = this.parts[this.activePart].params.spaceDecay;
    const decayNorm = Math.max(0, Math.min(1, activeDecay / 100));
    const fb = 0.18 + decayNorm * 0.66;
    this.delayFeedbackL.gain.setTargetAtTime(fb, t, 0.08);
    this.delayFeedbackR.gain.setTargetAtTime(fb * 0.96, t, 0.08);
  }

  public updateParameters(params: SynthParameters, part: PartIndex = this.activePart) {
    const p = this.parts[part];
    const prevSwitch2 = p.params.switch2;
    p.params = cloneSynthParams(params);

    if (prevSwitch2 && !params.switch2 && p.latchedNotes.size > 0) {
      p.latchedNotes.forEach((n) => {
        if (!p.heldNotes.includes(n)) {
          if (this.nativeMode) {
            nativeSynthNoteOff(n, part);
          } else {
            this.releaseVoice(part, n);
          }
        }
      });
      p.latchedNotes.clear();
    }

    if (this.nativeMode) {
      nativeSynthUpdateParams(params, part);
      return;
    }

    if (!this.ctx) return;
    this.applyParamsToPartWebAudio(p);
    if (part === this.activePart) {
      this.updateSharedSpaceDecay();
    }
  }

  private applyAdsrRoutingToVoice(
    voice: ActiveVoice,
    params: SynthParameters,
    effCutoff: number,
    t: number
  ) {
    const adsrSlot = params.modMatrix.adsr;
    const amt = adsrSlot.amount / 100;
    const dest = adsrSlot.dest;

    voice.adsrCutoffGain.gain.setTargetAtTime(
      dest === 'cutoff' ? Math.max(-effCutoff * 0.85, Math.min(7500, effCutoff * 2.2 * amt)) : 0,
      t,
      0.03
    );
    voice.adsrResGain.gain.setTargetAtTime(dest === 'resonance' ? amt * 8.0 : 0, t, 0.03);
    voice.adsrPitchGain.gain.setTargetAtTime(dest === 'pitch' ? amt * 200 : 0, t, 0.03);
    voice.adsrDetuneGain.gain.setTargetAtTime(dest === 'detune' ? amt * 45 : 0, t, 0.03);
    voice.adsrMixPos.gain.setTargetAtTime(dest === 'oscMix' ? amt * 0.35 : 0, t, 0.03);
    voice.adsrMixNeg.gain.setTargetAtTime(dest === 'oscMix' ? -amt * 0.35 : 0, t, 0.03);
    voice.adsrNoiseGain.gain.setTargetAtTime(dest === 'noiseLevel' ? amt * 0.28 : 0, t, 0.03);
    voice.adsrShimmerGain.gain.setTargetAtTime(dest === 'shimmer' ? amt * 0.24 : 0, t, 0.03);
  }

  private applyParamsToPartWebAudio(part: PartChannel) {
    if (!this.ctx || !part.nodes) return;
    const t = this.ctx.currentTime;
    const params = part.params;
    const nodes = part.nodes;
    const eff = this.computeEffectiveMod(part);

    nodes.lfo.frequency.setTargetAtTime(eff.lfoRate, t, 0.04);

    const lfoDest = params.modMatrix.lfo.dest;
    const lfoAmt = eff.lfoAmountNorm;

    nodes.lfoCutoffGain.gain.setTargetAtTime(
      lfoDest === 'cutoff' ? Math.min(eff.cutoff * 0.85, 4800) * lfoAmt : 0,
      t,
      0.04
    );
    nodes.lfoResGain.gain.setTargetAtTime(lfoDest === 'resonance' ? 5.5 * lfoAmt : 0, t, 0.04);
    nodes.lfoPitchGain.gain.setTargetAtTime(lfoDest === 'pitch' ? 200 * lfoAmt : 0, t, 0.04);
    nodes.lfoDetuneGain.gain.setTargetAtTime(lfoDest === 'detune' ? 45 * lfoAmt : 0, t, 0.04);
    nodes.lfoAmpGain.gain.setTargetAtTime(lfoDest === 'amp' ? 0.42 * lfoAmt : 0, t, 0.04);
    nodes.lfoMixGainPos.gain.setTargetAtTime(lfoDest === 'oscMix' ? 0.35 * lfoAmt : 0, t, 0.04);
    nodes.lfoMixGainNeg.gain.setTargetAtTime(lfoDest === 'oscMix' ? -0.35 * lfoAmt : 0, t, 0.04);
    nodes.lfoNoiseGain.gain.setTargetAtTime(lfoDest === 'noiseLevel' ? 0.25 * lfoAmt : 0, t, 0.04);
    nodes.lfoShimmerGain.gain.setTargetAtTime(lfoDest === 'shimmer' ? 0.35 * lfoAmt : 0, t, 0.04);
    nodes.lfoReverbGain.gain.setTargetAtTime(lfoDest === 'reverbMix' ? 0.35 * lfoAmt : 0, t, 0.04);

    nodes.driveNode.curve = this.createDistortionCurve(eff.drive);

    // Per-part dry / space send / shimmer send into shared Master Space bus
    const wet = (eff.reverbMix / 100) * (part.mix.spaceSend / 100);
    const decayNorm = params.spaceDecay / 100;
    const shimmerNorm = (eff.shimmer / 100) * (part.mix.spaceSend / 100);
    const anySolo = this.parts.some((p) => p.mix.solo);
    const audible = anySolo ? part.mix.solo : !part.mix.mute;
    const partVolScale = audible ? Math.max(0, Math.min(1, part.mix.volume / 100)) : 0;

    nodes.spaceSendGain.gain.setTargetAtTime(wet * (0.55 + decayNorm * 0.38), t, 0.05);
    nodes.drySendGain.gain.setTargetAtTime(1 - wet * 0.52, t, 0.05);
    nodes.shimmerSendGain.gain.setTargetAtTime(shimmerNorm * 0.55 * partVolScale, t, 0.05);

    // Live-update all singing voices of this part
    const pitchMult = Math.pow(2, eff.pitchSemitones / 12);
    const osc2Ratio = Math.pow(2, params.osc2Interval / 12);
    const mix2 = eff.oscMix / 100;
    const mix1 = 1 - mix2;
    const subLvl = (params.subLevel / 100) * 0.55;
    const noiseLvl = (eff.noiseLevel / 100) * 0.42;
    const shimOscLvl = (eff.shimmer / 100) * 0.24;
    const driftCents = (params.drift / 100) * 24;
    const w1 = mapWaveform(params.osc1Wave);
    const w2 = mapWaveform(params.osc2Wave);
    const fType: BiquadFilterType = params.filterType as FilterType;

    part.activeVoices.forEach((voice) => {
      if (voice.osc1.type !== w1) voice.osc1.type = w1;
      if (voice.osc2.type !== w2) voice.osc2.type = w2;

      const bentFreq = voice.frequency * pitchMult;
      voice.osc1.frequency.setTargetAtTime(bentFreq, t, 0.02);
      voice.osc2.frequency.setTargetAtTime(bentFreq * osc2Ratio, t, 0.02);
      voice.subOsc.frequency.setTargetAtTime(bentFreq * 0.5, t, 0.02);
      voice.shimmerOsc.frequency.setTargetAtTime(bentFreq * 2.0, t, 0.02);

      voice.osc2.detune.setTargetAtTime(eff.detune * 0.5, t, 0.04);
      voice.osc1.detune.setTargetAtTime(-eff.detune * 0.25, t, 0.04);

      voice.osc1Gain.gain.setTargetAtTime(mix1 * 0.65, t, 0.04);
      voice.osc2Gain.gain.setTargetAtTime(mix2 * 0.65, t, 0.04);
      voice.subGain.gain.setTargetAtTime(subLvl, t, 0.04);
      voice.noiseGain.gain.setTargetAtTime(noiseLvl, t, 0.04);
      voice.shimmerOscGain.gain.setTargetAtTime(shimOscLvl, t, 0.05);
      voice.driftGain.gain.setTargetAtTime(driftCents, t, 0.08);
      voice.vca.gain.setTargetAtTime(eff.ampScale, t, 0.03);

      voice.filter1.type = fType;
      voice.filter1.frequency.setTargetAtTime(eff.cutoff, t, 0.03);
      voice.filter1.Q.setTargetAtTime(eff.resonance, t, 0.03);

      voice.filter2.type = fType;
      if (!params.switch1) {
        voice.filter2.frequency.setTargetAtTime(eff.cutoff, t, 0.03);
        voice.filter2.Q.setTargetAtTime(Math.max(0.7, eff.resonance * 0.45), t, 0.03);
      } else {
        voice.filter2.frequency.setTargetAtTime(fType === 'highpass' ? 20 : 20000, t, 0.03);
        voice.filter2.Q.setTargetAtTime(0.7, t, 0.03);
      }

      this.applyAdsrRoutingToVoice(voice, params, eff.cutoff, t);
    });
  }

  public noteOn(midiNote: number, velocity = 0.8, part: PartIndex = this.activePart) {
    const p = this.parts[part];

    if (p.params.switch2) {
      if (p.latchedNotes.has(midiNote)) {
        p.latchedNotes.delete(midiNote);
        p.heldNotes = p.heldNotes.filter((n) => n !== midiNote);
        if (this.nativeMode) {
          nativeSynthNoteOn(midiNote, velocity, part);
        } else {
          this.releaseVoice(part, midiNote);
        }
        return;
      } else {
        p.latchedNotes.add(midiNote);
      }
    }

    if (!p.heldNotes.includes(midiNote)) {
      p.heldNotes.push(midiNote);
      p.heldNotes.sort((a, b) => a - b);
    }

    if (this.nativeMode) {
      nativeSynthNoteOn(midiNote, velocity, part);
      return;
    }

    // Browser preview audio disabled
    return;
  }

  public noteOff(midiNote: number, part: PartIndex = this.activePart) {
    const p = this.parts[part];

    // Always track physical NoteOff so preset changes know the key is no longer held
    p.heldNotes = p.heldNotes.filter((n) => n !== midiNote);

    if (this.nativeMode) {
      nativeSynthNoteOff(midiNote, part);
      return;
    }

    if (p.params.switch2 && p.latchedNotes.has(midiNote)) {
      return;
    }

    if (p.isSustainActive) {
      p.sustainedNotes.add(midiNote);
      return;
    }

    this.releaseVoice(part, midiNote);
  }

  /**
   * Called before switching presets on a Part:
   * Immediately silences (click-free ~12ms fade) any voice where NoteOff was already sent
   * (including previously latched notes and long release tails), so the new preset never
   * sounds unless a key is still physically held down.
   */
  public preparePresetChange(part: PartIndex = this.activePart) {
    const p = this.parts[part];
    const heldSet = new Set(p.heldNotes);

    p.latchedNotes.forEach((n) => {
      if (!heldSet.has(n)) {
        p.latchedNotes.delete(n);
      }
    });
    p.sustainedNotes.forEach((n) => {
      if (!heldSet.has(n)) {
        p.sustainedNotes.delete(n);
      }
    });

    if (this.nativeMode) {
      nativeSynthSilenceNonHeld(part);
      return;
    }

    const toKill: Array<[number, ActiveVoice]> = [];
    p.activeVoices.forEach((voice, note) => {
      if (!heldSet.has(note)) {
        toKill.push([note, voice]);
      }
    });
    for (const [note, voice] of toKill) {
      // Remove from activeVoices immediately so updateParameters cannot morph it into the new preset
      p.activeVoices.delete(note);
      this.disposeVoiceWithFade(part, voice, 0.012);
    }
  }

  public setSustainPedal(isDown: boolean, part: PartIndex = this.activePart) {
    const p = this.parts[part];
    p.isSustainActive = isDown;
    if (this.nativeMode) {
      nativeSynthSetSustain(isDown, part);
      return;
    }

    if (!isDown) {
      p.sustainedNotes.forEach((note) => {
        if (!p.heldNotes.includes(note) && !p.latchedNotes.has(note)) {
          this.releaseVoice(part, note);
        }
      });
      p.sustainedNotes.clear();
    }
  }

  public setPitchBend(semitones: number, part: PartIndex = this.activePart) {
    const p = this.parts[part];
    p.pitchWheelNorm = Math.max(-1, Math.min(1, semitones / 2));
    if (this.nativeMode) {
      nativeSynthSetPitchBend(semitones, part);
      return;
    }

    if (!this.ctx) return;
    this.applyParamsToPartWebAudio(p);
  }

  private enforceVoicePoolLimit() {
    const total = this.parts.reduce((acc, p) => acc + p.activeVoices.size, 0);
    if (total < MAX_TOTAL_VOICES) return;

    // Steal oldest voice globally across all 4 parts
    let oldest: { part: PartIndex; note: number; startedAt: number } | null = null;
    for (const part of this.parts) {
      part.activeVoices.forEach((v, note) => {
        if (!oldest || v.startedAt < oldest.startedAt) {
          oldest = { part: part.index, note, startedAt: v.startedAt };
        }
      });
    }
    if (oldest) {
      const target = oldest as { part: PartIndex; note: number; startedAt: number };
      this.releaseVoice(target.part, target.note, 0.03);
    }
  }

  private triggerVoice(partIdx: PartIndex, midiNote: number, velocity: number) {
    const part = this.parts[partIdx];
    const nodes = part.nodes;
    if (!this.ctx || !nodes) return;

    if (part.activeVoices.has(midiNote)) {
      this.releaseVoice(partIdx, midiNote, 0.04);
    } else {
      this.enforceVoicePoolLimit();
    }

    const baseFreq = this.midiToFreq(midiNote);
    const params = part.params;
    const eff = this.computeEffectiveMod(part);
    const freq = baseFreq * Math.pow(2, eff.pitchSemitones / 12);
    const t = this.ctx.currentTime;

    const osc2Ratio = Math.pow(2, params.osc2Interval / 12);
    const mix2 = eff.oscMix / 100;
    const mix1 = 1 - mix2;

    const osc1 = this.ctx.createOscillator();
    osc1.type = mapWaveform(params.osc1Wave);
    osc1.frequency.setValueAtTime(freq, t);
    osc1.detune.setValueAtTime(-eff.detune * 0.25, t);

    const osc2 = this.ctx.createOscillator();
    osc2.type = mapWaveform(params.osc2Wave);
    osc2.frequency.setValueAtTime(freq * osc2Ratio, t);
    osc2.detune.setValueAtTime(eff.detune * 0.5, t);

    const subOsc = this.ctx.createOscillator();
    subOsc.type = 'sine';
    subOsc.frequency.setValueAtTime(freq * 0.5, t);

    const shimmerOsc = this.ctx.createOscillator();
    shimmerOsc.type = 'sine';
    shimmerOsc.frequency.setValueAtTime(freq * 2.0, t);
    shimmerOsc.detune.setValueAtTime(eff.detune * 0.4 + 4, t);

    const noiseSource = this.ctx.createBufferSource();
    if (this.pinkNoiseBuffer) {
      noiseSource.buffer = this.pinkNoiseBuffer;
      noiseSource.loop = true;
    }

    const driftLfo = this.ctx.createOscillator();
    driftLfo.type = 'sine';
    driftLfo.frequency.setValueAtTime(0.08 + ((midiNote * 17 + partIdx * 5) % 13) * 0.011, t);
    const driftGain = this.ctx.createGain();
    driftGain.gain.setValueAtTime((params.drift / 100) * 24, t);
    driftLfo.connect(driftGain);
    driftGain.connect(osc1.detune);
    driftGain.connect(osc2.detune);

    const osc1Gain = this.ctx.createGain();
    osc1Gain.gain.setValueAtTime(mix1 * 0.65, t);

    const osc2Gain = this.ctx.createGain();
    osc2Gain.gain.setValueAtTime(mix2 * 0.65, t);

    const subGain = this.ctx.createGain();
    subGain.gain.setValueAtTime((params.subLevel / 100) * 0.55, t);

    const noiseGain = this.ctx.createGain();
    noiseGain.gain.setValueAtTime((eff.noiseLevel / 100) * 0.42, t);

    const shimmerOscGain = this.ctx.createGain();
    shimmerOscGain.gain.setValueAtTime((eff.shimmer / 100) * 0.24, t);

    const fType: BiquadFilterType = params.filterType as FilterType;
    const filter1 = this.ctx.createBiquadFilter();
    filter1.type = fType;
    filter1.frequency.setValueAtTime(eff.cutoff, t);
    filter1.Q.setValueAtTime(eff.resonance, t);

    const filter2 = this.ctx.createBiquadFilter();
    filter2.type = fType;
    if (!params.switch1) {
      filter2.frequency.setValueAtTime(eff.cutoff, t);
      filter2.Q.setValueAtTime(Math.max(0.7, eff.resonance * 0.45), t);
    } else {
      filter2.frequency.setValueAtTime(fType === 'highpass' ? 20 : 20000, t);
      filter2.Q.setValueAtTime(0.7, t);
    }

    const envGain = this.ctx.createGain();
    const peakGain = Math.max(0.1, Math.min(1.0, velocity * 0.36));
    const attackSec = Math.max(0.01, params.attack);
    const decaySec = Math.max(0.1, params.decay * 0.35);

    envGain.gain.setValueAtTime(0.0001, t);
    envGain.gain.exponentialRampToValueAtTime(peakGain, t + attackSec);
    const sustainLevel = Math.max(0.02, peakGain * 0.78);
    envGain.gain.exponentialRampToValueAtTime(sustainLevel, t + attackSec + decaySec);

    const adsrSource = this.ctx.createConstantSource();
    adsrSource.offset.setValueAtTime(1.0, t);
    const adsrEnvGain = this.ctx.createGain();
    adsrEnvGain.gain.setValueAtTime(0.0001, t);
    adsrEnvGain.gain.exponentialRampToValueAtTime(1.0, t + attackSec);
    adsrEnvGain.gain.exponentialRampToValueAtTime(0.78, t + attackSec + decaySec);

    const adsrCutoffGain = this.ctx.createGain();
    const adsrResGain = this.ctx.createGain();
    const adsrPitchGain = this.ctx.createGain();
    const adsrDetuneGain = this.ctx.createGain();
    const adsrMixPos = this.ctx.createGain();
    const adsrMixNeg = this.ctx.createGain();
    const adsrNoiseGain = this.ctx.createGain();
    const adsrShimmerGain = this.ctx.createGain();

    adsrSource.connect(adsrEnvGain);
    adsrEnvGain.connect(adsrCutoffGain);
    adsrEnvGain.connect(adsrResGain);
    adsrEnvGain.connect(adsrPitchGain);
    adsrEnvGain.connect(adsrDetuneGain);
    adsrEnvGain.connect(adsrMixPos);
    adsrEnvGain.connect(adsrMixNeg);
    adsrEnvGain.connect(adsrNoiseGain);
    adsrEnvGain.connect(adsrShimmerGain);

    adsrCutoffGain.connect(filter1.frequency);
    adsrResGain.connect(filter1.Q);
    adsrPitchGain.connect(osc1.detune);
    adsrPitchGain.connect(osc2.detune);
    adsrPitchGain.connect(subOsc.detune);
    adsrPitchGain.connect(shimmerOsc.detune);
    adsrDetuneGain.connect(osc2.detune);
    adsrMixPos.connect(osc2Gain.gain);
    adsrMixNeg.connect(osc1Gain.gain);
    adsrNoiseGain.connect(noiseGain.gain);
    adsrShimmerGain.connect(shimmerOscGain.gain);

    const vca = this.ctx.createGain();
    vca.gain.setValueAtTime(eff.ampScale, t);

    // Wire this part's dedicated LFO buses
    nodes.lfoCutoffGain.connect(filter1.frequency);
    nodes.lfoResGain.connect(filter1.Q);
    nodes.lfoPitchGain.connect(osc1.detune);
    nodes.lfoPitchGain.connect(osc2.detune);
    nodes.lfoPitchGain.connect(subOsc.detune);
    nodes.lfoDetuneGain.connect(osc2.detune);
    nodes.lfoAmpGain.connect(vca.gain);
    nodes.lfoMixGainPos.connect(osc2Gain.gain);
    nodes.lfoMixGainNeg.connect(osc1Gain.gain);
    nodes.lfoNoiseGain.connect(noiseGain.gain);

    osc1.connect(osc1Gain);
    osc2.connect(osc2Gain);
    subOsc.connect(subGain);
    noiseSource.connect(noiseGain);

    osc1Gain.connect(filter1);
    osc2Gain.connect(filter1);
    subGain.connect(filter1);
    noiseGain.connect(filter1);

    filter1.connect(filter2);
    filter2.connect(envGain);
    envGain.connect(vca);
    vca.connect(nodes.driveNode);

    shimmerOsc.connect(shimmerOscGain);
    shimmerOscGain.connect(envGain);
    vca.connect(nodes.shimmerSendGain);

    const voice: ActiveVoice = {
      part: partIdx,
      note: midiNote,
      frequency: baseFreq,
      startedAt: performance.now(),
      osc1,
      osc2,
      subOsc,
      shimmerOsc,
      noiseSource,
      osc1Gain,
      osc2Gain,
      subGain,
      shimmerOscGain,
      noiseGain,
      driftLfo,
      driftGain,
      adsrSource,
      adsrEnvGain,
      adsrCutoffGain,
      adsrResGain,
      adsrPitchGain,
      adsrDetuneGain,
      adsrMixPos,
      adsrMixNeg,
      adsrNoiseGain,
      adsrShimmerGain,
      filter1,
      filter2,
      vca,
      envGain,
    };

    this.applyAdsrRoutingToVoice(voice, params, eff.cutoff, t);

    osc1.start(t);
    osc2.start(t);
    subOsc.start(t);
    shimmerOsc.start(t);
    driftLfo.start(t);
    adsrSource.start(t);
    noiseSource.start(t, Math.random() * 2.0);

    part.activeVoices.set(midiNote, voice);
  }

  private disposeVoiceWithFade(partIdx: PartIndex, voice: ActiveVoice, fadeSec: number) {
    const part = this.parts[partIdx];
    const nodes = part.nodes;
    if (!this.ctx) return;

    const t = this.ctx.currentTime;
    const safeFade = Math.max(0.008, fadeSec);

    voice.envGain.gain.cancelScheduledValues(t);
    voice.envGain.gain.setValueAtTime(Math.max(0.0001, voice.envGain.gain.value), t);
    voice.envGain.gain.exponentialRampToValueAtTime(0.0001, t + safeFade);

    voice.adsrEnvGain.gain.cancelScheduledValues(t);
    voice.adsrEnvGain.gain.setValueAtTime(Math.max(0.0001, voice.adsrEnvGain.gain.value), t);
    voice.adsrEnvGain.gain.exponentialRampToValueAtTime(0.0001, t + safeFade);

    if (voice.releaseTimer !== undefined) {
      window.clearTimeout(voice.releaseTimer);
    }

    voice.releaseTimer = window.setTimeout(() => {
      try {
        voice.osc1.stop();
        voice.osc2.stop();
        voice.subOsc.stop();
        voice.shimmerOsc.stop();
        voice.driftLfo.stop();
        voice.adsrSource.stop();
        voice.noiseSource.stop();

        voice.osc1.disconnect();
        voice.osc2.disconnect();
        voice.subOsc.disconnect();
        voice.shimmerOsc.disconnect();
        voice.driftLfo.disconnect();
        voice.driftGain.disconnect();
        voice.adsrSource.disconnect();
        voice.adsrEnvGain.disconnect();
        voice.adsrCutoffGain.disconnect();
        voice.adsrResGain.disconnect();
        voice.adsrPitchGain.disconnect();
        voice.adsrDetuneGain.disconnect();
        voice.adsrMixPos.disconnect();
        voice.adsrMixNeg.disconnect();
        voice.adsrNoiseGain.disconnect();
        voice.adsrShimmerGain.disconnect();
        voice.noiseSource.disconnect();

        if (nodes) {
          try { nodes.lfoCutoffGain.disconnect(voice.filter1.frequency); } catch {}
          try { nodes.lfoResGain.disconnect(voice.filter1.Q); } catch {}
          try {
            nodes.lfoPitchGain.disconnect(voice.osc1.detune);
            nodes.lfoPitchGain.disconnect(voice.osc2.detune);
            nodes.lfoPitchGain.disconnect(voice.subOsc.detune);
          } catch {}
          try { nodes.lfoDetuneGain.disconnect(voice.osc2.detune); } catch {}
          try { nodes.lfoAmpGain.disconnect(voice.vca.gain); } catch {}
          try {
            nodes.lfoMixGainPos.disconnect(voice.osc2Gain.gain);
            nodes.lfoMixGainNeg.disconnect(voice.osc1Gain.gain);
          } catch {}
          try { nodes.lfoNoiseGain.disconnect(voice.noiseGain.gain); } catch {}
        }

        voice.filter1.disconnect();
        voice.filter2.disconnect();
        voice.envGain.disconnect();
        voice.vca.disconnect();
      } catch {
        // Ignore cleanup race
      }
      if (part.activeVoices.get(voice.note) === voice) {
        part.activeVoices.delete(voice.note);
      }
    }, safeFade * 1000 + 80);
  }

  private releaseVoice(partIdx: PartIndex, midiNote: number, customRelease?: number) {
    const part = this.parts[partIdx];
    const voice = part.activeVoices.get(midiNote);
    if (!voice || !this.ctx) return;

    const releaseTime =
      customRelease !== undefined ? customRelease : Math.max(0.08, part.params.decay);
    this.disposeVoiceWithFade(partIdx, voice, releaseTime);
  }

  public allNotesOff(part?: PartIndex) {
    const targets: PartIndex[] =
      part !== undefined ? [part] : (Array.from({ length: NUM_PARTS }, (_, i) => i) as PartIndex[]);

    for (const idx of targets) {
      const p = this.parts[idx];
      p.heldNotes = [];
      p.latchedNotes.clear();
      p.sustainedNotes.clear();
    }

    if (this.nativeMode) {
      nativeSynthAllNotesOff(part);
      return;
    }

    for (const idx of targets) {
      const p = this.parts[idx];
      p.activeVoices.forEach((_, note) => {
        this.releaseVoice(idx, note, 0.12);
      });
    }
  }

  public playSwitchSound() {
    if (this.nativeMode) {
      nativeSynthPlaySwitchClick();
      return;
    }
    // Browser preview audio disabled
  }

  private midiToFreq(m: number): number {
    return 440 * Math.pow(2, (m - 69) / 12);
  }

  private createDistortionCurve(amount: number): Float32Array<ArrayBuffer> {
    const k = Math.max(0, amount);
    const n_samples = 4096;
    const buffer = new ArrayBuffer(n_samples * 4);
    const curve = new Float32Array(buffer);
    const deg = Math.PI / 180;

    for (let i = 0; i < n_samples; ++i) {
      const x = (i * 2) / n_samples - 1;
      if (k === 0) {
        curve[i] = x;
      } else {
        curve[i] = ((3 + k * 0.5) * x * 20 * deg) / (Math.PI + k * 0.5 * Math.abs(x));
      }
    }
    return curve;
  }

  private createPinkNoiseBuffer(durationSec: number): AudioBuffer {
    if (!this.ctx) {
      return new AudioBuffer({ length: 1, sampleRate: 44100, numberOfChannels: 1 });
    }
    const sr = this.ctx.sampleRate;
    const length = Math.floor(sr * durationSec);
    const buffer = this.ctx.createBuffer(1, length, sr);
    const out = buffer.getChannelData(0);

    let b0 = 0, b1 = 0, b2 = 0, b3 = 0, b4 = 0, b5 = 0, b6 = 0;
    for (let i = 0; i < length; i++) {
      const white = Math.random() * 2 - 1;
      b0 = 0.99886 * b0 + white * 0.0555179;
      b1 = 0.99332 * b1 + white * 0.0750759;
      b2 = 0.96900 * b2 + white * 0.1538520;
      b3 = 0.86650 * b3 + white * 0.3104856;
      b4 = 0.55000 * b4 + white * 0.5329522;
      b5 = -0.7616 * b5 - white * 0.0168980;
      out[i] = (b0 + b1 + b2 + b3 + b4 + b5 + b6 + white * 0.5362) * 0.11;
      b6 = white * 0.115926;
    }
    return buffer;
  }

  private createSyntheticImpulse(duration: number, decay: number): AudioBuffer {
    if (!this.ctx) {
      return new AudioBuffer({ length: 1, sampleRate: 44100, numberOfChannels: 2 });
    }
    const sampleRate = this.ctx.sampleRate;
    const length = Math.floor(sampleRate * duration);
    const impulse = this.ctx.createBuffer(2, length, sampleRate);
    const left = impulse.getChannelData(0);
    const rightCh = impulse.getChannelData(1);

    let lpL = 0;
    let lpR = 0;
    for (let i = 0; i < length; i++) {
      const n = i / length;
      const rise = Math.min(1, i / (sampleRate * 0.04));
      const env = Math.pow(1 - n, decay) * rise;
      const damp = 0.25 + n * 0.65;
      lpL = lpL * damp + (Math.random() * 2 - 1) * (1 - damp);
      lpR = lpR * damp + (Math.random() * 2 - 1) * (1 - damp);
      left[i] = lpL * env * 1.3;
      rightCh[i] = lpR * env * 1.3;
    }
    return impulse;
  }
}

export const synthAudio = new SynthEngine();
