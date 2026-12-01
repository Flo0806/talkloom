<script setup lang="ts">
import { formatDuration } from "../format";
import type { PreviewLine } from "../types/protocol";

const props = defineProps<{ lines: PreviewLine[]; speakers: string[] }>();

const hue = (speaker: string) => (Math.max(0, props.speakers.indexOf(speaker)) * 67 + 250) % 360;
</script>

<template>
  <section class="preview glass">
    <TransitionGroup v-if="lines.length" tag="ol" name="line" class="lines">
      <li v-for="line in lines" :key="`${line.startMs}-${line.speaker}`">
        <span class="time">{{ formatDuration(line.startMs) }}</span>
        <span class="who" :style="{ color: `hsl(${hue(line.speaker)} 65% 55%)` }">
          {{ line.speaker }}
        </span>
        <span class="text">
          <em v-if="line.overlaps" class="overlap">gleichzeitig</em>
          {{ line.text }}
        </span>
      </li>
    </TransitionGroup>
    <div v-else class="empty">Hier erscheint das Gespräch, sobald die erste Datei fertig ist.</div>
  </section>
</template>

<style scoped>
.preview {
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-xl);
  overflow: hidden;
}

.lines {
  list-style: none;
  margin: 0;
  padding: var(--space-4) var(--space-5);
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  user-select: text;
}

li {
  display: grid;
  grid-template-columns: 56px 120px 1fr;
  gap: var(--space-3);
  line-height: 1.5;
}

.time {
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
  font-size: 12.5px;
  padding-top: 2px;
}

.who {
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.overlap {
  font-style: normal;
  font-size: 11px;
  font-weight: 600;
  color: var(--text-2);
  background: var(--hover);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  margin-right: 4px;
}

.empty {
  flex: 1;
  display: grid;
  place-items: center;
  padding: var(--space-5);
  color: var(--text-3);
  text-align: center;
}

.line-enter-active {
  transition:
    opacity 400ms ease,
    transform 400ms var(--ease);
}

.line-enter-from {
  opacity: 0;
  transform: translateY(4px);
}
</style>
