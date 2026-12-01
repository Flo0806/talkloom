// One context menu for the whole window: whoever is right-clicked fills it, `ContextMenu.vue`
// shows it at the pointer.

import { reactive } from "vue";

export type ContextItem =
  | { separator: true }
  | {
      separator?: false;
      label: string;
      action: () => void;
      /** Shown dimmed instead of left out, so the menu keeps its shape. */
      disabled?: boolean;
      destructive?: boolean;
      shortcut?: string;
    };

export const contextMenu = reactive({
  open: false,
  x: 0,
  y: 0,
  items: [] as ContextItem[],
});

export function openContextMenu(event: MouseEvent, items: ContextItem[]) {
  event.preventDefault();
  Object.assign(contextMenu, { open: true, x: event.clientX, y: event.clientY, items });
}

export function closeContextMenu() {
  contextMenu.open = false;
}
