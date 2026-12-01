<script setup lang="ts">
import { onMounted, ref } from "vue";
import AppBackdrop from "./components/AppBackdrop.vue";
import HomeView from "./components/HomeView.vue";
import NoticeStack from "./components/NoticeStack.vue";
import RecordView from "./components/RecordView.vue";
import TitleBar from "./components/TitleBar.vue";
import { connectEngine } from "./engine";

const view = ref<"home" | "record">("home");

onMounted(connectEngine);
</script>

<template>
  <AppBackdrop />
  <div class="shell">
    <TitleBar :can-go-back="view !== 'home'" @back="view = 'home'" />
    <main class="content">
      <Transition name="view" mode="out-in">
        <HomeView v-if="view === 'home'" @open="view = $event" />
        <RecordView v-else-if="view === 'record'" />
      </Transition>
    </main>
    <NoticeStack />
  </div>
</template>

<style scoped>
.shell {
  position: relative;
  height: 100%;
  display: flex;
  flex-direction: column;
}

.content {
  flex: 1;
  min-height: 0;
  padding: 0 var(--space-7) var(--space-6);
}

.view-enter-active,
.view-leave-active {
  transition:
    opacity var(--duration) var(--ease),
    transform var(--duration) var(--ease);
}

.view-enter-from {
  opacity: 0;
  transform: translateY(12px) scale(0.99);
}

.view-leave-to {
  opacity: 0;
  transform: translateY(-8px) scale(0.99);
}
</style>
