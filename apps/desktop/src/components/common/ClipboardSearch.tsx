import React from 'react';
import { Search, X } from 'lucide-react';

interface ClipboardSearchProps {
  value: string;
  onChange: (val: string) => void;
  placeholder?: string;
  autoFocus?: boolean;
  className?: string;
}

export const ClipboardSearch: React.FC<ClipboardSearchProps> = ({
  value,
  onChange,
  placeholder = 'Search clipboard history...',
  autoFocus = false,
  className = ''
}) => {
  return (
    <div className={`relative flex items-center ${className}`}>
      <Search className="w-4 h-4 absolute left-3 text-cv-secondary pointer-events-none" />
      <input
        type="text"
        autoFocus={autoFocus}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        className="w-full bg-cv-secondary border border-cv rounded-lg pl-9 pr-8 py-1.5 text-xs text-cv-primary placeholder:text-cv-muted focus:outline-none focus:border-cv-accent transition-colors"
      />
      {value && (
        <button
          onClick={() => onChange('')}
          className="absolute right-2.5 p-0.5 text-cv-secondary hover:text-cv-primary rounded"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      )}
    </div>
  );
};
