import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { buildProgramSceneVerticalSlicePreview, fixtureBackground, writeProgramSceneReviewPreview } from "./program-scene-vertical-slice-preview.js";

const root = resolve(import.meta.dirname, "..");
const assetBytes = await readFile(resolve(root, fixtureBackground.sourcePath));
const historicalPackage = JSON.parse(await readFile(resolve(root, "packages/dicebox-foundry/program-scene-vertical-slice-package.json"), "utf8")) as unknown;
const preview = await buildProgramSceneVerticalSlicePreview(assetBytes, historicalPackage);
const output = await writeProgramSceneReviewPreview(root, preview);
console.log(JSON.stringify({
  operation: preview.operation,
  status: preview.status,
  ...output,
  planSha256: preview.plan.planSha256,
  candidateCount: preview.candidateCount,
  wallCount: preview.wallCount,
  reviewBlockers: preview.reviewBlockers,
  noFoundryWrite: preview.noFoundryWrite,
  noLegacyPackageWrite: preview.noLegacyPackageWrite,
}, null, 2));
