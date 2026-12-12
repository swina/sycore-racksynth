import React, { useState, useEffect } from 'react';
import { RackChassis } from './components/RackChassis';
import { SplashScreen } from './components/SplashScreen';
import { SystemInfoModal } from './components/SystemInfoModal';
import { synthAudio } from './audio/synthEngine';
import { NativeAudioInfo } from './native/tauriBridge';

const SPLASH_SKIP_STORAGE_KEY = 'racksynth_skip_splash';

function readSkipSplashPreference(): boolean {
  try {
    return localStorage.getItem(SPLASH_SKIP_STORAGE_KEY) === 'true';
  } catch {
    return false;
  }
}

export default function App() {
  const isNative = synthAudio.getBackendMode() === 'native';
  const [audioStarted, setAudioStarted] = useState(isNative);
  const [skipSplashPref, setSkipSplashPref] = useState<boolean>(() => readSkipSplashPreference());
  const [showSplash, setShowSplash] = useState<boolean>(() => !readSkipSplashPreference());
  const [isSystemInfoOpen, setIsSystemInfoOpen] = useState<boolean>(false);
  const [nativeAudioInfo, setNativeAudioInfo] = useState<NativeAudioInfo | null>(
    synthAudio.getNativeInfo()
  );

  const startAudio = () => {
    synthAudio.resume();
    setAudioStarted(true);
  };

  const handleEnterFromSplash = (skipNextTime: boolean) => {
    setSkipSplashPref(skipNextTime);
    try {
      localStorage.setItem(SPLASH_SKIP_STORAGE_KEY, skipNextTime ? 'true' : 'false');
    } catch {
      // ignore storage errors
    }
    synthAudio.resume();
    setAudioStarted(true);
    setShowSplash(false);
  };

  useEffect(() => {
    const unsubNative = synthAudio.onNativeInfoChange((info) => {
      setNativeAudioInfo(info);
    });

    if (isNative) {
      synthAudio.init();
      setAudioStarted(true);
      return () => {
        unsubNative();
      };
    }

    const handleFirstInteraction = () => {
      synthAudio.resume();
      setAudioStarted(true);
      window.removeEventListener('click', handleFirstInteraction);
      window.removeEventListener('keydown', handleFirstInteraction);
    };

    window.addEventListener('click', handleFirstInteraction);
    window.addEventListener('keydown', handleFirstInteraction);

    return () => {
      unsubNative();
      window.removeEventListener('click', handleFirstInteraction);
      window.removeEventListener('keydown', handleFirstInteraction);
    };
  }, [isNative]);

  return (
    <div className="min-h-screen bg-[#07090c] text-zinc-200 flex flex-col justify-center selection:bg-amber-500/30">
      {showSplash && (
        <SplashScreen
          isNative={isNative}
          onEnter={handleEnterFromSplash}
          initialSkipPreference={skipSplashPref}
        />
      )}

      <main className="w-full max-w-7xl mx-auto px-3 sm:px-5 py-3 sm:py-5 flex flex-col justify-center">
        <RackChassis onOpenSystemInfo={() => setIsSystemInfoOpen(true)} />
      </main>

      <SystemInfoModal
        isOpen={isSystemInfoOpen}
        onClose={() => setIsSystemInfoOpen(false)}
        isNative={isNative}
        audioStarted={audioStarted}
        onStartAudio={startAudio}
        onShowSplash={() => setShowSplash(true)}
        nativeAudioInfo={nativeAudioInfo}
      />
    </div>
  );
}
