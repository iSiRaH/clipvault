import React, { useEffect, useState } from 'react';
import { useAppStore } from '../store/useAppStore';
import { ConfirmationDialog } from './common/ConfirmationDialog';
import { 
  Sliders, 
  Keyboard, 
  Database, 
  Shield, 
  Palette, 
  Info, 
  HardDrive, 
  FolderOpen
} from 'lucide-react';

export const SettingsView: React.FC = () => {
  const { settings, updateSettings, setPopupShortcut, clearHistory } = useAppStore();
  const [activeSection, setActiveSection] = useState<'general' | 'shortcuts' | 'clipboard' | 'privacy' | 'storage' | 'appearance' | 'about'>('general');
  const [showPurgeConfirm, setShowPurgeConfirm] = useState(false);
  const [shortcutDraft, setShortcutDraft] = useState(settings.popupShortcut);
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [isSavingShortcut, setIsSavingShortcut] = useState(false);

  useEffect(() => {
    setShortcutDraft(settings.popupShortcut);
  }, [settings.popupShortcut]);

  const recordShortcut = (event: React.KeyboardEvent<HTMLInputElement>) => {
    event.preventDefault();
    const key = event.key;
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(key)) return;

    const modifiers = [
      event.ctrlKey && 'Control',
      event.altKey && 'Alt',
      event.shiftKey && 'Shift',
      event.metaKey && 'Super',
    ].filter(Boolean);
    if (modifiers.length === 0) {
      setShortcutError('Include Control, Alt, Shift, or Super in the shortcut.');
      return;
    }

    const normalizedKey = key.length === 1 ? key.toUpperCase() : key;
    setShortcutDraft([...modifiers, normalizedKey].join('+'));
    setShortcutError(null);
  };

  const saveShortcut = async () => {
    setIsSavingShortcut(true);
    setShortcutError(null);
    try {
      await setPopupShortcut(shortcutDraft);
    } catch (error) {
      setShortcutError(error instanceof Error ? error.message : 'Could not register that shortcut.');
    } finally {
      setIsSavingShortcut(false);
    }
  };

  return (
    <div className="flex-1 flex overflow-hidden bg-cv-main select-none">
      {/* Category Subnav */}
      <div className="w-56 border-r border-cv p-3 space-y-1">
        <div className="text-[10px] uppercase font-semibold text-cv-muted px-2 py-1 tracking-wider">
          Settings
        </div>
        {[
          { id: 'general', label: 'General', icon: Sliders },
          { id: 'shortcuts', label: 'Keyboard Shortcuts', icon: Keyboard },
          { id: 'clipboard', label: 'Clipboard Engine', icon: Database },
          { id: 'privacy', label: 'Privacy & Security', icon: Shield },
          { id: 'storage', label: 'Storage & Database', icon: HardDrive },
          { id: 'appearance', label: 'Appearance', icon: Palette },
          { id: 'about', label: 'About ClipVault', icon: Info },
        ].map((sec) => {
          const Icon = sec.icon;
          const isActive = activeSection === sec.id;
          return (
            <button
              key={sec.id}
              onClick={() => setActiveSection(sec.id as any)}
              className={`w-full flex items-center gap-2.5 px-3 py-2 rounded-lg text-xs font-medium transition-all border ${
                isActive
                  ? 'cv-active'
                  : 'border-transparent text-cv-secondary cv-nav-hover'
              }`}
            >
              <Icon className="w-4 h-4" />
              <span>{sec.label}</span>
            </button>
          );
        })}
      </div>

      {/* Main Settings Body */}
      <div className="flex-1 overflow-y-auto p-6 max-w-2xl space-y-6">
        {/* GENERAL SECTION */}
        {activeSection === 'general' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">General Settings</h2>
              <p className="text-xs text-cv-secondary">Desktop integration, system tray, and startup preferences.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 divide-y divide-[var(--cv-border)]">
              <div className="flex items-center justify-between pb-3">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Start on system login</div>
                  <div className="text-[11px] text-cv-secondary">Automatically launch ClipVault daemon on desktop session start</div>
                </div>
                <input 
                  type="checkbox" 
                  checked={settings.autostart} 
                  onChange={(e) => updateSettings({ autostart: e.target.checked })}
                  className="accent-[var(--cv-accent)] w-4 h-4 rounded cursor-pointer" 
                />
              </div>

              <div className="flex items-center justify-between py-3">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Minimize to System Tray</div>
                  <div className="text-[11px] text-cv-secondary">Closing the main window keeps background monitoring active</div>
                </div>
                <input 
                  type="checkbox" 
                  checked={settings.minimizeToTray} 
                  onChange={(e) => updateSettings({ minimizeToTray: e.target.checked })}
                  className="accent-[var(--cv-accent)] w-4 h-4 rounded cursor-pointer" 
                />
              </div>

              <div className="flex items-center justify-between pt-3">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Launch Behavior</div>
                  <div className="text-[11px] text-cv-secondary">Default window displayed when summoned</div>
                </div>
                <select 
                  value={settings.launchBehavior}
                  onChange={(e) => updateSettings({ launchBehavior: e.target.value as any })}
                  className="bg-cv-inset border border-cv rounded-lg px-2.5 py-1 text-xs text-cv-primary focus:outline-none focus:border-cv-accent"
                >
                  <option value="popup">Quick Floating Popup</option>
                  <option value="window">Full Application Window</option>
                  <option value="tray">Silent in System Tray</option>
                </select>
              </div>
            </div>
          </div>
        )}

        {/* KEYBOARD SHORTCUTS */}
        {activeSection === 'shortcuts' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">Keyboard Shortcuts</h2>
              <p className="text-xs text-cv-secondary">Choose the global shortcut that opens your clipboard popup.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-3">
              <div className="space-y-3">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Open Quick Clipboard Popup</div>
                  <div className="text-[11px] text-cv-secondary">Summons the floating history search list</div>
                </div>
                <div className="flex items-center gap-2">
                  <input
                    value={shortcutDraft}
                    onChange={(event) => {
                      setShortcutDraft(event.target.value);
                      setShortcutError(null);
                    }}
                    onKeyDown={recordShortcut}
                    aria-label="Quick popup shortcut"
                    spellCheck={false}
                    className="min-w-0 flex-1 bg-cv-inset border border-cv-accent rounded-lg px-2.5 py-2 text-xs text-cv-primary font-mono focus:outline-none"
                  />
                  <button
                    onClick={saveShortcut}
                    disabled={isSavingShortcut || shortcutDraft === settings.popupShortcut}
                    className="px-3 py-2 rounded-lg bg-cv-accent text-xs font-semibold text-white disabled:opacity-50"
                  >
                    {isSavingShortcut ? 'Saving…' : 'Save'}
                  </button>
                </div>
                <p className="text-[10px] text-cv-muted">Click the field and press a combination, or enter one such as <span className="font-mono">Control+Shift+V</span>. On Fedora and other Wayland desktops, restart ClipVault after saving for the new shortcut to take effect. On Windows, avoid <span className="font-mono">Super+V</span> because it is used by Clipboard History.</p>
                {shortcutError && <p className="text-[11px] text-red-400">{shortcutError}</p>}
              </div>
            </div>
          </div>
        )}

        {/* CLIPBOARD ENGINE */}
        {activeSection === 'clipboard' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">Clipboard Engine & Storage</h2>
              <p className="text-xs text-cv-secondary">Retention limits, deduplication policies, and automated cleanup schedules.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-4">
              <div>
                <div className="flex items-center justify-between mb-1">
                  <span className="text-xs font-semibold text-cv-primary">Maximum History Size</span>
                  <span className="text-xs font-mono text-cv-accent">{settings.maxHistorySize} items</span>
                </div>
                <input
                  type="range"
                  min="100"
                  max="5000"
                  step="100"
                  value={settings.maxHistorySize}
                  onChange={(e) => updateSettings({ maxHistorySize: Number(e.target.value) })}
                  className="w-full accent-[var(--cv-accent)] cursor-pointer"
                />
                <span className="text-[10px] text-cv-muted">Older unpinned items are automatically recycled when limit is reached.</span>
              </div>

              <div className="pt-3 border-t border-cv flex items-center justify-between">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Duplicate Item Handling</div>
                  <div className="text-[11px] text-cv-secondary">Deduplication strategy for identical content hashes</div>
                </div>
                <select 
                  value={settings.duplicatePolicy} 
                  onChange={(e) => updateSettings({ duplicatePolicy: e.target.value as any })}
                  className="bg-cv-inset border border-cv rounded-lg px-2.5 py-1 text-xs text-cv-primary focus:outline-none"
                >
                  <option value="bump">Update timestamp & bump to top</option>
                  <option value="ignore">Ignore duplicate copies</option>
                  <option value="allow">Store duplicate as new item</option>
                </select>
              </div>

              <div className="pt-3 border-t border-cv flex items-center justify-between">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Automatic Retention Period</div>
                  <div className="text-[11px] text-cv-secondary">Purge items older than configured days</div>
                </div>
                <select 
                  value={settings.retentionDays} 
                  onChange={(e) => updateSettings({ retentionDays: Number(e.target.value) })}
                  className="bg-cv-inset border border-cv rounded-lg px-2.5 py-1 text-xs text-cv-primary focus:outline-none"
                >
                  <option value={7}>7 Days</option>
                  <option value={30}>30 Days (Recommended)</option>
                  <option value={90}>90 Days</option>
                  <option value={0}>Keep Indefinitely</option>
                </select>
              </div>
            </div>
          </div>
        )}

        {/* PRIVACY SECTION */}
        {activeSection === 'privacy' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">Privacy & Security</h2>
              <p className="text-xs text-cv-secondary">Exclude sensitive applications, password managers, and pause tracking.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-4">
              <div className="flex items-center justify-between pb-3 border-b border-cv">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Pause Clipboard Monitoring</div>
                  <div className="text-[11px] text-cv-secondary">Temporarily disable clipboard interception (incognito mode)</div>
                </div>
                <button
                  onClick={() => updateSettings({ pauseMonitoring: !settings.pauseMonitoring })}
                  className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors ${
                    settings.pauseMonitoring 
                      ? 'bg-[#EF4444] text-white' 
                      : 'bg-cv-secondary border border-cv text-cv-secondary hover:text-cv-primary'
                  }`}
                >
                  {settings.pauseMonitoring ? 'Monitoring Paused' : 'Monitoring Active'}
                </button>
              </div>

              <div>
                <div className="text-xs font-semibold text-cv-primary mb-1">Excluded Applications</div>
                <div className="text-[11px] text-cv-secondary mb-2">Clips copied in these window instances are never recorded:</div>
                <div className="flex flex-wrap gap-1.5">
                  {settings.excludedApps.map(app => (
                    <span key={app} className="px-2 py-0.5 rounded bg-cv-inset border border-cv text-xs text-cv-accent flex items-center gap-1">
                      {app}
                    </span>
                  ))}
                  <button className="px-2 py-0.5 rounded bg-cv-secondary border border-cv text-xs text-cv-secondary hover:text-cv-primary">
                    + Add Application
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* STORAGE & DATA */}
        {activeSection === 'storage' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">Storage & Database</h2>
              <p className="text-xs text-cv-secondary">Inspect local SQLite cache, disk consumption, and history resets.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">SQLite Database Location</div>
                  <div className="text-[11px] font-mono text-cv-secondary">~/.local/share/clipvault/history.sqlite</div>
                </div>
                <button className="px-2.5 py-1 rounded bg-cv-inset border border-cv text-xs text-cv-secondary hover:text-cv-primary flex items-center gap-1.5">
                  <FolderOpen className="w-3.5 h-3.5" />
                  <span>Reveal in Files</span>
                </button>
              </div>

              <div className="pt-3 border-t border-cv flex items-center justify-between">
                <div>
                  <div className="text-xs font-semibold text-cv-danger">Danger Zone: Clear All Data</div>
                  <div className="text-[11px] text-cv-secondary">Irreversibly delete all recorded clipboard history and cache</div>
                </div>
                <button 
                  onClick={() => setShowPurgeConfirm(true)}
                  className="px-3 py-1.5 rounded-lg bg-cv-danger-tint border border-cv-danger text-cv-danger text-xs font-semibold hover:bg-[#EF4444] hover:text-white transition-colors"
                >
                  Purge Vault
                </button>
              </div>
            </div>
          </div>
        )}

        {/* APPEARANCE */}
        {activeSection === 'appearance' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">Appearance & Density</h2>
              <p className="text-xs text-cv-secondary">Visual themes and list display density.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-4">
              <div>
                <div className="text-xs font-semibold text-cv-primary mb-2">Theme Mode</div>
                <div className="grid grid-cols-3 gap-3">
                  {[
                    { id: 'dark', label: 'Dark Mode (Default)' },
                    { id: 'light', label: 'Light Mode' },
                    { id: 'system', label: 'Follow System' }
                  ].map((t) => (
                    <button
                      key={t.id}
                      onClick={() => updateSettings({ theme: t.id as any })}
                      className={`p-3 rounded-lg border text-xs font-medium text-left transition-all ${
                        settings.theme === t.id
                          ? 'border-cv-accent bg-cv-accent-tint text-cv-accent'
                          : 'border-cv bg-cv-inset text-cv-secondary hover:text-cv-primary'
                      }`}
                    >
                      {t.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="pt-3 border-t border-cv flex items-center justify-between">
                <div>
                  <div className="text-xs font-semibold text-cv-primary">Layout Density</div>
                  <div className="text-[11px] text-cv-secondary">Adjust padding for clipboard list items</div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => updateSettings({ density: 'compact' })}
                    className={`px-3 py-1 rounded text-xs font-medium border ${
                      settings.density === 'compact'
                        ? 'border-cv-accent text-cv-accent bg-cv-accent-tint'
                        : 'border-cv text-cv-secondary'
                    }`}
                  >
                    Compact
                  </button>
                  <button
                    onClick={() => updateSettings({ density: 'comfortable' })}
                    className={`px-3 py-1 rounded text-xs font-medium border ${
                      settings.density === 'comfortable'
                        ? 'border-cv-accent text-cv-accent bg-cv-accent-tint'
                        : 'border-cv text-cv-secondary'
                    }`}
                  >
                    Comfortable
                  </button>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* ABOUT */}
        {activeSection === 'about' && (
          <div className="space-y-4">
            <div>
              <h2 className="text-base font-bold text-cv-primary">About ClipVault</h2>
              <p className="text-xs text-cv-secondary">Open-source, cross-platform clipboard manager.</p>
            </div>

            <div className="bg-cv-card border border-cv rounded-xl p-4 space-y-2 text-xs">
              <div className="flex justify-between py-1 border-b border-cv">
                <span className="text-cv-secondary">Application Version</span>
                <span className="font-mono text-cv-primary">0.1.0 (release)</span>
              </div>
              <div className="flex justify-between py-1 border-b border-cv">
                <span className="text-cv-secondary">Backend Architecture</span>
                <span className="font-mono text-cv-primary">Rust 2024 + Tauri v2 (Wayland/X11)</span>
              </div>
              <div className="flex justify-between py-1 border-b border-cv">
                <span className="text-cv-secondary">Frontend Architecture</span>
                <span className="font-mono text-cv-primary">React 19 + TypeScript + Zustand</span>
              </div>
              <div className="flex justify-between py-1">
                <span className="text-cv-secondary">License</span>
                <span className="text-cv-accent">MIT License</span>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Purge Vault Confirmation Dialog */}
      <ConfirmationDialog
        isOpen={showPurgeConfirm}
        title="Purge Entire Vault"
        description="This will irreversibly delete all recorded clipboard history and cache from the SQLite database. Are you sure?"
        confirmLabel="Purge Everything"
        isDestructive
        onConfirm={() => {
          clearHistory();
          setShowPurgeConfirm(false);
        }}
        onCancel={() => setShowPurgeConfirm(false)}
      />
    </div>
  );
};
