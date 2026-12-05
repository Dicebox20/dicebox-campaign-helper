import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { compileSceneFoundryPreview, serializeSceneFoundryPreview } from "@dicebox/compiler";
import type { ProjectAssetReference } from "@dicebox/compiler";
import type { SceneDocument, SceneEntity } from "@dicebox/scene";

const backgroundId = "dbx:asset:test-map";
const asset: ProjectAssetReference = {
  sha256: "a".repeat(64), mediaType: "image/png", byteLength: 256,
  relativePath: "assets/sha256/" + "a".repeat(64),
  registration: { assetId: backgroundId, role: "background", label: "Fixture", provenance: "Synthetic fixture", approval: "approved" },
};
const entity = (id: string, kind: SceneEntity["kind"]): SceneEntity => ({
  id, kind, name: id, color: 0x123456, locked: false, x: 20, y: 20, width: 100, height: 60,
});
const scene: SceneDocument = {
  schemaVersion: "0.1.0", revision: 3, id: "dbx:scene:test-preview", name: "Test preview",
  width: 800, height: 600, background: { color: 0x123456, gridSize: 50, assetId: backgroundId },
  entities: [
    entity("dbx:room:chamber", "room"),
    entity("dbx:door:entry", "door"),
    entity("dbx:region:entry", "region"),
    entity("dbx:apparatus:altar", "apparatus"),
  ],
};
const compile = (s: SceneDocument = scene, assets: readonly ProjectAssetReference[] = [asset]) =>
  compileSceneFoundryPreview({ projectId: "dbx:project:compiler-fixture", scene: s, assets });
const canonical = (value: unknown): string => {
  if (value === null || typeof value !== "object") return JSON.stringify(value);
  if (Array.isArray(value)) return "[" + value.map(canonical).join(",") + "]";
  const r = value as Record<string, unknown>;
  return "{" + Object.keys(r).sort().map(k => JSON.stringify(k) + ":" + canonical(r[k])).join(",") + "}";
};

describe("pure scene-to-Foundry preview contract", () => {
  it("preserves valid stable IDs, deterministic content hash, parent scope and no-write boundary", async () => {
    const plan = await compile();
    const second = await compile({ ...scene, entities: [...scene.entities].reverse() });
    expect(serializeSceneFoundryPreview(second)).toBe(serializeSceneFoundryPreview(plan));
    expect(plan.documents.map(d => d.stableId).sort()).toEqual([
      "dbx:region:entry", "dbx:scene:test-preview", "dbx:scene:test-preview:initial-level",
      "dbx:tile:altar", "dbx:wall:chamber-east", "dbx:wall:chamber-north",
      "dbx:wall:chamber-south", "dbx:wall:chamber-west", "dbx:wall:entry",
    ].sort());
    expect(plan.documents.every(d => d.runtimeId === null && d.ownership.stableId === d.stableId)).toBe(true);
    expect(plan.documents.filter(d => d.documentType !== "Scene").every(d => d.parentStableId === scene.id)).toBe(true);
    expect(plan.noWrite).toBe(true);
    expect(plan.mutation).toBe("disabled-until-exact-runtime-gate");
    expect(plan.preservation).toEqual({ foreign:"preserve", unknown:"preserve", runtimeOwned:"preserve", cleanup:"disabled" });
    expect(plan.target).toEqual({ foundryVersion:"14.367", systemId:"dnd5e", systemVersion:"5.3.3" });
    expect(plan.blockers).toEqual(["DOOR_WALL_UNANCHORED:dbx:door:entry"]);
    const { planSha256, ...unsigned } = plan;
    expect(planSha256).toBe(createHash("sha256").update(canonical(unsigned)).digest("hex"));
  });
  it("preserves background missing and unbound blockers", async () => {
    expect((await compile(scene, [])).blockers).toEqual(["BACKGROUND_ASSET_MISSING", "DOOR_WALL_UNANCHORED:dbx:door:entry"]);
    const { assetId: _assetId, ...background } = scene.background;
    expect((await compile({ ...scene, background }, [])).blockers).toEqual(["BACKGROUND_ASSET_UNBOUND", "DOOR_WALL_UNANCHORED:dbx:door:entry"]);
  });
  it("rejects duplicate registered asset IDs with different content", async () => {
    await expect(compile(scene, [asset, { ...asset, sha256:"b".repeat(64), relativePath:"assets/sha256/"+"b".repeat(64) }])).rejects.toThrow();
  });
  it("rejects exact duplicate registered asset IDs", async () => {
    await expect(compile(scene, [asset, asset])).rejects.toThrow();
  });
  it.each([NaN, Infinity])("rejects non-finite scene width %s", async width => {
    await expect(compile({ ...scene, width })).rejects.toThrow();
  });
  it.each([NaN, Infinity])("rejects non-finite scene height %s", async height => {
    await expect(compile({ ...scene, height })).rejects.toThrow();
  });
  it.each([NaN, Infinity])("rejects non-finite grid size %s", async gridSize => {
    await expect(compile({ ...scene, background:{ ...scene.background, gridSize } })).rejects.toThrow();
  });
  it.each([-1, 0x1000000, NaN, 1.5])("rejects invalid background color %s", async color => {
    await expect(compile({ ...scene, background:{ ...scene.background, color } })).rejects.toThrow();
  });
  it.each([NaN, Infinity, 1.5, Number.MAX_SAFE_INTEGER + 1])("rejects invalid byte count %s", async byteLength => {
    await expect(compile(scene, [{ ...asset, byteLength }])).rejects.toThrow();
  });
  it("rejects generated wall identity collisions between room and door", async () => {
    await expect(compile({ ...scene, entities:[entity("dbx:room:chamber","room"), entity("dbx:door:chamber-north","door")] })).rejects.toThrow();
  });
  it("rejects generated identity collisions after local-key normalization", async () => {
    await expect(compile({ ...scene, entities:[entity("dbx:apparatus:a.b","apparatus"), entity("dbx:apparatus:a-b","apparatus")] })).rejects.toThrow();
  });
  it("rejects empty entity local identity", async () => {
    await expect(compile({ ...scene, entities:[entity("dbx:door:","door")] })).rejects.toThrow();
  });
  it("rejects empty scene local identity", async () => {
    await expect(compile({ ...scene, id:"dbx:scene:" })).rejects.toThrow();
  });
});
