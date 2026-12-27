<script lang="ts" module>
  import type { Kind } from "./kinds.ts";

  // White shapes on a square of 24, like single tiles of a Moroccan wall.
  const shapes: Record<Kind, string> = {
    pdf: "M12 3l2.6 6.4L21 12l-6.4 2.6L12 21l-2.6-6.4L3 12l6.4-2.6zm0 7a2 2 0 100 4 2 2 0 000-4z",
    doc: "M12 3.5l8.5 8.5-8.5 8.5L3.5 12zm0 5.5l-3 3 3 3 3-3z",
    text: "M5 5h14v2.6H5zm0 5.7h14v2.6H5zm0 5.7h9V19H5z",
    sheet: "M5 5h6.2v6.2H5zm7.8 0H19v6.2h-6.2zM5 12.8h6.2V19H5zm7.8 0H19V19h-6.2z",
    picture:
      "M12 4a3.6 3.6 0 013.5 4.5A3.6 3.6 0 1115.5 15.5 3.6 3.6 0 118.5 15.5 3.6 3.6 0 118.5 8.5 3.6 3.6 0 0112 4zm0 5.8a2.2 2.2 0 100 4.4 2.2 2.2 0 000-4.4z",
    video: "M7 4.5l12.5 7.5L7 19.5z",
    sound: "M9 5l10-2v12.2a2.9 2.9 0 11-2-2.7V7.4l-6 1.2v8.6a2.9 2.9 0 11-2-2.7z",
    zip: "M8.4 3.5h7.2l4.9 4.9v7.2l-4.9 4.9H8.4l-4.9-4.9V8.4zM9.2 9.2v5.6h5.6V9.2z",
    other: "M6 3.5h8l4 4v13H6zm7 1.5v3.5h3.5z",
  };
  const colours: Record<Kind, string> = {
    pdf: "bg-pdf",
    doc: "bg-doc",
    text: "bg-doc",
    sheet: "bg-sheet",
    picture: "bg-picture",
    video: "bg-video",
    sound: "bg-video",
    zip: "bg-zip",
    other: "bg-zip",
  };
</script>

<script lang="ts">
  import { kindOf, type Named } from "./kinds.ts";

  let { isFolder, ...file }: Named & { isFolder: boolean } = $props();

  const kind = $derived(kindOf(file));
</script>

<!-- As wide as the box around it. -->
{#if isFolder}
  <svg viewBox="0 0 24 24" class="aspect-square w-full rounded-icon bg-soft" aria-hidden="true">
    <path
      d="M5 7.3C5 6.6 5.6 6 6.3 6h3.3c.4 0 .8.2 1 .5l.9 1.2h6.2c.7 0 1.3.6 1.3 1.3v7.7c0 .7-.6 1.3-1.3 1.3H6.3C5.6 18 5 17.4 5 16.7z"
      class="fill-accent"
    />
  </svg>
{:else}
  <svg
    viewBox="0 0 24 24"
    class="aspect-square w-full rounded-icon {colours[kind]}"
    aria-hidden="true"
  >
    <path d={shapes[kind]} fill="#fff" fill-rule="evenodd" />
  </svg>
{/if}
