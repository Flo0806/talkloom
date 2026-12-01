<script setup lang="ts">
import { computed } from "vue";
import { reveal, type LastRecording } from "../engine";
import { fileName, formatDuration } from "../format";
import { transcribable } from "../names";
import type { RecordMode } from "../types/protocol";
import ModePicker from "./ModePicker.vue";

const props = defineProps<{
  count: number;
  recording: boolean;
  elapsedMs: number;
  last: LastRecording | null;
}>();
defineEmits<{ start: []; stop: []; transcribe: [files: string[]] }>();
const mode = defineModel<RecordMode>("mode", { required: true });

const hint = computed(() => {
  if (props.recording) return "Aufnahme läuft";
  if (props.count === 0) return "Wähle mindestens eine Quelle aus";
  return props.count === 1 ? "1 Quelle ausgewählt" : `${props.count} Quellen ausgewählt`;
});
</script>

<template>
  <footer class="bar glass">
    <div class="left">
      <Transition name="swap" mode="out-in">
        <div v-if="recording" key="rec" class="status">
          <span class="pulse" />
          <span class="time">{{ formatDuration(elapsedMs) }}</span>
        </div>
        <div v-else-if="last" key="last" class="saved">
          <span class="saved-title">
            Gespeichert
            <button class="link" @click="reveal(last.folder)">Im Ordner zeigen</button>
            <button class="link" @click="$emit('transcribe', transcribable(last.files))">
              Transkribieren
            </button>
          </span>
          <span class="saved-files">{{ last.files.map(fileName).join(", ") }}</span>
        </div>
        <span v-else key="hint" class="hint">{{ hint }}</span>
      </Transition>
    </div>

    <button
      class="record"
      :class="{ on: recording }"
      :disabled="!recording && count === 0"
      :title="recording ? 'Aufnahme beenden' : 'Aufnahme starten'"
      @click="recording ? $emit('stop') : $emit('start')"
    >
      <span class="core" />
    </button>

    <div class="right">
      <ModePicker v-if="count > 1" v-model="mode" :disabled="recording" />
    </div>
  </footer>
</template>

<style scoped>
.bar {
  flex: none;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-3) var(--space-5);
  border-radius: var(--radius-xl);
}

.left,
.right {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.right {
  justify-content: flex-end;
}

.hint {
  color: var(--text-2);
}

.status {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.time {
  font-size: 22px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.01em;
}

.pulse {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--record);
  animation: pulse 1.6s ease-in-out infinite;
}

@keyframes pulse {
  50% {
    opacity: 0.35;
    transform: scale(0.8);
  }
}

.saved {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.saved-title {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  font-weight: 600;
  color: var(--ok);
}

.saved-title .link {
  padding: 2px 8px;
  font-size: 13px;
}

.saved-files {
  color: var(--text-2);
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.record {
  width: 76px;
  height: 76px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  background: var(--glass-strong);
  box-shadow:
    inset 0 0 0 3px var(--text-3),
    0 0 16px -4px rgb(0 0 0 / 0.3);
  transition:
    transform 200ms var(--ease),
    box-shadow var(--duration) var(--ease);
}

.record:not(:disabled):hover {
  transform: scale(1.05);
}

.record:not(:disabled):active {
  transform: scale(0.96);
}

.record:disabled {
  cursor: default;
  opacity: 0.5;
}

.core {
  width: 52px;
  height: 52px;
  border-radius: 50%;
  background: var(--record);
  box-shadow: 0 0 0 0 var(--record-glow);
  transition:
    width var(--duration) var(--ease),
    height var(--duration) var(--ease),
    border-radius var(--duration) var(--ease);
}

.record.on {
  box-shadow:
    inset 0 0 0 3px var(--record),
    0 0 28px -4px var(--record-glow);
}

.record.on .core {
  width: 26px;
  height: 26px;
  border-radius: 7px;
}

.link {
  padding: 6px 12px;
  border-radius: var(--radius-pill);
  font-weight: 550;
  color: var(--accent);
  transition: background 160ms ease;
}

.link:hover {
  background: var(--accent-soft);
}

.swap-enter-active,
.swap-leave-active {
  transition: opacity 180ms ease;
}

.swap-enter-from,
.swap-leave-to {
  opacity: 0;
}
</style>
