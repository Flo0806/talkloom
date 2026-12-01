<script setup lang="ts">
import { fileName } from "../format";

defineProps<{ path: string; locked: boolean; active: boolean }>();
defineEmits<{ remove: [] }>();
const speaker = defineModel<string>("speaker", { required: true });
</script>

<template>
  <div class="row" :class="{ active }">
    <input
      v-model="speaker"
      class="speaker"
      :disabled="locked"
      aria-label="Name des Sprechers"
      spellcheck="false"
    />
    <span class="file" :title="path">{{ fileName(path) }}</span>
    <button v-if="!locked" class="remove" title="Entfernen" @click="$emit('remove')">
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
</template>

<style scoped>
.row {
  display: grid;
  grid-template-columns: minmax(140px, 220px) 1fr auto;
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-md);
  transition: background var(--duration) var(--ease);
}

.row.active {
  background: var(--accent-soft);
}

.speaker {
  font: inherit;
  font-weight: 600;
  color: var(--text);
  padding: 7px 10px;
  border: 0;
  border-radius: 10px;
  background: var(--glass-strong);
  box-shadow: inset 0 0 0 1px var(--glass-edge);
  user-select: text;
}

.speaker:focus {
  outline: 2px solid var(--accent);
  outline-offset: 0;
}

.speaker:disabled {
  background: transparent;
  box-shadow: none;
}

.file {
  min-width: 0;
  color: var(--text-2);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.remove {
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--text-3);
}

.remove:hover {
  color: var(--text);
  background: var(--hover);
}
</style>
