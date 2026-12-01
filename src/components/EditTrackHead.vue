<script setup lang="ts">
import { ref, watch } from "vue";
import { command, toggleTrackInSelection } from "../edit";
import type { EditTrack } from "../types/protocol";
import MenuButton from "./MenuButton.vue";

const props = defineProps<{ track: EditTrack }>();

// The slider moves freely; the edit changes once it is let go, so one drag is one undo step.
const gain = ref(props.track.gainDb);
watch(
  () => props.track.gainDb,
  (db) => (gain.value = db),
);

const label = (db: number) =>
  `${db > 0 ? "+" : ""}${db.toLocaleString("de-DE", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} dB`;

const items = [
  {
    label: "Spur entfernen",
    danger: true,
    action: () => void command({ type: "removeTrack", track: props.track.id }),
  },
];
</script>

<template>
  <div
    class="head"
    :class="{ silent: !track.audible }"
    title="Umschalt-Klick: Spur in die Markierung nehmen oder herausnehmen"
    @click.shift="toggleTrackInSelection(track.id)"
  >
    <div class="top">
      <span class="name" :title="track.path">{{ track.name }}</span>
      <MenuButton :items="items" label="Optionen für diese Spur" />
    </div>
    <div class="controls">
      <button
        class="pill"
        :class="{ on: track.solo }"
        title="Nur diese Spur hören"
        @click="command({ type: 'setSolo', track: track.id, solo: !track.solo })"
      >
        S
      </button>
      <button
        class="pill mute"
        :class="{ on: track.muted }"
        title="Stumm schalten"
        @click="command({ type: 'setMuted', track: track.id, muted: !track.muted })"
      >
        M
      </button>
      <input
        v-model.number="gain"
        class="gain"
        type="range"
        min="-20"
        max="12"
        step="0.5"
        aria-label="Lautstärke"
        @change="command({ type: 'setGain', track: track.id, gainDb: gain })"
        @dblclick="command({ type: 'setGain', track: track.id, gainDb: 0 })"
      />
      <span class="db">{{ label(gain) }}</span>
    </div>
  </div>
</template>

<style scoped>
.head {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 6px;
  padding: 0 var(--space-2) 0 var(--space-4);
  border-bottom: 1px solid var(--meter-track);
  transition: opacity 200ms ease;
}

.head.silent {
  opacity: 0.5;
}

.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-width: 0;
}

.name {
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.controls {
  display: grid;
  grid-template-columns: auto auto 1fr auto;
  align-items: center;
  gap: 6px;
  padding-right: var(--space-2);
}

.pill {
  width: 22px;
  height: 20px;
  border-radius: 6px;
  font-size: 11px;
  font-weight: 700;
  color: var(--text-2);
  background: var(--hover);
}

.pill.on {
  color: white;
  background: var(--accent);
}

.pill.mute.on {
  background: var(--warn);
}

.gain {
  width: 100%;
  min-width: 0;
  accent-color: var(--accent);
}

.db {
  width: 52px;
  text-align: right;
  font-size: 11.5px;
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
}
</style>
