export interface ShortcutHandlers {
  onEscape: () => void;
  onWire: () => void;
  onRotate: () => void;
  onNetLabel: () => void;
  onDelete: () => void;
  onRunSim: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFitToPage: () => void;
  onSpaceChange: (down: boolean) => void;
  onNewTab?: () => void;
  onSave?: () => void;
  onSaveAs?: () => void;
  onCopy?: () => void;
  onPaste?: () => void;
  onSelectAll?: () => void;
  onReloadFromDisk?: () => void;
}

export function isInputFocused(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

export function attachCanvasShortcuts(handlers: ShortcutHandlers): () => void {
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "F8") {
      e.preventDefault();
      handlers.onRunSim();
      return;
    }
    if (e.key === "F5" && handlers.onReloadFromDisk) {
      e.preventDefault();
      handlers.onReloadFromDisk();
      return;
    }

    if (isInputFocused(e.target)) return;

    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    const code = e.code;

    // Support both English and Thai keyboard layouts on Windows via e.code
    if (ctrl && (key === "z" || code === "KeyZ")) {
      e.preventDefault();
      if (e.shiftKey) {
        handlers.onRedo();
      } else {
        handlers.onUndo();
      }
    } else if (ctrl && (key === "y" || code === "KeyY")) {
      e.preventDefault();
      handlers.onRedo();
    } else if (ctrl && (key === "s" || code === "KeyS")) {
      e.preventDefault();
      if (e.shiftKey && handlers.onSaveAs) {
        handlers.onSaveAs();
      } else if (handlers.onSave) {
        handlers.onSave();
      }
    } else if (ctrl && (key === "n" || code === "KeyN") && handlers.onNewTab) {
      e.preventDefault();
      handlers.onNewTab();
    } else if (ctrl && (key === "c" || code === "KeyC") && handlers.onCopy) {
      e.preventDefault();
      handlers.onCopy();
    } else if (ctrl && (key === "v" || code === "KeyV") && handlers.onPaste) {
      e.preventDefault();
      handlers.onPaste();
    } else if (ctrl && (key === "a" || code === "KeyA") && handlers.onSelectAll) {
      e.preventDefault();
      handlers.onSelectAll();
    } else if (e.key === " ") {
      e.preventDefault();
      handlers.onSpaceChange(true);
    } else if (e.key === "Escape") {
      e.preventDefault();
      handlers.onEscape();
    } else if (!ctrl && (key === "w" || code === "KeyW")) {
      e.preventDefault();
      handlers.onWire();
    } else if (!ctrl && (key === "r" || code === "KeyR")) {
      e.preventDefault();
      handlers.onRotate();
    } else if (!ctrl && (key === "n" || code === "KeyN")) {
      e.preventDefault();
      handlers.onNetLabel();
    } else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      handlers.onDelete();
    } else if (e.key === "+" || e.key === "=") {
      e.preventDefault();
      handlers.onZoomIn();
    } else if (e.key === "-") {
      e.preventDefault();
      handlers.onZoomOut();
    } else if (e.key === "Home") {
      e.preventDefault();
      handlers.onFitToPage();
    }
  };

  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key === " ") {
      handlers.onSpaceChange(false);
    }
  };

  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("keyup", onKeyUp);
  return () => {
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("keyup", onKeyUp);
  };
}
