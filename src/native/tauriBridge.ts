import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { PartIndex, PartMixSettings, SynthParameters } from '../types/synth';

export interface NativeAudioInfo {
  backend: string;
  deviceName: string;
  sampleRate: number;
  bufferSize: number;
  channels: number;
  estimatedLatencyMs: number;
  availableDevices: string[];
}

export interface NativeTelemetry {
  waveform: number[];
  vuLevel: number;
  activeVoices: number;
  partVoices?: number[];
}

export interface NativeMidiDevice {
  id: string;
  name: string;
  manufacturer: string;
  state: string;
}

export interface NativeMidiPacket {
  deviceId: string;
  bytes: number[];
}

export function isTauriRuntime(): boolean {
  if (typeof window === 'undefined') return false;
  const win = window as unknown as Record<string, unknown>;
  return '__TAURI_INTERNALS__' in win || '__TAURI__' in win;
}

export async function nativeAudioGetInfo(): Promise<NativeAudioInfo> {
  return invoke<NativeAudioInfo>('audio_get_info');
}

export async function nativeAudioSetDevice(deviceName: string | null): Promise<NativeAudioInfo> {
  return invoke<NativeAudioInfo>('audio_set_device', { deviceName });
}

export function nativeSynthNoteOn(note: number, velocity: number, part: PartIndex = 0): void {
  void invoke('synth_note_on', { part, note, velocity }).catch(() => {});
}

export function nativeSynthNoteOff(note: number, part: PartIndex = 0): void {
  void invoke('synth_note_off', { part, note }).catch(() => {});
}

export function nativeSynthAllNotesOff(part?: PartIndex): void {
  void invoke('synth_all_notes_off', { part: part ?? null }).catch(() => {});
}

export function nativeSynthSilenceNonHeld(part: PartIndex = 0): void {
  void invoke('synth_silence_non_held', { part }).catch(() => {});
}

export function nativeSynthUpdateParams(params: SynthParameters, part: PartIndex = 0): void {
  void invoke('synth_update_params', { part, params }).catch(() => {});
}

export function nativeSynthUpdatePartMix(part: PartIndex, mix: PartMixSettings): void {
  void invoke('synth_update_part_mix', { part, mix }).catch(() => {});
}

export function nativeSynthSetPitchBend(semitones: number, part: PartIndex = 0): void {
  void invoke('synth_set_pitch_bend', { part, semitones }).catch(() => {});
}

export function nativeSynthSetModWheel(value: number, part: PartIndex = 0): void {
  void invoke('synth_set_mod_wheel', { part, value }).catch(() => {});
}

export function nativeSynthSetSustain(isDown: boolean, part: PartIndex = 0): void {
  void invoke('synth_set_sustain', { part, isDown }).catch(() => {});
}

export function nativeSynthSetMasterVolume(volume: number): void {
  void invoke('synth_set_master_volume', { volume }).catch(() => {});
}

export function nativeSynthPlaySwitchClick(): void {
  void invoke('synth_play_switch_click').catch(() => {});
}

export async function nativeSynthGetTelemetry(): Promise<NativeTelemetry> {
  return invoke<NativeTelemetry>('synth_get_telemetry');
}

export async function nativeMidiListDevices(): Promise<NativeMidiDevice[]> {
  return invoke<NativeMidiDevice[]>('midi_list_devices');
}

export async function nativeMidiConnect(deviceId: string): Promise<NativeMidiDevice[]> {
  return invoke<NativeMidiDevice[]>('midi_connect', { deviceId });
}

export async function nativeMidiSetChannel(channel: number): Promise<void> {
  return invoke('midi_set_channel', { channel });
}

export async function nativeMidiSetPartChannels(channels: number[]): Promise<void> {
  return invoke('midi_set_part_channels', { channels });
}

export async function listenNativeMidi(
  handler: (packet: NativeMidiPacket) => void
): Promise<UnlistenFn> {
  return listen<NativeMidiPacket>('native-midi-message', (event) => {
    handler(event.payload);
  });
}

export async function saveTextFileExport(options: {
  defaultName: string;
  content: string;
  mimeType: string;
  filterName: string;
  extension: string;
}): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>('export_text_file', {
      defaultName: options.defaultName,
      content: options.content,
      filterName: options.filterName,
      extension: options.extension,
    });
  }

  const blob = new Blob([options.content], { type: options.mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = options.defaultName;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
  return options.defaultName;
}
