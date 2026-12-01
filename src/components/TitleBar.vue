<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";

defineProps<{ canGoBack: boolean }>();
defineEmits<{ back: [] }>();

const appWindow = getCurrentWindow();

// The whole bar moves the window, like a native title bar; only buttons keep their clicks.
// Double clicks arrive here as `detail === 2`, since dragging swallows the dblclick event.
function onMouseDown(event: MouseEvent) {
  if (event.button !== 0 || (event.target as Element).closest("button")) return;
  if (event.detail === 2) void appWindow.toggleMaximize();
  else void appWindow.startDragging();
}
</script>

<template>
  <header class="bar" @mousedown="onMouseDown">
    <div class="side">
      <Transition name="fade">
        <button v-if="canGoBack" class="back" title="Zurück" @click="$emit('back')">
          <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
            <path
              d="M12.5 4.5 7 10l5.5 5.5"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          Übersicht
        </button>
      </Transition>
    </div>
    <span class="title">Talkloom</span>
    <div class="side controls">
      <button class="dot" title="Minimieren" @click="appWindow.minimize()">
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M2.5 6h7" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
      <button class="dot close" title="Schließen" @click="appWindow.close()">
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path
            d="m3 3 6 6M9 3 3 9"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
.bar {
  height: 56px;
  flex: none;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  padding: 0 var(--space-4);
}

.title {
  font-weight: 600;
  font-size: 13px;
  letter-spacing: 0.01em;
  color: var(--text-2);
}

.side {
  display: flex;
  align-items: center;
}

.controls {
  justify-content: flex-end;
  gap: var(--space-2);
}

.back {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  padding: 6px 12px 6px 8px;
  border-radius: var(--radius-pill);
  color: var(--text-2);
  font-weight: 500;
  transition: background var(--duration) var(--ease);
}

.back:hover {
  background: var(--hover);
  color: var(--text);
}

.dot {
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--text-2);
  background: var(--hover);
  transition: background 160ms ease;
}

.dot:hover {
  color: var(--text);
  background: var(--glass-strong);
}

.dot.close:hover {
  background: var(--record);
  color: white;
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 200ms ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
