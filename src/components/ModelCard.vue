<script setup lang="ts">
import { computed } from "vue";
import { formatBytes } from "../format";
import { describeModelError } from "../messages";
import { cancelDownload, downloadModel, transcription } from "../transcribe";

const model = computed(() => transcription.model);
const percent = computed(() =>
  model.value.totalBytes ? Math.round((model.value.doneBytes / model.value.totalBytes) * 100) : 0,
);
</script>

<template>
  <section class="card glass">
    <div class="text">
      <strong>Einmalig: Sprachmodell laden</strong>
      <span>
        Talkloom erkennt Sprache direkt auf deinem Rechner. Dafür braucht es einmal ein Modell ({{
          formatBytes(model.totalBytes)
        }}). Danach geht alles ohne Internet.
      </span>
      <span v-if="model.error" class="error">{{ describeModelError(model.error) }}</span>
    </div>
    <div v-if="model.downloading" class="progress">
      <div class="track"><div class="fill" :style="{ width: `${percent}%` }" /></div>
      <span class="numbers">
        {{ formatBytes(model.doneBytes) }} von {{ formatBytes(model.totalBytes) }}
      </span>
      <button class="secondary" @click="cancelDownload">Abbrechen</button>
    </div>
    <button v-else class="primary" @click="downloadModel">
      {{ model.error ? "Noch einmal versuchen" : "Modell laden" }}
    </button>
  </section>
</template>

<style scoped>
.card {
  display: flex;
  align-items: center;
  gap: var(--space-5);
  padding: var(--space-4) var(--space-5);
  border-radius: var(--radius-lg);
}

.text {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
  color: var(--text-2);
}

.text strong {
  color: var(--text);
  font-weight: 600;
}

.error {
  color: var(--record);
}

.progress {
  width: 280px;
  display: grid;
  grid-template-columns: 1fr auto;
  align-items: center;
  gap: 6px var(--space-3);
}

.track {
  grid-column: 1 / -1;
  height: 8px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
  overflow: hidden;
}

.fill {
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 200ms linear;
}

.numbers {
  font-size: 12.5px;
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
}
</style>
