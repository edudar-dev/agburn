// Inlines assets/icons/agburn.svg, so that the page needs no other file; a test keeps them in step.
export const ICON = `<svg class="icon" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" aria-hidden="true">
<rect width="64" height="64" rx="10" fill="#341912" />
<polygon points="16,10 20,14 24,10 28,14 32,10 36,14 40,10 44,14 48,10 48,54 44,50 40,54 36,50 32,54 28,50 24,54 20,50 16,54" fill="#F3E9E6" />
<rect x="21" y="20" width="22" height="6" fill="#E09582" />
<rect x="21" y="31" width="12" height="4" fill="#341912" />
<rect x="37" y="31" width="6" height="4" fill="#341912" />
<rect x="35" y="39" width="8" height="4" fill="#341912" />
</svg>`;

export const FAVICON = `data:image/svg+xml,${encodeURIComponent(ICON)}`;
