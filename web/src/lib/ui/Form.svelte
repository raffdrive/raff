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
</script>

<form
  class="grid gap-5"
  onsubmit={(event) => {
    event.preventDefault();
    if (!busy) onsend();
  }}
>
  {@render children()}
  <Trouble {error} />
  <div class="grid auto-cols-fr grid-flow-col gap-3">
    {#if oncancel}<Button type="button" onclick={oncancel}>{m.cancel()}</Button>{/if}
    <Button look="main" {busy}>{button}</Button>
  </div>
</form>
