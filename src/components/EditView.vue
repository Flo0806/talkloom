<script setup lang="ts">
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import {
  addFiles,
  closeEdit,
  deleteChosen,
  editor,
  redo,
  selectAll,
  selectClip,
  selectRange,
  split,
  togglePlay,
  undo,
} from "../edit";
import { notify } from "../engine";
import { fileName } from "../format";
import ContextMenu from "./ContextMenu.vue";
import EditTimeline from "./EditTimeline.vue";
import EditTransport from "./EditTransport.vue";

const AUDIO = ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac"];

const dragging = ref(false);
const edit = computed(() => editor.edit);
const empty = computed(
  () => !edit.value || (!edit.value.tracks.length && !edit.value.loading.length),
);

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
  const sure = await ask(
    `Deine Schnitte bleiben gespeichert. Öffnest du später Dateien aus „${fileName(edit.value?.folder ?? "")}“, ist alles wieder da.`,
    {
      title: "Neue Bearbeitung beginnen?",
      kind: "info",
      okLabel: "Neu beginnen",
      cancelLabel: "Abbrechen",
    },
  );
  if (sure) await closeEdit();
}

function key(event: KeyboardEvent) {
  const typing = (event.target as HTMLElement).closest("input, textarea, select");
  if (typing || empty.value) return;
  const mod = event.ctrlKey || event.metaKey;
  if (event.code === "Space") {
    event.preventDefault();
    void togglePlay();
  } else if (event.key === "Delete" || event.key === "Backspace") {
    void deleteChosen(event.shiftKey);
  } else if (!mod && event.key.toLowerCase() === "s") {
    void split();
  } else if (mod && event.key.toLowerCase() === "z") {
    event.preventDefault();
    void (event.shiftKey ? redo() : undo());
  } else if (mod && event.key.toLowerCase() === "y") {
    event.preventDefault();
    void redo();
  } else if (mod && event.key.toLowerCase() === "a") {
    event.preventDefault();
    selectAll();
  } else if (event.key === "Escape") {
    selectRange(null);
    selectClip(null);
  }
}

let unlisten: (() => void) | undefined;
onMounted(async () => {
  window.addEventListener("keydown", key);
  unlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const kind = event.payload.type;
    dragging.value = kind === "enter" || kind === "over";
    if (kind === "drop") void add(event.payload.paths);
  });
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", key);
  unlisten?.();
});
</script>

<template>
  <section class="edit" :class="{ dragging }">
    <header class="head">
      <div>
        <h1>Schneiden</h1>
        <p v-if="!empty && edit">{{ fileName(edit.folder) }}</p>
        <p v-else>Spuren zusammen abhören, Stellen entfernen, Lautstärken angleichen.</p>
      </div>
      <div v-if="!empty" class="actions">
        <button class="secondary" @click="choose">Spuren hinzufügen</button>
        <button class="secondary" @click="startNew">Neue Bearbeitung</button>
      </div>
    </header>

    <button v-if="empty" class="drop glass" @click="choose">
      <span class="icon" aria-hidden="true">
        <svg viewBox="0 0 32 32" width="30" height="30">
          <circle cx="10" cy="22" r="4" fill="none" stroke="currentColor" stroke-width="2.2" />
          <circle cx="22" cy="22" r="4" fill="none" stroke="currentColor" stroke-width="2.2" />
          <path
            d="M12.5 19 24 6M19.5 19 8 6"
            stroke="currentColor"
            stroke-width="2.2"
            stroke-linecap="round"
          />
        </svg>
      </span>
      <strong>Spuren hierher ziehen</strong>
      <span
        >oder klicken, um sie auszuwählen. Alle Spuren laufen gemeinsam auf einer Zeitleiste.</span
      >
    </button>

    <template v-else>
      <EditTimeline class="grow" />
      <EditTransport />
    </template>
    <ContextMenu />
  </section>
</template>

<style scoped>
.edit {
  height: 100%;
  max-width: 1100px;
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

.actions {
  display: flex;
  gap: var(--space-2);
}

.grow {
  flex: 1;
  min-height: 0;
  align-self: stretch;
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
  background: linear-gradient(160deg, color-mix(in srgb, #ff9f0a 75%, white), #ff9f0a);
  box-shadow: 0 10px 24px -8px #ff9f0a;
}

.dragging .drop,
.dragging :deep(.timeline) {
  box-shadow:
    inset 0 0 0 2px var(--accent),
    var(--shadow);
}
</style>
