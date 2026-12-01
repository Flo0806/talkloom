<script setup lang="ts">
import { save } from "@tauri-apps/plugin-dialog";
import { computed, ref } from "vue";
import {
  cancelJob,
  editor,
  exportEdit,
  length,
  matchLoudness,
  redo,
  deleteClip,
  removeSelection,
  split,
  togglePlay,
  undo,
} from "../edit";
import { reveal } from "../engine";
import { fileName, formatDuration } from "../format";
import { describeEditError } from "../messages";

const edit = computed(() => editor.edit);
const selection = computed(() => editor.selection);
const job = computed(() => edit.value?.job ?? null);

const format = ref<"flac" | "wav">("flac");
const perTrack = ref(false);
const exportOpen = ref(false);

async function chooseAndExport() {
  exportOpen.value = false;
  const folder = edit.value?.folder ?? "";
  const path = await save({
    defaultPath: `${folder}/Schnitt.${format.value}`,
    filters: [{ name: format.value.toUpperCase(), extensions: [format.value] }],
  });
  if (path) await exportEdit(path, perTrack.value);
}

const jobLine = computed(() => {
  const percent = Math.round((edit.value?.jobFraction ?? 0) * 100);
  return job.value === "loudness"
    ? `Lautstärken werden gemessen · ${percent} %`
    : `Wird exportiert · ${percent} %`;
});
</script>

<template>
  <footer class="bar glass">
    <button
      class="play"
      :title="editor.playing ? 'Pause (Leertaste)' : 'Abspielen (Leertaste)'"
      @click="togglePlay"
    >
      <svg v-if="editor.playing" viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
        <rect x="5" y="4" width="3.5" height="12" rx="1" />
        <rect x="11.5" y="4" width="3.5" height="12" rx="1" />
      </svg>
      <svg v-else viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
        <path
          d="M6 4.2v11.6c0 .7.8 1.1 1.4.7l8.7-5.8a.8.8 0 0 0 0-1.4L7.4 3.5C6.8 3.1 6 3.5 6 4.2Z"
        />
      </svg>
    </button>
    <div class="time">
      <strong>{{ formatDuration(editor.positionMs) }}</strong>
      <span>/ {{ formatDuration(length) }}</span>
    </div>

    <div class="middle">
      <template v-if="job">
        <div class="job">
          <span>{{ jobLine }}</span>
          <div class="track">
            <div class="fill" :style="{ width: `${(edit?.jobFraction ?? 0) * 100}%` }" />
          </div>
        </div>
        <button class="secondary" @click="cancelJob">Abbrechen</button>
      </template>
      <template v-else-if="selection">
        <span class="info">
          Auswahl {{ formatDuration(selection.startMs) }} – {{ formatDuration(selection.endMs) }}
        </span>
        <button
          class="secondary"
          title="Löschen, die Stelle bleibt als Stille stehen (Umschalt+Entf)"
          @click="removeSelection(false)"
        >
          Nur löschen
        </button>
        <button
          class="primary danger"
          title="Entfernen und alles Folgende nachrücken lassen (Entf)"
          @click="removeSelection(true)"
        >
          Entfernen
        </button>
      </template>
      <template v-else-if="editor.clip">
        <span class="info">Clip ausgewählt · ziehen zum Verschieben</span>
        <button class="secondary" title="Clip löschen, die Lücke bleibt (Entf)" @click="deleteClip">
          Löschen
        </button>
      </template>
      <span v-else-if="edit?.error" class="error">{{ describeEditError(edit.error) }}</span>
      <span v-else-if="edit?.exported.length" class="done">
        Gespeichert: {{ fileName(edit.exported[0]!) }}
        <button class="link" @click="reveal(edit.exported[0]!)">Im Ordner zeigen</button>
      </span>
      <span v-else class="hint">
        Im Zeitlineal ziehen markiert · Clips ziehen verschiebt, mit ⇧ die ganze Spur
      </span>
    </div>

    <div class="tools">
      <button
        class="icon"
        :disabled="!edit?.tracks.length"
        title="Am Abspielkopf trennen (S)"
        @click="split"
      >
        <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
          <circle cx="6" cy="14.5" r="2.5" fill="none" stroke="currentColor" stroke-width="1.6" />
          <circle cx="14" cy="14.5" r="2.5" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path
            d="M7.6 12.6 15 3.5M12.4 12.6 5 3.5"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
          />
        </svg>
      </button>
      <button class="icon" :disabled="!edit?.canUndo" title="Rückgängig (Strg+Z)" @click="undo">
        <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
          <path
            d="M7.5 5 4 8.5 7.5 12M4.5 8.5h7a4.5 4.5 0 0 1 0 9H9"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
      <button
        class="icon"
        :disabled="!edit?.canRedo"
        title="Wiederholen (Strg+Umschalt+Z)"
        @click="redo"
      >
        <svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true">
          <path
            d="M12.5 5 16 8.5 12.5 12M15.5 8.5h-7a4.5 4.5 0 0 0 0 9H11"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
      <button
        class="secondary"
        :disabled="!!job || !edit?.tracks.length"
        title="Alle Spuren auf dieselbe Lautheit bringen"
        @click="matchLoudness"
      >
        Lautstärke angleichen
      </button>
      <div class="export">
        <button
          class="primary"
          :disabled="!!job || !edit?.tracks.length"
          @click="exportOpen = !exportOpen"
        >
          Exportieren…
        </button>
        <Transition name="pop">
          <div v-if="exportOpen" class="sheet glass">
            <strong>Exportieren</strong>
            <div class="formats" role="radiogroup">
              <button :class="{ on: format === 'flac' }" @click="format = 'flac'">FLAC</button>
              <button :class="{ on: format === 'wav' }" @click="format = 'wav'">WAV</button>
            </div>
            <label class="check">
              <input v-model="perTrack" type="checkbox" />
              Zusätzlich jede Spur einzeln
            </label>
            <button class="primary" @click="chooseAndExport">Speichern…</button>
          </div>
        </Transition>
      </div>
    </div>
  </footer>
</template>

<style scoped>
.bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-3) var(--space-4);
  border-radius: var(--radius-xl);
}

.play {
  width: 48px;
  height: 48px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: white;
  fill: currentColor;
  background: var(--accent);
  box-shadow: 0 6px 16px -6px var(--accent);
  transition: transform 160ms var(--ease);
}

.play:hover {
  transform: scale(1.05);
}

.play:active {
  transform: scale(0.95);
}

.time {
  display: flex;
  align-items: baseline;
  gap: 4px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.time strong {
  font-size: 18px;
  font-weight: 600;
}

.time span {
  color: var(--text-3);
}

.middle {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-3);
}

.info,
.hint {
  color: var(--text-2);
  white-space: nowrap;
}

.hint {
  color: var(--text-3);
}

.error {
  color: var(--record);
}

.done {
  color: var(--ok);
  font-weight: 600;
}

.link {
  color: var(--accent);
  font-weight: 550;
  margin-left: var(--space-2);
}

.danger {
  background: var(--record);
  box-shadow: 0 4px 14px -6px var(--record);
}

.job {
  flex: 1;
  max-width: 320px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--text-2);
}

.track {
  height: 6px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
  overflow: hidden;
}

.fill {
  height: 100%;
  background: var(--accent);
  transition: width 300ms var(--ease);
}

.tools {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.icon {
  width: 34px;
  height: 34px;
  display: grid;
  place-items: center;
  border-radius: 50%;
  color: var(--text-2);
}

.icon:hover:not(:disabled) {
  color: var(--text);
  background: var(--hover);
}

.icon:disabled {
  opacity: 0.35;
  cursor: default;
}

.export {
  position: relative;
}

.sheet {
  position: absolute;
  right: 0;
  bottom: calc(100% + 10px);
  z-index: 20;
  width: 250px;
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-lg);
  background: var(--glass-strong);
}

.formats {
  display: flex;
  padding: 3px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
}

.formats button {
  flex: 1;
  padding: 5px;
  border-radius: var(--radius-pill);
  font-weight: 600;
  color: var(--text-2);
}

.formats button.on {
  color: var(--text);
  background: var(--glass-strong);
  box-shadow: 0 1px 3px rgb(0 0 0 / 0.12);
}

.check {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  color: var(--text-2);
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
  transform: translateY(4px);
}
</style>
