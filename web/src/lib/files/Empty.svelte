<script lang="ts" module>
  import { Refused } from "#lib/ask.ts";

  /** The server says that it is not there, or not for them. That is an answer and no problem. */
  export const isNo = (error?: Error | null) =>
    error instanceof Refused && [403, 404].includes(error.status);
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import { explain } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";

  let {
    title,
    text,
    error,
    again,
    children,
    action,
  }: {
    title: string;
    text?: string;
    /** It is not empty, the server did not answer. "It is not there" is an answer. */
    error?: Error | null;
    again?: () => unknown;
    children?: Snippet;
    /** What to do about it. */
    action?: Snippet;
  } = $props();
</script>

<!-- Instead of a list: nothing here, and why. -->
<div class="grid min-h-[45dvh] place-content-center justify-items-center px-4 text-center">
  {#if error && !isNo(error)}
    <p role="alert" class="mb-4 max-w-[44ch] text-balance">{explain(error)}</p>
    <Button onclick={() => again?.()}>{m.try_again()}</Button>
  {:else}
    <h2 class="text-subtitle font-semibold text-balance">{title}</h2>
    <div class="mt-2 max-w-[44ch] text-balance text-mute">
      {#if children}{@render children()}{:else}{text}{/if}
    </div>
    {#if action}<div class="mt-5">{@render action()}</div>{/if}
  {/if}
</div>
