<template>
  <svg viewBox="0 0 32 32" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <defs>
      <linearGradient id="wisp-bg" x1="0" y1="0" x2="32" y2="32" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="var(--wisp-accent)" />
        <stop offset="100%" stop-color="var(--wisp-accent-hover)" />
      </linearGradient>
    </defs>
    <rect width="32" height="32" rx="8.5" fill="url(#wisp-bg)" />
    <path
      d="M7 10.5L10.5 21.5M16 10.5L19.5 21.5"
      stroke="var(--wisp-on-accent)"
      stroke-opacity="0.58"
      stroke-width="3.6"
      stroke-linecap="round"
    />
    <path
      d="M10.5 21.5L16 10.5M19.5 21.5L25 10.5"
      stroke="var(--wisp-on-accent)"
      stroke-width="3.6"
      stroke-linecap="round"
    />
  </svg>
</template>
