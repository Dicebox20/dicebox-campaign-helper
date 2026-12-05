/** Local UI publication guard. It does not cancel requests or authorize tools. */
export function createScopedResultGuard() {
  let generation = 0;
  return {
    capture: () => generation,
    begin: () => ++generation,
    invalidate: () => { generation += 1; },
    publish(token: number, commit: () => void): boolean {
      if (token !== generation) return false;
      commit();
      return true;
    },
  };
}
