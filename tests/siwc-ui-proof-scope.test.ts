import { describe, expect, it } from "vitest";
import { createScopedResultGuard } from "../apps/campaign-helper-desktop/src/scoped-result-guard";

describe("native ChatGPT UI proof and readiness scope", () => {
  it("does not publish a late receipt after account or provider invalidation", () => {
    const guard = createScopedResultGuard();
    let proof = "unverified";
    const old = guard.capture();
    guard.invalidate();
    expect(guard.publish(old, () => { proof = "tool-verified"; })).toBe(false);
    expect(proof).toBe("unverified");
    const current = guard.capture();
    expect(guard.publish(current, () => { proof = "tool-verified"; })).toBe(true);
    expect(proof).toBe("tool-verified");
  });
  it("does not let an older failing readiness check clear a newer valid result", async () => {
    const guard = createScopedResultGuard();
    let readiness = "checking";
    let rejectOld!: (reason?: unknown) => void;
    const oldToken = guard.begin();
    const oldResult = new Promise<never>((_, reject) => { rejectOld = reject; });
    const oldCompletion = oldResult.catch(() => guard.publish(oldToken, () => { readiness = "unknown"; }));
    const newToken = guard.begin();
    guard.publish(newToken, () => { readiness = "checked"; });
    rejectOld(new Error("late failure"));
    expect(await oldCompletion).toBe(false);
    expect(readiness).toBe("checked");
  });
  it("invalidates pending readiness on scope change or cleanup", () => {
    const guard = createScopedResultGuard();
    const pending = guard.begin();
    guard.invalidate();
    expect(guard.publish(pending, () => { throw new Error("stale update"); })).toBe(false);
    const newRequest = guard.begin();
    let observed = false;
    expect(guard.publish(newRequest, () => { observed = true; })).toBe(true);
    expect(observed).toBe(true);
  });
  it("does not allow a stale failure to clear newer proof", () => {
    const guard = createScopedResultGuard();
    let proof = "unverified";
    const old = guard.capture();
    guard.invalidate();
    guard.publish(guard.capture(), () => { proof = "tool-verified"; });
    expect(guard.publish(old, () => { proof = "unverified"; })).toBe(false);
    expect(proof).toBe("tool-verified");
  });
});
