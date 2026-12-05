export type BuildIdentity = {
  packageVersion: string;
  sourceRevision: string | null;
  checkoutState: "clean" | "modified" | "unknown";
  frontendMode: "build" | "serve" | "unknown";
};

declare const __DCH_BUILD_IDENTITY__: unknown;

// This metadata describes the frontend at bundle time, not native release acceptance.
export function normalizeBuildIdentity(value: unknown): BuildIdentity {
  const fallback: BuildIdentity = {
    packageVersion: "Unknown", sourceRevision: null, checkoutState: "unknown", frontendMode: "unknown",
  };
  if (!value || typeof value !== "object") return fallback;
  const raw = value as Record<string, unknown>;
  const packageVersion = typeof raw.packageVersion === "string" &&
    /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.+-]+)?$/.test(raw.packageVersion) ? raw.packageVersion : "Unknown";
  const sourceRevision = typeof raw.sourceRevision === "string" &&
    /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(raw.sourceRevision) ? raw.sourceRevision : null;
  const checkoutState = sourceRevision && (raw.checkoutState === "clean" || raw.checkoutState === "modified")
    ? raw.checkoutState : "unknown";
  const frontendMode = raw.frontendMode === "build" || raw.frontendMode === "serve" ? raw.frontendMode : "unknown";
  return { packageVersion, sourceRevision, checkoutState, frontendMode };
}

export const BUILD_IDENTITY = normalizeBuildIdentity(
  typeof __DCH_BUILD_IDENTITY__ === "undefined" ? undefined : __DCH_BUILD_IDENTITY__,
);
