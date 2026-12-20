import { invoke } from '@tauri-apps/api/core';
import { ClipboardItem, ContentType, DateGroup, SettingsState } from '../types';

export type BackendClipboardContent =
  | { type: 'Text'; data: string }
  | { type: 'Html'; data: string }
  | {
      type: 'Image';
      data: {
        mime_type: string;
        data: number[];
        width: number | null;
        height: number | null;
      };
    }
  | { type: 'Files'; data: string[] };

export interface BackendClipboardItem {
  id: string;
  content: BackendClipboardContent;
  content_hash: string;
  content_type: string;
  created_at: string;
  updated_at: string;
  is_pinned: boolean;
  source_app: string | null;
}

export interface StoredItem {
  item: BackendClipboardItem;
  title: string | null;
  preview: string;
  byte_size: number;
  char_count: number | null;
  file_count: number | null;
  copy_count: number;
  tags: string[];
}

export interface ListItemsFilter {
  contentType?: string;
  pinnedOnly?: boolean;
  tag?: string;
  limit?: number;
  offset?: number;
}

function classifyTextType(text: string): ContentType {
  const trimmed = text.trim();
  if (/^https?:\/\/\S+$/i.test(trimmed)) {
    return 'link';
  }
  if (
    trimmed.includes('{') ||
    trimmed.includes('fn ') ||
    trimmed.includes('const ') ||
    trimmed.includes('import ') ||
    trimmed.includes('SELECT ')
  ) {
    return 'code';
  }
  return 'text';
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatRelativeTime(isoTimestamp: string): { relativeTime: string; dateGroup: DateGroup } {
  const date = new Date(isoTimestamp);
  if (Number.isNaN(date.getTime())) {
    return { relativeTime: 'Just now', dateGroup: 'Today' };
  }

  const now = new Date();
  const diffMs = Math.max(0, now.getTime() - date.getTime());
  const diffMins = Math.floor(diffMs / 60_000);
  const diffHours = Math.floor(diffMs / 3_600_000);

  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfYesterday = startOfToday - 86_400_000;
  const itemTime = date.getTime();

  let dateGroup: DateGroup = 'Earlier';
  if (itemTime >= startOfToday) {
    dateGroup = 'Today';
  } else if (itemTime >= startOfYesterday) {
    dateGroup = 'Yesterday';
  }

  let relativeTime: string;
  if (diffMins < 1) {
    relativeTime = 'Just now';
  } else if (diffMins < 60) {
    relativeTime = `${diffMins}m ago`;
  } else if (diffHours < 24 && dateGroup === 'Today') {
    relativeTime = `${diffHours}h ago`;
  } else if (dateGroup === 'Yesterday') {
    relativeTime = 'Yesterday';
  } else {
    const diffDays = Math.max(2, Math.floor(diffMs / 86_400_000));
    relativeTime = `${diffDays} days ago`;
  }

  return { relativeTime, dateGroup };
}

function bytesToDataUrl(mimeType: string, bytes: number[]): string {
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.slice(i, i + chunkSize));
  }
  return `data:${mimeType};base64,${btoa(binary)}`;
}

function extractContentFields(
  content: BackendClipboardContent,
  storedMeta?: { preview?: string; byteSize?: number; charCount?: number | null; fileCount?: number | null }
): {
  type: ContentType;
  preview: string;
  fullContent: string;
  size?: string;
  dimensions?: string;
  fileCount?: number;
  charCount?: number;
} {
  switch (content.type) {
    case 'Text':
    case 'Html': {
      const text = content.data;
      return {
        type: classifyTextType(text),
        preview: storedMeta?.preview ?? text.slice(0, 240),
        fullContent: text,
        charCount: storedMeta?.charCount ?? text.length,
        size: storedMeta?.byteSize !== undefined ? formatBytes(storedMeta.byteSize) : undefined,
      };
    }
    case 'Image': {
      const { mime_type, data, width, height } = content.data;
      const dataUrl = bytesToDataUrl(mime_type, data);
      return {
        type: 'image',
        preview: dataUrl,
        fullContent: dataUrl,
        size: formatBytes(storedMeta?.byteSize ?? data.length),
        dimensions: width && height ? `${width} × ${height}` : undefined,
      };
    }
    case 'Files': {
      const paths = content.data;
      const joined = paths.join('\n');
      return {
        type: 'files',
        preview: storedMeta?.preview ?? joined.slice(0, 240),
        fullContent: joined,
        fileCount: storedMeta?.fileCount ?? paths.length,
        size: storedMeta?.byteSize !== undefined ? formatBytes(storedMeta.byteSize) : undefined,
      };
    }
  }
}

export function mapStoredItemToUi(stored: StoredItem): ClipboardItem {
  const timestamp = stored.item.updated_at || stored.item.created_at;
  const { relativeTime, dateGroup } = formatRelativeTime(timestamp);
  const fields = extractContentFields(stored.item.content, {
    preview: stored.preview,
    byteSize: stored.byte_size,
    charCount: stored.char_count,
    fileCount: stored.file_count,
  });

  return {
    id: stored.item.id,
    title: stored.title ?? undefined,
    contentHash: stored.item.content_hash,
    timestamp,
    relativeTime,
    isPinned: stored.item.is_pinned,
    sourceApp: stored.item.source_app ?? undefined,
    tags: stored.tags.length > 0 ? stored.tags : undefined,
    dateGroup,
    ...fields,
  };
}

export function mapCapturedEventToUi(raw: BackendClipboardItem): ClipboardItem {
  const timestamp = raw.updated_at || raw.created_at || new Date().toISOString();
  const { relativeTime, dateGroup } = formatRelativeTime(timestamp);
  const fields = extractContentFields(raw.content);

  return {
    id: raw.id,
    contentHash: raw.content_hash,
    timestamp,
    relativeTime,
    isPinned: raw.is_pinned,
    sourceApp: raw.source_app ?? undefined,
    dateGroup,
    ...fields,
  };
}

export async function listClipboardItems(filter?: ListItemsFilter): Promise<ClipboardItem[]> {
  const rows = await invoke<StoredItem[]>('list_clipboard_items', { filter: filter ?? null });
  return rows.map(mapStoredItemToUi);
}

export async function searchClipboardItems(query: string, limit = 50): Promise<ClipboardItem[]> {
  const rows = await invoke<StoredItem[]>('search_clipboard_items', { query, limit });
  return rows.map(mapStoredItemToUi);
}

export async function setClipboardItemPinned(id: string, pinned: boolean): Promise<boolean> {
  return invoke<boolean>('set_clipboard_item_pinned', { id, pinned });
}

export async function setClipboardItemTitle(id: string, title: string | null): Promise<boolean> {
  return invoke<boolean>('set_clipboard_item_title', { id, title });
}

export async function deleteClipboardItem(id: string): Promise<boolean> {
  return invoke<boolean>('delete_clipboard_item', { id });
}

export async function clearUnpinnedItems(): Promise<number> {
  return invoke<number>('clear_unpinned_items');
}

export async function addClipboardItemTag(id: string, tag: string): Promise<void> {
  return invoke<void>('add_clipboard_item_tag', { id, tag });
}

export async function removeClipboardItemTag(id: string, tag: string): Promise<boolean> {
  return invoke<boolean>('remove_clipboard_item_tag', { id, tag });
}

export async function enforceHistoryLimit(maxItems: number): Promise<number> {
  return invoke<number>('enforce_history_limit', { maxItems });
}

export async function pruneOldItems(maxAgeDays: number): Promise<number> {
  return invoke<number>('prune_old_items', { maxAgeDays });
}

export async function setDuplicatePolicy(
  policy: SettingsState['duplicatePolicy']
): Promise<void> {
  return invoke<void>('set_duplicate_policy', { policy });
}

export async function openDashboardWindow(tab?: string): Promise<void> {
  return invoke<void>('open_dashboard_window', { tab: tab ?? null });
}

export async function openPopupWindow(): Promise<void> {
  return invoke<void>('open_popup_window');
}

export async function hidePopupWindow(): Promise<void> {
  return invoke<void>('hide_popup_window');
}

export async function writeClipboardItem(id: string): Promise<void> {
  return invoke<void>('write_clipboard_item', { id });
}

export async function setPopupShortcut(shortcut: string): Promise<string> {
  return invoke<string>('set_popup_shortcut', { shortcut });
}

export interface DashboardStats {
  /** Total clipboard items in the database. */
  total_count: number;
  /** Number of pinned items. */
  pinned_count: number;
  /** Total raw byte size of all stored payloads. */
  total_bytes: number;
  /**
   * Per-day copy counts for the last 7 days, oldest first.
   * Index 0 = 6 days ago, index 6 = today.
   */
  daily_counts: number[];
}

export async function getDashboardStats(): Promise<DashboardStats> {
  return invoke<DashboardStats>('get_dashboard_stats');
}

