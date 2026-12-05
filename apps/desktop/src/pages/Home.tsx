import { Bot } from "lucide-react";
import {
  demoHistory,
  demoPinnedFolders,
  demoRecentFolders,
  demoUserName,
} from "../demo/demoData";
import { Avatar } from "../components/Avatar";
import { FolderCard } from "../components/FolderCard";
import { useDemoWorkspace } from "../app/demoWorkspace";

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

interface HomePageProps {
  readonly onOpenFolder: () => void;
}

/** Home with pinned folders, recent work and the activity overview (UI_SPEC.md 4.1). */
export function HomePage({ onOpenFolder }: HomePageProps) {
  const { approvals } = useDemoWorkspace();
  const now = new Date();
  const recent = demoHistory.slice(0, 3);
  const pendingAgents = approvals.map((approval) => approval.agent).join(", ");

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <h1 className="sr-only">Home</h1>
      <p className="m-0 text-base text-text-subtle">{formatHomeDate(now)}</p>
      <p className="mb-0 mt-1 text-3xl font-semibold tracking-[-0.02em] text-text-primary">
        {`${greetingForHour(now.getHours())}, ${demoUserName}`}
      </p>

      <SectionTitle title="Pinned" count={demoPinnedFolders.length} />
      <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
        {demoPinnedFolders.map((folder) => (
          <FolderCard key={folder.id} folder={folder} onOpen={onOpenFolder} />
        ))}
      </div>

      <SectionTitle title="Recently opened" count={demoRecentFolders.length} />
      <div className="grid grid-cols-2 gap-3 xl:grid-cols-4">
        {demoRecentFolders.map((folder) => (
          <FolderCard key={folder.id} folder={folder} onOpen={onOpenFolder} />
        ))}
      </div>

      <SectionTitle title="Activity" />
      <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.7fr)]">
        <div className="flex flex-col gap-2 rounded-xl border border-border-default bg-surface-card p-4">
          <span className="flex items-center gap-2 text-base text-text-subtle">
            <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-accent-default" />
            Waiting for approval
          </span>
          <span className="text-3xl font-semibold text-text-primary">{approvals.length}</span>
          <span className="text-base text-text-faint">
            {approvals.length === 0 ? "Nothing pending" : `From ${pendingAgents}`}
          </span>
        </div>

        <div className="overflow-hidden rounded-xl border border-border-default bg-surface-panel">
          {recent.map((entry) => (
            <div
              key={entry.id}
              className="flex items-center gap-3 border-b border-border-subtle px-4 py-2.5 last:border-b-0"
            >
              <span className="w-11 flex-none text-sm text-text-faint">{entry.time}</span>
              <Avatar initial={entry.initial} label={entry.actor === "you" ? "You" : "Agent"} />
              <span className="truncate text-base text-text-secondary">{entry.text}</span>
              <Bot size={14} strokeWidth={1.75} aria-hidden="true" className="ml-auto flex-none text-text-placeholder" />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function SectionTitle({ title, count }: { title: string; count?: number }) {
  return (
    <div className="mb-3 mt-6 flex items-center gap-2">
      <h2 className="m-0 text-lg font-semibold text-text-primary">{title}</h2>
      {count === undefined ? null : (
        <span className="rounded-xs bg-surface-hover px-1.5 py-0.5 text-sm text-text-faint">
          {count}
        </span>
      )}
    </div>
  );
}
