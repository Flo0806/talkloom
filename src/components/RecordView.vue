<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { engine, send } from "../engine";
import type { RecordMode, Source, SourceId } from "../types/protocol";
import RecordBar from "./RecordBar.vue";
import SourceRow from "./SourceRow.vue";

defineEmits<{ transcribe: [files: string[]] }>();

const selected = ref<SourceId[]>([]);
const mode = ref<RecordMode>("both");
/** What is being recorded, kept so a source that ends mid-recording stays visible. */
const recorded = ref<Source[]>([]);

const rows = computed(() => {
  const live = engine.sources.map((source) => ({ source, gone: false }));
  const gone = recorded.value
    .filter((r) => !engine.sources.some((s) => s.id === r.id))
    .map((source) => ({ source, gone: true }));
  return [...live, ...gone];
});

// Selection follows the list: a source that disappears while idle is deselected.
watch(
  () => engine.sources,
  (sources) => {
    if (engine.recording) return;
    selected.value = selected.value.filter((id) => sources.some((s) => s.id === id));
  },
);

watch(
  () => engine.recording,
  (recording) => {
    if (!recording) recorded.value = [];
  },
);

function toggle(id: SourceId) {
  if (engine.recording) return;
  selected.value = selected.value.includes(id)
    ? selected.value.filter((s) => s !== id)
    : [...selected.value, id];
}

function start() {
  recorded.value = engine.sources.filter((s) => selected.value.includes(s.id));
  void send({ type: "startRecording", sources: selected.value, mode: mode.value });
}

function stop() {
  void send({ type: "stopRecording" });
}
</script>

<template>
  <section class="record">
    <header class="head">
      <h1>Aufnehmen</h1>
      <p>Wähle aus, was du aufnehmen möchtest. Der Pegel zeigt dir, was gerade Ton macht.</p>
    </header>

    <div class="panel glass">
      <div v-if="engine.blocked" class="empty">
        <strong>Aufnehmen geht gerade nicht</strong>
        <span>{{ engine.blocked }}</span>
      </div>
      <div v-else-if="rows.length === 0" class="empty">
        <strong>Gerade spielt keine App Ton ab</strong>
        <span>Starte Musik, ein Video oder einen Anruf. Die Quelle erscheint dann hier.</span>
      </div>
      <TransitionGroup v-else tag="div" name="list" class="list">
        <SourceRow
          v-for="{ source, gone } in rows"
          :key="source.id"
          :app="source.app"
          :title="source.title"
          :peak="engine.levels[source.id] ?? 0"
          :selected="selected.includes(source.id)"
          :locked="engine.recording"
          :gone="gone"
          @toggle="toggle(source.id)"
        />
      </TransitionGroup>
    </div>

    <RecordBar
      v-model:mode="mode"
      :count="selected.length"
      :recording="engine.recording"
      :elapsed-ms="engine.recordingMs"
      :last="engine.last"
      @start="start"
      @stop="stop"
      @transcribe="$emit('transcribe', $event)"
    />
  </section>
</template>

<style scoped>
.record {
  height: 100%;
  max-width: 880px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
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

.panel {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--space-2);
  border-radius: var(--radius-xl);
}

.list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.empty {
  height: 100%;
  min-height: 160px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  padding: var(--space-6);
  text-align: center;
  color: var(--text-2);
}

.empty strong {
  color: var(--text);
  font-size: 16px;
  font-weight: 600;
}

.list-enter-active,
.list-leave-active {
  transition:
    opacity 260ms var(--ease),
    transform 260ms var(--ease);
}

.list-enter-from,
.list-leave-to {
  opacity: 0;
  transform: translateY(6px);
}

.list-move {
  transition: transform 320ms var(--ease);
}
</style>
