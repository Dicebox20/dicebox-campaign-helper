/** Conversational routing for currently supported native Scene translation proposals. */
export function isSupportedSceneTranslationIntent(prompt: string, entityNames: readonly string[]): boolean {
  const text = prompt.trim();
  if (!text || text.length > 1200) return false;
  if (!/\b(move|shift|translate|reposition|nudge)\b/i.test(text)) return false;
  if (/^(how|why|what|when|where|who|which|explain|describe|tell\s+me|show\s+me\s+how|is\s+there|are\s+there|should\s+i)\b/i.test(text)) return false;
  if (/^(?:(?:please|kindly)\s+)?(?:apply|commit|undo|redo|recover|retry|fix)\b/i.test(text)) return false;
  if (/\b(?:don't|do\s+not|never|avoid|without)\b.{0,35}\b(?:move|shift|translate|reposition|nudge)\b/i.test(text)) return false;
  if (/\btranslate\s+(?:(?:this|the|a)\s+)?(?:text|description|language|sentence)\b/i.test(text)) return false;

  // No scene creation is implemented in the typed tool: only existing entities.
  if (/\b(?:wall|door|room|tile|token|region|light|object|entity|altar|apparatus|fixture|furniture|actor|selected|map\s+object)\b/i.test(text)) {
    return true;
  }
  const normalized = " " + text.toLowerCase().replace(/[^a-z0-9]+/g, " ").trim() + " ";
  return entityNames.some((name) => {
    const key = name.toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();
    // A possessive owner name can refer to a different target.
    const lower = text.toLowerCase();
    const rawName = name.trim().toLowerCase();
    const possessive = lower.includes(rawName + "'s") || lower.includes(rawName + "’s");
    return key.length >= 3 && !possessive && normalized.includes(" " + key + " ");
  });
}

/** The native tool selector only advertises a SceneCommand under this exact intent prefix.
 * User language stays part of the model proposal; the resulting candidate is still
 * untrusted, unapproved, and checked against the independently saved Scene.
 */
export type NativeSceneProposalTarget = Readonly<{ id: string; name: string; locked: boolean }>;
/** Supply bounded, lower-trust UI metadata only; native Rust must reread exact saved project/Scene. */
export function buildNativeSceneProposalIntent(
  prompt: string,
  selection: Readonly<{ baseRevision: number; targets: readonly NativeSceneProposalTarget[] }>,
): string {
  const text = prompt.trim();
  if (!text || text.length > 1200) throw new Error("Scene proposal prompt is empty or too long.");
  if (!Number.isSafeInteger(selection.baseRevision) || selection.baseRevision < 0) {
    throw new Error("Native proposal requires an exact nonnegative saved Scene revision.");
  }
  const known = new Set<string>();
  const eligible = selection.targets.filter((target) => {
    if (target.locked || typeof target.name !== "string" ||
        !/^[\p{L}\p{N}][\p{L}\p{N} _.'-]{0,79}$/u.test(target.name.trim()) ||
        !/^dbx:[A-Za-z0-9_.:-]{1,150}$/.test(target.id) || known.has(target.id)) return false;
    known.add(target.id);
    return true;
  }).slice(0, 12);
  if (eligible.length === 0) throw new Error("No eligible unlocked saved Scene target is available.");
  const idHints = eligible.map((target) => target.name.trim() + " = " + target.id).join("; ");
  const native = "Propose dch.propose_scene_command now. " +
    "Use exact saved baseRevision " + selection.baseRevision +
    " and one eligible unlocked entityId: " + idHints + ". " +
    "Return only an unapproved no-write typed candidate. User request: " + text;
  if (native.length > 1200) throw new Error("Bounded native Scene proposal context exceeds request limit.");
  return native;
}
