/** Neutral badge with a red dot for a file an agent wants to change (UI_SPEC.md 3.6). */
export function PendingBadge({ text }: { readonly text: string }) {
  return (
    <span
      title="An agent change is waiting for your approval"
      className="flex h-[22px] flex-none items-center gap-[5px] rounded-[6px] border border-border-badge bg-surface-badge px-2 text-xs text-text-secondary"
    >
      <span
        aria-hidden="true"
        className="h-1.5 w-1.5 rounded-full bg-accent-default shadow-accent-dot"
      />
      {text}
    </span>
  );
}
