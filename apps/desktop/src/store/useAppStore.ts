import { create } from 'zustand';
import {
  ClipboardItem,
  FilterType,
  SortOrder,
  SettingsState,
  NavTab,
  WindowMode,
} from '../types';
import { listen } from '@tauri-apps/api/event';
import {
  BackendClipboardItem,
  clearUnpinnedItems,
  deleteClipboardItem,
  enforceHistoryLimit,
  listClipboardItems,
  mapCapturedEventToUi,
  pruneOldItems,
  setClipboardItemPinned,
  setDuplicatePolicy,
  setPopupShortcut as registerPopupShortcut,
  writeClipboardItem,
} from '../api/clipboard';

const SETTINGS_STORAGE_KEY = 'clipvault.settings';

const DEFAULT_SETTINGS: SettingsState = {
  autostart: true,
  minimizeToTray: true,
  launchBehavior: 'popup',
  popupShortcut:
    typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent)
      ? 'Control+Shift+V'
      : 'Super+V',
  searchShortcut: 'Super + Shift + V',
  clearShortcut: 'Super + Alt + X',
  maxHistorySize: 1000,
  duplicatePolicy: 'bump',
  retentionDays: 30,
  pauseMonitoring: false,
  sensitiveFilter: true,
  excludedApps: ['1Password', 'Bitwarden', 'KeePassXC', 'GnuPG Pinentry'],
  theme: 'dark',
  density: 'compact',
};

function normalizeShortcut(value: unknown, fallback: string): string {
  if (typeof value !== 'string' || !value.trim()) return fallback;
  return value
    .trim()
    .replace(/\s*\+\s*/g, '+')
    .replace(/^Ctrl\+/i, 'Control+')
    .replace(/^Win\+/i, 'Super+');
}

function loadPersistedSettings(): SettingsState {
  if (typeof window === 'undefined') return DEFAULT_SETTINGS;
  try {
    const raw = window.localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return DEFAULT_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<SettingsState>;
    const theme =
      parsed.theme === 'light' || parsed.theme === 'dark' || parsed.theme === 'system'
        ? parsed.theme
        : DEFAULT_SETTINGS.theme;
    const density =
      parsed.density === 'compact' || parsed.density === 'comfortable'
        ? parsed.density
        : DEFAULT_SETTINGS.density;
    return {
      ...DEFAULT_SETTINGS,
      ...parsed,
      popupShortcut: normalizeShortcut(parsed.popupShortcut, DEFAULT_SETTINGS.popupShortcut),
      theme,
      density,
    };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

function persistSettings(settings: SettingsState) {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Ignore storage failures (private mode/quota)
  }
}

const INITIAL_SETTINGS: SettingsState = loadPersistedSettings();

let backendListenersInitialized = false;

interface AppStore {
  // Navigation & UI State
  windowMode: WindowMode;
  setWindowMode: (mode: WindowMode) => void;
  activeTab: NavTab;
  setActiveTab: (tab: NavTab) => void;
  toastMessage: string | null;
  setToastMessage: (msg: string | null) => void;
  showToast: (msg: string) => void;

  // Search & Filtering
  searchQuery: string;
  setSearchQuery: (query: string) => void;
  activeFilter: FilterType;
  setActiveFilter: (filter: FilterType) => void;
  sortOrder: SortOrder;
  setSortOrder: (order: SortOrder) => void;

  // Clipboard Items
  items: ClipboardItem[];
  selectedItemId: string | null;
  setSelectedItemId: (id: string | null) => void;
  refreshItems: () => Promise<void>;
  copyItem: (item: ClipboardItem) => void;
  togglePin: (id: string) => void;
  deleteItem: (id: string) => void;
  clearHistory: () => void;
  addItem: (item: ClipboardItem) => void;

  // Settings State
  settings: SettingsState;
  updateSettings: (updates: Partial<SettingsState>) => void;
  setPopupShortcut: (shortcut: string, silent?: boolean) => Promise<void>;

  // Backend sync status
  isBackendConnected: boolean;
  initBackendListener: () => void;
}

export const useAppStore = create<AppStore>((set, get) => ({
  windowMode: 'popup',
  setWindowMode: (mode) => set({ windowMode: mode }),
  activeTab: 'overview',
  setActiveTab: (tab) => set({ activeTab: tab }),
  toastMessage: null,
  setToastMessage: (msg) => set({ toastMessage: msg }),
  showToast: (msg) => {
    set({ toastMessage: msg });
    setTimeout(() => {
      if (get().toastMessage === msg) {
        set({ toastMessage: null });
      }
    }, 1500);
  },

  searchQuery: '',
  setSearchQuery: (query) => set({ searchQuery: query }),
  activeFilter: 'all',
  setActiveFilter: (filter) => set({ activeFilter: filter }),
  sortOrder: 'newest',
  setSortOrder: (order) => set({ sortOrder: order }),

  items: [],
  selectedItemId: null,
  setSelectedItemId: (id) => set({ selectedItemId: id }),

  refreshItems: async () => {
    try {
      const items = await listClipboardItems({ limit: get().settings.maxHistorySize });
      set((state) => ({
        items,
        selectedItemId:
          state.selectedItemId && items.some((i) => i.id === state.selectedItemId)
            ? state.selectedItemId
            : items[0]?.id ?? null,
        isBackendConnected: true,
      }));
    } catch {
      // Safe fallback outside Tauri runtime
    }
  },

  copyItem: (item) => {
    const label = item.title || item.preview.slice(0, 24);
    if (get().isBackendConnected) {
      writeClipboardItem(item.id)
        .then(() => {
          get().showToast(`Copied to clipboard: ${label}...`);
        })
        .catch((error) => {
          const message = error instanceof Error ? error.message : String(error);
          get().showToast(`Failed to copy: ${message}`);
        });
      return;
    }

    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      navigator.clipboard.writeText(item.fullContent);
    }
    get().showToast(`Copied to clipboard: ${label}...`);
  },

  togglePin: (id) => {
    const current = get().items.find((item) => item.id === id);
    if (!current) return;
    const nextPinned = !current.isPinned;

    set((state) => ({
      items: state.items.map((item) =>
        item.id === id ? { ...item, isPinned: nextPinned } : item
      ),
    }));

    setClipboardItemPinned(id, nextPinned).catch(() => {
      set((state) => ({
        items: state.items.map((item) =>
          item.id === id ? { ...item, isPinned: current.isPinned } : item
        ),
      }));
      get().showToast('Failed to update pin state');
    });
  },

  deleteItem: (id) => {
    const previousItems = get().items;
    const previousSelected = get().selectedItemId;

    set((state) => {
      const remaining = state.items.filter((item) => item.id !== id);
      const newSelected =
        state.selectedItemId === id ? remaining[0]?.id || null : state.selectedItemId;
      return {
        items: remaining,
        selectedItemId: newSelected,
      };
    });
    get().showToast('Item removed from history');

    deleteClipboardItem(id).catch(() => {
      set({ items: previousItems, selectedItemId: previousSelected });
      get().showToast('Failed to delete item');
    });
  },

  clearHistory: () => {
    const previousItems = get().items;
    const pinnedOnly = previousItems.filter((item) => item.isPinned);

    set({
      items: pinnedOnly,
      selectedItemId: pinnedOnly[0]?.id ?? null,
    });
    get().showToast('Unpinned clipboard history cleared');

    clearUnpinnedItems().catch(() => {
      set({ items: previousItems });
      get().showToast('Failed to clear history');
    });
  },

  addItem: (item) => {
    set((state) => {
      const existsIndex = state.items.findIndex((i) => i.contentHash === item.contentHash);
      if (existsIndex !== -1) {
        if (state.settings.duplicatePolicy === 'bump') {
          const updated = [...state.items];
          const existing = updated.splice(existsIndex, 1)[0];
          return {
            items: [
              {
                ...existing,
                id: item.id,
                timestamp: item.timestamp,
                relativeTime: 'Just now',
                dateGroup: 'Today',
              },
              ...updated,
            ],
          };
        } else if (state.settings.duplicatePolicy === 'ignore') {
          return state;
        }
      }

      return {
        items: [item, ...state.items],
        selectedItemId: state.selectedItemId ?? item.id,
      };
    });
  },

  settings: INITIAL_SETTINGS,
  updateSettings: (updates) => {
    set((state) => ({
      settings: { ...state.settings, ...updates },
    }));
    persistSettings(get().settings);

    if (updates.duplicatePolicy) {
      setDuplicatePolicy(updates.duplicatePolicy).catch(() => {});
    }
    if (updates.maxHistorySize !== undefined) {
      enforceHistoryLimit(updates.maxHistorySize)
        .then(() => get().refreshItems())
        .catch(() => {});
    }
    if (updates.retentionDays !== undefined) {
      pruneOldItems(updates.retentionDays)
        .then(() => get().refreshItems())
        .catch(() => {});
    }

    get().showToast('Settings saved');
  },

  setPopupShortcut: async (shortcut, silent = false) => {
    const registeredShortcut = await registerPopupShortcut(shortcut);
    set((state) => ({
      settings: { ...state.settings, popupShortcut: registeredShortcut },
    }));
    persistSettings(get().settings);
    if (!silent) get().showToast('Shortcut saved');
  },

  isBackendConnected: false,
  initBackendListener: () => {
    if (backendListenersInitialized) return;
    backendListenersInitialized = true;

    get().refreshItems();
    setDuplicatePolicy(get().settings.duplicatePolicy).catch(() => {});

    try {
      listen<BackendClipboardItem>('clipboard://item', (event) => {
        set({ isBackendConnected: true });
        if (!event.payload) return;
        const newItem = mapCapturedEventToUi(event.payload);
        get().addItem(newItem);
      }).catch(() => {
        // Fallback in web/preview mode
      });

      listen<string>('clipboard://error', (event) => {
        if (event.payload) {
          get().showToast(`Clipboard error: ${event.payload}`);
        }
      }).catch(() => {});

      listen('clipboard://changed', () => {
        get().refreshItems();
      }).catch(() => {});

      listen<NavTab>('app://navigate', (event) => {
        if (event.payload) {
          get().setActiveTab(event.payload);
        }
      }).catch(() => {});
    } catch {
      // Safe fallback outside Tauri runtime
    }
  },
}));
