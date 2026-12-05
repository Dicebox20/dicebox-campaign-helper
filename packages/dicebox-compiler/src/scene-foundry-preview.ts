import { isStableDiceBoxId } from "@dicebox/core";
import { validateSceneDocument, type SceneDocument, type SceneEntity } from "@dicebox/scene";

export type ProjectAssetReference = Readonly<{
  sha256: string;
  mediaType: string;
  byteLength: number;
  relativePath: string;
  registration?: Readonly<{
    assetId: string;
    role: "background" | "handout" | "audio" | "token";
    label: string;
    provenance: string;
    approval: "approved";
  }>;
}>;

export type FoundryDocumentCandidate = Readonly<{
  stableId: string;
  documentType: "Scene" | "Level" | "Wall" | "Region" | "Tile";
  operation: "create-candidate" | "update-candidate";
  parentStableId: string | null;
  foundryApi: string;
  runtimeId: null;
  data: Readonly<Record<string, unknown>>;
  ownership: Readonly<{
    moduleId: "dicebox-campaign-helper";
    stableId: string;
  }>;
}>;

export type SceneFoundryPreview = Readonly<{
  schemaVersion: "0.1.0";
  operation: "dicebox.scene.compile-foundry-preview";
  projectId: string;
  sceneId: string;
  sourceRevision: number;
  target: Readonly<{
    foundryVersion: "14.367";
    systemId: "dnd5e";
    systemVersion: "5.3.3";
  }>;
  documents: readonly FoundryDocumentCandidate[];
  preservation: Readonly<{
    foreign: "preserve";
    unknown: "preserve";
    runtimeOwned: "preserve";
    cleanup: "disabled";
  }>;
  mutation: "disabled-until-exact-runtime-gate";
  noWrite: true;
  blockers: readonly string[];
  planSha256: string;
}>;

function candidate(
  stableId: string,
  documentType: FoundryDocumentCandidate["documentType"],
  operation: FoundryDocumentCandidate["operation"],
  parentStableId: string | null,
  foundryApi: string,
  data: Readonly<Record<string, unknown>>,
): FoundryDocumentCandidate {
  return {
    stableId,
    documentType,
    operation,
    parentStableId,
    foundryApi,
    runtimeId: null,
    data,
    ownership: { moduleId: "dicebox-campaign-helper", stableId },
  };
}

function localKey(entity: SceneEntity): string {
  return entity.id.split(":").slice(2).join("-").replaceAll(/[^a-zA-Z0-9-]/g, "-").toLowerCase();
}

function rectanglePoints(entity: SceneEntity): readonly (readonly [number, number])[] {
  return [
    [entity.x, entity.y],
    [entity.x + entity.width, entity.y],
    [entity.x + entity.width, entity.y + entity.height],
    [entity.x, entity.y + entity.height],
    [entity.x, entity.y],
  ];
}

function roomWalls(scene: SceneDocument, room: SceneEntity): FoundryDocumentCandidate[] {
  const key = localKey(room);
  const x1 = room.x;
  const y1 = room.y;
  const x2 = room.x + room.width;
  const y2 = room.y + room.height;
  return [
    ["north", [x1, y1, x2, y1]],
    ["east", [x2, y1, x2, y2]],
    ["south", [x2, y2, x1, y2]],
    ["west", [x1, y2, x1, y1]],
  ].map(([side, coordinates]) => {
    const stableId = `dbx:wall:${key}-${side as string}`;
    return candidate(stableId, "Wall", "create-candidate", scene.id, "scene.createEmbeddedDocuments(\"Wall\", data)", {
      c: coordinates,
      door: 0,
      move: 20,
      sight: 20,
      flags: { "dicebox-campaign-helper": { stableId } },
    });
  });
}

function entityCandidate(scene: SceneDocument, entity: SceneEntity): FoundryDocumentCandidate[] {
  const key = localKey(entity);
  if (entity.kind === "room") return roomWalls(scene, entity);
  if (entity.kind === "door") {
    const stableId = `dbx:wall:${key}`;
    const horizontal = entity.width >= entity.height;
    const coordinates = horizontal
      ? [entity.x, entity.y + entity.height / 2, entity.x + entity.width, entity.y + entity.height / 2]
      : [entity.x + entity.width / 2, entity.y, entity.x + entity.width / 2, entity.y + entity.height];
    return [candidate(stableId, "Wall", "create-candidate", scene.id, "scene.createEmbeddedDocuments(\"Wall\", data)", {
      c: coordinates,
      door: 1,
      ds: 0,
      move: 20,
      sight: 20,
      flags: { "dicebox-campaign-helper": { stableId, sourceEntityId: entity.id } },
    })];
  }
  if (entity.kind === "region") {
    const stableId = entity.id;
    return [candidate(stableId, "Region", "create-candidate", scene.id, "scene.createEmbeddedDocuments(\"Region\", data)", {
      name: entity.name,
      shapes: [{ type: "polygon", points: rectanglePoints(entity).flat(), hole: false }],
      flags: { "dicebox-campaign-helper": { stableId } },
    })];
  }
  const stableId = `dbx:tile:${key}`;
  return [candidate(stableId, "Tile", "create-candidate", scene.id, "scene.createEmbeddedDocuments(\"Tile\", data)", {
    x: entity.x,
    y: entity.y,
    width: entity.width,
    height: entity.height,
    texture: { src: null },
    flags: { "dicebox-campaign-helper": { stableId, sourceEntityId: entity.id } },
  })];
}

// The scene document supplies authored geometry. Only an exact, unambiguous
// collinear anchor permits an opening; never snap a door or infer a room link.
type WallAxis = Readonly<{
  axis: "horizontal" | "vertical";
  line: number;
  start: number;
  end: number;
  forward: boolean;
}>;
type WallSegment = Readonly<{ document: FoundryDocumentCandidate; axis: WallAxis }>;

function wallAxis(document: FoundryDocumentCandidate): WallAxis {
  const c = document.data.c;
  if (!Array.isArray(c) || c.length !== 4 || !c.every(Number.isFinite)) {
    throw new Error("Invalid generated wall coordinates.");
  }
  const [x1, y1, x2, y2] = c as [number, number, number, number];
  if (y1 === y2 && x1 !== x2) {
    return { axis: "horizontal", line: y1, start: Math.min(x1, x2), end: Math.max(x1, x2), forward: x1 < x2 };
  }
  if (x1 === x2 && y1 !== y2) {
    return { axis: "vertical", line: x1, start: Math.min(y1, y2), end: Math.max(y1, y2), forward: y1 < y2 };
  }
  throw new Error("Generated wall must be a nonzero axis-aligned segment.");
}

function overlaps(a: WallAxis, b: WallAxis): boolean {
  return a.axis === b.axis && a.line === b.line && Math.max(a.start, b.start) < Math.min(a.end, b.end);
}

function crossesDoorInterior(door: WallAxis, other: WallAxis): boolean {
  return door.axis !== other.axis && other.line > door.start && other.line < door.end
    && door.line >= other.start && door.line <= other.end;
}

function doorSourceId(document: FoundryDocumentCandidate): string {
  // These flags are constructed locally by entityCandidate, not model-supplied.
  const flags = document.data.flags as Record<string, { sourceEntityId?: string }>;
  const id = flags["dicebox-campaign-helper"]?.sourceEntityId;
  if (!id) throw new Error("Generated door has no source entity identity.");
  return id;
}

function splitSolidWall(wall: WallSegment, cuts: readonly WallSegment[]): FoundryDocumentCandidate[] {
  if (cuts.length === 0) return [wall.document];
  const { axis } = wall;
  const ordered = [...cuts].sort((a, b) => a.axis.start - b.axis.start || a.document.stableId.localeCompare(b.document.stableId));
  const gaps: { start: number; end: number; after: WallSegment | undefined; before: WallSegment | undefined }[] = [];
  let cursor = axis.start;
  let previous: WallSegment | undefined;
  for (const cut of ordered) {
    if (cursor < cut.axis.start) gaps.push({ start: cursor, end: cut.axis.start, after: previous, before: cut });
    cursor = cut.axis.end;
    previous = cut;
  }
  if (cursor < axis.end) gaps.push({ start: cursor, end: axis.end, after: previous, before: undefined });
  if (!axis.forward) gaps.reverse();
  return gaps.map((gap, index) => {
    const start = axis.forward ? gap.start : gap.end;
    const end = axis.forward ? gap.end : gap.start;
    const anchor = axis.forward ? gap.after : gap.before;
    // Retain the original wall ID on its first directed residual. Additional
    // residuals are keyed to the preceding door, not their array position.
    // This is a create-only preview, not authorization to delete/update live IDs.
    if (index !== 0 && !anchor) throw new Error("Missing opening identity for split wall.");
    const stableId = index === 0 ? wall.document.stableId
      : wall.document.stableId + "-after-" + anchor!.document.stableId.slice("dbx:wall:".length);
    const c = axis.axis === "horizontal" ? [start, axis.line, end, axis.line] : [axis.line, start, axis.line, end];
    return candidate(stableId, "Wall", wall.document.operation, wall.document.parentStableId, wall.document.foundryApi, {
      ...wall.document.data, c,
      flags: { "dicebox-campaign-helper": { stableId, sourceWallStableId: wall.document.stableId } },
    });
  });
}

function resolveDoorTopology(documents: readonly FoundryDocumentCandidate[], blockers: string[]): FoundryDocumentCandidate[] {
  const solids: WallSegment[] = documents.filter(d => d.documentType === "Wall" && d.data.door === 0)
    .map(document => ({ document, axis: wallAxis(document) }));
  const doors: WallSegment[] = documents.filter(d => d.documentType === "Wall" && d.data.door === 1)
    .map(document => ({ document, axis: wallAxis(document) }));
  const blocked = new Set<string>();
  const anchors = new Map<WallSegment, WallSegment>();
  const report = (door: WallSegment, code: string) => {
    const diagnostic = code + ":" + doorSourceId(door.document);
    if (!blockers.includes(diagnostic)) blockers.push(diagnostic);
    blocked.add(door.document.stableId);
  };

  for (const door of doors) {
    const matches = solids.filter(wall => overlaps(door.axis, wall.axis));
    const [match] = matches;
    if (!match) report(door, "DOOR_WALL_UNANCHORED");
    else if (matches.length !== 1) report(door, "DOOR_WALL_AMBIGUOUS");
    else if (door.axis.start < match.axis.start || door.axis.end > match.axis.end) report(door, "DOOR_WALL_PARTIAL");
    else {
      anchors.set(door, match);
      if (solids.some(wall => crossesDoorInterior(door.axis, wall.axis))) report(door, "DOOR_WALL_CROSSING");
    }
  }
  for (let i = 0; i < doors.length; i++) {
    const a = doors[i]!;
    for (let j = i + 1; j < doors.length; j++) {
      const b = doors[j]!;
      if (overlaps(a.axis, b.axis)) {
        report(a, "DOOR_WALL_OVERLAP");
        report(b, "DOOR_WALL_OVERLAP");
      } else if (crossesDoorInterior(a.axis, b.axis) || crossesDoorInterior(b.axis, a.axis)) {
        report(a, "DOOR_WALL_CROSSING");
        report(b, "DOOR_WALL_CROSSING");
      }
    }
  }
  const cutsByWall = new Map<WallSegment, WallSegment[]>();
  for (const [door, wall] of anchors) {
    if (blocked.has(door.document.stableId)) continue;
    const cuts = cutsByWall.get(wall) ?? [];
    cuts.push(door);
    cutsByWall.set(wall, cuts);
  }
  const solidDocuments = new Set(solids.map(wall => wall.document));
  return [
    ...documents.filter(document => !solidDocuments.has(document)),
    ...solids.flatMap(wall => splitSolidWall(wall, cutsByWall.get(wall) ?? [])),
  ].sort((left, right) => left.stableId.localeCompare(right.stableId));
}

function assertUniqueDocuments(documents: readonly FoundryDocumentCandidate[]): void {
  if (new Set(documents.map(document => document.stableId)).size !== documents.length) {
    throw new Error("Scene preview contains duplicate generated document stable IDs.");
  }
}

function canonicalJson(value: unknown): string {
  if (value === null || typeof value !== "object") return JSON.stringify(value);
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(",")}]`;
  const record = value as Record<string, unknown>;
  return `{${Object.keys(record).sort().map((key) => `${JSON.stringify(key)}:${canonicalJson(record[key])}`).join(",")}}`;
}

async function sha256(value: string): Promise<string> {
  const bytes = new TextEncoder().encode(value);
  const digest = await globalThis.crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function compileSceneFoundryPreview(input: {
  readonly projectId: string;
  readonly scene: SceneDocument;
  readonly assets: readonly ProjectAssetReference[];
}): Promise<SceneFoundryPreview> {
  if (!/^dbx:project:[a-z0-9-]+$/.test(input.projectId)) throw new Error("Project ID must use the canonical dbx:project namespace.");
  const errors = validateSceneDocument(input.scene);
  if (errors.length > 0) throw new Error(`Scene cannot compile: ${errors.join(" ")}`);
  // Reject values which cannot be represented faithfully in the preview.
  if (![input.scene.width, input.scene.height, input.scene.background.gridSize].every(Number.isFinite)
    || !Number.isInteger(input.scene.background.color)
    || input.scene.background.color < 0 || input.scene.background.color > 0xffffff) {
    throw new Error("Scene preview dimensions, grid or background color are invalid.");
  }
  if (!isStableDiceBoxId(input.scene.id) || input.scene.entities.some((entity) => !isStableDiceBoxId(entity.id))) {
    throw new Error("Scene preview requires canonical DiceBox scene and entity IDs.");
  }
  const assets = [...input.assets].sort((left, right) => (left.registration?.assetId ?? left.sha256).localeCompare(right.registration?.assetId ?? right.sha256));
  const assetIds = new Set<string>();
  for (const asset of assets) {
    if (!/^[0-9a-f]{64}$/.test(asset.sha256) || !Number.isSafeInteger(asset.byteLength) || asset.byteLength <= 0 || asset.relativePath !== `assets/sha256/${asset.sha256}`) {
      throw new Error("Project asset reference is not content-addressed.");
    }
    if (asset.registration) {
      if (!/^dbx:asset:[a-z0-9][a-z0-9._-]*$/.test(asset.registration.assetId)
        || !["background", "handout", "audio", "token"].includes(asset.registration.role)
        || asset.registration.approval !== "approved"
        || !asset.registration.label
        || !asset.registration.provenance
        || assetIds.has(asset.registration.assetId)) {
        throw new Error("Project asset registration is invalid or duplicated.");
      }
      assetIds.add(asset.registration.assetId);
    }
  }
  const backgroundAssetId = input.scene.background.assetId;
  const background = backgroundAssetId
    ? assets.find((asset) => asset.registration?.assetId === backgroundAssetId && asset.registration.role === "background")
    : undefined;
  const blockers: string[] = [];
  if (backgroundAssetId && !background) blockers.push("BACKGROUND_ASSET_MISSING");
  if (!backgroundAssetId) blockers.push("BACKGROUND_ASSET_UNBOUND");
  const sceneCandidate = candidate(input.scene.id, "Scene", "create-candidate", null, "Scene.create(data)", {
    name: input.scene.name,
    width: input.scene.width,
    height: input.scene.height,
    grid: { type: 1, size: input.scene.background.gridSize },
    backgroundColor: `#${input.scene.background.color.toString(16).padStart(6, "0")}`,
    flags: { "dicebox-campaign-helper": { stableId: input.scene.id, sourceRevision: input.scene.revision } },
  });
  const levelStableId = `${input.scene.id}:initial-level`;
  const levelCandidate = candidate(levelStableId, "Level", "update-candidate", input.scene.id, "scene.initialLevel.update(data)", {
    background: { src: background?.relativePath ?? null },
    flags: { "dicebox-campaign-helper": { stableId: levelStableId, sourceAssetId: background?.registration?.assetId ?? null, sourceAssetSha256: background?.sha256 ?? null } },
  });
  const generated = [sceneCandidate, levelCandidate, ...input.scene.entities.flatMap((entity) => entityCandidate(input.scene, entity))];
  // Check pre-split identities, including walls that may be fully opened.
  assertUniqueDocuments(generated);
  const documents = resolveDoorTopology(generated, blockers);
  assertUniqueDocuments(documents);
  const withoutHash = {
    schemaVersion: "0.1.0" as const,
    operation: "dicebox.scene.compile-foundry-preview" as const,
    projectId: input.projectId,
    sceneId: input.scene.id,
    sourceRevision: input.scene.revision,
    target: { foundryVersion: "14.367" as const, systemId: "dnd5e" as const, systemVersion: "5.3.3" as const },
    documents,
    preservation: { foreign: "preserve" as const, unknown: "preserve" as const, runtimeOwned: "preserve" as const, cleanup: "disabled" as const },
    mutation: "disabled-until-exact-runtime-gate" as const,
    noWrite: true as const,
    blockers: blockers.sort(),
  };
  return { ...withoutHash, planSha256: await sha256(canonicalJson(withoutHash)) };
}

export function serializeSceneFoundryPreview(preview: SceneFoundryPreview): string {
  return canonicalJson(preview);
}
