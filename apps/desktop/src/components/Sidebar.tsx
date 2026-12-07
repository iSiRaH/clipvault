import React from 'react';
import { useAppStore } from '../store/useAppStore';
import { openPopupWindow } from '../api/clipboard';
import { NavTab } from '../types';
import appIcon from '../assets/icon.png';
import { 
  LayoutDashboard, 
  History, 
  Pin, 
  FileText, 
  Image as ImageIcon, 
  FolderArchive, 
  Settings, 
  ShieldCheck,
  Layers
} from 'lucide-react';

export const Sidebar: React.FC = () => {
  const { items, activeTab, setActiveTab, isBackendConnected, settings, setWindowMode } = useAppStore();

  const counts = {
    all: items.length,
    pinned: items.filter(i => i.isPinned).length,
    text: items.filter(i => i.type === 'text' || i.type === 'code' || i.type === 'link').length,
    images: items.filter(i => i.type === 'image').length,
    files: items.filter(i => i.type === 'files').length,
  };

  const navItems = [
    { id: 'overview' as NavTab, label: 'Overview', icon: LayoutDashboard },
    { id: 'all' as NavTab, label: 'All Items', icon: History, count: counts.all },
    { id: 'pinned' as NavTab, label: 'Pinned', icon: Pin, count: counts.pinned },
    { id: 'text' as NavTab, label: 'Text & Code', icon: FileText, count: counts.text },
    { id: 'images' as NavTab, label: 'Images', icon: ImageIcon, count: counts.images },
    { id: 'files' as NavTab, label: 'Files', icon: FolderArchive, count: counts.files },
  ];

  return (
    <aside className="w-60 bg-cv-secondary border-r border-cv flex flex-col justify-between select-none">
      <div>
        {/* Brand Header */}
        <div className="h-14 flex items-center px-4 gap-2.5 border-b border-cv">
          <div className="w-7 h-7 rounded-lg bg-cv-accent-tint border border-cv-accent flex items-center justify-center text-cv-accent">
            <img className="w-5 h-5 object-contain" src={appIcon} alt="ClipVault" />
          </div>
          <div>
            <div className="font-semibold text-sm tracking-wide text-cv-primary leading-none">ClipVault</div>
            <div className="text-[10px] text-cv-secondary mt-1 flex items-center gap-1.5">
              <span className={`w-1.5 h-1.5 rounded-full ${isBackendConnected ? 'bg-[#22C55E]' : 'bg-cv-accent'}`}></span>
              <span>{isBackendConnected ? 'Listener Live' : 'Daemon Standby'}</span>
            </div>
          </div>
        </div>

        {/* Navigation List */}
        <div className="p-3 space-y-1">
          <div className="text-[10px] uppercase font-semibold text-cv-muted px-2 py-1 tracking-wider">
            Library
          </div>
          {navItems.map((item) => {
            const Icon = item.icon;
            const isActive = activeTab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                className={`w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-xs font-medium transition-all border ${
                  isActive
                    ? 'cv-active'
                    : 'border-transparent text-cv-secondary cv-nav-hover'
                }`}
              >
                <div className="flex items-center gap-2.5">
                  <Icon className={`w-4 h-4 ${isActive ? 'text-cv-accent' : 'text-cv-secondary'}`} />
                  <span>{item.label}</span>
                </div>
                {item.count !== undefined && (
                  <span className={`text-[10px] px-1.5 py-0.5 rounded-md font-mono ${
                    isActive ? 'bg-cv-accent-tint text-cv-accent' : 'bg-cv-inset text-cv-muted'
                  }`}>
                    {item.count}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      {/* Settings & System status */}
      <div className="p-3 border-t border-cv space-y-2">
        <button
          onClick={() => {
            openPopupWindow().catch(() => {
              setWindowMode('popup');
            });
          }}
          className="w-full flex items-center justify-between px-2.5 py-2 rounded-lg text-xs font-medium transition-colors border border-transparent text-cv-secondary cv-nav-hover"
        >
          <div className="flex items-center gap-2.5">
            <Layers className="w-4 h-4 text-cv-secondary" />
            <span>Quick Popup</span>
          </div>
          <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-cv-inset border border-cv text-cv-muted truncate max-w-[84px]">
            {settings.popupShortcut}
          </span>
        </button>

        <button
          onClick={() => setActiveTab('settings')}
          className={`w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-xs font-medium transition-colors border ${
            activeTab === 'settings'
              ? 'cv-active'
              : 'border-transparent text-cv-secondary cv-nav-hover'
          }`}
        >
          <Settings className="w-4 h-4" />
          <span>Settings</span>
        </button>

        <div className="flex items-center justify-between px-2 pt-1 text-[10px] text-cv-muted">
          <span className="flex items-center gap-1">
            <ShieldCheck className="w-3.5 h-3.5 text-cv-success" /> SQLite DB
          </span>
          <span className="font-mono">v0.1.0</span>
        </div>
      </div>
    </aside>
  );
};
