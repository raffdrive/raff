<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import CopyIcon from "@lucide/svelte/icons/copy";
  import { m } from "#lib/paraglide/messages.js";

  let { text, label }: { text: string; label: string } = $props();

  let copied = $state(false);
  let shown: HTMLElement;

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      // Without https the browser has no clipboard. Selected, it is only one step away.
      getSelection()?.selectAllChildren(shown);
    }
  }
</script>

<!-- Something to pass on: a link, a secret, a list of codes. -->
<div class="flex items-start gap-1 rounded-control bg-panel ps-3">
  <code
    bind:this={shown}
    class="flex-1 py-3 text-small whitespace-pre-wrap wrap-anywhere select-all"
    aria-label={label}
  >
    {text}
  </code>
  <button
    type="button"
    class="grid size-11.5 shrink-0 place-items-center rounded-control text-mute hover:text-ink"
    aria-label={copied ? m.copied() : m.copy()}
    onclick={copy}
  >
    {#if copied}
      <Check size={19} strokeWidth={1.75} />
    {:else}
      <CopyIcon size={19} strokeWidth={1.75} />
    {/if}
  </button>
</div>
