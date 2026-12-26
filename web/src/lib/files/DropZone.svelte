<script lang="ts">
  import Upload from "@lucide/svelte/icons/upload";
  import { m } from "#lib/paraglide/messages.js";
  import { dropped } from "./adding.svelte.ts";
  import { uploads } from "./uploads.svelte.ts";

  let { folder, name }: { folder?: string; name: string } = $props();

  let over = $state<{ id: string; name: string }>();
  let leaving: ReturnType<typeof setTimeout> | undefined;
  const hasFiles = (event: DragEvent) => event.dataTransfer?.types.includes("Files");

  /** The folder below the mouse, or else the open one. */
  function target(event: DragEvent) {
    const box = (event.target as Element).closest?.<HTMLElement>("[data-folder]");
    if (box) return { id: box.dataset.folder!, name: box.dataset.name! };
    return folder ? { id: folder, name } : undefined;
  }

  // Everywhere on the page. Otherwise the browser opens the file and leaves Raff.
  function ondragover(event: DragEvent) {
    if (!hasFiles(event)) return;
    event.preventDefault();
    // It says so again and again as long as the mouse is here, and nothing when it leaves.
    clearTimeout(leaving);
    leaving = setTimeout(() => (over = undefined), 250);
    const next = document.querySelector("dialog[open]") ? undefined : target(event);
    event.dataTransfer!.dropEffect = next ? "copy" : "none";
    if (next?.id !== over?.id) over = next;
  }

  function ondrop(event: DragEvent) {
    if (!hasFiles(event)) return;
    event.preventDefault();
    if (over) void uploads.add(over.id, dropped(event.dataTransfer!));
    over = undefined;
  }
</script>

<svelte:window {ondragover} {ondrop} />

{#if over}
  <div
    class="pointer-events-none fixed inset-0 z-10 grid place-items-end justify-center border-3 border-accent pb-10"
  >
    <p
      role="status"
      class="flex items-center gap-3 rounded-control bg-button px-5 py-3.5 font-semibold text-button-ink shadow-float"
    >
      <Upload size={20} strokeWidth={1.75} aria-hidden="true" />
      {m.drop_here({ folder: over.name })}
    </p>
  </div>
{/if}
