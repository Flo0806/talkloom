<script setup lang="ts">
import { save } from "@tauri-apps/plugin-dialog";
import { computed, ref } from "vue";
import {
  cancelJob,
  deleteClip,
  editor,
  exportEdit,
  length,
  matchLoudness,
  redo,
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
const hasTracks = computed(() => (edit.value?.tracks.length ?? 0) > 0);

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

const jobLine = computed(() =>
  job.value === "loudness" ? "Lautstärken werden gemessen" : "Wird exportiert",
);
const percent = computed(() => Math.round((edit.value?.jobFraction ?? 0) * 100));

/** "über alle Spuren" or "über 2 Spuren" for the marked stretch. */
const selectionTracks = computed(() => {
  const all = edit.value?.tracks.length ?? 0;
  const count = selection.value?.tracks?.length || all;
  return count === all ? "alle Spuren" : count === 1 ? "1 Spur" : `${count} Spuren`;
});
</script>

<template>
  <footer class="bar glass">
    <div class="layout">
      <div class="transport">
        <button
          class="play"
          :aria-label="editor.playing ? 'Pause' : 'Abspielen'"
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
        <div class="lcd" aria-live="off">
          <span class="now">{{ formatDuration(editor.positionMs) }}</span>
          <span class="total">von {{ formatDuration(length) }}</span>
        </div>
      </div>

      <div class="context">
        <Transition name="swap" mode="out-in">
          <div v-if="job" key="job" class="group">
            <div class="job">
              <span>{{ jobLine }} · {{ percent }} %</span>
              <div class="track"><div class="fill" :style="{ width: `${percent}%` }" /></div>
            </div>
            <button class="secondary" @click="cancelJob">Abbrechen</button>
          </div>
          <div v-else-if="selection" key="selection" class="group">
            <span class="label">
              {{ formatDuration(selection.startMs) }} – {{ formatDuration(selection.endMs) }}
              <small>{{ selectionTracks }}</small>
            </span>
            <button
              class="secondary"
              title="Die Stelle bleibt als Stille stehen (Umschalt+Entf)"
              @click="removeSelection(false)"
            >
              Durch Stille ersetzen
            </button>
            <button
              class="primary destructive"
              title="Alles Folgende rückt nach (Entf)"
              @click="removeSelection(true)"
            >
              Entfernen
            </button>
          </div>
          <div v-else-if="editor.clip" key="clip" class="group">
            <button class="secondary" title="Am Abspielkopf trennen (S)" @click="split">
              Trennen
            </button>
            <button
              class="secondary destructive-text"
              title="Die Lücke bleibt (Entf)"
              @click="deleteClip"
            >
              Löschen
            </button>
          </div>
          <span
            v-else-if="edit?.error"
            key="error"
            class="message"
            :class="edit.error === 'cancelled' ? 'quiet' : 'error'"
            :title="describeEditError(edit.error, edit.errorFile && fileName(edit.errorFile))"
          >
            {{ describeEditError(edit.error, edit.errorFile && fileName(edit.errorFile)) }}
          </span>
          <span v-else-if="edit?.exported.length" key="done" class="message done">
            Gespeichert: {{ fileName(edit.exported[0]!) }}
            <button class="link" @click="reveal(edit.exported[0]!)">Im Ordner zeigen</button>
          </span>
          <span v-else-if="hasTracks" key="hint" class="message quiet hint">
            Zum Markieren über die Spuren ziehen
          </span>
        </Transition>
      </div>

      <div class="tools">
        <button
          class="tool"
          :disabled="!hasTracks"
          title="Am Abspielkopf trennen (S)"
          @click="split"
        >
          <svg viewBox="0 0 20 20" width="17" height="17" aria-hidden="true">
            <circle cx="6" cy="14.5" r="2.5" fill="none" stroke="currentColor" stroke-width="1.6" />
            <circle
              cx="14"
              cy="14.5"
              r="2.5"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
            />
            <path
              d="M7.6 12.6 15 3.5M12.4 12.6 5 3.5"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
            />
          </svg>
          <span>Trennen</span>
        </button>
        <div class="pair" role="group" aria-label="Rückgängig und Wiederholen">
          <button class="tool" :disabled="!edit?.canUndo" title="Rückgängig (Strg+Z)" @click="undo">
            <svg viewBox="0 0 20 20" width="17" height="17" aria-hidden="true">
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
            class="tool"
            :disabled="!edit?.canRedo"
            title="Wiederholen (Strg+Umschalt+Z)"
            @click="redo"
          >
            <svg viewBox="0 0 20 20" width="17" height="17" aria-hidden="true">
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
        </div>
        <button
          class="tool"
          :disabled="!!job || !hasTracks"
          title="Alle Spuren auf dieselbe Lautheit bringen"
          @click="matchLoudness"
        >
          <svg viewBox="0 0 20 20" width="17" height="17" aria-hidden="true">
            <path
              d="M4 13V7M8 15V5M12 12V8M16 14V6"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
            />
          </svg>
          <span>Angleichen</span>
        </button>
        <div class="export">
          <button class="primary" :disabled="!!job || !hasTracks" @click="exportOpen = !exportOpen">
            Exportieren…
          </button>
          <Transition name="pop">
            <div v-if="exportOpen" class="sheet glass">
              <strong>Exportieren</strong>
              <div class="formats" role="radiogroup" aria-label="Format">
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
    </div>
  </footer>
</template>

<style scoped>
.bar {
  flex: none;
  container-type: inline-size;
  padding: var(--space-3) var(--space-4);
  border-radius: var(--radius-xl);
}

/* One row when everything fits; below that two rows, the context under the controls, so no zone
   ever runs into another (widths measured: the marked-stretch group needs 370 px). */
.layout {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  grid-template-areas: "transport context tools";
  align-items: center;
  gap: var(--space-3) var(--space-4);
}

.transport {
  grid-area: transport;
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.play {
  width: 46px;
  height: 46px;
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

/* A quiet time display, like the LCD in Logic. */
.lcd {
  min-width: 104px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  padding: 5px 12px;
  border-radius: var(--radius-md);
  background: var(--meter-track);
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
}

.now {
  font-size: 17px;
  font-weight: 600;
  letter-spacing: 0.01em;
}

.total {
  font-size: 11px;
  color: var(--text-3);
}

.context {
  grid-area: context;
  min-width: 0;
  min-height: 36px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.group {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.label {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  margin-right: var(--space-2);
  font-variant-numeric: tabular-nums;
  font-weight: 600;
  white-space: nowrap;
  line-height: 1.2;
}

.label small {
  font-size: 11px;
  font-weight: 500;
  color: var(--text-3);
}

.message {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Problems are whole sentences: two lines, never cut mid-word on one. */
.message.error,
.message.quiet {
  white-space: normal;
  font-size: 13px;
  line-height: 1.3;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.quiet {
  color: var(--text-2);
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

.destructive {
  background: var(--record);
  box-shadow: 0 4px 14px -6px var(--record);
}

.destructive-text {
  color: var(--record);
}

.job {
  width: 240px;
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--text-2);
  font-size: 13px;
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
  grid-area: tools;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--space-1);
}

.tool {
  height: 34px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border-radius: var(--radius-pill);
  color: var(--text-2);
  font-weight: 550;
  white-space: nowrap;
  transition:
    background 160ms ease,
    color 160ms ease;
}

.tool:hover:not(:disabled) {
  color: var(--text);
  background: var(--hover);
}

.tool:disabled {
  opacity: 0.35;
  cursor: default;
}

.pair {
  display: flex;
  margin: 0 var(--space-1);
  border-radius: var(--radius-pill);
  background: var(--meter-track);
}

.pair .tool {
  padding: 0 9px;
}

.export {
  position: relative;
  margin-left: var(--space-2);
}

/* Narrow windows keep the icons; the names stay in the tooltips. */
@container (max-width: 1020px) {
  .tool span {
    display: none;
  }
}

@container (max-width: 880px) {
  .layout {
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas:
      "transport tools"
      "context context";
  }
}

@container (min-width: 640px) and (max-width: 880px) {
  .tool span {
    display: revert;
  }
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

.swap-enter-active,
.swap-leave-active {
  transition:
    opacity 160ms ease,
    transform 160ms var(--ease);
}

.swap-enter-from,
.swap-leave-to {
  opacity: 0;
  transform: translateY(3px);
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
