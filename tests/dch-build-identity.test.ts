import { describe, expect, it } from "vitest";
import { normalizeBuildIdentity } from "../apps/campaign-helper-desktop/src/build-identity";

describe("DCH build identity", () => {
  const hash = "a".repeat(40);
  it("preserves the exact source revision and version", () => {
    expect(normalizeBuildIdentity({ packageVersion: "0.1.0", sourceRevision: hash, checkoutState: "clean", frontendMode: "build" }))
      .toEqual({ packageVersion: "0.1.0", sourceRevision: hash, checkoutState: "clean", frontendMode: "build" });
  });
  it("does not label an unknown revision as clean", () => {
    expect(normalizeBuildIdentity({ packageVersion: "0.1.0", sourceRevision: "invalid", checkoutState: "clean" }).checkoutState).toBe("unknown");
  });
  it("retains a modified checkout indication", () => {
    expect(normalizeBuildIdentity({ sourceRevision: hash, checkoutState: "modified", frontendMode: "serve" }).checkoutState).toBe("modified");
  });
  it("fails to explicit unknown values when metadata is absent", () => {
    expect(normalizeBuildIdentity(undefined)).toEqual({ packageVersion: "Unknown", sourceRevision: null, checkoutState: "unknown", frontendMode: "unknown" });
  });
});
