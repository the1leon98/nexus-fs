import { useMemo, useState } from "react";
import type { MouseEvent } from "react";
import { ChevronRight, FolderPlus } from "lucide-react";
import type { FolderCardData, FolderColor } from "../demo/demoData";
import type { UiColor } from "../generated/protocol";
import { Avatar } from "../components/Avatar";
import { ContextMenu } from "../components/ContextMenu";
import { FolderCard } from "../components/FolderCard";
import { Toast } from "../components/Toast";
import { useUiData } from "../app/uiData";
import { useApprovals } from "../data/useApprovals";
import { useOperations } from "../data/useOperations";
import { useWorkspace } from "../app/workspace";
import { useFolderSummaries, summaryKey } from "../data/useFolderSummaries";
import { useDisplayName } from "../data/useSettings";
import { recoveryHasActivity, recoverySummary, useRecoveryNotice } from "../data/useRecoveryNotice";
import { describeError } from "../lib/errors";
import { operationStatusLabel } from "../lib/operationText";
import { operationClockLabel, operationTimeLabel } from "../lib/operations";

/** Greeting depends on the local hour (UI_SPEC.md 4.1). */
export function greetingForHour(hour: number): string {
  if (hour < 12) {
    return "Good morning";
  }
  if (hour < 18) {
    return "Good afternoon";
  }
  return "Good evening";
}

/** Full greeting line; an empty name leaves it at "Good morning". */
export function greetingLine(hour: number, displayName: string | null): string {
  const greeting = greetingForHour(hour);
  const name = displayName?.trim() ?? "";
  return name.length === 0 ? greeting : `${greeting}, ${name}`;
}

/** Formats the date line above the greeting, e.g. "Friday, 4 December". */
export function formatHomeDate(date: Date): string {
  const parts = new Intl.DateTimeFormat("en-GB", {
    weekday: "long",
    day: "numeric",
    month: "long",
  }).formatToParts(date);
  const value = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((part) => part.type === type)?.value ?? "";
  return `${value("weekday")}, ${value("day")} ${value("month")}`;
}

/** "Opened 25 min ago", "Opened 3 h ago", "Opened yesterday". */
export function formatOpenedAgo(unixMs: number, now = Date.now()): string {
  const minutes = Math.max(0, Math.round((now - unixMs) / 60_000));
  if (minutes < 1) {
    return "just now";
  }
  if (minutes < 60) {
    return `${minutes} min ago`;
  }
  const hours = Math.round(minutes / 60);
  if (hours < 24) {
    return `${hours} h ago`;
  }
  if (hours < 48) {
    return "yesterday";
  }
  const days = Math.round(hours / 24);
  return `${days} days ago`;
}

/** "You" for the person, otherwise the identifier of the agent. */
export function actorName(principal: string): string {
  return principal.startsWith("user:") ? "You" : principal.replace(/^agent:/, "");
}

/** Clock time for today, otherwise the short date, so the column stays narrow. */
export function shortTimeLabel(createdAt: number, now: Date): string {
  const date = new Date(createdAt);
  return date.toDateString() === now.toDateString()
    ? operationClockLabel(createdAt)
    : new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short" }).format(date);
}

interface HomePageProps {
  readonly onOpenFolder: () => void;
  readonly onOpenActivity: () => void;
}

interface HomeMenu {
  readonly rootId: string;
  readonly relPath: string;
  readonly name: string;
  readonly color: UiColor;
  readonly x: number;
  readonly y: number;
}

interface HomeToast {
  readonly message: string;
  readonly tone: "success" | "info";
  readonly actionLabel?: string;
  readonly onAction?: () => void;
}

/** Home with pinned folders, recently opened folders and the activity overview (UI_SPEC.md 4.1). */
export function HomePage({ onOpenFolder, onOpenActivity }: HomePageProps) {
  const workspace = useWorkspace();
  const ui = useUiData();
  const operations = useOperations();
  const { approvals, pendingCount } = useApprovals();
  const now = new Date();
  const displayName = useDisplayName();
  const recovery = useRecoveryNotice();
  const [recoveryHidden, setRecoveryHidden] = useState(false);
  const [menu, setMenu] = useState<HomeMenu | null>(null);
  const [toast, setToast] = useState<HomeToast | null>(null);

  const pinned = useMemo(
    () =>
      ui.pins.filter(
        (pin) => pin.kind === "folder" && pin.placement !== "sidebar",
      ),
    [ui.pins],
  );
  const recent = useMemo(
    () => ui.recent.filter((entry) => entry.kind === "folder").slice(0, 4),
    [ui.recent],
  );
  const targets = useMemo(() => {
    const unique = new Map<string, { rootId: string; relPath: string }>();
    for (const entry of [...pinned, ...recent]) {
      unique.set(summaryKey(entry.root_id, entry.rel_path), {
        rootId: entry.root_id,
        relPath: entry.rel_path,
      });
    }
    return [...unique.values()];
  }, [pinned, recent]);
  const summaries = useFolderSummaries(targets, ui.revision);
  const rootNames = useMemo(
    () =>
      new Map(workspace.roots.map((root) => [root.root_id, root.display_name])),
    [workspace.roots],
  );

  function openEntry(rootId: string, relPath: string) {
    // The shell records the opened folder as recently opened (useRecentTracking).
    workspace.openFolder(rootId, relPath);
    onOpenFolder();
  }

  function openMenu(event: MouseEvent<HTMLElement>, entry: HomeMenu) {
    event.preventDefault();
    setMenu(entry);
  }

  async function pinAgain(entry: HomeMenu) {
    const target = { root_id: entry.rootId, rel_path: entry.relPath };
    try {
      await ui.addPin(target, "both");
      setToast({ message: "Pinned to Home and Favorites", tone: "success" });
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
    }
  }

  async function recolor(entry: HomeMenu, color: FolderColor) {
    const target = { root_id: entry.rootId, rel_path: entry.relPath };
    try {
      await ui.setAppearance(target, color);
      setToast({
        message: "Folder color updated",
        tone: "success",
        actionLabel: "Undo",
        onAction: () => {
          void ui.setAppearance(target, entry.color);
          setToast(null);
        },
      });
    } catch (reason) {
      setToast({ message: describeError(reason), tone: "info" });
    }
  }

  function cardsFor(
    entries: readonly {
      root_id: string;
      rel_path: string;
      name: string;
      opened_at?: number;
    }[],
    kind: "pinned" | "recent",
  ): readonly {
    card: FolderCardData;
    rootId: string;
    relPath: string;
    color: UiColor;
  }[] {
    return entries.map((entry) => {
      const summary = summaries[summaryKey(entry.root_id, entry.rel_path)];
      const color = summary?.color ?? "grey";
      const meta =
        kind === "recent" && entry.opened_at !== undefined
          ? `Opened ${formatOpenedAgo(entry.opened_at, now.getTime())}`
          : `${summary?.total ?? 0} items · ${rootNames.get(entry.root_id) ?? entry.root_id}`;
      return {
        card: {
          id: `${entry.root_id}\u0000${entry.rel_path}`,
          name: entry.name,
          meta,
          color: color as FolderColor,
          labels: summary?.labels ?? ["", ""],
        },
        rootId: entry.root_id,
        relPath: entry.rel_path,
        color,
      };
    });
  }

  const pinnedCards = cardsFor(pinned, "pinned");
  const recentCards = cardsFor(recent, "recent");
  const recentOperations = operations.history.slice(0, 4);
  const waitingAgents = [...new Set(approvals.map((entry) => actorName(entry.requested_by)))];

  return (
    <div className="h-full min-w-0 flex-1 overflow-y-auto px-7 pb-8 pt-7">
      <h1 className="sr-only">Home</h1>
      <p className="m-0 text-base text-text-faint">{formatHomeDate(now)}</p>
      <p className="mb-0 mt-1 text-3xl font-semibold tracking-[-0.015em] text-text-primary">
        {greetingLine(now.getHours(), displayName)}
      </p>

      {recovery !== null && recoveryHasActivity(recovery) && !recoveryHidden ? (
        <div className="mt-4 flex items-start gap-3 rounded-xl border border-status-warning/40 bg-surface-card px-4 py-3">
          <span
            aria-hidden="true"
            className="mt-1.5 h-1.5 w-1.5 flex-none rounded-full bg-status-warning"
          />
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-text-secondary">
              Checked after an unexpected stop
            </span>
            <span className="text-sm text-text-faint">{recoverySummary(recovery)}</span>
          </div>
          <button
            type="button"
            onClick={() => setRecoveryHidden(true)}
            className="ml-auto flex h-7 flex-none items-center rounded-lg px-2 text-sm text-text-faint hover:bg-surface-hover hover:text-text-primary"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      <SectionTitle title="Pinned" count={pinnedCards.length} />
      {pinnedCards.length === 0 ? (
        <EmptyFolderHint
          title="No pinned folders yet"
          text="Right-click a folder in the Explorer and choose Pin to Home."
          onOpen={onOpenFolder}
        />
      ) : (
        <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
          {pinnedCards.map(({ card, rootId, relPath, color }) => (
            <FolderCard
              key={card.id}
              folder={card}
              size="large"
              onOpen={() => openEntry(rootId, relPath)}
              onContextMenu={(_, event) =>
                openMenu(event, {
                  rootId,
                  relPath,
                  name: card.name,
                  color,
                  x: event.clientX,
                  y: event.clientY,
                })
              }
            />
          ))}
        </div>
      )}

      <SectionTitle title="Recently opened" count={recentCards.length} />
      {recentCards.length === 0 ? (
        <EmptyFolderHint
          title="Nothing opened yet"
          text="Folders you open appear here."
          onOpen={onOpenFolder}
        />
      ) : (
        <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
          {recentCards.map(({ card, rootId, relPath, color }) => (
            <FolderCard
              key={card.id}
              folder={card}
              size="large"
              onOpen={() => openEntry(rootId, relPath)}
              onContextMenu={(_, event) =>
                openMenu(event, {
                  rootId,
                  relPath,
                  name: card.name,
                  color,
                  x: event.clientX,
                  y: event.clientY,
                })
              }
            />
          ))}
        </div>
      )}

      <SectionTitle title="Activity" />
      <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
        <div className="flex flex-col rounded-xl border border-border-default bg-surface-card p-5">
          <span className="flex items-center gap-2 text-base text-text-muted">
            <span
              aria-hidden="true"
              className={`h-1.5 w-1.5 rounded-full ${
                pendingCount > 0 ? "bg-accent-default shadow-accent-dot" : "bg-text-placeholder"
              }`}
            />
            Waiting for approval
          </span>
          <span className="mt-2.5 text-4xl font-semibold leading-tight tracking-[-0.02em] text-text-primary">
            {pendingCount}
          </span>
          <span className="mt-0.5 text-base text-text-muted">
            {pendingCount === 0 ? "Nothing to review" : `From ${waitingAgents.join(", ")}`}
          </span>
          {pendingCount > 0 ? (
            <button
              type="button"
              onClick={onOpenActivity}
              className="mt-[18px] flex h-[34px] items-center gap-[7px] self-start rounded-lg border-0 bg-accent-button px-3.5 text-base font-semibold text-text-strong hover:bg-accent-default"
            >
              Review changes
              <ChevronRight size={14} strokeWidth={2} aria-hidden="true" />
            </button>
          ) : null}
        </div>

        <div className="overflow-hidden rounded-xl border border-border-default bg-surface-panel">
          {recentOperations.length === 0 ? (
            <p className="m-0 px-4 py-6 text-base text-text-placeholder">
              No operations yet. File actions you make in NEXUS appear here.
            </p>
          ) : (
            recentOperations.map((entry) => {
              const actor = actorName(entry.principal);
              return (
                <div
                  key={entry.op_id}
                  className="grid h-[46px] grid-cols-[48px_28px_minmax(0,1fr)_auto] items-center gap-3 border-b border-border-subtle px-4"
                >
                  <span
                    className="text-md text-text-faint"
                    title={operationTimeLabel(entry.created_at, now)}
                  >
                    {shortTimeLabel(entry.created_at, now)}
                  </span>
                  <Avatar
                    initial={actor === "You" ? "L" : actor.charAt(0).toUpperCase()}
                    label={actor}
                    className="!h-[26px] !w-[26px] !rounded-md"
                  />
                  <span className="truncate text-body text-text-secondary" title={entry.summary}>
                    {entry.summary}
                  </span>
                  <span className="text-sm text-text-faint">
                    {entry.status === "succeeded" ? null : operationStatusLabel(entry.status)}
                  </span>
                </div>
              );
            })
          )}
          <button
            type="button"
            onClick={onOpenActivity}
            className="flex h-10 w-full items-center border-0 bg-transparent px-4 text-base text-text-muted hover:bg-surface-input hover:text-text-primary"
          >
            Open full history
          </button>
        </div>
      </div>

      {menu ? (
        <ContextMenu
          kind="folder"
          x={menu.x}
          y={menu.y}
          folderColor={menu.color as FolderColor}
          onClose={() => setMenu(null)}
          onAction={() =>
            setToast({ message: "Available in a later version", tone: "info" })
          }
          onOpen={() => openEntry(menu.rootId, menu.relPath)}
          onPin={() => void pinAgain(menu)}
          onFolderColor={(color) => void recolor(menu, color)}
        />
      ) : null}

      {toast ? (
        <Toast
          message={toast.message}
          tone={toast.tone}
          actionLabel={toast.actionLabel}
          onAction={toast.onAction}
        />
      ) : null}
    </div>
  );
}

function EmptyFolderHint({
  title,
  text,
  onOpen,
}: {
  title: string;
  text: string;
  onOpen: () => void;
}) {
  return (
    <div className="flex flex-col items-start gap-2 rounded-xl border border-dashed border-border-strong bg-surface-card px-4 py-5">
      <span className="text-base font-medium text-text-secondary">{title}</span>
      <span className="text-sm text-text-faint">{text}</span>
      <button
        type="button"
        onClick={onOpen}
        className="mt-1 flex h-8 items-center gap-1.5 rounded-lg border border-border-strong bg-surface-input px-3 text-sm font-medium text-text-secondary hover:bg-surface-hover-strong hover:text-text-primary"
      >
        <FolderPlus size={14} strokeWidth={1.75} aria-hidden="true" />
        Open Explorer
      </button>
    </div>
  );
}

function SectionTitle({ title, count }: { title: string; count?: number }) {
  return (
    <div className="mb-3 mt-7 flex items-center gap-1">
      <h2 className="m-0 text-lg font-semibold text-text-primary">{title}</h2>
      {count === undefined ? null : (
        <span className="text-lg font-medium text-text-placeholder">{count}</span>
      )}
    </div>
  );
}
