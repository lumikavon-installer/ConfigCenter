import type { MouseEvent } from "react";
import {
  getCurrentWindow,
  type Window as TauriWindow,
} from "@tauri-apps/api/window";

export function withDesktopWindow(action: (win: TauriWindow) => Promise<unknown>) {
  try {
    void action(getCurrentWindow()).catch(() => {});
  } catch {
    /* Browser previews have no desktop window. */
  }
}

export function dragTitlebar(
  event: MouseEvent<HTMLElement>,
  toggleMaximize?: () => void,
) {
  if (
    event.button !== 0 ||
    event.defaultPrevented ||
    (event.target as Element).closest(
      "button, a, input, select, textarea, [role='button'], [contenteditable='true'], [data-no-drag]",
    )
  )
    return;
  event.preventDefault();
  if (event.detail === 2) toggleMaximize?.();
  else if (event.detail === 1) withDesktopWindow((win) => win.startDragging());
}

export const resizeDirections = [
  "North",
  "NorthEast",
  "East",
  "SouthEast",
  "South",
  "SouthWest",
  "West",
  "NorthWest",
] as const;

export function resizeWindow(
  event: MouseEvent<HTMLElement>,
  direction: (typeof resizeDirections)[number],
) {
  if (event.button !== 0) return;
  event.preventDefault();
  event.stopPropagation();
  withDesktopWindow((win) => win.startResizeDragging(direction));
}

export function blockNativeContextMenu() {
  const prevent = (event: Event) => event.preventDefault();
  document.addEventListener("contextmenu", prevent);
  return () => document.removeEventListener("contextmenu", prevent);
}
