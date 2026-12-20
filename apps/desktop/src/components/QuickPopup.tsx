import React, { useState, useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useAppStore } from '../store/useAppStore';
import { openDashboardWindow, hidePopupWindow } from '../api/clipboard';
import { ClipboardItem } from '../types';
import { ClipboardSearch } from './common/ClipboardSearch';
import { ClipboardFilters } from './common/ClipboardFilters';
import { ContentTypeIcon } from './common/ContentTypeIcon';
import { ConfirmationDialog } from './common/ConfirmationDialog';
import { 
  Sparkles, 
  Settings, 
  MoreVertical, 
  Trash2, 
  ExternalLink, 
  Pin, 
  Check,
  X
} from 'lucide-react';

export const QuickPopup: React.FC = () => {
  const {
    items,
    searchQuery,
    setSearchQuery,
    activeFilter,
    setActiveFilter,
    copyItem,
    togglePin,
    deleteItem,
    clearHistory,
    setWindowMode,
    setActiveTab
  } = useAppStore();

  const [selectedIndex, setSelectedIndex] = useState(0);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [showClearConfirm, setShowClearConfirm] = useState(false);

  // Filter items
  const filteredItems = items.filter(item => {
    if (activeFilter === 'pinned' && !item.isPinned) return false;
    if (activeFilter === 'text' && item.type !== 'text' && item.type !== 'code' && item.type !== 'link') return false;
    if (activeFilter === 'image' && item.type !== 'image') return false;
    if (activeFilter === 'files' && item.type !== 'files') return false;

    if (!searchQuery.trim()) return true;
    const q = searchQuery.toLowerCase();
    return (
      item.preview.toLowerCase().includes(q) ||
      (item.title && item.title.toLowerCase().includes(q)) ||
      (item.sourceApp && item.sourceApp.toLowerCase().includes(q))
    );
  });

  // Keyboard navigation: Arrow keys, Enter to copy, Escape to dismiss
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        setSelectedIndex(prev => Math.min(prev + 1, Math.max(0, filteredItems.length - 1)));
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setSelectedIndex(prev => Math.max(prev - 1, 0));
      } else if (e.key === 'Enter' && filteredItems[selectedIndex]) {
        e.preventDefault();
        handleItemClick(filteredItems[selectedIndex]);
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [filteredItems, selectedIndex]);

  const handleItemClick = (item: ClipboardItem) => {
    setCopiedId(item.id);
    copyItem(item);
    setTimeout(() => {
      setCopiedId(null);
    }, 1200);
  };

  const counts = {
    all: items.length,
    text: items.filter(i => i.type === 'text' || i.type === 'code' || i.type === 'link').length,
    image: items.filter(i => i.type === 'image').length,
    files: items.filter(i => i.type === 'files').length,
    pinned: items.filter(i => i.isPinned).length,
  };

  // Group items by Today, Yesterday, Earlier
  const groups = [
    { title: 'Today', list: filteredItems.filter(i => i.dateGroup === 'Today') },
    { title: 'Yesterday', list: filteredItems.filter(i => i.dateGroup === 'Yesterday') },
    { title: 'Earlier', list: filteredItems.filter(i => i.dateGroup === 'Earlier') },
  ].filter(g => g.list.length > 0);

  return (
    <div className="w-full h-full bg-cv-main text-cv-primary flex flex-col rounded-xl border border-cv shadow-2xl overflow-hidden select-none">
      {/* Header */}
      <div
        data-tauri-drag-region
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          if ((e.target as HTMLElement).closest('button')) return;
          try {
            getCurrentWindow().startDragging().catch(() => {});
          } catch {
            // Ignore outside Tauri runtime (browser preview)
          }
        }}
        className="flex items-center justify-between px-3.5 py-2.5 bg-cv-secondary border-b border-cv cursor-grab active:cursor-grabbing"
      >
        <div className="flex items-center gap-2">
          <div className="w-6 h-6 rounded-md bg-cv-accent-tint border border-cv-accent flex items-center justify-center text-cv-accent">
            <Sparkles className="w-3.5 h-3.5" />
          </div>
          <span className="font-semibold text-sm tracking-wide">ClipVault</span>
          <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-cv-inset border border-cv text-cv-secondary">
            Super + V
          </span>
        </div>
        <div className="flex items-center gap-1">
          <button 
            onClick={() => {
              openDashboardWindow('settings').catch(() => {
                setWindowMode('window');
                setActiveTab('settings');
              });
            }}
            title="Settings"
            className="p-1.5 rounded-md hover:bg-cv-hover text-cv-secondary hover:text-cv-primary transition-colors"
          >
            <Settings className="w-4 h-4" />
          </button>
          <button 
            title="Options"
            className="p-1.5 rounded-md hover:bg-cv-hover text-cv-secondary hover:text-cv-primary transition-colors"
          >
            <MoreVertical className="w-4 h-4" />
          </button>
          <button
            onClick={() => {
              hidePopupWindow().catch(() => {
                setWindowMode('window');
              });
            }}
            title="Close"
            aria-label="Close popup"
            className="p-1.5 rounded-md hover:bg-cv-danger-tint text-cv-secondary hover:text-cv-danger transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Search Input Bar & Tabs */}
      <div className="p-3 bg-cv-main space-y-2.5">
        <ClipboardSearch
          value={searchQuery}
          onChange={(q) => {
            setSearchQuery(q);
            setSelectedIndex(0);
          }}
          autoFocus
        />

        <ClipboardFilters
          activeFilter={activeFilter}
          onChange={(f) => {
            setActiveFilter(f);
            setSelectedIndex(0);
          }}
          counts={counts}
        />
      </div>

      {/* Scrollable Grouped Clipboard History */}
      <div className="flex-1 overflow-y-auto px-3 py-1 space-y-3">
        {groups.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-full text-center py-16 text-cv-secondary">
            <div className="w-10 h-10 rounded-full bg-cv-secondary flex items-center justify-center mb-2 text-cv-muted">
              <Sparkles className="w-5 h-5" />
            </div>
            <p className="text-xs font-semibold text-cv-primary">No clipboard items found</p>
            <p className="text-[11px] text-cv-muted mt-0.5">Try a different search query or filter</p>
          </div>
        ) : (
          groups.map(({ title, list }) => (
            <div key={title} className="space-y-1.5">
              <div className="text-[10px] font-semibold text-cv-muted uppercase tracking-wider px-1">
                {title}
              </div>
              {list.map((item) => {
                const globalIndex = filteredItems.findIndex(i => i.id === item.id);
                const isSelected = globalIndex === selectedIndex;
                const isCopied = copiedId === item.id;

                return (
                  <div
                    key={item.id}
                    onClick={() => handleItemClick(item)}
                    onMouseEnter={() => setSelectedIndex(globalIndex)}
                    className={`group relative p-2.5 rounded-lg border transition-all cursor-pointer flex gap-3 bg-cv-card ${
                      isSelected
                        ? 'border-cv-accent shadow-md ring-1 ring-cv-accent'
                        : 'border-cv hover:border-cv-accent'
                    }`}
                  >
                    {/* Content-type icon */}
                    <div className="flex-shrink-0 pt-0.5">
                      <div className={`w-7 h-7 rounded-md flex items-center justify-center border ${
                        item.type === 'image' ? 'bg-purple-500/10 border-purple-500/30' :
                        item.type === 'files' ? 'bg-emerald-500/10 border-emerald-500/30' :
                        item.type === 'code' ? 'bg-cyan-500/10 border-cyan-500/30' :
                        'bg-cv-secondary border-cv'
                      }`}>
                        <ContentTypeIcon type={item.type} size="sm" />
                      </div>
                    </div>

                    {/* Metadata & Preview */}
                    <div className="flex-1 min-w-0 pr-12">
                      <div className="flex items-center gap-1.5 mb-0.5">
                        {item.title && (
                          <span className="text-xs font-semibold text-cv-primary truncate max-w-[200px]">
                            {item.title}
                          </span>
                        )}
                        <span className="text-[10px] text-cv-secondary capitalize font-mono">
                          {item.type}
                        </span>
                        <span className="text-cv-muted text-[10px]">•</span>
                        <span className="text-[10px] text-cv-secondary">
                          {item.relativeTime}
                        </span>
                        {item.sourceApp && (
                          <>
                            <span className="text-cv-muted text-[10px]">•</span>
                            <span className="text-[10px] text-cv-accent font-medium">
                              {item.sourceApp}
                            </span>
                          </>
                        )}
                      </div>

                      {item.type === 'image' ? (
                        <div className="mt-1 flex items-center gap-2">
                          <img
                            src={item.preview}
                            alt="Preview"
                            className="w-14 h-9 object-cover rounded border border-cv"
                          />
                          <div className="text-[11px] text-cv-secondary">
                            <div>{item.dimensions || '1920 × 1080'}</div>
                            <div className="text-[10px] text-cv-muted">{item.size || '1.4 MB'}</div>
                          </div>
                        </div>
                      ) : (
                        <p className="text-xs text-cv-secondary font-mono leading-relaxed line-clamp-2 break-all">
                          {item.preview}
                        </p>
                      )}
                    </div>

                    {/* Action buttons */}
                    <div className="absolute right-2 top-2.5 flex items-center gap-1">
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          togglePin(item.id);
                        }}
                        title={item.isPinned ? "Unpin" : "Pin"}
                        className={`p-1 rounded transition-colors ${
                          item.isPinned
                            ? 'text-cv-accent hover:bg-cv-accent-tint'
                            : 'text-cv-muted hover:text-cv-primary hover:bg-cv-hover'
                        }`}
                      >
                        <Pin className={`w-3.5 h-3.5 ${item.isPinned ? 'fill-current' : ''}`} />
                      </button>

                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          deleteItem(item.id);
                        }}
                        title="Delete"
                        className="p-1 rounded text-cv-muted hover:text-cv-danger hover:bg-cv-danger-tint transition-colors opacity-0 group-hover:opacity-100"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>

                    {/* Feedback copy toast */}
                    {isCopied && (
                      <div className="absolute inset-0 bg-[#22C55E]/15 border border-[#22C55E] rounded-lg flex items-center justify-center gap-1.5 backdrop-blur-[1px] animate-in fade-in duration-100">
                        <Check className="w-4 h-4 text-cv-success" />
                        <span className="text-xs font-semibold text-cv-success">Copied to clipboard</span>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          ))
        )}
      </div>

      {/* Footer */}
      <div className="px-3.5 py-2.5 bg-cv-secondary border-t border-cv flex items-center justify-between text-[11px]">
        <button
          onClick={() => setShowClearConfirm(true)}
          className="flex items-center gap-1 text-cv-secondary hover:text-cv-danger transition-colors"
        >
          <Trash2 className="w-3.5 h-3.5" />
          <span>Clear History</span>
        </button>

        <div className="flex items-center gap-2 text-cv-muted">
          <span className="flex items-center gap-0.5">
            <kbd className="px-1 py-0.5 bg-cv-inset border border-cv rounded text-[9px] font-mono">↑↓</kbd> Navigate
          </span>
          <span className="flex items-center gap-0.5">
            <kbd className="px-1 py-0.5 bg-cv-inset border border-cv rounded text-[9px] font-mono">⏎</kbd> Copy
          </span>
        </div>

        <button
          onClick={() => {
            openDashboardWindow('overview').catch(() => {
              setWindowMode('window');
              setActiveTab('overview');
            });
          }}
          className="flex items-center gap-1 text-cv-accent hover:underline font-medium"
        >
          <span>Open ClipVault</span>
          <ExternalLink className="w-3 h-3" />
        </button>
      </div>

      {/* Clear History Confirmation Dialog */}
      <ConfirmationDialog
        isOpen={showClearConfirm}
        title="Clear Clipboard History"
        description="Are you sure you want to clear your entire clipboard history? Pinned items will be cleared as well."
        confirmLabel="Clear All"
        isDestructive
        onConfirm={() => {
          clearHistory();
          setShowClearConfirm(false);
        }}
        onCancel={() => setShowClearConfirm(false)}
      />
    </div>
  );
};
