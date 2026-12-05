import { fileIconSrc } from "../lib/fileList";

interface FileIconProps {
  /** File-type icon key, e.g. `docx`. */
  readonly icon: string;
  /** Pixel size; defaults to the 20 px table size. */
  readonly size?: number;
  readonly className?: string;
}

/** Approved file-type icon from `design/icons/filetypes/` (UI_SPEC.md 3.8). */
export function FileIcon({ icon, size = 20, className = "" }: FileIconProps) {
  return (
    <img
      src={fileIconSrc(icon)}
      alt=""
      aria-hidden="true"
      width={size}
      height={size}
      className={`flex-none ${className}`}
    />
  );
}
