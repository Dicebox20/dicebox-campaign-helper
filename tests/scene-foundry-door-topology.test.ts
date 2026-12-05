import { describe, expect, it } from "vitest";
import { formatFoundryPreviewStatus } from "../apps/campaign-helper-desktop/src/foundry-preview-status";
import { compileSceneFoundryPreview, serializeSceneFoundryPreview } from "@dicebox/compiler";
import type { FoundryDocumentCandidate, ProjectAssetReference } from "@dicebox/compiler";
import type { SceneDocument, SceneEntity } from "@dicebox/scene";

const assetId = "dbx:asset:topology-map";
const asset: ProjectAssetReference = {
  sha256: "b".repeat(64), byteLength: 512, mediaType: "image/png",
  relativePath: "assets/sha256/" + "b".repeat(64),
  registration: { assetId, role: "background", label: "Synthetic", provenance: "Fixture only", approval: "approved" },
};
const rect = (kind: SceneEntity["kind"], key: string, x: number, y: number, width: number, height: number): SceneEntity =>
  ({ id: "dbx:" + kind + ":" + key, kind, name: key, x, y, width, height, color: 0x123456, locked: false });
const room = rect("room", "chamber", 100, 100, 300, 200);
const north = rect("door", "north", 180, 95, 60, 10);
const east = rect("door", "east", 395, 160, 10, 80);
const scene = (entities: readonly SceneEntity[]): SceneDocument =>
  ({ schemaVersion: "0.1.0", revision: 2, id: "dbx:scene:topology", name: "Topology fixture",
    width: 800, height: 600, background: { color: 0, gridSize: 50, assetId }, entities });
const compile = (entities: readonly SceneEntity[]) =>
  compileSceneFoundryPreview({ projectId: "dbx:project:topology-fixture", scene: scene(entities), assets: [asset] });
const wall = (d: FoundryDocumentCandidate) => d.documentType === "Wall";
const solids = (docs: readonly FoundryDocumentCandidate[]) => docs.filter(d => wall(d) && d.data.door === 0);
const coords = (docs: readonly FoundryDocumentCandidate[]) => docs.map(d => d.data.c);

describe("scene preview exact door-wall topology", () => {
  it("splits an exactly anchored horizontal wall around the unchanged door", async () => {
    const plan = await compile([room, north]);
    expect(plan.blockers).toEqual([]);
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 180, 100]);
    expect(coords(solids(plan.documents))).toContainEqual([240, 100, 400, 100]);
    expect(coords(solids(plan.documents))).not.toContainEqual([100, 100, 400, 100]);
    expect(plan.documents.find(d => d.stableId === "dbx:wall:north")?.data.c).toEqual([180, 100, 240, 100]);
    expect(solids(plan.documents)).toHaveLength(5);
    expect(plan.noWrite).toBe(true);
  });
  it("splits a vertical wall and preserves untouched wall IDs", async () => {
    const plan = await compile([room, east]);
    expect(plan.blockers).toEqual([]);
    expect(coords(solids(plan.documents))).toContainEqual([400, 100, 400, 160]);
    expect(coords(solids(plan.documents))).toContainEqual([400, 240, 400, 300]);
    expect(plan.documents.find(d => d.stableId === "dbx:wall:chamber-north")?.data.c).toEqual([100, 100, 400, 100]);
  });
  it("handles multiple nonoverlapping doors deterministically, independent of input order", async () => {
    const second = rect("door", "north-two", 280, 95, 50, 10);
    const p = await compile([room, north, second]);
    expect(p.blockers).toEqual([]);
    expect(coords(solids(p.documents))).toContainEqual([240, 100, 280, 100]);
    expect(coords(solids(p.documents))).toContainEqual([330, 100, 400, 100]);
    expect(serializeSceneFoundryPreview(await compile([second, north, room]))).toBe(serializeSceneFoundryPreview(p));
    expect(new Set(p.documents.map(d => d.stableId)).size).toBe(p.documents.length);
  });
  it("preserves reverse-directed south wall coordinates", async () => {
    const south = rect("door", "south", 180, 295, 60, 10);
    const plan = await compile([room, south]);
    expect(plan.blockers).toEqual([]);
    expect(coords(solids(plan.documents))).toContainEqual([400, 300, 240, 300]);
    expect(coords(solids(plan.documents))).toContainEqual([180, 300, 100, 300]);
  });
  it("omits zero-length solid pieces when a door covers a complete side", async () => {
    const whole = rect("door", "whole", 100, 95, 300, 10);
    const plan = await compile([room, whole]);
    expect(plan.blockers).toEqual([]);
    expect(solids(plan.documents)).toHaveLength(3);
    expect(coords(solids(plan.documents))).not.toContainEqual([100, 100, 400, 100]);
  });
  it("blocks an unanchored door rather than snapping or claiming readiness", async () => {
    const floating = rect("door", "floating", 180, 120, 60, 10);
    const plan = await compile([room, floating]);
    expect(plan.blockers).toContain("DOOR_WALL_UNANCHORED:dbx:door:floating");
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
    expect(plan.documents.find(d => d.stableId === "dbx:wall:floating")?.data.c).toEqual([180, 125, 240, 125]);
  });
  it("blocks a door which extends beyond the matched wall", async () => {
    const partial = rect("door", "partial", 75, 95, 60, 10);
    const plan = await compile([room, partial]);
    expect(plan.blockers).toContain("DOOR_WALL_PARTIAL:dbx:door:partial");
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
  });
  it("blocks shared-wall ambiguity and preserves both solids", async () => {
    const other = rect("room", "adjacent", 100, 30, 300, 70);
    const plan = await compile([room, north, other]);
    expect(plan.blockers).toContain("DOOR_WALL_AMBIGUOUS:dbx:door:north");
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
    expect(coords(solids(plan.documents))).toContainEqual([400, 100, 100, 100]);
  });
  it("blocks overlapping door segments without carving either opening", async () => {
    const overlap = rect("door", "overlap", 220, 95, 60, 10);
    const plan = await compile([room, north, overlap]);
    expect(plan.blockers).toEqual([
      "DOOR_WALL_OVERLAP:dbx:door:north", "DOOR_WALL_OVERLAP:dbx:door:overlap",
    ]);
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
  });
  it("allows touching openings without producing zero-length wall fragments", async () => {
    const touching = rect("door", "touching", 240, 95, 60, 10);
    const plan = await compile([room, north, touching]);
    expect(plan.blockers).toEqual([]);
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 180, 100]);
    expect(coords(solids(plan.documents))).toContainEqual([300, 100, 400, 100]);
    expect(solids(plan.documents)).toHaveLength(5);
  });

  it("blocks a solid wall crossing the interior of an otherwise anchored opening", async () => {
    const crossing = rect("room", "crossing", 210, 50, 60, 100);
    const plan = await compile([room, north, crossing]);
    expect(plan.blockers).toContain("DOOR_WALL_CROSSING:dbx:door:north");
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
  });
  it("does not snap a near-wall door onto an authored wall", async () => {
    const near = rect("door", "near", 180, 95.01, 60, 10);
    const plan = await compile([room, near]);
    expect(plan.blockers).toEqual(["DOOR_WALL_UNANCHORED:dbx:door:near"]);
    expect(coords(solids(plan.documents))).toContainEqual([100, 100, 400, 100]);
  });
  it("checks identity collisions after splitting rather than silently renaming fragments", async () => {
    const collision = rect("door", "chamber-north-after-north", 180, 120, 60, 10);
    await expect(compile([room, north, collision])).rejects.toThrow("duplicate generated document stable IDs");
  });
  it("keeps all original solid walls and identities if no doors exist", async () => {
    const plan = await compile([room]);
    expect(plan.blockers).toEqual([]);
    expect(solids(plan.documents).map(d => d.stableId)).toEqual([
      "dbx:wall:chamber-east", "dbx:wall:chamber-north", "dbx:wall:chamber-south", "dbx:wall:chamber-west",
    ]);
    expect(coords(solids(plan.documents))).toEqual([
      [400,100,400,300], [100,100,400,100], [400,300,100,300], [100,300,100,100],
    ]);
  });
  it("preserves exact geometry and stable ownership across many ordered openings", async () => {
    const doors = [0, 1, 2, 3, 4, 5].map(i => rect("door", "door-" + i, 110 + i*45, 95, 20, 10));
    const plan = await compile([room, ...doors]);
    expect(plan.blockers).toEqual([]);
    const horizontal = plan.documents.filter(d => wall(d) && Array.isArray(d.data.c) &&
      d.data.c[1] === 100 && d.data.c[3] === 100);
    const spans = horizontal.map(d => {
      const c = d.data.c as number[];
      return [Math.min(c[0]!, c[2]!), Math.max(c[0]!, c[2]!)] as const;
    }).sort((a,b) => a[0] - b[0]);
    expect(spans[0]![0]).toBe(100);
    expect(spans.at(-1)![1]).toBe(400);
    expect(spans.reduce((total, [a,b]) => total + b-a, 0)).toBe(300);
    expect(spans.every(([a,b],i) => b>a && (i===0 || spans[i-1]![1]===a))).toBe(true);
    expect(plan.documents.every(d => d.runtimeId===null && d.ownership.stableId===d.stableId)).toBe(true);
    expect(serializeSceneFoundryPreview(await compile([...doors].reverse().concat(room)))).toBe(serializeSceneFoundryPreview(plan));
  });
  it("reports real compiler blockers in the desktop preview summary", async () => {
    const floating = rect("door", "floating", 180, 120, 60, 10);
    const blocked = await compile([room, floating]);
    const passing = await compile([room, north]);
    expect(formatFoundryPreviewStatus(blocked)).toContain("BLOCKED: DOOR_WALL_UNANCHORED:dbx:door:floating");
    expect(formatFoundryPreviewStatus(blocked)).not.toContain("PASS:");
    expect(formatFoundryPreviewStatus(blocked)).toContain("no write");
    expect(formatFoundryPreviewStatus(passing)).toMatch(/^PASS:/);
  });
});
