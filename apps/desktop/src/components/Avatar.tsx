interface AvatarProps {
  readonly initial: string;
  /** Accessible name, e.g. the agent or user name. */
  readonly label?: string;
  /** Extra classes for size overrides. */
  readonly className?: string;
}

/** Square avatar with the initial in a dark tile (UI_SPEC.md 3.8). */
export function Avatar({ initial, label, className = "" }: AvatarProps) {
  return (
    <span
      role="img"
      aria-label={label ?? initial}
      title={label}
      className={`flex h-avatar w-avatar flex-none items-center justify-center rounded-lg border border-border-strong bg-surface-hover-strong text-xs font-semibold text-text-secondary ${className}`}
    >
      {initial}
    </span>
  );
}
