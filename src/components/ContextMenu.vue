<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { closeContextMenu, contextMenu, type ContextItem } from "../contextMenu";

const menu = ref<HTMLElement>();
const position = ref({ left: 0, top: 0 });

// Opens at the pointer, moved inwards when it would leave the window.
watch(
  () => [contextMenu.open, contextMenu.x, contextMenu.y],
  async () => {
    if (!contextMenu.open) return;
    position.value = { left: contextMenu.x, top: contextMenu.y };
    await nextTick();
    const box = menu.value?.getBoundingClientRect();
    if (!box) return;
    position.value = {
      left: Math.min(contextMenu.x, window.innerWidth - box.width - 8),
      top: Math.min(contextMenu.y, window.innerHeight - box.height - 8),
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape);
    window.addEventListener("blur", closeContextMenu);
  },
);

function outside(event: Event) {
  if (!menu.value?.contains(event.target as Node)) close();
}
function escape(event: KeyboardEvent) {
  if (event.key === "Escape") close();
}
function close() {
  closeContextMenu();
  document.removeEventListener("pointerdown", outside, true);
  document.removeEventListener("keydown", escape);
  window.removeEventListener("blur", closeContextMenu);
}
onBeforeUnmount(close);

function choose(item: ContextItem) {
  if (item.separator || item.disabled) return;
  close();
  item.action();
}
</script>

<template>
  <Transition name="menu">
    <ul
      v-if="contextMenu.open"
      ref="menu"
      class="menu glass"
      role="menu"
      :style="{ left: `${position.left}px`, top: `${position.top}px` }"
      @contextmenu.prevent
    >
      <template v-for="(item, i) in contextMenu.items" :key="i">
        <li v-if="item.separator" class="separator" role="separator" />
        <li v-else>
          <button
            role="menuitem"
            :class="{ destructive: item.destructive }"
            :disabled="item.disabled"
            @click="choose(item)"
          >
            <span>{{ item.label }}</span>
            <kbd v-if="item.shortcut">{{ item.shortcut }}</kbd>
          </button>
        </li>
      </template>
    </ul>
  </Transition>
</template>

<style scoped>
.menu {
  position: fixed;
  z-index: 50;
  min-width: 220px;
  margin: 0;
  padding: 5px;
  list-style: none;
  border-radius: var(--radius-md);
  background: var(--glass-strong);
  transform-origin: top left;
}

button {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
  padding: 6px 10px;
  border-radius: 7px;
  text-align: left;
  white-space: nowrap;
}

button:hover:not(:disabled) {
  color: white;
  background: var(--accent);
}

button:disabled {
  color: var(--text-3);
  cursor: default;
}

button.destructive {
  color: var(--record);
}

button.destructive:hover:not(:disabled) {
  color: white;
  background: var(--record);
}

kbd {
  font: inherit;
  font-size: 12px;
  color: var(--text-3);
}

button:hover:not(:disabled) kbd {
  color: rgb(255 255 255 / 0.75);
}

.separator {
  height: 1px;
  margin: 5px 8px;
  background: var(--glass-edge);
}

.menu-enter-active {
  transition:
    opacity 120ms ease,
    transform 120ms var(--ease);
}

.menu-leave-active {
  transition: opacity 80ms ease;
  pointer-events: none;
}

.menu-enter-from {
  opacity: 0;
  transform: scale(0.97);
}

.menu-leave-to {
  opacity: 0;
}
</style>
