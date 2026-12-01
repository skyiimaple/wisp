<template>
  <svg viewBox="0 0 32 32" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <defs>
      <linearGradient id="wisp-bg" x1="2" y1="2" x2="30" y2="30" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="var(--wisp-accent)" />
        <stop offset="100%" stop-color="var(--wisp-accent-hover)" />
      </linearGradient>
    </defs>
    <rect width="32" height="32" rx="9" fill="url(#wisp-bg)" />
    <!-- Geometric double-wing / air-stream W mark -->
    <path
      d="M7.2 11.4L11.5 21.2L15.6 14.3L19.7 21.2L24.8 10.8"
      stroke="var(--wisp-on-accent)"
      stroke-width="2.4"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <circle cx="24.8" cy="10.8" r="1.8" fill="var(--wisp-on-accent)" fill-opacity="0.9" />
  </svg>
</template>
