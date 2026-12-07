import { useEffect, useMemo, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './App.css';
import { useAppStore } from './store/useAppStore';
import { QuickPopup } from './components/QuickPopup';
import { Sidebar } from './components/Sidebar';
import { DashboardOverview } from './components/DashboardOverview';
import { ClipboardHistory } from './components/ClipboardHistory';
import { SettingsView } from './components/SettingsView';
import {
  Layers,
  Monitor,
  Check,
  Minimize2,
  Maximize2,
  X,
} from 'lucide-react';

function getWindowLabel(): string | null {
  try {
    return getCurrentWindow().label;
  } catch {
    return null;
  }
}

function getSystemThemeClass(): 'dark' | 'light' {
  if (typeof window === 'undefined' || !window.matchMedia) return 'dark';
  return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
}

/** Map the settings theme value to a root CSS class. */
function resolveThemeClass(theme: string, systemTheme: 'dark' | 'light'): 'dark' | 'light' {
  if (theme === 'light') return 'light';
  if (theme === 'system') return systemTheme;
  return 'dark';
}

export function App() {
  const {
    windowMode,
    setWindowMode,
    activeTab,
    toastMessage,
    settings,
    initBackendListener,
    setPopupShortcut,
  } = useAppStore();

  useEffect(() => {
    initBackendListener();
  }, [initBackendListener]);

  useEffect(() => {
    setPopupShortcut(settings.popupShortcut, true).catch(() => {
      // The Settings view presents registration errors when the user changes it.
    });
  }, [setPopupShortcut]);

  const windowLabel = useMemo(() => getWindowLabel(), []);
  const [systemTheme, setSystemTheme] = useState<'dark' | 'light'>(() => getSystemThemeClass());
  const themeClass = resolveThemeClass(settings.theme, systemTheme);

  useEffect(() => {
    if (settings.theme !== 'system' || typeof window === 'undefined' || !window.matchMedia) return;
    const media = window.matchMedia('(prefers-color-scheme: light)');
    const update = () => setSystemTheme(media.matches ? 'light' : 'dark');
    update();

    if (typeof media.addEventListener === 'function') {
      media.addEventListener('change', update);
      return () => media.removeEventListener('change', update);
    }

    media.addListener(update);
    return () => media.removeListener(update);
  }, [settings.theme]);

  // Keep <html> class in sync so CSS vars update everywhere
  useEffect(() => {
    document.documentElement.classList.remove('dark', 'light');
    document.documentElement.classList.add(themeClass);
  }, [themeClass]);

  const toast = toastMessage ? (
    <div className="fixed bottom-4 right-4 bg-cv-card border border-cv-accent text-cv-primary px-3.5 py-2 rounded-lg text-xs flex items-center gap-2 shadow-2xl z-50 animate-in fade-in slide-in-from-bottom-2">
      <Check className="w-4 h-4 text-cv-accent" />
      <span>{toastMessage}</span>
    </div>
  ) : null;

  if (windowLabel === 'popup') {
    return (
      <div className={`${themeClass} w-screen h-screen flex items-center justify-center overflow-hidden bg-cv-main text-cv-primary font-sans select-none`}>
        <QuickPopup />
        {toast}
      </div>
    );
  }

  const dashboardView = (
    <div className="flex-1 flex overflow-hidden">
      <Sidebar />
      <div className="flex-1 flex flex-col overflow-hidden bg-cv-main">
        {activeTab === 'overview' && <DashboardOverview />}
        {activeTab === 'all' && <ClipboardHistory />}
        {activeTab === 'pinned' && <ClipboardHistory filterTypeOverride="pinned" />}
        {activeTab === 'text' && <ClipboardHistory filterTypeOverride="text" />}
        {activeTab === 'images' && <ClipboardHistory filterTypeOverride="image" />}
        {activeTab === 'files' && <ClipboardHistory filterTypeOverride="files" />}
        {activeTab === 'settings' && <SettingsView />}
      </div>
    </div>
  );

  if (windowLabel === 'dashboard') {
    return (
      <div className={`${themeClass} w-screen h-screen flex flex-col overflow-hidden font-sans select-none transition-colors duration-150 bg-cv-main text-cv-primary`}>
        <main className="flex-1 overflow-hidden relative flex">{dashboardView}</main>
        {toast}
      </div>
    );
  }

  // Fallback for browser preview outside Tauri runtime
  return (
    <div className={`${themeClass} w-screen h-screen flex flex-col overflow-hidden font-sans select-none transition-colors duration-150 bg-cv-main text-cv-primary`}>
      <header className="h-10 border-b border-cv px-4 flex items-center justify-between z-40 bg-cv-secondary">
        <div className="flex items-center gap-2">
          <div className="w-2.5 h-2.5 rounded-full bg-cv-accent" />
          <span className="text-xs font-semibold tracking-wide text-cv-primary">ClipVault Desktop</span>
          <span className="text-[10px] font-mono px-1.5 py-0.5 rounded border border-cv bg-cv-inset text-cv-secondary">
            Tauri v2
          </span>
        </div>

        <div className="flex items-center p-0.5 rounded-lg border border-cv bg-cv-inset">
          <button
            onClick={() => setWindowMode('popup')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-all ${
              windowMode === 'popup'
                ? 'bg-cv-accent text-cv-on-accent font-semibold shadow-sm'
                : 'text-cv-secondary hover:text-cv-primary'
            }`}
          >
            <Layers className="w-3.5 h-3.5" />
            <span>Popup (Super+V)</span>
          </button>
          <button
            onClick={() => setWindowMode('window')}
            className={`px-3 py-1 rounded-md text-xs font-medium flex items-center gap-1.5 transition-all ${
              windowMode === 'window'
                ? 'bg-cv-accent text-cv-on-accent font-semibold shadow-sm'
                : 'text-cv-secondary hover:text-cv-primary'
            }`}
          >
            <Monitor className="w-3.5 h-3.5" />
            <span>Dashboard Window</span>
          </button>
        </div>

        <div className="flex items-center gap-2 text-cv-secondary">
          <button title="Minimize" className="hover:text-cv-primary p-1">
            <Minimize2 className="w-3.5 h-3.5" />
          </button>
          <button title="Maximize" className="hover:text-cv-primary p-1">
            <Maximize2 className="w-3.5 h-3.5" />
          </button>
          <button title="Close" className="hover:text-cv-danger p-1">
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      <main className="flex-1 overflow-hidden relative flex">
        {windowMode === 'popup' ? (
          <div
            onClick={() => setWindowMode('window')}
            className="flex-1 flex flex-col items-center justify-center relative p-6 bg-cv-main"
          >
            <div className="absolute top-4 left-6 text-xs text-cv-secondary">
              <span className="text-cv-accent font-semibold">Simulated Desktop Environment:</span>{' '}
              Global trigger{' '}
              <kbd className="px-1.5 py-0.5 rounded bg-cv-secondary border border-cv text-cv-primary font-mono">
                {settings.popupShortcut}
              </kbd>
            </div>
            <div onClick={(e) => e.stopPropagation()} className="w-[460px] h-[540px]">
              <QuickPopup />
            </div>
          </div>
        ) : (
          dashboardView
        )}
      </main>

      {toast}
    </div>
  );
}

export default App;
