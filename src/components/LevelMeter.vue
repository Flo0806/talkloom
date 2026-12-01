<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";

// Level data arrives in bursts; the bar eases down and a peak mark holds briefly, so the
// meter reads calmly instead of flickering.
const props = defineProps<{ peak: number; active: boolean }>();
const emit = defineEmits<{ audible: [boolean] }>();

const FLOOR_DB = -60;
const FALL_PER_SECOND = 0.9;
const HOLD_MS = 900;
const AUDIBLE = 0.04;

const bar = ref(0);
const hold = ref(0);
let holdSince = 0;
let last = performance.now();
let frame = 0;
let audible = false;

function toUnit(peak: number) {
  if (peak <= 0) return 0;
  const db = 20 * Math.log10(peak);
  return Math.min(1, Math.max(0, 1 - db / FLOOR_DB));
}

watch(
  () => props.peak,
  (peak) => {
    const value = toUnit(peak);
    if (value > bar.value) bar.value = value;
    if (value >= hold.value) {
      hold.value = value;
      holdSince = performance.now();
    }
  },
);

function animate(now: number) {
  const dt = (now - last) / 1000;
  last = now;
  bar.value = Math.max(0, bar.value - FALL_PER_SECOND * dt);
  if (now - holdSince > HOLD_MS)
    hold.value = Math.max(bar.value, hold.value - FALL_PER_SECOND * dt);
  const nowAudible = bar.value > AUDIBLE;
  if (nowAudible !== audible) {
    audible = nowAudible;
    emit("audible", audible);
  }
  frame = requestAnimationFrame(animate);
}

onMounted(() => (frame = requestAnimationFrame(animate)));
onBeforeUnmount(() => cancelAnimationFrame(frame));
</script>

<template>
  <div class="meter" :class="{ active }" role="meter" :aria-valuenow="Math.round(bar * 100)">
    <!-- Clipped, not scaled: red must stay at the top of the scale, not at the bar's end. -->
    <div class="fill" :style="{ clipPath: `inset(0 ${100 - bar * 100}% 0 0 round 99px)` }" />
    <div class="hold" :style="{ left: `${hold * 100}%`, opacity: hold > 0.02 ? 1 : 0 }" />
  </div>
</template>

<style scoped>
.meter {
  position: relative;
  height: 8px;
  border-radius: var(--radius-pill);
  background: var(--meter-track);
  overflow: hidden;
}

.fill {
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: linear-gradient(90deg, #30d158 0%, #30d158 65%, #ffd60a 85%, #ff453a 100%);
  opacity: 0.55;
  transition: opacity 200ms ease;
}

.active .fill {
  opacity: 1;
}

.hold {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 3px;
  margin-left: -3px;
  border-radius: 2px;
  background: var(--text-2);
  transition: opacity 200ms ease;
}
</style>
