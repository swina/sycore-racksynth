import React, { useEffect, useState, useCallback } from 'react';
import { synthAudio } from '../audio/synthEngine';
import { midiService, MidiEventLog } from '../services/midiService';
import { LedTheme, PartIndex } from '../types/synth';
import { ChevronDown, ChevronUp, Music, Play, Radio, Square, Volume2, XCircle } from 'lucide-react';

interface KeyboardControllerProps {
  theme: LedTheme;
  onVoiceCountChange: (count: number) => void;
  isDroneLatch: boolean;
  activePart: PartIndex;
  partMidiChannel: number;
}

interface KeyNote {
  note: number;
  name: string;
  isBlack: boolean;
  charKey: string;
}

export const KeyboardController: React.FC<KeyboardControllerProps> = ({
  theme,
  onVoiceCountChange,
  isDroneLatch,
  activePart,
  partMidiChannel,
}) => {
  const [octave, setOctave] = useState<number>(2); // C2 base for deep drones & lush pads
  const [activeNotes, setActiveNotes] = useState<Set<number>>(new Set());
  const [latchedNotes, setLatchedNotes] = useState<Set<number>>(new Set());
  const [chordDroneNotes, setChordDroneNotes] = useState<number[]>([]);
  const [pitchBendVal, setPitchBendVal] = useState<number>(0);
  const [modWheelVal, setModWheelVal] = useState<number>(0);
  const [midiDeviceName, setMidiDeviceName] = useState<string | null>(null);
  const [isCollapsed, setIsCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem('racksynth_keyboard_collapsed') === 'true';
    } catch {
      return false;
    }
  });

  const toggleCollapsed = () => {
    setIsCollapsed((prev) => {
      const next = !prev;
      try {
        localStorage.setItem('racksynth_keyboard_collapsed', String(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  const generateKeys = (baseOctave: number): KeyNote[] => {
    const noteNames = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
    const charMap = ['A', 'W', 'S', 'E', 'D', 'F', 'T', 'G', 'Y', 'H', 'U', 'J', 'K', 'O', 'L', 'P', ';'];
    const keys: KeyNote[] = [];

    const startMidi = (baseOctave + 1) * 12;
    for (let i = 0; i <= 24; i++) {
      const midi = startMidi + i;
      const noteInOct = i % 12;
      const isBlack = [1, 3, 6, 8, 10].includes(noteInOct);
      const name = `${noteNames[noteInOct]}${Math.floor(midi / 12) - 1}`;
      const charKey = charMap[i] || '';
      keys.push({ note: midi, name, isBlack, charKey });
    }
    return keys;
  };

  const keys = generateKeys(octave);

  const syncVoiceCount = useCallback(
    (held: Set<number>, latched: Set<number>, chord: number[]) => {
      const combined = new Set<number>([...held, ...latched, ...chord]);
      onVoiceCountChange(Math.max(synthAudio.getTotalActiveVoiceCount(), combined.size));
    },
    [onVoiceCountChange]
  );

  // Sync displayed latched keys when switching active Part or leaving Drone Latch mode
  useEffect(() => {
    const engineLatched = new Set<number>(synthAudio.getLatchedNotes(activePart));
    setLatchedNotes(engineLatched);
    setActiveNotes(new Set());
    setChordDroneNotes([]);
  }, [activePart]);

  // When switching out of DRONE LATCH mode, clear local latched set to match audio engine
  useEffect(() => {
    if (!isDroneLatch && latchedNotes.size > 0) {
      const empty = new Set<number>();
      setLatchedNotes(empty);
      syncVoiceCount(activeNotes, empty, chordDroneNotes);
    }
  }, [isDroneLatch, latchedNotes.size, activeNotes, chordDroneNotes, syncVoiceCount]);

  const startNote = useCallback(
    (midi: number) => {
      synthAudio.resume();
      synthAudio.noteOn(midi, 0.82, activePart);

      if (isDroneLatch) {
        setLatchedNotes((prev) => {
          const next = new Set(prev);
          if (next.has(midi)) {
            next.delete(midi);
          } else {
            next.add(midi);
          }
          syncVoiceCount(activeNotes, next, chordDroneNotes);
          return next;
        });
      } else {
        setActiveNotes((prev) => {
          const next = new Set(prev).add(midi);
          syncVoiceCount(next, latchedNotes, chordDroneNotes);
          return next;
        });
      }
    },
    [activePart, isDroneLatch, activeNotes, latchedNotes, chordDroneNotes, syncVoiceCount]
  );

  const stopNote = useCallback(
    (midi: number) => {
      if (isDroneLatch) return;
      if (chordDroneNotes.includes(midi)) return;

      synthAudio.noteOff(midi, activePart);
      setActiveNotes((prev) => {
        if (!prev.has(midi)) return prev;
        const next = new Set(prev);
        next.delete(midi);
        syncVoiceCount(next, latchedNotes, chordDroneNotes);
        return next;
      });
    },
    [activePart, isDroneLatch, chordDroneNotes, latchedNotes, syncVoiceCount]
  );

  // One-click Open-Fifth + Ninth Ambient Chord Drone Audition on active Part
  const toggleChordDrone = useCallback(() => {
    synthAudio.resume();
    if (chordDroneNotes.length > 0) {
      chordDroneNotes.forEach((n) => {
        if (isDroneLatch) {
          synthAudio.noteOn(n, 0.7, activePart);
        } else {
          synthAudio.noteOff(n, activePart);
        }
      });
      setChordDroneNotes([]);
      syncVoiceCount(activeNotes, latchedNotes, []);
    } else {
      const root = (octave + 1) * 12;
      const chord = [root, root + 7, root + 14];
      chord.forEach((n, idx) => {
        synthAudio.noteOn(n, idx === 0 ? 0.78 : 0.65, activePart);
      });
      setChordDroneNotes(chord);
      syncVoiceCount(activeNotes, latchedNotes, chord);
    }
  }, [activePart, chordDroneNotes, isDroneLatch, octave, activeNotes, latchedNotes, syncVoiceCount]);

  // Clear all latched & singing voices on active Part
  const handleReleaseAll = () => {
    synthAudio.allNotesOff(activePart);
    const empty = new Set<number>();
    setActiveNotes(empty);
    setLatchedNotes(empty);
    setChordDroneNotes([]);
    onVoiceCountChange(synthAudio.getTotalActiveVoiceCount());
  };

  // Computer keyboard playing
  useEffect(() => {
    const keyToMidiMap: { [key: string]: number } = {
      KeyA: (octave + 1) * 12,
      KeyW: (octave + 1) * 12 + 1,
      KeyS: (octave + 1) * 12 + 2,
      KeyE: (octave + 1) * 12 + 3,
      KeyD: (octave + 1) * 12 + 4,
      KeyF: (octave + 1) * 12 + 5,
      KeyT: (octave + 1) * 12 + 6,
      KeyG: (octave + 1) * 12 + 7,
      KeyY: (octave + 1) * 12 + 8,
      KeyH: (octave + 1) * 12 + 9,
      KeyU: (octave + 1) * 12 + 10,
      KeyJ: (octave + 1) * 12 + 11,
      KeyK: (octave + 1) * 12 + 12,
      KeyO: (octave + 1) * 12 + 13,
      KeyL: (octave + 1) * 12 + 14,
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (
        e.repeat ||
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement
      ) {
        return;
      }
      const midi = keyToMidiMap[e.code];
      if (midi !== undefined) {
        startNote(midi);
      } else if (e.code === 'KeyZ') {
        setOctave((prev) => Math.max(1, prev - 1));
      } else if (e.code === 'KeyX') {
        setOctave((prev) => Math.min(5, prev + 1));
      } else if (e.code === 'Space') {
        e.preventDefault();
        toggleChordDrone();
      }
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      const midi = keyToMidiMap[e.code];
      if (midi !== undefined) {
        stopNote(midi);
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('keyup', handleKeyUp);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('keyup', handleKeyUp);
    };
  }, [octave, startNote, stopNote, toggleChordDrone]);

  // Sync external MIDI activity with on-screen visual keys & wheels
  useEffect(() => {
    const checkDevices = () => {
      const devs = midiService.getDevices();
      setMidiDeviceName(devs.length > 0 ? devs[0].name : null);
    };
    checkDevices();
    const unsubDev = midiService.onDeviceChange(checkDevices);

    const unsubAct = midiService.onActivity((log: MidiEventLog) => {
      if (log.type === 'noteOn' && log.data1 !== undefined) {
        const note = log.data1;
        setActiveNotes((prev) => {
          const next = new Set(prev).add(note);
          syncVoiceCount(next, latchedNotes, chordDroneNotes);
          return next;
        });
      } else if (log.type === 'noteOff' && log.data1 !== undefined) {
        const note = log.data1;
        setActiveNotes((prev) => {
          const next = new Set(prev);
          next.delete(note);
          syncVoiceCount(next, latchedNotes, chordDroneNotes);
          return next;
        });
      } else if (log.type === 'pitchBend' && log.data1 !== undefined && log.data2 !== undefined) {
        const raw = log.data1 | (log.data2 << 7);
        setPitchBendVal((raw - 8192) / 8192);
      } else if (log.type === 'cc' && log.data1 === 1 && log.data2 !== undefined) {
        setModWheelVal(log.data2 / 127);
      }
    });

    return () => {
      unsubDev();
      unsubAct();
    };
  }, [latchedNotes, chordDroneNotes, syncVoiceCount]);

  const handlePitchWheelChange = (val: number) => {
    setPitchBendVal(val);
    synthAudio.setPitchBend(val * 2, activePart);
  };

  const resetPitchWheel = () => {
    setPitchBendVal(0);
    synthAudio.setPitchBend(0, activePart);
  };

  const handleModWheelChange = (val: number) => {
    setModWheelVal(val);
    synthAudio.setModWheel(val, activePart);
  };

  const themeAccent = {
    amber: {
      keyActive: 'bg-amber-400 text-black shadow-[0_0_12px_#f59e0b]',
      blackActive: 'bg-amber-500 shadow-[0_0_12px_#f59e0b]',
      droneBtn: 'bg-amber-500/20 text-amber-300 border-amber-500/50',
    },
    cyan: {
      keyActive: 'bg-sky-400 text-black shadow-[0_0_12px_#38bdf8]',
      blackActive: 'bg-sky-500 shadow-[0_0_12px_#38bdf8]',
      droneBtn: 'bg-sky-500/20 text-sky-300 border-sky-500/50',
    },
    green: {
      keyActive: 'bg-emerald-400 text-black shadow-[0_0_12px_#22c55e]',
      blackActive: 'bg-emerald-500 shadow-[0_0_12px_#22c55e]',
      droneBtn: 'bg-emerald-500/20 text-emerald-300 border-emerald-500/50',
    },
  }[theme];

  const isChordActive = chordDroneNotes.length > 0;
  const hasAnyLatched = latchedNotes.size > 0 || isChordActive;

  return (
    <div className="w-full bg-[#0a0c0f] rounded-lg border border-zinc-800/80 p-3 shadow-lg select-none">
      {/* Top Toolbar */}
      <div
        className={`flex flex-wrap items-center justify-between gap-3 text-xs font-mono ${
          isCollapsed ? '' : 'pb-3 border-b border-zinc-800/80'
        }`}
      >
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={toggleCollapsed}
            className="flex items-center gap-1.5 px-2 py-1 rounded bg-[#12151b] hover:bg-zinc-800 border border-zinc-800 text-zinc-300 hover:text-white text-[10px] font-bold transition-colors whitespace-nowrap"
            title={isCollapsed ? 'Expand on-screen keyboard and wheels' : 'Collapse on-screen keyboard'}
          >
            {isCollapsed ? (
              <>
                <ChevronDown className="w-3.5 h-3.5 text-zinc-400" />
                <span>SHOW KEYS</span>
              </>
            ) : (
              <>
                <ChevronUp className="w-3.5 h-3.5 text-zinc-400" />
                <span>HIDE KEYS</span>
              </>
            )}
          </button>

          <span className="text-zinc-400 text-[11px] font-semibold hidden sm:flex items-center gap-1.5">
            <Music className="w-3.5 h-3.5 text-zinc-400" />
            <span>
              PART {activePart + 1} ·{' '}
              {partMidiChannel < 0
                ? 'OFF'
                : partMidiChannel === 0
                ? 'OMNI'
                : `CH ${String(partMidiChannel).padStart(2, '0')}`}
            </span>
          </span>

          <div className="flex items-center rounded bg-[#12151b] border border-zinc-800 p-0.5">
            <button
              type="button"
              onClick={() => setOctave((prev) => Math.max(1, prev - 1))}
              disabled={octave <= 1}
              className="px-2 py-0.5 rounded text-zinc-400 hover:text-white disabled:opacity-30 transition-colors"
              title="Octave Down [Z]"
            >
              OCT -
            </button>
            <span className="px-2 font-bold text-zinc-200 tabular-nums">C{octave}</span>
            <button
              type="button"
              onClick={() => setOctave((prev) => Math.min(5, prev + 1))}
              disabled={octave >= 5}
              className="px-2 py-0.5 rounded text-zinc-400 hover:text-white disabled:opacity-30 transition-colors"
              title="Octave Up [X]"
            >
              OCT +
            </button>
          </div>
        </div>

        {/* Chord Drone Audition & Latch Release Controls */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={toggleChordDrone}
            className={`px-3 py-1 rounded text-[11px] font-bold border transition-all flex items-center gap-1.5 whitespace-nowrap ${
              isChordActive
                ? themeAccent.droneBtn
                : 'bg-[#12151b] text-zinc-300 border-zinc-800 hover:text-white hover:border-zinc-700'
            }`}
            title="Sustain a 3-note open fifth + ninth chord drone to sculpt textures hands-free [SPACE]"
          >
            {isChordActive ? (
              <>
                <Square className="w-3 h-3 fill-current" />
                <span>STOP CHORD DRONE</span>
              </>
            ) : (
              <>
                <Play className="w-3 h-3 fill-current" />
                <span>CHORD DRONE [SPACE]</span>
              </>
            )}
          </button>

          {hasAnyLatched && (
            <button
              type="button"
              onClick={handleReleaseAll}
              className="px-2.5 py-1 rounded text-[10px] font-semibold bg-zinc-900 hover:bg-zinc-800 text-zinc-300 hover:text-white border border-zinc-800 transition-colors flex items-center gap-1 whitespace-nowrap"
              title="Release all latched and sustaining voices"
            >
              <XCircle className="w-3 h-3" />
              <span>RELEASE ALL</span>
            </button>
          )}

          {isDroneLatch && (
            <span className="text-[10px] text-zinc-400 hidden sm:inline">
              LATCH MODE · Click keys to stack/remove notes
            </span>
          )}
        </div>

        {/* MIDI Device Readout */}
        {midiDeviceName ? (
          <div className="flex items-center gap-1.5 text-emerald-400 text-[10px]">
            <Radio className="w-3 h-3" />
            <span className="truncate max-w-[200px]">MIDI: {midiDeviceName}</span>
          </div>
        ) : (
          <div className="hidden lg:flex items-center gap-1.5 text-[10px] text-zinc-500">
            <Volume2 className="w-3 h-3 text-zinc-500" />
            <span>Play [A-K] · Chord Drone [SPACE] · Wheels routed via Mod Matrix</span>
          </div>
        )}
      </div>

      {/* Main Playing Deck: Pitch/Mod Wheels + Piano Keys (Collapsible) */}
      {!isCollapsed && (
      <div className="relative h-28 w-full mt-3 flex justify-center gap-3 overflow-x-auto pb-1">
        {/* Physical Pitch & Mod Wheels */}
        <div className="hidden sm:flex items-center gap-2 px-2 py-1 bg-[#07080a] border border-zinc-800/90 rounded shrink-0">
          {/* Pitch Bend Wheel */}
          <div className="flex flex-col items-center h-full justify-between">
            <span className="text-[8px] font-mono text-zinc-500">PITCH</span>
            <div
              className="relative w-5 h-20 bg-zinc-900 border border-zinc-700/80 rounded-xs flex items-center justify-center cursor-ns-resize overflow-hidden"
              onMouseDown={(e) => {
                const startY = e.clientY;
                const onMove = (ev: MouseEvent) => {
                  const delta = (startY - ev.clientY) / 40;
                  handlePitchWheelChange(Math.max(-1, Math.min(1, delta)));
                };
                const onUp = () => {
                  resetPitchWheel();
                  window.removeEventListener('mousemove', onMove);
                  window.removeEventListener('mouseup', onUp);
                };
                window.addEventListener('mousemove', onMove);
                window.addEventListener('mouseup', onUp);
              }}
              title="Pitch Bend Wheel (Spring-loaded center)"
            >
              <div
                className="w-full h-3 bg-zinc-400 rounded-xs shadow-md transition-transform duration-75"
                style={{ transform: `translateY(${-pitchBendVal * 28}px)` }}
              />
            </div>
            <span className="text-[7px] font-mono text-zinc-500">BEND</span>
          </div>

          {/* Modulation Wheel (Wired to LFO Depth + Shimmer Boost) */}
          <div className="flex flex-col items-center h-full justify-between">
            <span className="text-[8px] font-mono text-zinc-500">MOD</span>
            <div
              className="relative w-5 h-20 bg-zinc-900 border border-zinc-700/80 rounded-xs flex items-end justify-center cursor-ns-resize overflow-hidden"
              onMouseDown={(e) => {
                const startY = e.clientY;
                const initial = modWheelVal;
                const onMove = (ev: MouseEvent) => {
                  const delta = (startY - ev.clientY) / 60;
                  handleModWheelChange(Math.max(0, Math.min(1, initial + delta)));
                };
                const onUp = () => {
                  window.removeEventListener('mousemove', onMove);
                  window.removeEventListener('mouseup', onUp);
                };
                window.addEventListener('mousemove', onMove);
                window.addEventListener('mouseup', onUp);
              }}
              title="Modulation Wheel (CC 01 — Routed via Modulation Matrix)"
            >
              <div
                className="w-full h-3 bg-zinc-400 rounded-xs shadow-md transition-transform duration-75"
                style={{ transform: `translateY(${-modWheelVal * 56}px)` }}
              />
            </div>
            <span className="text-[7px] font-mono text-zinc-500">CC 01</span>
          </div>
        </div>

        {/* Piano Keys */}
        <div className="relative flex h-full min-w-[580px] max-w-4xl w-full">
          {keys
            .filter((k) => !k.isBlack)
            .map((k) => {
              const isPressed =
                activeNotes.has(k.note) ||
                latchedNotes.has(k.note) ||
                chordDroneNotes.includes(k.note);
              return (
                <button
                  key={k.note}
                  type="button"
                  onMouseDown={() => startNote(k.note)}
                  onMouseUp={() => stopNote(k.note)}
                  onMouseLeave={() => stopNote(k.note)}
                  onTouchStart={(e) => {
                    e.preventDefault();
                    startNote(k.note);
                  }}
                  onTouchEnd={(e) => {
                    e.preventDefault();
                    stopNote(k.note);
                  }}
                  className={`relative flex-1 h-full rounded-b border border-zinc-900 flex flex-col justify-end items-center pb-1.5 font-mono text-[9px] transition-colors ${
                    isPressed
                      ? themeAccent.keyActive
                      : 'bg-[#e2e8f0] text-zinc-600 hover:bg-[#cbd5e1] active:bg-[#94a3b8]'
                  }`}
                  style={{
                    boxShadow: isPressed
                      ? 'inset 0 -2px 0 rgba(0,0,0,0.5)'
                      : 'inset 0 -4px 0 rgba(0,0,0,0.15), 0 2px 4px rgba(0,0,0,0.4)',
                  }}
                >
                  <span className="font-bold opacity-80">{k.charKey}</span>
                  <span className="text-[8px] opacity-50">{k.name}</span>
                </button>
              );
            })}

          {keys.map((k, index) => {
            if (!k.isBlack) return null;
            const whiteKeysBefore = keys.slice(0, index).filter((item) => !item.isBlack).length;
            const totalWhiteKeys = keys.filter((item) => !item.isBlack).length;
            const percentLeft = (whiteKeysBefore / totalWhiteKeys) * 100;
            const isPressed =
              activeNotes.has(k.note) ||
              latchedNotes.has(k.note) ||
              chordDroneNotes.includes(k.note);

            return (
              <button
                key={k.note}
                type="button"
                onMouseDown={() => startNote(k.note)}
                onMouseUp={() => stopNote(k.note)}
                onMouseLeave={() => stopNote(k.note)}
                onTouchStart={(e) => {
                  e.preventDefault();
                  startNote(k.note);
                }}
                onTouchEnd={(e) => {
                  e.preventDefault();
                  stopNote(k.note);
                }}
                className={`absolute z-10 w-[3.4%] h-[62%] -ml-[1.7%] rounded-b flex flex-col justify-end items-center pb-1 font-mono text-[8px] transition-colors ${
                  isPressed
                    ? themeAccent.blackActive
                    : 'bg-[#181a20] text-zinc-400 hover:bg-[#252830]'
                }`}
                style={{
                  left: `${percentLeft}%`,
                  boxShadow: '0 4px 6px rgba(0,0,0,0.7), inset 0 -2px 0 rgba(255,255,255,0.1)',
                }}
              >
                <span className="font-bold text-white/80">{k.charKey}</span>
              </button>
            );
          })}
        </div>
      </div>
      )}
    </div>
  );
};
