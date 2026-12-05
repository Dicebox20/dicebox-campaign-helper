/**
 * Preserve a pending approval review across unrelated chat turns.
 * Only an incoming review of the same kind replaces it.
 * Explicit approval, dismissal and rejection clear the state separately.
 */
export function retainPendingDevelopmentReview<T>(
  current: T | null,
  incoming: T | null,
): T | null {
  return incoming ?? current;
}
