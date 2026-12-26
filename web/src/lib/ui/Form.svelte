<script lang="ts">
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    button,
    busy,
    error,
    onsend,
    oncancel,
    children,
  }: {
    /** What its button says. */
    button: string;
    busy: boolean;
    error?: Error | null;
    onsend: () => void;
    oncancel?: () => void;
    children: Snippet;
  } = $props();

  // A moment passes until `busy` is there. A key that bounces is faster and would send it twice.
  let justSent = false;
  $effect(() => {
    if (busy) justSent = false;
  });
</script>

<form
  class="grid gap-5"
  onsubmit={(event) => {
    event.preventDefault();
    if (busy || justSent) return;
    justSent = true;
    setTimeout(() => (justSent = false), 50);
    onsend();
  }}
>
  {@render children()}
  <Trouble {error} />
  <div class="flex flex-wrap gap-3 *:flex-1">
    {#if oncancel}<Button type="button" onclick={oncancel}>{m.cancel()}</Button>{/if}
    <Button look="main" {busy}>{button}</Button>
  </div>
</form>
