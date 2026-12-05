import { Undo2 } from "lucide-react";
import type { HistoryEntry } from "../demo/demoData";
import { Avatar } from "./Avatar";

export type HistoryFilter = "all" | "you" | "agents";

const filters: readonly { id: HistoryFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "you", label: "You" },
  { id: "agents", label: "Agents" },
];

interface HistoryListProps {
  readonly entries: readonly HistoryEntry[];
  readonly filter: HistoryFilter;
  readonly onFilterChange: (filter: HistoryFilter) => void;
  readonly onUndo: (entry: HistoryEntry) => void;
}

/** Activity history with actor filter and per-entry undo (UI_SPEC.md 4.5). */
export function HistoryList({ entries, filter, onFilterChange, onUndo }: HistoryListProps) {
  const visible = entries.filter((entry) => filter === "all" || entry.actor === filter);

  return (
    <section aria-label="History" className="flex flex-col gap-3">
      <div className="flex items-center">
        <h2 className="m-0 flex-1 text-lg font-semibold">History</h2>
        <div
          role="group"
          aria-label="Filter history"
          className="flex items-center gap-0.5 rounded-lg border border-border-default bg-surface-input p-0.5"
        >
          {filters.map((item) => (
            <button
              key={item.id}
              type="button"
              aria-pressed={filter === item.id}
              onClick={() => onFilterChange(item.id)}
              className={`h-7 rounded-md px-3 text-base ${
                filter === item.id
                  ? "bg-surface-hover-strong text-text-primary"
                  : "text-text-faint hover:text-text-secondary"
              }`}
            >
              {item.label}
            </button>
          ))}
        </div>
      </div>

      <div className="overflow-hidden rounded-xl border border-border-default bg-surface-panel">
        <div className="border-b border-border-subtle px-4 py-2 text-sm text-text-faint">Today</div>
        {visible.length === 0 ? (
          <div className="px-4 py-6 text-center text-base text-text-placeholder">
            No history entries for this filter.
          </div>
        ) : (
          visible.map((entry) => (
            <div
              key={entry.id}
              className="flex items-center gap-3 border-b border-border-subtle px-4 py-2.5 last:border-b-0"
            >
              <span className="w-11 flex-none text-sm text-text-faint">{entry.time}</span>
              <Avatar initial={entry.initial} label={entry.actor === "you" ? "You" : "Agent"} />
              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="truncate text-base text-text-primary">{entry.text}</span>
                <span className="truncate text-sm text-text-faint">{entry.subtitle}</span>
              </div>
              <button
                type="button"
                aria-label={`Undo ${entry.text}`}
                onClick={() => onUndo(entry)}
                className="flex h-7 flex-none items-center gap-1.5 rounded-md border border-border-strong bg-surface-input px-2 text-sm text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
              >
                <Undo2 size={12} strokeWidth={2} aria-hidden="true" />
                Undo
              </button>
            </div>
          ))
        )}
      </div>
    </section>
  );
}
