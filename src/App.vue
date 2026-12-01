<script setup lang="ts">
import { onMounted, ref } from "vue";
import AppBackdrop from "./components/AppBackdrop.vue";
import HomeView from "./components/HomeView.vue";
import NoticeStack from "./components/NoticeStack.vue";
import RecordView from "./components/RecordView.vue";
import TitleBar from "./components/TitleBar.vue";
import EditView from "./components/EditView.vue";
import TranscribeView from "./components/TranscribeView.vue";
import { connectEditor, editor } from "./edit";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask } from "@tauri-apps/plugin-dialog";
import { connectEngine, engine } from "./engine";
import { connectTranscription, running, startWith } from "./transcribe";

type View = "home" | "record" | "transcribe" | "edit";
const view = ref<View>("home");

async function transcribeRecording(files: string[]) {
  await startWith(files);
  view.value = "transcribe";
}

/** Asks before closing while something is still at work; finished work is safe either way. */
async function confirmClose(): Promise<boolean> {
  const what = engine.recording
    ? {
        title: "Aufnahme läuft",
        text: "Wenn du Talkloom jetzt beendest, endet die Aufnahme. Bisher Aufgenommenes ist gespeichert.",
      }
    : running.value
      ? {
          title: "Transkription läuft",
          text: "Wenn du Talkloom jetzt beendest, wird sie angehalten. Fertige Dateien bleiben erhalten.",
        }
      : editor.edit?.job === "export"
        ? {
            title: "Export läuft",
            text: "Wenn du Talkloom jetzt beendest, wird der Export abgebrochen. Deine Schnitte bleiben gespeichert.",
          }
        : null;
  if (!what) return true;
  return ask(what.text, {
    title: what.title,
    kind: "warning",
    okLabel: "Beenden",
    cancelLabel: "Weiterlaufen lassen",
  });
}

onMounted(async () => {
  await Promise.all([connectEngine(), connectTranscription(), connectEditor()]);
  await getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await confirmClose())) event.preventDefault();
  });
});
</script>

<template>
  <AppBackdrop />
  <div class="shell">
    <TitleBar :can-go-back="view !== 'home'" @back="view = 'home'" />
    <main class="content">
      <Transition name="view" mode="out-in">
        <HomeView v-if="view === 'home'" @open="view = $event" />
        <RecordView v-else-if="view === 'record'" @transcribe="transcribeRecording" />
        <TranscribeView v-else-if="view === 'transcribe'" />
        <EditView v-else-if="view === 'edit'" />
      </Transition>
    </main>
    <NoticeStack />
  </div>
</template>

<style scoped>
.shell {
  position: relative;
  height: 100%;
  display: flex;
  flex-direction: column;
}

.content {
  flex: 1;
  min-height: 0;
  padding: 0 var(--space-7) var(--space-6);
}

.view-enter-active,
.view-leave-active {
  transition:
    opacity var(--duration) var(--ease),
    transform var(--duration) var(--ease);
}

.view-enter-from {
  opacity: 0;
  transform: translateY(12px) scale(0.99);
}

.view-leave-to {
  opacity: 0;
  transform: translateY(-8px) scale(0.99);
}
</style>
