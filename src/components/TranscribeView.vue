<script setup lang="ts">
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { notify } from "../engine";
import { fileName } from "../format";
import { addFiles, closeProject, files, running, transcription as t } from "../transcribe";
import ModelCard from "./ModelCard.vue";
import ProjectFileRow from "./ProjectFileRow.vue";
import TranscribeBar from "./TranscribeBar.vue";
import TranscriptPreview from "./TranscriptPreview.vue";

const AUDIO = ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac"];

const dragging = ref(false);
const project = computed(() => t.project);
const speakers = computed(() => files.value.map((f) => f.speaker));

async function add(paths: string[]) {
  const skipped = await addFiles(paths);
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
  const picked = await open({ multiple: true, filters: [{ name: "Audio", extensions: AUDIO }] });
  if (picked) await add(Array.isArray(picked) ? picked : [picked]);
}

async function startNew() {
  const name = fileName(t.project?.folder ?? "");
  const sure = await ask(
    `Dein Transkript bleibt gespeichert, auch die Dateien im Ordner „${name}“. Ziehst du später Dateien aus diesem Ordner hinein, ist alles wieder da.`,
    {
      title: "Neues Transkript beginnen?",
      kind: "info",
      okLabel: "Neu beginnen",
      cancelLabel: "Abbrechen",
    },
  );
  if (sure) await closeProject();
}

let unlisten: (() => void) | undefined;
onMounted(async () => {
  unlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const kind = event.payload.type;
    dragging.value = !running.value && (kind === "enter" || kind === "over");
    if (kind === "drop" && !running.value) void add(event.payload.paths);
  });
});
onBeforeUnmount(() => unlisten?.());
</script>

<template>
  <section class="transcribe" :class="{ dragging }">
    <header class="head">
      <div>
        <h1>Transkribieren</h1>
        <p v-if="project">{{ fileName(project.folder) }}</p>
        <p v-else>Eine Datei pro Person ergibt das beste Ergebnis.</p>
      </div>
      <button v-if="project && !running" class="secondary" @click="startNew">
        Neues Transkript
      </button>
    </header>

    <ModelCard v-if="!t.model.ready" />

    <button v-if="!project" class="drop glass" @click="choose">
      <span class="icon" aria-hidden="true">
        <svg viewBox="0 0 32 32" width="30" height="30">
          <path
            d="M16 21V7m0 0-5.5 5.5M16 7l5.5 5.5M7 21v2.5A2.5 2.5 0 0 0 9.5 26h13a2.5 2.5 0 0 0 2.5-2.5V21"
            fill="none"
            stroke="currentColor"
            stroke-width="2.2"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </span>
      <strong>Audiodateien hierher ziehen</strong>
      <span>oder klicken, um sie auszuwählen. Der Dateiname wird zum Namen der Person.</span>
    </button>

    <template v-else>
      <div class="files glass">
        <TransitionGroup name="row" tag="div" class="list">
          <ProjectFileRow v-for="file in files" :key="file.id" :file="file" />
        </TransitionGroup>
      </div>
      <TranscriptPreview class="grow" :lines="project.preview" :speakers="speakers" />
      <TranscribeBar @add="choose" />
    </template>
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

.head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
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

.drop {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  border-radius: var(--radius-xl);
  color: var(--text-2);
  text-align: center;
  transition:
    box-shadow var(--duration) var(--ease),
    transform var(--duration) var(--ease);
}

.drop strong {
  color: var(--text);
  font-size: 17px;
  font-weight: 600;
}

.drop:hover {
  transform: translateY(-2px);
}

.icon {
  width: 64px;
  height: 64px;
  display: grid;
  place-items: center;
  margin-bottom: var(--space-3);
  border-radius: 20px;
  color: white;
  background: linear-gradient(160deg, color-mix(in srgb, var(--accent) 75%, white), var(--accent));
  box-shadow: 0 10px 24px -8px var(--accent);
  transition: transform var(--duration) var(--ease);
}

.dragging .drop,
.dragging .files {
  box-shadow:
    inset 0 0 0 2px var(--accent),
    var(--shadow);
}

.dragging .icon {
  transform: translateY(-4px) scale(1.06);
}

.files {
  flex: none;
  max-height: 40%;
  overflow-y: auto;
  padding: var(--space-2);
  border-radius: var(--radius-xl);
}

.list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.grow {
  flex: 1;
  min-height: 0;
}

.row-enter-active,
.row-leave-active {
  transition:
    opacity 260ms var(--ease),
    transform 260ms var(--ease);
}

.row-enter-from,
.row-leave-to {
  opacity: 0;
  transform: translateY(6px);
}
</style>
