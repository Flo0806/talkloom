<!-- Soft colour behind the glass, so the surfaces have something to blur. -->
<template>
  <div class="backdrop" aria-hidden="true">
    <span class="blob one" />
    <span class="blob two" />
    <span class="blob three" />
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  overflow: hidden;
  pointer-events: none;
}

.blob {
  position: absolute;
  width: 60vmax;
  height: 60vmax;
  border-radius: 50%;
  filter: blur(80px);
  opacity: 0.75;
  animation: drift 40s ease-in-out infinite alternate;
}

.one {
  background: var(--blob-1);
  top: -25vmax;
  left: -15vmax;
}

.two {
  background: var(--blob-2);
  bottom: -30vmax;
  right: -20vmax;
  animation-delay: -12s;
}

.three {
  background: var(--blob-3);
  top: 20vmax;
  left: 35vmax;
  width: 40vmax;
  height: 40vmax;
  opacity: 0.5;
  animation-delay: -24s;
}

@keyframes drift {
  to {
    transform: translate(6vmax, 4vmax) scale(1.08);
  }
}
</style>
