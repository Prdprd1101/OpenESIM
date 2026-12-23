export interface UndoHistory<T> {
  past: T[];
  future: T[];
  maxDepth: number;
}

export function createUndoHistory<T>(maxDepth = 50): UndoHistory<T> {
  return { past: [], future: [], maxDepth };
}

export function pushUndoSnapshot<T>(history: UndoHistory<T>, snapshot: T): UndoHistory<T> {
  const cloned = structuredClone(snapshot);
  const past = [...history.past, cloned];
  if (past.length > history.maxDepth) {
    past.shift();
  }
  return {
    ...history,
    past,
    future: [],
  };
}

export function undoSnapshot<T>(
  history: UndoHistory<T>,
  current: T,
): { history: UndoHistory<T>; value: T | null } {
  if (history.past.length === 0) {
    return { history, value: null };
  }
  const past = history.past.slice(0, -1);
  const previous = structuredClone(history.past[history.past.length - 1]);
  const future = [...history.future, structuredClone(current)];
  return {
    history: { ...history, past, future },
    value: previous,
  };
}

export function redoSnapshot<T>(
  history: UndoHistory<T>,
  current: T,
): { history: UndoHistory<T>; value: T | null } {
  if (history.future.length === 0) {
    return { history, value: null };
  }
  const future = history.future.slice(0, -1);
  const next = structuredClone(history.future[history.future.length - 1]);
  const past = [...history.past, structuredClone(current)];
  if (past.length > history.maxDepth) {
    past.shift();
  }
  return {
    history: { ...history, past, future },
    value: next,
  };
}
