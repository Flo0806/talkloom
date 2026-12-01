<script setup lang="ts">
import { computed, ref } from "vue";
import LevelMeter from "./LevelMeter.vue";

const props = defineProps<{
  app: string;
  title: string;
  peak: number;
  selected: boolean;
  locked: boolean;
  gone?: boolean;
}>();
defineEmits<{ toggle: [] }>();

const audible = ref(false);
const initial = computed(() => props.app.trim().charAt(0).toUpperCase() || "?");
const state = computed(() => {
  if (props.gone) return "Beendet";
  return audible.value ? "Spielt" : "Still";
});
</script>

<template>
  <button
    class="row"
    :class="{ selected, locked, gone }"
    :aria-pressed="selected"
    :disabled="locked"
    @click="$emit('toggle')"
  >
    <span class="check" aria-hidden="true">
      <svg viewBox="0 0 16 16" width="12" height="12">
        <path
          d="m3.5 8.5 3 3 6-7"
          fill="none"
          stroke="currentColor"
          stroke-width="2.2"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
      </svg>
    </span>
    <span class="avatar">{{ initial }}</span>
    <span class="names">
      <span class="app">{{ app }}</span>
      <span class="title">{{ title || "Gesamter Ton der App" }}</span>
    </span>
    <span class="level">
      <LevelMeter :peak="peak" :active="selected" @audible="audible = $event" />
      <span class="state" :class="{ on: audible && !gone }">{{ state }}</span>
    </span>
  </button>
</template>

<style scoped>
.row {
  width: 100%;
  display: grid;
  grid-template-columns: auto auto 1fr minmax(160px, 34%);
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-3) var(--space-4);
  border-radius: var(--radius-lg);
  text-align: left;
  transition:
    background var(--duration) var(--ease),
    box-shadow var(--duration) var(--ease);
}

.row:not(.locked):hover {
  background: var(--hover);
}

.row.selected {
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent);
}

.row.locked {
  cursor: default;
}

.row.locked:not(.selected) {
  opacity: 0.45;
}

.row.gone {
  opacity: 0.6;
}

.check {
  width: 22px;
  height: 22px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: transparent;
  box-shadow: inset 0 0 0 1.5px var(--text-3);
  transition: all 200ms var(--ease);
}

.selected .check {
  color: white;
  background: var(--accent);
  box-shadow: none;
}

.avatar {
  width: 38px;
  height: 38px;
  display: grid;
  place-items: center;
  border-radius: 12px;
  font-weight: 650;
  font-size: 16px;
  color: var(--text-2);
  background: var(--glass-strong);
  box-shadow: 0 0 0 0.5px var(--glass-edge);
}

.names {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.app {
  font-weight: 600;
  font-size: 14.5px;
}

.title {
  color: var(--text-2);
  font-size: 13px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.level {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.state {
  align-self: flex-end;
  font-size: 11.5px;
  font-weight: 550;
  color: var(--text-3);
  transition: color 200ms ease;
}

.state.on {
  color: var(--ok);
}
</style>
