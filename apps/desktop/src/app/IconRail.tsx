import type { ReactNode } from "react";
import { Folder, Home, Search, Settings, Sparkles } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { RouteId } from "./routes";
import { useDemoWorkspace } from "./demoWorkspace";

interface IconRailProps {
  readonly active: RouteId;
  readonly onNavigate: (id: RouteId) => void;
}

const mainItems: readonly { id: RouteId; label: string; icon: LucideIcon; tooltip: string }[] = [
  { id: "home", label: "Home", icon: Home, tooltip: "Home" },
  { id: "explorer", label: "Explorer", icon: Folder, tooltip: "Explorer" },
  { id: "search", label: "Search", icon: Search, tooltip: "Search (Ctrl K)" },
  { id: "ai", label: "AI Workspace", icon: Sparkles, tooltip: "AI Workspace" },
];

/**
 * Icon rail with the primary areas (UI_SPEC.md 3.1).
 *
 * The active entry gets the red bar with glow; Activity switches to the approved filled icon
 * while approvals are pending.
 */
export function IconRail({ active, onNavigate }: IconRailProps) {
  const { approvals } = useDemoWorkspace();
  const pending = approvals.length > 0;
  const pendingTooltip = `${approvals.length} awaiting approval`;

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
        tooltip={pending ? `Activity · ${pendingTooltip}` : "Activity"}
        active={active === "activity"}
        onClick={() => onNavigate("activity")}
      >
        {pending ? (
          <img
            src="/icons/app/activity-pending.svg"
            alt=""
            className="h-5 w-5"
            style={{ filter: "drop-shadow(0 0 6px var(--nx-color-accent-glow))" }}
          />
        ) : (
          <span
            aria-hidden="true"
            className="block h-5 w-5 bg-current"
            style={{
              maskImage: "url('/icons/app/activity.svg')",
              maskPosition: "center",
              maskRepeat: "no-repeat",
              maskSize: "contain",
              WebkitMaskImage: "url('/icons/app/activity.svg')",
              WebkitMaskPosition: "center",
              WebkitMaskRepeat: "no-repeat",
              WebkitMaskSize: "contain",
            }}
          />
        )}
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
        className="mt-2 flex h-avatar w-avatar items-center justify-center rounded-lg border border-border-strong bg-surface-hover-strong text-xs font-semibold text-text-secondary"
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
        className={`absolute left-0 top-3 h-5 w-[3px] rounded-r-2xs bg-accent-default shadow-[0_0_10px_1px_var(--nx-color-accent-glow)] transition-opacity ${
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
            ? "bg-surface-hover-strong text-text-primary"
            : "bg-transparent text-text-muted hover:bg-surface-hover hover:text-text-primary"
        }`}
      >
        {children}
      </button>
    </div>
  );
}
