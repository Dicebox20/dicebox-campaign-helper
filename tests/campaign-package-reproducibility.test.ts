import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { createCurrentCampaignPackage } from "@dicebox/compiler";

describe("Ascendancy campaign package reproducibility", () => {
  it("regenerates the reviewed four-scene artifact without dropping projections", () => {
    const generated = createCurrentCampaignPackage();
    const shipped = readFileSync(new URL("../packages/dicebox-foundry/ascendancy-campaign-package.json", import.meta.url), "utf8");
    expect(JSON.stringify(generated, null, 2) + "\n").toBe(shipped);
    expect(generated.assets.bound.every(asset => asset.status === "scene-bound")).toBe(true);
    expect(generated.staticBackgroundObjectPreview.objects).toHaveLength(29);
    expect(generated.blockers.map(blocker => blocker.blockerId)).toEqual([
      "dbx:blocker:exact-foundry-runtime",
      "dbx:blocker:regionwright-integration-receipt",
    ]);
    expect(generated.mutation).toBe("disabled-until-exact-runtime-gate");
  });
});
