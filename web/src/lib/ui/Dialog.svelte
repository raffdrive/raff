<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } =
    $props();

  const id = $props.id();

  function open(dialog: HTMLDialogElement) {
    const opener = document.activeElement as HTMLElement | null;
    dialog.showModal();
    return () => opener?.focus();
  }
</script>

<!-- The browser's own dialog: Escape closes it, and Tab stays inside. -->
<dialog
  {@attach open}
  aria-labelledby={id}
  {onclose}
  class="m-auto max-h-[calc(100dvh-2rem)] w-[min(100%-2rem,28rem)] overflow-y-auto overscroll-contain rounded-panel border border-line bg-paper p-6 text-ink shadow-[0_8px_18px_rgb(6_14_34/0.3)] transition backdrop:bg-[rgb(6_14_34/0.5)] starting:translate-y-2 starting:opacity-0"
>
  <h2 {id} class="mb-4 text-subtitle font-semibold">{title}</h2>
  {@render children()}
</dialog>
