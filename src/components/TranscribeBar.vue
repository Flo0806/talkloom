<script setup lang="ts">
import { ask } from "@tauri-apps/plugin-dialog";
import { computed } from "vue";
import { reveal } from "../engine";
import { formatDuration, formatRemaining, languageName } from "../format";
import {
  cancel,
  discard,
  done,
  files,
  openFile,
  overallFraction,
  pending,
  position,
  running,
  secondsLeft,
  setLanguage,
  start,
  transcription as t,
} from "../transcribe";
import MenuButton, { type MenuItem } from "./MenuButton.vue";

const emit = defineEmits<{ add: [] }>();

const project = computed(() => t.project);
const language = computed(() => {
  const p = project.value;
  if (p?.language) return languageName(p.language);
  return p?.detectedLanguage ? `${languageName(p.detectedLanguage)} erkannt` : null;
});
const duration = computed(() =>
  Math.max(0, ...files.value.map((f) => (f.state === "done" ? f.durationMs : 0))),
);

const runLine = computed(() => {
  const { index, total } = position.value;
  const count = total > 1 ? `Transkribiere ${index} von ${total}` : "Transkribiere";
  const left = secondsLeft.value;
  return left === null ? count : `${count} · ${formatRemaining(left)}`;
});

const idleLine = computed(() => {
  const waiting = pending.value.length;
  if (waiting === 0) {
    const people = done.value.length;
    return [
      `${people} ${people === 1 ? "Person" : "Personen"}`,
      formatDuration(duration.value),
      language.value,
    ]
      .filter(Boolean)
      .join(" · ");
  }
  return waiting === 1 ? "1 Datei wartet" : `${waiting} Dateien warten`;
});

async function chooseLanguage(code: string | null) {
  if ((project.value?.language ?? null) === code) return;
  const redo =
    done.value.length === 0 ||
    (await ask("Dafür werden alle Dateien noch einmal erkannt. Das Fertige wird ersetzt.", {
      title: "Sprache ändern?",
      kind: "info",
      okLabel: "Ändern",
      cancelLabel: "Abbrechen",
    }));
  if (redo) await setLanguage(code);
}

async function confirmDiscard() {
  const sure = await ask(
    "Das Transkript kommt in den Papierkorb. Deine Audiodateien bleiben, wo sie sind.",
    {
      title: "Transkript verwerfen?",
      kind: "warning",
      okLabel: "Verwerfen",
      cancelLabel: "Behalten",
    },
  );
  if (sure) await discard();
}

const menu = computed<MenuItem[]>(() => {
  const chosen = project.value?.language ?? null;
  return [
    { label: "Dateien hinzufügen…", action: () => emitAdd() },
    {
      label: "Sprache automatisch erkennen",
      checked: chosen === null,
      action: () => void chooseLanguage(null),
    },
    {
      label: "Sprache: Deutsch",
      checked: chosen === "de",
      action: () => void chooseLanguage("de"),
    },
    {
      label: "Sprache: Englisch",
      checked: chosen === "en",
      action: () => void chooseLanguage("en"),
    },
    { label: "Transkript verwerfen…", danger: true, action: () => void confirmDiscard() },
  ];
});

const emitAdd = () => emit("add");
</script>

<template>
  <footer class="bar glass">
    <template v-if="running">
      <div class="info">
        <span class="line">{{ runLine }}</span>
        <div class="track">
          <div class="fill" :style="{ width: `${overallFraction() * 100}%` }" />
        </div>
      </div>
      <button class="secondary" @click="cancel">Anhalten</button>
    </template>
    <template v-else>
      <div class="info">
        <span class="line" :class="{ ok: pending.length === 0 }">
          {{ pending.length === 0 ? "Fertig" : idleLine }}
        </span>
        <span v-if="pending.length === 0" class="sub">{{ idleLine }}</span>
        <span v-if="t.error" class="error">{{ t.error }}</span>
      </div>
      <MenuButton :items="menu" up label="Weitere Möglichkeiten" />
      <template v-if="pending.length === 0 && project?.markdown">
        <button class="secondary" @click="reveal(project.markdown)">Im Ordner zeigen</button>
        <button class="primary" @click="openFile(project.markdown)">Öffnen</button>
      </template>
      <button v-else class="primary" :disabled="!t.model.ready" @click="start">
        {{ done.length ? "Weiter transkribieren" : "Transkribieren" }}
      </button>
    </template>
  </footer>
</template>

<style scoped>
.bar {
  flex: none;
  min-height: 68px;
  display: flex;
  align-items: center;
  gap: var(--space-3);
  padding: var(--space-3) var(--space-4) var(--space-3) var(--space-5);
  border-radius: var(--radius-xl);
}

.info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.line {
  font-weight: 600;
}

.line.ok {
  color: var(--ok);
}

.sub {
  color: var(--text-2);
  font-size: 13px;
}

.error {
  color: var(--record);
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
  border-radius: inherit;
  background: var(--accent);
  transition: width 400ms var(--ease);
}
</style>
