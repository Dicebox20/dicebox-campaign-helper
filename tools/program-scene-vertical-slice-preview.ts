import { createHash } from "node:crypto";
import { lstat, mkdir, readFile, realpath, writeFile } from "node:fs/promises";
import { isAbsolute, relative, resolve } from "node:path";
import { compileSceneFoundryPreview } from "@dicebox/compiler";
import { fixtureScene } from "../apps/campaign-helper-desktop/src/fixture-scene.js";

export const fixtureBackground = {
  assetId: "dbx:asset:desktop-fixture-tram-calibration-graybox-v1",
  sourcePath: "assets/maps/ascendancy-tram-calibration-graybox-v1.png",
  foundryPath: "modules/dicebox-campaign-helper/assets/maps/ascendancy-tram-calibration-graybox-v1.png",
  sha256: "7adeb330329550eb18753187e8dbf001815bf22e056f14bc2cdc76188b0cf852",
  bytes: 20655,
} as const;
const legacyPlanSha256 = "10c4925a5eabdb7c0f6537440d2f083b1c999ca27fd6719f61f36eafed946c1e";
const sha256 = (bytes: Uint8Array | string): string => createHash("sha256").update(bytes).digest("hex");

function record(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown> : undefined;
}

export async function buildProgramSceneVerticalSlicePreview(assetBytes: Uint8Array, legacy: unknown) {
  const previous = record(legacy);
  const deployment = record(previous?.assetDeployment);
  const oldPlan = record(previous?.plan);
  if (previous?.packageId !== "dbx:package:program-scene-vertical-slice-v1"
    || previous.adapterVersion !== "0.1.0"
    || deployment?.sourcePath !== fixtureBackground.sourcePath
    || deployment?.foundryPath !== fixtureBackground.foundryPath
    || deployment?.sourceSha256 !== fixtureBackground.sha256
    || deployment?.sourceBytes !== fixtureBackground.bytes
    || oldPlan?.planSha256 !== legacyPlanSha256) {
    throw new Error("Historical fixture deployment identity changed; review before regeneration.");
  }
  const digest = sha256(assetBytes);
  if (digest !== fixtureBackground.sha256 || assetBytes.byteLength !== fixtureBackground.bytes) {
    throw new Error("Fixture background bytes do not match the recorded deployment.");
  }
  // Bind only the historical fixture's reviewed, immutable background.
  // This does not register an asset in any saved project or live Foundry world.
  const plan = await compileSceneFoundryPreview({
    projectId: "dbx:project:desktop-foundation",
    scene: { ...fixtureScene, background: { ...fixtureScene.background, assetId: fixtureBackground.assetId } },
    assets: [{
      sha256: digest,
      mediaType: "image/png",
      byteLength: assetBytes.byteLength,
      relativePath: `assets/sha256/${digest}`,
      registration: {
        assetId: fixtureBackground.assetId,
        role: "background",
        label: "Historical tram-calibration graybox fixture",
        provenance: "Exact v1 fixture deployment SHA-256 and byte count",
        approval: "approved",
      },
    }],
  });
  const wallCount = plan.documents.filter(document => document.documentType === "Wall").length;
  const reviewBlockers = [
    ...plan.blockers,
    "LEGACY_ADAPTER_REVIEW_REQUIRED",
    "RUNTIME_ADMISSION_NOT_ESTABLISHED",
  ];
  if (plan.planSha256 !== legacyPlanSha256) reviewBlockers.push("LEGACY_PLAN_IDENTITY_CHANGED");
  if (plan.documents.length !== 10) reviewBlockers.push("LEGACY_CANDIDATE_COUNT_CHANGED");
  if (wallCount !== 5) reviewBlockers.push("LEGACY_WALL_COUNT_CHANGED");
  for (const document of plan.documents) {
    if (document.documentType === "Tile" && !record(document.data.texture)?.src) {
      reviewBlockers.push("TILE_TEXTURE_UNBOUND:" + document.stableId);
    }
  }
  // Intentionally not a deployable v1 package: its identity and shape differ.
  return {
    schemaVersion: "0.1.0",
    operation: "dicebox.program-scene-vertical-slice.review-preview",
    previewId: "dbx:preview:program-scene-vertical-slice-topology-v2",
    status: "REVIEW_ONLY_BLOCKED" as const,
    noFoundryWrite: true as const,
    noLegacyPackageWrite: true as const,
    historicalDeployment: {
      packageId: "dbx:package:program-scene-vertical-slice-v1",
      adapterVersion: "0.1.0",
      planSha256: legacyPlanSha256,
      candidateCount: 10,
      wallCount: 5,
    },
    sourceAsset: { ...fixtureBackground },
    candidateCount: plan.documents.length,
    wallCount,
    reviewBlockers: [...new Set(reviewBlockers)].sort(),
    plan,
  };
}

// Validate each existing parent before creating a child. This is a bounded
// local-workspace guard, not a hostile-filesystem race or OS isolation claim.
async function ensureOwnedChildDirectory(parent: string, name: string): Promise<string> {
  const child = resolve(parent, name);
  try {
    await mkdir(child);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
  }
  const metadata = await lstat(child);
  if (!metadata.isDirectory() || metadata.isSymbolicLink()) {
    throw new Error("Preview output directory is not an owned regular directory.");
  }
  const actual = await realpath(child);
  const difference = relative(parent, actual);
  if (difference !== name || isAbsolute(difference)) {
    throw new Error("Preview output directory escapes the workspace.");
  }
  return actual;
}

export async function writeProgramSceneReviewPreview(root: string, preview: Awaited<ReturnType<typeof buildProgramSceneVerticalSlicePreview>>) {
  const canonicalRoot = await realpath(root);
  const workDir = await ensureOwnedChildDirectory(canonicalRoot, "work");
  const realOutputDir = await ensureOwnedChildDirectory(workDir, "program-scene-vertical-slice-preview");
  const contents = JSON.stringify(preview, null, 2) + "\n";
  const outputPath = resolve(realOutputDir, `preview-${sha256(contents)}.json`);
  let created = true;
  try {
    await writeFile(outputPath, contents, { encoding: "utf8", flag: "wx" });
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
    const existing = await lstat(outputPath); if (!existing.isFile() || existing.isSymbolicLink() || await readFile(outputPath, "utf8") !== contents) {
      throw new Error("Existing preview artifact differs; refusing to overwrite it.");
    }
    created = false;
  }
  return { outputPath, sha256: sha256(contents), created };
}
