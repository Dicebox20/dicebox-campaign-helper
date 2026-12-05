import { mkdtemp, readFile, readdir, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { buildProgramSceneVerticalSlicePreview, fixtureBackground, writeProgramSceneReviewPreview } from "../tools/program-scene-vertical-slice-preview.js";

const root = resolve(import.meta.dirname, "..");
const fixture = async () => ({
  bytes: await readFile(resolve(root, fixtureBackground.sourcePath)),
  legacy: JSON.parse(await readFile(resolve(root, "packages/dicebox-foundry/program-scene-vertical-slice-package.json"), "utf8")),
});

describe("program scene review-only vertical slice", () => {
  it("uses the exact historical asset and binds it by stable ID without a false ready claim", async () => {
    const { bytes, legacy } = await fixture();
    const p = await buildProgramSceneVerticalSlicePreview(bytes, legacy);
    expect(p.plan.blockers).toEqual([]);
    expect(p.plan.documents.find(d => d.documentType === "Level")?.data.background).toEqual({
      src: "assets/sha256/" + fixtureBackground.sha256,
    });
    expect(p.candidateCount).toBe(11);
    expect(p.wallCount).toBe(6);
    expect(p.status).toBe("REVIEW_ONLY_BLOCKED");
    expect(p.noFoundryWrite).toBe(true);
    expect(p.noLegacyPackageWrite).toBe(true);
    expect(p.reviewBlockers).toEqual([
      "LEGACY_ADAPTER_REVIEW_REQUIRED",
      "LEGACY_CANDIDATE_COUNT_CHANGED",
      "LEGACY_PLAN_IDENTITY_CHANGED",
      "LEGACY_WALL_COUNT_CHANGED",
      "RUNTIME_ADMISSION_NOT_ESTABLISHED",
      "TILE_TEXTURE_UNBOUND:dbx:tile:core",
    ]);
    expect(p).not.toHaveProperty("packageId");
    expect(p.plan.documents.filter(d => d.documentType === "Wall" && d.data.door === 0).map(d => d.data.c))
      .toContainEqual([120,100,688,100]);
    expect(p.plan.documents.filter(d => d.documentType === "Wall" && d.data.door === 0).map(d => d.data.c))
      .toContainEqual([848,100,1416,100]);
  });
  it("rejects source byte drift, even with the same length", async () => {
    const { bytes, legacy } = await fixture();
    const changed = Buffer.from(bytes);
    changed[0] = changed[0]! ^ 1;
    await expect(buildProgramSceneVerticalSlicePreview(changed, legacy)).rejects.toThrow("background bytes");
  });
  it("rejects a substituted deployment identity", async () => {
    const { bytes, legacy } = await fixture();
    await expect(buildProgramSceneVerticalSlicePreview(bytes, { ...legacy, packageId: "dbx:package:other" })).rejects.toThrow("deployment identity");
    await expect(buildProgramSceneVerticalSlicePreview(bytes, { ...legacy, assetDeployment: { ...legacy.assetDeployment, sourcePath: "other.png" } })).rejects.toThrow("deployment identity");
  });
  it("produces deterministic, content-addressed output and never overwrites a collision", async () => {
    const { bytes, legacy } = await fixture();
    const a = await buildProgramSceneVerticalSlicePreview(bytes, legacy);
    const b = await buildProgramSceneVerticalSlicePreview(bytes, legacy);
    expect(a).toEqual(b);
    const scratch = await mkdtemp(resolve(tmpdir(), "dch-scene-review-"));
    try {
      const first = await writeProgramSceneReviewPreview(scratch, a);
      expect(first.created).toBe(true);
      const second = await writeProgramSceneReviewPreview(scratch, b);
      expect(second).toEqual({ ...first, created: false });
      expect(JSON.parse(await readFile(first.outputPath, "utf8"))).toEqual(a);
      await writeFile(first.outputPath, "foreign content", "utf8");
      await expect(writeProgramSceneReviewPreview(scratch, a)).rejects.toThrow("refusing to overwrite");
      expect(await readFile(first.outputPath, "utf8")).toBe("foreign content");
    } finally {
      await rm(scratch, { recursive: true, force: true });
    }
  });

  it("refuses a linked output parent before creating anything in its target", async () => {
    const { bytes, legacy } = await fixture();
    const preview = await buildProgramSceneVerticalSlicePreview(bytes, legacy);
    const scratch = await mkdtemp(resolve(tmpdir(), "dch-scene-link-"));
    const outside = await mkdtemp(resolve(tmpdir(), "dch-scene-outside-"));
    try {
      await symlink(outside, resolve(scratch, "work"), process.platform === "win32" ? "junction" : "dir");
      await expect(writeProgramSceneReviewPreview(scratch, preview)).rejects.toThrow("owned regular directory");
      expect(await readdir(outside)).toEqual([]);
    } finally {
      await rm(scratch, { recursive: true, force: true });
      await rm(outside, { recursive: true, force: true });
    }
  });
});
