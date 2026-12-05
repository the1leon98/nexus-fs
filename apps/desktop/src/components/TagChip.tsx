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
}

/** Small tag chip with a color dot (UI_SPEC.md 3.8). */
export function TagChip({ name, color }: TagChipProps) {
  return (
    <span className="inline-flex h-6 max-w-32 items-center gap-1.5 truncate rounded-md border border-border-default bg-surface-input px-2 text-sm text-text-secondary">
      <span aria-hidden="true" className={`h-1.5 w-1.5 flex-none rounded-full ${tagDot[color]}`} />
      <span className="truncate">{name}</span>
    </span>
  );
}
