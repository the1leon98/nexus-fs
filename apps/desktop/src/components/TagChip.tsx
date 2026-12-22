import { X } from "lucide-react";
import type { TagColor } from "../demo/demoData";

const tagDot: Record<TagColor, string> = {
  blue: "bg-tag-blue",
  green: "bg-tag-green",
  yellow: "bg-tag-yellow",
  purple: "bg-tag-purple",
  gray: "bg-tag-gray",
  red: "bg-tag-red",
};

interface TagChipProps {
  readonly name: string;
  readonly color: TagColor;
  /** Stored colour of a real tag; takes precedence over the token class. */
  readonly hex?: string | null;
  readonly onRemove?: () => void;
}

/** Small tag chip with a color dot (UI_SPEC.md 3.8). */
export function TagChip({ name, color, hex, onRemove }: TagChipProps) {
  return (
    <span className="inline-flex h-[22px] max-w-40 items-center gap-1.5 truncate rounded-[6px] border border-border-chip bg-surface-menu-hover px-2 text-sm text-text-tertiary">
      <span
        aria-hidden="true"
        className={`h-1.5 w-1.5 flex-none rounded-full ${hex ? "" : tagDot[color]}`}
        style={hex ? { backgroundColor: hex } : undefined}
      />
      <span className="truncate">{name}</span>
      {onRemove ? (
        <button
          type="button"
          aria-label={`Remove tag ${name}`}
          onClick={onRemove}
          className="-mr-0.5 flex h-4 w-4 flex-none items-center justify-center rounded-xs text-text-placeholder hover:bg-surface-hover-strong hover:text-text-primary"
        >
          <X size={10} strokeWidth={2.4} aria-hidden="true" />
        </button>
      ) : null}
    </span>
  );
}
