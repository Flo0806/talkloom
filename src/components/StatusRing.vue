<script setup lang="ts">
import { computed } from "vue";
import type { RowStatus } from "../transcribe";

const props = defineProps<{ status: RowStatus; fraction?: number }>();

const R = 9;
const CIRCUMFERENCE = 2 * Math.PI * R;
const dash = computed(() => CIRCUMFERENCE * (1 - Math.min(1, Math.max(0.02, props.fraction ?? 0))));
</script>

<template>
  <span class="ring" :class="status" :aria-label="status" role="img">
    <svg viewBox="0 0 22 22" width="22" height="22">
      <circle class="track" cx="11" cy="11" :r="R" />
      <circle
        v-if="status === 'running'"
        class="arc"
        cx="11"
        cy="11"
        :r="R"
        :stroke-dasharray="CIRCUMFERENCE"
        :stroke-dashoffset="dash"
      />
      <circle
        v-else-if="status === 'preparing'"
        class="arc spin"
        cx="11"
        cy="11"
        :r="R"
        :stroke-dasharray="`${CIRCUMFERENCE * 0.28} ${CIRCUMFERENCE}`"
      />
      <template v-else-if="status === 'done'">
        <circle class="fill" cx="11" cy="11" r="10" />
        <path class="mark" d="m6.8 11.3 2.7 2.7 5.7-6" />
      </template>
      <template v-else-if="status === 'failed'">
        <circle class="fill" cx="11" cy="11" r="10" />
        <path class="mark" d="M11 6.5v5.2M11 15.2v.1" />
      </template>
    </svg>
  </span>
</template>

<style scoped>
.ring {
  display: inline-grid;
  width: 22px;
  height: 22px;
  flex: none;
}

circle {
  fill: none;
  stroke-width: 2.2;
}

.track {
  stroke: var(--meter-track);
}

.waiting .track {
  stroke: var(--text-3);
  stroke-dasharray: 2.2 3.4;
}

.arc {
  stroke: var(--accent);
  stroke-linecap: round;
  transform: rotate(-90deg);
  transform-origin: 11px 11px;
  transition: stroke-dashoffset 400ms var(--ease);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(-90deg);
  }
  to {
    transform: rotate(270deg);
  }
}

.fill {
  stroke: none;
}

.done .fill {
  fill: var(--ok);
}

.failed .fill {
  fill: var(--record);
}

.mark {
  fill: none;
  stroke: white;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.done svg {
  animation: pop 360ms var(--ease);
}

@keyframes pop {
  0% {
    transform: scale(0.6);
  }
  60% {
    transform: scale(1.12);
  }
  100% {
    transform: scale(1);
  }
}
</style>
