import { describe, expect, it } from "vitest";
import { NexusCallError } from "./nexus";
import {
  describeOperationError,
  isUndoable,
  itemErrorText,
  operationKindLabel,
  operationStatusLabel,
  undoReasonText,
} from "./operationText";

function call(code: string, details?: Record<string, unknown>) {
  return new NexusCallError(code, "message", false, details);
}

describe("describeOperationError", () => {
  it("explains the states a person can act on", () => {
    expect(describeOperationError(call("LOCKED"))).toContain("open in another program");
    expect(describeOperationError(call("CONFLICT"))).toContain("changed since NEXUS read it");
    expect(describeOperationError(call("ALREADY_EXISTS"))).toContain(
      "with this name already exists",
    );
    expect(describeOperationError(call("NOT_FOUND"))).toContain("no longer exists");
    expect(describeOperationError(call("TOO_LARGE"))).toContain("more than 1000");
    expect(describeOperationError(call("PERMISSION_DENIED"))).toContain("Only the user");
  });

  it("names the Windows Explorer when the drive has no recycle bin", () => {
    const text = describeOperationError(
      call("NOT_SUPPORTED", { reason: "no_recycle_bin" }),
    );
    expect(text).toContain("no recycle bin");
    expect(text).toContain("Windows Explorer");
    expect(text).toContain("never deletes files permanently");
  });

  it("maps every UNDO_NOT_POSSIBLE reason", () => {
    expect(undoReasonText("changed_since")).toContain("will not overwrite your newer change");
    expect(undoReasonText("target_exists")).toContain("name is taken again");
    expect(undoReasonText("snapshot_missing")).toContain("saved copy");
    expect(undoReasonText("already_undone")).toContain("already undone");
    expect(undoReasonText("restore_from_recycle_bin")).toContain("Windows recycle bin");
    expect(undoReasonText("something_new")).toContain("cannot be undone");
    expect(
      describeOperationError(
        call("UNDO_NOT_POSSIBLE", { reason: "restore_from_recycle_bin" }),
      ),
    ).toContain("Windows recycle bin");
  });

  it("falls back to the message of the core", () => {
    expect(describeOperationError(new Error("Disk is full"))).toBe("Disk is full");
  });
});

describe("itemErrorText", () => {
  it("asks the person to check the file after an unclear recovery", () => {
    expect(itemErrorText("RECOVERY_UNCLEAR")).toBe(
      "NEXUS could not tell whether this step ran. Please check the file yourself.",
    );
    expect(itemErrorText("RECOVERY_NOT_EXECUTED")).toBe(
      "This step did not run. Please check the file yourself.",
    );
  });

  it("has no sentence for a successful step", () => {
    expect(itemErrorText(null)).toBeNull();
    expect(itemErrorText(undefined)).toBeNull();
  });
});

describe("operation labels", () => {
  it("names kinds and statuses", () => {
    expect(operationKindLabel("create_dir")).toBe("Create folder");
    expect(operationKindLabel("delete")).toBe("Delete");
    expect(operationStatusLabel("partially_failed")).toBe("Partly done");
    expect(operationStatusLabel("undone")).toBe("Undone");
  });

  it("allows undo only for a successful change that is not an undo itself", () => {
    expect(
      isUndoable({ status: "succeeded", kind: "rename", undone_by: null }),
    ).toBe(true);
    expect(
      isUndoable({ status: "succeeded", kind: "undo", undone_by: null }),
    ).toBe(false);
    expect(
      isUndoable({ status: "partially_failed", kind: "move", undone_by: null }),
    ).toBe(false);
    expect(
      isUndoable({ status: "succeeded", kind: "copy", undone_by: "op-2" }),
    ).toBe(false);
    // A deletion can only be restored in the Windows recycle bin, not with `ops.undo`.
    expect(
      isUndoable({ status: "succeeded", kind: "delete", undone_by: null }),
    ).toBe(false);
  });
});
