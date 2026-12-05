import type { ReactNode } from "react";

interface PagePlaceholderProps {
  readonly title: string;
  readonly subtitle: string;
  readonly note: string;
  readonly children?: ReactNode;
}

/** Page header plus a neutral placeholder for content scheduled in a later sprint. */
export function PagePlaceholder({ title, subtitle, note, children }: PagePlaceholderProps) {
  return (
    <div className="px-7 py-6">
      <h1 className="m-0 text-2xl font-semibold tracking-[-0.01em]">{title}</h1>
      <p className="mb-0 mt-1 text-base text-text-subtle">{subtitle}</p>
      <div className="mt-6 flex min-h-40 items-center justify-center rounded-xl border border-dashed border-border-strong bg-surface-card p-6 text-center text-body text-text-subtle">
        {note}
      </div>
      {children}
    </div>
  );
}
