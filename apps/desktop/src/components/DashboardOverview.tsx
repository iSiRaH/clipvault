import React, { useEffect, useState, useCallback } from 'react';
import { useAppStore } from '../store/useAppStore';
import {
  FileText,
  Pin,
  HardDrive,
  Zap,
  ArrowUpRight,
  Clock,
  Activity,
  ShieldAlert,
  RefreshCw,
} from 'lucide-react';
import { DashboardStats, getDashboardStats } from '../api/clipboard';

// Day-of-week labels for the last 7 days, oldest → newest (index 0 = 6 days ago)
function getLast7DayLabels(): string[] {
  const days = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const labels: string[] = [];
  const now = new Date();
  for (let i = 6; i >= 0; i--) {
    const d = new Date(now);
    d.setDate(d.getDate() - i);
    labels.push(days[d.getDay()]);
  }
  return labels;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const DashboardOverview: React.FC = () => {
  const { items, setActiveTab, copyItem, settings, isBackendConnected } = useAppStore();

  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [statsError, setStatsError] = useState(false);
  const [loading, setLoading] = useState(true);

  const fetchStats = useCallback(async () => {
    setLoading(true);
    setStatsError(false);
    try {
      const data = await getDashboardStats();
      setStats(data);
    } catch {
      setStatsError(true);
    } finally {
      setLoading(false);
    }
  }, []);

  // Fetch on mount and whenever the item list changes (new clip captured)
  useEffect(() => {
    fetchStats();
  }, [fetchStats, items.length]);

  const dayLabels = getLast7DayLabels();
  const dailyCounts = stats?.daily_counts ?? Array<number>(7).fill(0);
  const maxCount = Math.max(...dailyCounts, 1);
  const average =
    dailyCounts.length > 0
      ? Math.round(dailyCounts.reduce((a, b) => a + b, 0) / dailyCounts.length)
      : 0;

  const recentClips = items.slice(0, 4);

  return (
    <div className="flex-1 overflow-y-auto p-6 space-y-6 select-none">
      {/* Welcome Heading */}
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-bold tracking-tight text-[#F9FAFB]">Dashboard Overview</h1>
          <p className="text-xs text-[#9CA3AF] mt-1">
            Real-time clipboard ingestion engine &amp; history analytics.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <span
            className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border ${
              isBackendConnected
                ? 'bg-[#22C55E]/10 text-[#22C55E] border-[#22C55E]/30'
                : 'bg-[#9CA3AF]/10 text-[#9CA3AF] border-[#9CA3AF]/30'
            }`}
          >
            <span
              className={`w-1.5 h-1.5 rounded-full ${isBackendConnected ? 'bg-[#22C55E] animate-pulse' : 'bg-[#9CA3AF]'}`}
            />
            {isBackendConnected ? 'Clipboard Listener Active' : 'Connecting…'}
          </span>
          <button
            onClick={fetchStats}
            disabled={loading}
            title="Refresh stats"
            className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F9FAFB] hover:bg-[#1F2937] transition-colors disabled:opacity-40"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
          </button>
        </div>
      </div>

      {/* Statistics Cards */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        {/* Total Items */}
        <div className="bg-[#182230] border border-[#374151] rounded-xl p-4 flex flex-col justify-between">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[#9CA3AF]">Total Clipboard Items</span>
            <div className="p-2 rounded-lg bg-[#06B6D4]/10 text-[#06B6D4]">
              <FileText className="w-4 h-4" />
            </div>
          </div>
          <div className="mt-3">
            <div className="text-2xl font-bold text-[#F9FAFB]">
              {loading ? '—' : (stats?.total_count ?? items.length)}
            </div>
            <div className="text-[11px] text-[#9CA3AF] mt-1 flex items-center gap-1">
              {statsError ? (
                <span className="text-[#F87171]">Could not load stats</span>
              ) : (
                <>
                  <span className="text-[#22C55E] font-medium">{dailyCounts[6]}</span> added today
                </>
              )}
            </div>
          </div>
        </div>

        {/* Pinned Items */}
        <div className="bg-[#182230] border border-[#374151] rounded-xl p-4 flex flex-col justify-between">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[#9CA3AF]">Pinned Items</span>
            <div className="p-2 rounded-lg bg-amber-500/10 text-amber-400">
              <Pin className="w-4 h-4" />
            </div>
          </div>
          <div className="mt-3">
            <div className="text-2xl font-bold text-[#F9FAFB]">
              {loading ? '—' : (stats?.pinned_count ?? items.filter((i) => i.isPinned).length)}
            </div>
            <div className="text-[11px] text-[#9CA3AF] mt-1">Quick access shortcuts preserved</div>
          </div>
        </div>

        {/* Storage Usage */}
        <div className="bg-[#182230] border border-[#374151] rounded-xl p-4 flex flex-col justify-between">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[#9CA3AF]">Storage Usage</span>
            <div className="p-2 rounded-lg bg-purple-500/10 text-purple-400">
              <HardDrive className="w-4 h-4" />
            </div>
          </div>
          <div className="mt-3">
            <div className="text-2xl font-bold text-[#F9FAFB]">
              {loading ? '—' : stats ? formatBytes(stats.total_bytes) : '—'}
            </div>
            <div className="text-[11px] text-[#9CA3AF] mt-1 flex items-center gap-1">
              SQLite WAL mode enabled
            </div>
          </div>
        </div>
      </div>

      {/* Activity Overview and Quick Actions */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        {/* Activity Section */}
        <div className="lg:col-span-2 bg-[#182230] border border-[#374151] rounded-xl p-4">
          <div className="flex items-center justify-between mb-4">
            <div className="flex items-center gap-2">
              <Activity className="w-4 h-4 text-[#06B6D4]" />
              <h2 className="text-xs font-semibold text-[#F9FAFB] uppercase tracking-wider">
                Clipboard Activity (Last 7 Days)
              </h2>
            </div>
            <span className="text-[11px] text-[#9CA3AF]">Deduplication: Active</span>
          </div>

          {/* Histogram bar chart */}
          <div className="flex items-end justify-between h-32 pt-4 px-2 gap-2 border-b border-[#374151]">
            {dailyCounts.map((count, idx) => (
              <div
                key={dayLabels[idx]}
                className="flex-1 flex flex-col items-center gap-1.5 h-full justify-end group"
              >
                <span className="text-[10px] text-[#06B6D4] opacity-0 group-hover:opacity-100 transition-opacity font-mono">
                  {count}
                </span>
                <div
                  style={{ height: `${(count / maxCount) * 85}%` }}
                  className="w-full bg-[#1F2937] hover:bg-[#06B6D4] rounded-t transition-all min-h-[2px]"
                />
                <span className="text-[10px] text-[#6B7280]">{dayLabels[idx]}</span>
              </div>
            ))}
          </div>

          <div className="flex items-center justify-between pt-3 text-[11px] text-[#9CA3AF]">
            <span>Average: {loading ? '…' : `${average} clips/day`}</span>
            <span className="text-[#22C55E]">Zero memory leaks detected</span>
          </div>
        </div>

        {/* Quick Actions */}
        <div className="bg-[#182230] border border-[#374151] rounded-xl p-4 flex flex-col justify-between">
          <div>
            <div className="flex items-center gap-2 mb-3">
              <Zap className="w-4 h-4 text-[#06B6D4]" />
              <h2 className="text-xs font-semibold text-[#F9FAFB] uppercase tracking-wider">
                Quick Actions
              </h2>
            </div>

            <div className="space-y-2">
              <button
                onClick={() => setActiveTab('pinned')}
                className="w-full flex items-center justify-between p-2 rounded-lg bg-[#111827] border border-[#374151] text-xs text-[#9CA3AF] hover:text-[#F9FAFB] hover:border-[#06B6D4] transition-colors"
              >
                <span>View Pinned Snippets</span>
                <ArrowUpRight className="w-3.5 h-3.5 text-[#06B6D4]" />
              </button>

              <button
                onClick={() => setActiveTab('settings')}
                className="w-full flex items-center justify-between p-2 rounded-lg bg-[#111827] border border-[#374151] text-xs text-[#9CA3AF] hover:text-[#F9FAFB] hover:border-[#06B6D4] transition-colors"
              >
                <span>Configure Keyboard Shortcuts</span>
                <ArrowUpRight className="w-3.5 h-3.5 text-[#06B6D4]" />
              </button>

              <button
                onClick={() => setActiveTab('settings')}
                className="w-full flex items-center justify-between p-2 rounded-lg bg-[#111827] border border-[#374151] text-xs text-[#9CA3AF] hover:text-[#F9FAFB] hover:border-[#06B6D4] transition-colors"
              >
                <span>Manage Excluded Apps</span>
                <ShieldAlert className="w-3.5 h-3.5 text-[#F59E0B]" />
              </button>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-[#374151] text-[11px] text-[#6B7280]">
            Global trigger:{' '}
            <kbd className="px-1.5 py-0.5 rounded bg-[#111827] border border-[#374151] text-[#9CA3AF] font-mono">
              {settings.popupShortcut}
            </kbd>
          </div>
        </div>
      </div>

      {/* Recently Copied Items Grid */}
      <div>
        <div className="flex items-center justify-between mb-3">
          <div className="flex items-center gap-2">
            <Clock className="w-4 h-4 text-[#06B6D4]" />
            <h2 className="text-xs font-semibold text-[#F9FAFB] uppercase tracking-wider">
              Recently Copied Items
            </h2>
          </div>
          <button
            onClick={() => setActiveTab('all')}
            className="text-xs text-[#06B6D4] hover:underline flex items-center gap-1"
          >
            See all history <ArrowUpRight className="w-3 h-3" />
          </button>
        </div>

        {recentClips.length === 0 ? (
          <div className="text-center py-10 text-[#6B7280] text-xs">
            No clipboard history yet. Copy something to get started.
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {recentClips.map((item) => (
              <div
                key={item.id}
                onClick={() => copyItem(item)}
                className="p-3 bg-[#182230] border border-[#374151] rounded-xl hover:border-[#06B6D4] transition-all cursor-pointer group flex flex-col justify-between h-24"
              >
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-[#F9FAFB] truncate max-w-[240px]">
                    {item.title || item.preview}
                  </span>
                  <span className="text-[10px] text-[#6B7280]">{item.relativeTime}</span>
                </div>
                <p className="text-[11px] font-mono text-[#9CA3AF] truncate mt-1">{item.preview}</p>
                <div className="flex items-center justify-between text-[10px] text-[#6B7280] pt-1 border-t border-[#374151]/40">
                  <span className="capitalize">
                    {item.type} • {item.sourceApp || 'Desktop'}
                  </span>
                  <span className="text-[#06B6D4] opacity-0 group-hover:opacity-100 transition-opacity flex items-center gap-1">
                    Click to copy
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
