import { useEffect, useState } from "react";
import { nexusCall } from "../lib/nexus";

/** Setting key of the display name that the Home greeting uses. */
export const DISPLAY_NAME_KEY = "user.display_name";

/**
 * Reads `user.display_name` once per mount.
 *
 * Returns `null` while loading, on an error, or when the user chose an empty name, so the greeting
 * stays complete without a name.
 */
export function useDisplayName(): string | null {
  const [displayName, setDisplayName] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void nexusCall({
      method: "settings.get",
      params: { keys: [DISPLAY_NAME_KEY] },
    })
      .then((result) => {
        if (!active) {
          return;
        }
        const value = result.settings.find(
          (setting) => setting.key === DISPLAY_NAME_KEY,
        )?.value;
        if (typeof value === "string" && value.trim().length > 0) {
          setDisplayName(value.trim());
        }
      })
      .catch(() => {
        // Without the setting the greeting stays "Good morning".
      });
    return () => {
      active = false;
    };
  }, []);

  return displayName;
}
