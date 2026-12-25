<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onclose,
    stays = false,
    children,
  }: {
    title: string;
    onclose: () => void;
    /** Only its own button closes it. For something that nobody sees a second time. */
    stays?: boolean;
    children: Snippet;
  } = $props();

  const id = $props.id();

  function open(dialog: HTMLDialogElement) {
    const opener = document.activeElement as HTMLElement | null;
    dialog.showModal();
    // What opened it can be gone by now, for example the button "Remove".
    return () => (opener?.isConnected ? opener : document.getElementById("content"))?.focus();
  }
</script>

<!-- The browser's own dialog: Escape closes it, and Tab stays inside. -->
<dialog
  {@attach open}
  aria-labelledby={id}
  {onclose}
  closedby={stays ? "none" : undefined}
  oncancel={(event) => stays && event.preventDefault()}
  class="m-auto max-h-[calc(100dvh-2rem-2*var(--safe-bottom))] w-[min(100%-2rem,28rem)] overflow-y-auto overscroll-contain rounded-panel border border-line bg-paper p-6 text-ink shadow-[0_8px_18px_rgb(6_14_34/0.3)] transition backdrop:bg-[rgb(6_14_34/0.5)] starting:translate-y-2 starting:opacity-0"
>
  <h2 {id} class="mb-4 text-subtitle font-semibold wrap-anywhere">{title}</h2>
  {@render children()}
</dialog>
