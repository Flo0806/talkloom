<script setup lang="ts">
import { computed } from "vue";
import { editor } from "../edit";
import { engine } from "../engine";
import { formatDuration } from "../format";
import { overallFraction, position, running, transcription } from "../transcribe";
import HomeTile from "./HomeTile.vue";

defineEmits<{ open: ["record" | "transcribe" | "edit"] }>();

const recordingBusy = computed(() =>
  engine.recording
    ? { label: `Nimmt auf · ${formatDuration(engine.recordingMs)}`, fraction: 0 }
    : null,
);
const editBusy = computed(() => {
  const edit = editor.edit;
  if (edit?.job === "export") {
    return {
      label: `Export · ${Math.round(edit.jobFraction * 100)} %`,
      fraction: edit.jobFraction,
    };
  }
  return editor.playing ? { label: "Spielt", fraction: 0 } : null;
});
const transcribeBusy = computed(() => {
  if (!running.value) return null;
  // Read to stay reactive: progress events change it.
  void transcription.current;
  const { index, total } = position.value;
  return { label: total > 1 ? `${index} von ${total}` : "Läuft", fraction: overallFraction() };
});
</script>

<template>
  <section class="home">
    <header class="intro">
      <h1>Was möchtest du tun?</h1>
      <p>Aufnehmen, schneiden, verschriftlichen. Alles bleibt auf deinem Rechner.</p>
    </header>
    <div class="tiles">
      <HomeTile
        title="Aufnehmen"
        text="Ton von Apps und Browser-Tabs aufzeichnen, auch mehrere gleichzeitig."
        tone="record"
        :busy="recordingBusy"
        @click="$emit('open', 'record')"
      >
        <circle cx="16" cy="16" r="7" fill="currentColor" />
        <circle cx="16" cy="16" r="12" fill="none" stroke="currentColor" stroke-width="2" />
      </HomeTile>
      <HomeTile
        title="Schneiden"
        text="Spuren anordnen, kürzen, lauter und leiser machen."
        tone="edit"
        :busy="editBusy"
        @click="$emit('open', 'edit')"
      >
        <circle cx="10" cy="22" r="4" fill="none" stroke="currentColor" stroke-width="2" />
        <circle cx="22" cy="22" r="4" fill="none" stroke="currentColor" stroke-width="2" />
        <path
          d="M12.5 19 24 6M19.5 19 8 6"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
        />
      </HomeTile>
      <HomeTile
        title="Transkribieren"
        text="Aus Gesprächen Text machen, mit Sprechern und Zeitmarken."
        tone="transcribe"
        :busy="transcribeBusy"
        @click="$emit('open', 'transcribe')"
      >
        <path
          d="M7 9h18M7 15h18M7 21h11"
          stroke="currentColor"
          stroke-width="2.2"
          stroke-linecap="round"
        />
      </HomeTile>
    </div>
  </section>
</template>

<style scoped>
.home {
  height: 100%;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: var(--space-7);
  max-width: 980px;
  margin: 0 auto;
  padding-bottom: var(--space-7);
}

.intro {
  text-align: center;
}

h1 {
  margin: 0 0 var(--space-2);
  font-size: 34px;
  font-weight: 650;
  letter-spacing: -0.02em;
}

p {
  margin: 0;
  color: var(--text-2);
  font-size: 15px;
}

.tiles {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: var(--space-5);
}
</style>
