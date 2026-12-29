<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import CopyIcon from "@lucide/svelte/icons/copy";
  import { m } from "#lib/texts.ts";
  import IconButton from "./IconButton.svelte";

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
  <IconButton
    icon={copied ? Check : CopyIcon}
    label={copied ? m.copied() : `${m.copy()}: ${label}`}
    onclick={copy}
  />
</div>
