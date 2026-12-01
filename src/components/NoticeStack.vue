<script setup lang="ts">
import { dismiss, engine } from "../engine";
</script>

<template>
  <TransitionGroup tag="div" name="notice" class="stack" aria-live="polite">
    <button
      v-for="notice in engine.notices"
      :key="notice.id"
      class="notice glass"
      :class="notice.tone"
      @click="dismiss(notice.id)"
    >
      {{ notice.text }}
    </button>
  </TransitionGroup>
</template>

<style scoped>
.stack {
  position: fixed;
  top: 64px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--space-2);
  z-index: 10;
}

.notice {
  max-width: 460px;
  padding: 10px 18px;
  border-radius: var(--radius-pill);
  background: var(--glass-strong);
  font-weight: 500;
  text-align: center;
}

.notice.error {
  color: var(--record);
}

.notice-enter-active,
.notice-leave-active {
  transition:
    opacity 260ms var(--ease),
    transform 260ms var(--ease);
}

.notice-enter-from,
.notice-leave-to {
  opacity: 0;
  transform: translateY(-8px);
}
</style>
