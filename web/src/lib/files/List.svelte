<script lang="ts">
  import type { CreateQueryResult } from "@tanstack/svelte-query";
  import type { Snippet } from "svelte";
  import type { Found } from "#lib/api/index.ts";
  import Bell from "#lib/Bell.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Empty from "./Empty.svelte";
  import type { About } from "./entries.ts";
  import Files from "./Files.svelte";
  import type { Crumb } from "./folder.ts";
  import SearchLink from "./SearchLink.svelte";
  import ViewSwitch from "./ViewSwitch.svelte";

  let {
    title,
    way,
    query,
    about,
    isReady = true,
    keepsOrder = false,
    noneTitle,
    noneText,
    children,
    buttons,
  }: {
    /** Nothing if it is still on its way. */
    title?: string;
    way?: Crumb[];
    query: CreateQueryResult<Found[], Error>;
    about?: About;
    /** What stands above the list is there too. */
    isReady?: boolean;
    keepsOrder?: boolean;
    /** What it says if there is nothing. */
    noneTitle: string;
    noneText: string;
    /** Between the title and the list. */
    children?: Snippet;
    /** At the end of the title. */
    buttons?: Snippet;
  } = $props();

  const items = $derived(isReady ? (query.data ?? (query.error ? [] : undefined)) : undefined);
</script>

<!-- Files that belong together for another reason than their folder. -->
<Files name={title ?? ""} {items} {about} {keepsOrder}>
  {#snippet head()}
    <Title text={title} {way}>
      {#if !way?.length}<Bell isOnBar />{/if}
      <SearchLink />
      <span class="max-tablet:hidden"><ViewSwitch /></span>
      {@render buttons?.()}
    </Title>
    {@render children?.()}
  {/snippet}
  {#snippet empty()}
    <Empty title={noneTitle} text={noneText} error={query.error} again={query.refetch} />
  {/snippet}
</Files>
