import type { ReactNode } from "react";
import { Folder, Home, Search, Settings, Sparkle } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { useApprovals } from "../data/useApprovals";
import type { RouteId } from "./routes";

interface IconRailProps {
  readonly active: RouteId;
  readonly onNavigate: (id: RouteId) => void;
}

const mainItems: readonly { id: RouteId; label: string; icon: LucideIcon; tooltip: string }[] = [
  { id: "home", label: "Home", icon: Home, tooltip: "Home" },
  { id: "explorer", label: "Explorer", icon: Folder, tooltip: "Explorer" },
  { id: "search", label: "Search", icon: Search, tooltip: "Search (Ctrl K)" },
  { id: "ai", label: "AI Workspace", icon: Sparkle, tooltip: "AI Workspace" },
];

/**
 * Icon rail with the primary areas (UI_SPEC.md 3.1).
 *
 * The active entry gets the red bar with glow. The Activity icon turns into the filled red pending
 * icon when approvals wait (UI_SPEC.md 3.1, S6-07).
 */
export function IconRail({ active, onNavigate }: IconRailProps) {
  const { pendingCount } = useApprovals();
  return (
    <nav
      aria-label="Primary"
      className="flex w-icon-rail flex-none flex-col items-center gap-1 border-r border-border-subtle bg-bg-chrome py-2.5"
    >
      {mainItems.map((item) => {
        const Icon = item.icon;
        return (
          <RailButton
            key={item.id}
            label={item.label}
            tooltip={item.tooltip}
            active={active === item.id}
            onClick={() => onNavigate(item.id)}
          >
            <Icon size={20} strokeWidth={1.75} aria-hidden="true" />
          </RailButton>
        );
      })}

      <RailButton
        label="Activity"
        tooltip={
          pendingCount > 0
            ? `Activity (${pendingCount} awaiting approval)`
            : "Activity"
        }
        active={active === "activity"}
        onClick={() => onNavigate("activity")}
      >
        <ActivityIcon pending={pendingCount > 0} />
      </RailButton>

      <div className="flex-1" />

      <RailButton
        label="Settings"
        tooltip="Settings"
        active={active === "settings"}
        onClick={() => onNavigate("settings")}
      >
        <Settings size={20} strokeWidth={1.75} aria-hidden="true" />
      </RailButton>

      <div
        title="Leon"
        className="mb-1 mt-2 flex h-avatar w-avatar items-center justify-center rounded-lg border border-border-strong bg-surface-hover-strong text-xs font-semibold text-text-secondary"
      >
        L
      </div>
    </nav>
  );
}

function RailButton({
  label,
  tooltip,
  active,
  onClick,
  children,
}: {
  label: string;
  tooltip: string;
  active: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <div className="relative flex h-rail-slot w-icon-rail items-center justify-center">
      <span
        aria-hidden="true"
        className={`absolute left-0 top-3 h-5 w-[3px] rounded-r-2xs bg-accent-default shadow-accent-bar transition-opacity ${
          active ? "opacity-100" : "opacity-0"
        }`}
      />
      <button
        type="button"
        title={tooltip}
        aria-label={label}
        aria-current={active ? "page" : undefined}
        onClick={onClick}
        className={`flex h-rail-button w-rail-button items-center justify-center rounded-lg border-0 ${
          active
            ? "text-text-strong"
            : "bg-transparent text-text-faint hover:bg-surface-hover hover:text-text-primary"
        }`}
        style={active ? { background: "var(--nx-color-accent-nav-active)" } : undefined}
      >
        {children}
      </button>
    </div>
  );
}

/** Outline without pending approvals, filled red with a white line when approvals wait. */
function ActivityIcon({ pending }: { pending: boolean }) {
  return (
    <svg
      aria-hidden="true"
      data-pending={pending ? "true" : "false"}
      width="20"
      height="20"
      viewBox="0 0 24 24"
      fill="none"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
      style={
        pending ? { filter: "drop-shadow(0 0 6px var(--nx-color-accent-glow-icon))" } : undefined
      }
    >
      <path
        d="M12 2.8c7.4 0 9.2 1.8 9.2 9.2s-1.8 9.2-9.2 9.2-9.2-1.8-9.2-9.2 1.8-9.2 9.2-9.2z"
        className={pending ? "fill-accent-default" : "stroke-current"}
      />
      <path
        d="M7.2 14.4l2.5-3.2c.4-.5 1.1-.6 1.6-.2l1.6 1.3c.5.4 1.2.3 1.6-.2l2.5-3"
        className={pending ? "stroke-text-strong" : "stroke-current"}
      />
    </svg>
  );
}
