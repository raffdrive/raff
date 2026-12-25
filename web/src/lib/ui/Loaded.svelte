<script lang="ts" generics="T">
  import type { CreateQueryResult } from "@tanstack/svelte-query";
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Bones from "./Bones.svelte";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    query,
    rows,
    shape,
    children,
  }: {
    query: CreateQueryResult<T, Error>;
    /** How many lines of a list we expect. */
    rows?: number;
    /** Or, if it is no list, the shape of what comes. */
    shape?: Snippet;
    children: Snippet<[T]>;
  } = $props();
</script>

<!-- Something from the server: there, on its way, or not possible. -->
{#if query.data !== undefined}
  {@render children(query.data)}
{:else if query.error}
  <div class="grid justify-items-start gap-3">
    <Trouble error={query.error} />
    <Button onclick={() => query.refetch()}>{m.try_again()}</Button>
  </div>
{:else}
  <Bones {rows} children={shape} />
{/if}
