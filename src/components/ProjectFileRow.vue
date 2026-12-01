<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { fileName, formatDuration } from "../format";
import { describeTranscribeError } from "../messages";
import { redo, removeFile, rename, rowStatus, running, transcription } from "../transcribe";
import type { ProjectFile } from "../types/protocol";
import MenuButton, { type MenuItem } from "./MenuButton.vue";
import StatusRing from "./StatusRing.vue";

const props = defineProps<{ file: ProjectFile }>();

const status = computed(() => rowStatus(props.file));
const fraction = computed(() =>
  transcription.current?.file === props.file.id ? transcription.current.fraction : 0,
);

const detail = computed(() => {
  const f = props.file;
  switch (status.value) {
    case "waiting":
      return f.state === "failed" ? "Wird noch einmal versucht" : "Wartet";
    case "preparing":
      return transcription.current?.stage === "loadingModel"
        ? "Sprachmodell wird geladen…"
        : "Wird vorbereitet…";
    case "running":
      return `Wird transkribiert · ${Math.round(fraction.value * 100)} %`;
    case "done":
      return f.state === "done"
        ? `${f.turns} ${f.turns === 1 ? "Beitrag" : "Beiträge"} · ${formatDuration(f.durationMs)}`
        : "";
    case "failed":
      return f.state === "failed" ? describeTranscribeError(f.code, fileName(f.path)) : "";
  }
  return "";
});

// The name is saved when the field is left, not on every key.
const name = ref(props.file.speaker);
watch(
  () => props.file.speaker,
  (speaker) => (name.value = speaker),
);
function saveName() {
  const speaker = name.value.trim();
  if (speaker && speaker !== props.file.speaker) void rename(props.file.id, speaker);
  else name.value = props.file.speaker;
}

const items = computed<MenuItem[]>(() => [
  ...(props.file.state === "done"
    ? [{ label: "Noch einmal erkennen", action: () => void redo(props.file.id) }]
    : []),
  {
    label: "Aus dem Transkript nehmen",
    danger: true,
    action: () => void removeFile(props.file.id),
  },
]);
</script>

<template>
  <div class="row" :class="status">
    <StatusRing :status="status" :fraction="fraction" />
    <div class="who">
      <input
        v-model="name"
        class="name"
        aria-label="Name"
        spellcheck="false"
        @blur="saveName"
        @keydown.enter="($event.target as HTMLInputElement).blur()"
        @keydown.escape="((name = file.speaker), ($event.target as HTMLInputElement).blur())"
      />
      <span class="file" :title="file.path">{{ fileName(file.path) }}</span>
    </div>
    <span class="detail">{{ detail }}</span>
    <MenuButton v-if="!running" :items="items" label="Optionen für diese Datei" />
    <span v-else class="menu-space" />
  </div>
</template>

<style scoped>
.row {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto 30px;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-md);
  transition: background var(--duration) var(--ease);
}

.row.running,
.row.preparing {
  background: var(--accent-soft);
}

.who {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.name {
  font: inherit;
  font-weight: 600;
  font-size: 14.5px;
  color: var(--text);
  width: 100%;
  margin-left: -6px;
  padding: 2px 6px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  user-select: text;
  transition: background 160ms ease;
}

.name:hover {
  background: var(--hover);
}

.name:focus {
  outline: 2px solid var(--accent);
  background: var(--glass-strong);
}

.file {
  color: var(--text-3);
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.detail {
  color: var(--text-2);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  text-align: right;
  max-width: 320px;
}

.failed .detail {
  color: var(--record);
}

.done .detail {
  color: var(--text-3);
}
</style>
