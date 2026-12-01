<script setup lang="ts">
import { computed } from "vue";
import { reveal } from "../engine";
import { fileName } from "../format";
import { openFile, type Result } from "../transcribe";

const props = defineProps<{ result: Result; speakers: string[] }>();

// Preview lines look like `[00:00:05-00:00:14] **Lena:** *(gleichzeitig)* Text`.
const lines = computed(() =>
  props.result.preview
    .split("\n\n")
    .map((line) => /^\[(.+?)-.+?\] \*\*(.+?):\*\*( \*\(gleichzeitig\)\*)? ?(.*)$/s.exec(line))
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => ({ time: m[1], speaker: m[2], overlap: Boolean(m[3]), text: m[4] })),
);

const hue = (speaker: string) => (Math.max(0, props.speakers.indexOf(speaker)) * 67 + 250) % 360;
</script>

<template>
  <section class="result glass">
    <header>
      <div>
        <strong>Fertig</strong>
        <span>{{ fileName(result.markdown) }} und {{ fileName(result.json) }}</span>
      </div>
      <div class="actions">
        <button class="secondary" @click="reveal(result.markdown)">Im Ordner zeigen</button>
        <button class="primary" @click="openFile(result.markdown)">Öffnen</button>
      </div>
    </header>
    <ol class="lines">
      <li v-for="(line, i) in lines" :key="i">
        <span class="time">{{ line.time }}</span>
        <span class="who" :style="{ color: `hsl(${hue(line.speaker)} 70% 55%)` }">
          {{ line.speaker }}
        </span>
        <span class="text">
          <em v-if="line.overlap" class="overlap">gleichzeitig</em>
          {{ line.text }}
        </span>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.result {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-radius: var(--radius-xl);
  overflow: hidden;
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
  padding: var(--space-4) var(--space-5);
  border-bottom: 1px solid var(--glass-edge);
}

header div:first-child {
  display: flex;
  flex-direction: column;
}

header strong {
  color: var(--ok);
  font-weight: 600;
}

header span {
  color: var(--text-2);
  font-size: 12.5px;
}

.actions {
  display: flex;
  gap: var(--space-2);
}

.lines {
  list-style: none;
  margin: 0;
  padding: var(--space-3) var(--space-5) var(--space-5);
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  user-select: text;
}

li {
  display: grid;
  grid-template-columns: 64px 120px 1fr;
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
</style>
