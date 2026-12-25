<script lang="ts" generics="T">
  import type { CreateQueryResult } from "@tanstack/svelte-query";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import type { Snippet } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let { query, children }: { query: CreateQueryResult<T, Error>; children: Snippet<[T]> } =
    $props();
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
  <LoaderCircle size={20} class="my-4 animate-spin text-mute" role="img" aria-label={m.loading()} />
{/if}
