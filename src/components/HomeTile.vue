<script setup lang="ts">
import StatusRing from "./StatusRing.vue";

defineProps<{
  title: string;
  text: string;
  tone: "record" | "edit" | "transcribe";
  soon?: boolean;
  /** Shown while this task works in the background. */
  busy?: { label: string; fraction: number } | null;
}>();
</script>

<template>
  <button class="tile glass" :class="[tone, { soon }]" :disabled="soon">
    <span class="icon">
      <svg viewBox="0 0 32 32" width="30" height="30" aria-hidden="true"><slot /></svg>
    </span>
    <span class="title">{{ title }}</span>
    <span class="text">{{ text }}</span>
    <span v-if="soon" class="badge">Bald</span>
    <span v-else-if="busy" class="badge busy">
      <StatusRing :status="busy.fraction > 0 ? 'running' : 'preparing'" :fraction="busy.fraction" />
      {{ busy.label }}
    </span>
  </button>
</template>

<style scoped>
.tile {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--space-2);
  min-height: 210px;
  padding: var(--space-6) var(--space-5);
  border-radius: var(--radius-xl);
  text-align: left;
  transition:
    transform var(--duration) var(--ease),
    box-shadow var(--duration) var(--ease),
    background var(--duration) var(--ease);
}

.tile:not(.soon):hover {
  transform: translateY(-4px);
  background: var(--glass-strong);
}

.tile:not(.soon):active {
  transform: translateY(-1px) scale(0.99);
}

.icon {
  --tint: var(--accent);
  width: 60px;
  height: 60px;
  display: grid;
  place-items: center;
  margin-bottom: var(--space-4);
  border-radius: 18px;
  color: white;
  background: linear-gradient(160deg, color-mix(in srgb, var(--tint) 80%, white), var(--tint));
  box-shadow: 0 8px 20px -6px color-mix(in srgb, var(--tint) 70%, transparent);
}

.record .icon {
  --tint: var(--record);
}

.edit .icon {
  --tint: #ff9f0a;
}

.transcribe .icon {
  --tint: var(--accent);
}

.title {
  font-size: 19px;
  font-weight: 620;
  letter-spacing: -0.01em;
}

.text {
  color: var(--text-2);
  font-size: 13.5px;
}

.soon {
  cursor: default;
}

.soon .icon,
.soon .title,
.soon .text {
  opacity: 0.55;
}

.soon .icon {
  filter: saturate(0.4);
}

.badge.busy {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 10px 4px 5px;
  color: var(--text);
  background: var(--accent-soft);
}

.badge {
  position: absolute;
  top: var(--space-5);
  right: var(--space-5);
  padding: 3px 10px;
  border-radius: var(--radius-pill);
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-2);
  background: var(--hover);
}
</style>
