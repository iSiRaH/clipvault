import React, { useState } from 'react';
import { ClipboardItem } from '../../types';
import { ContentTypeIcon } from '../common/ContentTypeIcon';
import { Pin, Trash2, Check, Copy } from 'lucide-react';

interface ClipboardItemCardProps {
  item: ClipboardItem;
  isSelected?: boolean;
  onSelect: () => void;
  onCopy: (item: ClipboardItem) => void;
  onTogglePin: (id: string) => void;
  onDelete: (id: string) => void;
  density?: 'compact' | 'comfortable';
}

export const ClipboardItemCard: React.FC<ClipboardItemCardProps> = ({
  item,
  isSelected = false,
  onSelect,
  onCopy,
  onTogglePin,
  onDelete,
  density = 'compact'
}) => {
  const [justCopied, setJustCopied] = useState(false);

  const handleCopy = (e: React.MouseEvent) => {
    e.stopPropagation();
    onCopy(item);
    setJustCopied(true);
    setTimeout(() => setJustCopied(false), 1200);
  };

  return (
    <div
      onClick={onSelect}
      onDoubleClick={handleCopy}
      className={`group relative rounded-lg border transition-all cursor-pointer flex gap-3 bg-cv-card ${
        density === 'compact' ? 'p-2.5' : 'p-3.5'
      } ${
        isSelected
          ? 'border-cv-accent shadow-md ring-1 ring-cv-accent'
          : 'border-cv hover:border-cv-accent'
      }`}
    >
      {/* Icon Badge */}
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

      {/* Main Content Info */}
      <div className="flex-1 min-w-0 pr-14">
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

        {/* Preview Snippet */}
        {item.type === 'image' ? (
          <div className="mt-1 flex items-center gap-2">
            <img 
              src={item.preview} 
              alt="Thumbnail" 
              className="w-16 h-10 object-cover rounded border border-cv"
            />
            <div className="text-[11px] text-cv-secondary">
              <div>{item.dimensions || 'Image'}</div>
              <div className="text-[10px] text-cv-muted">{item.size || '1.4 MB'}</div>
            </div>
          </div>
        ) : (
          <p className="text-xs text-cv-secondary font-mono leading-relaxed line-clamp-2 break-all">
            {item.preview}
          </p>
        )}
      </div>

      {/* Action Buttons */}
      <div className="absolute right-2 top-2.5 flex items-center gap-1">
        <button
          onClick={(e) => {
            e.stopPropagation();
            onTogglePin(item.id);
          }}
          title={item.isPinned ? 'Unpin' : 'Pin'}
          className={`p-1 rounded transition-colors ${
            item.isPinned
              ? 'text-cv-accent hover:bg-cv-accent-tint'
              : 'text-cv-muted hover:text-cv-primary hover:bg-cv-hover'
          }`}
        >
          <Pin className={`w-3.5 h-3.5 ${item.isPinned ? 'fill-current' : ''}`} />
        </button>

        <button
          onClick={handleCopy}
          title="Copy to clipboard"
          className="p-1 rounded text-cv-muted hover:text-cv-accent hover:bg-cv-accent-tint transition-colors opacity-0 group-hover:opacity-100"
        >
          <Copy className="w-3.5 h-3.5" />
        </button>

        <button
          onClick={(e) => {
            e.stopPropagation();
            onDelete(item.id);
          }}
          title="Delete item"
          className="p-1 rounded text-cv-muted hover:text-cv-danger hover:bg-cv-danger-tint transition-colors opacity-0 group-hover:opacity-100"
        >
          <Trash2 className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Copy Ripple Indicator */}
      {justCopied && (
        <div className="absolute inset-0 bg-[#22C55E]/15 border border-[#22C55E] rounded-lg flex items-center justify-center gap-1.5 backdrop-blur-[1px] animate-in fade-in duration-100">
          <Check className="w-4 h-4 text-cv-success" />
          <span className="text-xs font-semibold text-cv-success">Copied to clipboard</span>
        </div>
      )}
    </div>
  );
};
