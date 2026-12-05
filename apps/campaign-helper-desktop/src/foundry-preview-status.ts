import type { SceneFoundryPreview } from "@dicebox/compiler";

export function formatFoundryPreviewStatus(preview: Pick<SceneFoundryPreview, "documents" | "planSha256" | "blockers">): string {
  const summary = `${preview.documents.length} candidates · ${preview.planSha256.slice(0, 12)}… · foreign/unknown preserved · no write`;
  return preview.blockers.length > 0
    ? `BLOCKED: ${preview.blockers.join(", ")} · ${summary}`
    : `PASS: ${summary}`;
}
