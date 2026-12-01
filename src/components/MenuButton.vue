<!-- A small "..." button with a popover menu, closed by any click outside or by Escape. -->
<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";

export type MenuItem = { label: string; danger?: boolean; checked?: boolean; action: () => void };

withDefaults(defineProps<{ items: MenuItem[]; label?: string; up?: boolean }>(), { up: false });

const open = ref(false);
const root = ref<HTMLElement>();

function outside(event: Event) {
  if (!root.value?.contains(event.target as Node)) open.value = false;
}
function escape(event: KeyboardEvent) {
  if (event.key === "Escape") open.value = false;
}

function stopListening() {
  document.removeEventListener("pointerdown", outside);
  document.removeEventListener("keydown", escape);
}

watch(open, (isOpen) => {
  if (!isOpen) return stopListening();
  document.addEventListener("pointerdown", outside);
  document.addEventListener("keydown", escape);
});
onBeforeUnmount(stopListening);

function choose(item: MenuItem) {
  open.value = false;
  item.action();
}
</script>

<template>
  <div ref="root" class="menu">
    <button
      class="trigger"
      :class="{ on: open }"
      :title="label ?? 'Mehr'"
      :aria-label="label ?? 'Mehr'"
      aria-haspopup="menu"
      :aria-expanded="open"
      @click="open = !open"
    >
      <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
        <circle cx="4.5" cy="10" r="1.6" />
        <circle cx="10" cy="10" r="1.6" />
        <circle cx="15.5" cy="10" r="1.6" />
      </svg>
    </button>
    <Transition name="pop">
      <ul v-if="open" class="list glass" :class="{ up }" role="menu">
        <li v-for="item in items" :key="item.label">
          <button role="menuitem" :class="{ danger: item.danger }" @click="choose(item)">
            <span class="check">{{ item.checked ? "✓" : "" }}</span>
            {{ item.label }}
          </button>
        </li>
      </ul>
    </Transition>
  </div>
</template>

<style scoped>
.menu {
  position: relative;
}

.trigger {
  width: 30px;
  height: 30px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--text-2);
  fill: currentColor;
  transition: background 160ms ease;
}

.trigger:hover,
.trigger.on {
  color: var(--text);
  background: var(--hover);
}

.list {
  position: absolute;
  right: 0;
  top: calc(100% + 6px);
  z-index: 20;
  min-width: 200px;
  margin: 0;
  padding: 6px;
  list-style: none;
  border-radius: var(--radius-md);
  background: var(--glass-strong);
}

.list.up {
  top: auto;
  bottom: calc(100% + 6px);
}

.list button {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 10px;
  border-radius: 8px;
  text-align: left;
  white-space: nowrap;
}

.list button:hover {
  background: var(--accent);
  color: white;
}

.list button.danger {
  color: var(--record);
}

.list button.danger:hover {
  background: var(--record);
  color: white;
}

.check {
  width: 14px;
  font-size: 12px;
}

.pop-enter-active,
.pop-leave-active {
  transition:
    opacity 160ms ease,
    transform 160ms var(--ease);
}

.pop-enter-from,
.pop-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.98);
}
</style>
