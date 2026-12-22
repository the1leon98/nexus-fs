import { describe, expect, it } from "vitest";
import type { RootDto, VolumeDto } from "../generated/protocol";
import { folderSuggestions, type WindowsFolders } from "./windowsFolders";

const windows: WindowsFolders = {
  folders: [
    { kind: "desktop", path: "C:\\Users\\t\\OneDrive\\Desktop" },
    { kind: "downloads", path: "D:\\Downloads" },
  ],
  system_drive: "C:",
};

function volume(mount: string, label: string | null): VolumeDto {
  return {
    volume_id: mount,
    label,
    fs_type: "NTFS",
    mount_points: [mount],
    is_removable: false,
    total_bytes: 1,
    free_bytes: 1,
  };
}

function area(path: string, name: string): RootDto {
  return { root_id: name, display_name: name, path } as RootDto;
}

describe("folderSuggestions", () => {
  it("offers personal folders and other drives, but never the Windows drive", () => {
    const list = folderSuggestions(
      windows,
      [volume("C:\\", "Windows"), volume("D:\\", "Data"), volume("E:\\", null)],
      [],
    );
    expect(list.map((entry) => entry.label)).toEqual([
      "Desktop",
      "Downloads",
      "Data (D:)",
      "Drive (E:)",
    ]);
    expect(list.every((entry) => entry.blocked === null)).toBe(true);
  });

  it("blocks what overlaps an existing storage area", () => {
    const list = folderSuggestions(
      windows,
      [volume("D:\\", "Data")],
      [
        area("c:\\users\\T\\OneDrive\\Desktop\\", "Desk"),
        area("D:\\Downloads\\Games", "Games"),
      ],
    );
    expect(list.map((entry) => entry.blocked)).toEqual([
      "Already in NEXUS",
      'Contains "Games"',
      'Contains "Games"',
    ]);
    const inside = folderSuggestions(windows, [], [area("D:\\", "Data")]);
    expect(inside[1]?.blocked).toBe('Already part of "Data"');
    // A similar name is not the same folder.
    expect(
      folderSuggestions(windows, [], [area("D:\\Down", "Down")])[1]?.blocked,
    ).toBeNull();
  });
});
