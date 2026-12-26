<script lang="ts">
  import type { Snippet } from "svelte";
  import { Refused } from "#lib/ask.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { explain } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";

  let {
    title,
    text,
    error,
    again,
    children,
  }: {
    title: string;
    text?: string;
    /** It is not empty, the server did not answer. "It is not there" is an answer. */
    error?: Error | null;
    again?: () => unknown;
    children?: Snippet;
  } = $props();

  const isProblem = $derived(
    error && !(error instanceof Refused && [403, 404].includes(error.status)),
  );
</script>

<!-- Instead of a list: nothing here, and why. -->
<div class="grid min-h-[45dvh] place-content-center justify-items-center px-4 text-center">
  {#if error && isProblem}
    <p role="alert" class="mb-4 max-w-[44ch] text-balance">{explain(error)}</p>
    <Button onclick={() => again?.()}>{m.try_again()}</Button>
  {:else}
    <h2 class="text-subtitle font-semibold text-balance">{title}</h2>
    <div class="mt-2 max-w-[44ch] text-balance text-mute">
      {#if children}{@render children()}{:else}{text}{/if}
    </div>
  {/if}
</div>
