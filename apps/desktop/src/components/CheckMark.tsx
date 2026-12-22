import { Check, Minus } from "lucide-react";

/** Visible box of a checkbox: light with a dark mark when checked (UI_SPEC.md 3.6). */
export function CheckMark({ state }: { readonly state: "off" | "on" | "mixed" }) {
  const Icon = state === "mixed" ? Minus : Check;
  return (
    <span
      aria-hidden="true"
      className={`flex h-4 w-4 flex-none items-center justify-center rounded-xs border-[1.5px] ${
        state === "off"
          ? "border-border-checkbox bg-transparent"
          : "border-text-primary bg-text-primary text-bg-sidebar"
      }`}
    >
      {state === "off" ? null : <Icon size={12} strokeWidth={3.5} />}
    </span>
  );
}
