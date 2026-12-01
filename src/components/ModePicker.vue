<script setup lang="ts">
import type { RecordMode } from "../types/protocol";

defineProps<{ disabled: boolean }>();
const mode = defineModel<RecordMode>({ required: true });

const options: { value: RecordMode; label: string; hint: string }[] = [
  { value: "both", label: "Beides", hint: "Eine gemischte Datei und eine Spur pro Quelle" },
  { value: "mix", label: "Eine Datei", hint: "Alle Quellen zusammen in einer Datei" },
  { value: "tracks", label: "Spur pro Quelle", hint: "Jede Quelle in ihrer eigenen Datei" },
];
</script>

<template>
  <div class="picker" role="radiogroup" aria-label="Wie speichern?">
    <button
      v-for="option in options"
      :key="option.value"
      role="radio"
      :aria-checked="mode === option.value"
      :class="{ on: mode === option.value }"
      :title="option.hint"
      :disabled="disabled"
      @click="mode = option.value"
    >
      {{ option.label }}
    </button>
  </div>
</template>

<style scoped>
.picker {
  display: inline-flex;
  padding: 3px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
}

button {
  padding: 6px 14px;
  border-radius: var(--radius-pill);
  font-size: 13px;
  font-weight: 550;
  color: var(--text-2);
  transition:
    background 200ms var(--ease),
    color 200ms var(--ease);
}

button.on {
  color: var(--text);
  background: var(--glass-strong);
  box-shadow: 0 1px 3px rgb(0 0 0 / 0.12);
}

button:disabled {
  cursor: default;
}
</style>
