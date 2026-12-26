<script lang="ts" generics="T">
  import type { CreateQueryResult } from "@tanstack/svelte-query";
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "./Skeleton.svelte";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    name,
    query,
    rows,
    shape,
    children,
  }: {
    /** Anything, but only one of its kind. */
    name: string;
    query: CreateQueryResult<T, Error>;
    /** How many lines of a list we expect the first time. */
    rows?: number;
    /** Or, if it is no list, the shape of what comes. */
    shape?: Snippet;
    children: Snippet<[T]>;
  } = $props();

  // The skeleton takes the room it needed the last time, so nothing below it jumps when it comes.
  // svelte-ignore state_referenced_locally (its name never changes)
  const memory = `height ${name}`;
  const before = Number(localStorage.getItem(memory));
  let height = $state(0);
  $effect(() => {
    if (height) localStorage.setItem(memory, String(height));
  });
</script>

<!-- Something from the server: there, on its way, or not possible. -->
{#if query.data !== undefined}
  <div bind:offsetHeight={height}>{@render children(query.data)}</div>
{:else if query.error}
  <div class="grid justify-items-start gap-3">
    <Trouble error={query.error} />
    <Button onclick={() => query.refetch()}>{m.try_again()}</Button>
  </div>
{:else}
  <div class="overflow-clip" style:height={before ? `${before}px` : undefined}>
    <Skeleton rows={before ? Math.min(Math.round(before / 67), 12) : rows} children={shape} />
  </div>
{/if}
