<script setup lang="ts">
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { notify } from "../engine";
import { addFiles, cancel, removeFile, start, transcription as t } from "../transcribe";
import type { TranscribeStage } from "../types/protocol";
import ModelCard from "./ModelCard.vue";
import SpeakerFileRow from "./SpeakerFileRow.vue";
import TranscriptResult from "./TranscriptResult.vue";

const STAGES: Record<TranscribeStage, string> = {
  loadingModel: "Sprachmodell wird geladen",
  reading: "Datei wird gelesen",
  recognizing: "Sprache wird erkannt",
  writing: "Transkript wird geschrieben",
};

const LANGUAGES = [
  { value: "de", label: "Deutsch" },
  { value: "en", label: "Englisch" },
  { value: null, label: "Automatisch erkennen" },
];

const running = computed(() => t.phase === "running");
const dragging = ref(false);
const overall = computed(() => {
  const files = Math.max(1, t.files.length);
  const within = t.stage === "recognizing" ? t.fraction : t.stage === "writing" ? 1 : 0;
  return Math.min(1, (t.file + within) / files);
});
const status = computed(() => {
  const name = t.files[t.file]?.speaker;
  const where = t.files.length > 1 && t.stage !== "loadingModel" && t.stage !== "writing";
  return where ? `${STAGES[t.stage]}: ${name}` : STAGES[t.stage];
});

function add(paths: string[]) {
  const skipped = addFiles(paths);
  if (skipped > 0) {
    notify(
      "error",
      skipped === 1
        ? "Eine Datei ist keine Audiodatei."
        : `${skipped} Dateien sind keine Audiodateien.`,
    );
  }
}

async function choose() {
  const picked = await open({
    multiple: true,
    filters: [{ name: "Audio", extensions: ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac"] }],
  });
  if (picked) add(Array.isArray(picked) ? picked : [picked]);
}

let unlisten: (() => void) | undefined;
onMounted(async () => {
  unlisten = await getCurrentWebview().onDragDropEvent((event) => {
    if (running.value) return;
    const kind = event.payload.type;
    dragging.value = kind === "enter" || kind === "over";
    if (kind === "drop") add(event.payload.paths);
  });
});
onBeforeUnmount(() => unlisten?.());
</script>

<template>
  <section class="transcribe">
    <header class="head">
      <h1>Transkribieren</h1>
      <p>Eine Datei pro Person ergibt das beste Ergebnis. Der Dateiname wird zum Namen.</p>
    </header>

    <ModelCard v-if="!t.model.ready" />

    <TranscriptResult
      v-if="t.phase === 'done' && t.result"
      class="grow"
      :result="t.result"
      :speakers="t.files.map((f) => f.speaker)"
    />

    <div v-else class="panel glass grow" :class="{ dragging }">
      <div v-if="t.files.length === 0" class="empty">
        <strong>Audiodateien hierher ziehen</strong>
        <span>Zum Beispiel die Spuren einer Aufnahme oder einer Craig-Session.</span>
        <button class="secondary" @click="choose">Dateien auswählen</button>
      </div>
      <template v-else>
        <div class="list">
          <SpeakerFileRow
            v-for="(file, i) in t.files"
            :key="file.path"
            v-model:speaker="file.speaker"
            :path="file.path"
            :locked="running"
            :active="running && i === t.file"
            @remove="removeFile(file.path)"
          />
        </div>
        <button v-if="!running" class="more secondary" @click="choose">Weitere Dateien</button>
      </template>
    </div>

    <footer class="bar glass">
      <template v-if="running">
        <div class="progress">
          <span class="status">{{ status }}</span>
          <div class="track"><div class="fill" :style="{ width: `${overall * 100}%` }" /></div>
        </div>
        <button class="secondary" @click="cancel">Abbrechen</button>
      </template>
      <template v-else>
        <label class="language">
          Sprache
          <select v-model="t.language">
            <option v-for="l in LANGUAGES" :key="String(l.value)" :value="l.value">
              {{ l.label }}
            </option>
          </select>
        </label>
        <span v-if="t.error" class="error">{{ t.error }}</span>
        <span v-else class="spacer" />
        <button class="primary" :disabled="t.files.length === 0 || !t.model.ready" @click="start">
          {{ t.phase === "done" ? "Noch einmal" : "Transkribieren" }}
        </button>
      </template>
    </footer>
  </section>
</template>

<style scoped>
.transcribe {
  height: 100%;
  max-width: 880px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.head h1 {
  margin: 0 0 var(--space-1);
  font-size: 28px;
  font-weight: 650;
  letter-spacing: -0.02em;
}

.head p {
  margin: 0;
  color: var(--text-2);
}

.grow {
  flex: 1;
  min-height: 0;
}

.panel {
  display: flex;
  flex-direction: column;
  padding: var(--space-3);
  border-radius: var(--radius-xl);
  transition: box-shadow var(--duration) var(--ease);
}

.panel.dragging {
  box-shadow:
    inset 0 0 0 2px var(--accent),
    var(--shadow);
}

.list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.more {
  align-self: flex-start;
  margin: var(--space-3) var(--space-3) 0;
}

.empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  text-align: center;
  color: var(--text-2);
}

.empty strong {
  color: var(--text);
  font-size: 16px;
  font-weight: 600;
}

.empty button {
  margin-top: var(--space-3);
}

.bar {
  flex: none;
  min-height: 68px;
  display: flex;
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-3) var(--space-5);
  border-radius: var(--radius-xl);
}

.language {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  color: var(--text-2);
}

select {
  font: inherit;
  color: var(--text);
  padding: 6px 10px;
  border: 0;
  border-radius: 10px;
  background: var(--glass-strong);
  box-shadow: inset 0 0 0 1px var(--glass-edge);
}

.spacer {
  flex: 1;
}

.error {
  flex: 1;
  color: var(--record);
}

.progress {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.status {
  color: var(--text-2);
}

.track {
  height: 8px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
  overflow: hidden;
}

.fill {
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 300ms var(--ease);
}
</style>
