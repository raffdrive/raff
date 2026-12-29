<script lang="ts">
  import BookmarkPlus from "@lucide/svelte/icons/bookmark-plus";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { createInfiniteQuery, keepPreviousData } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    createMySearches,
    createSearchFilters,
    createSearchInside,
    createSearchOffers,
    createSearchSimilar,
    type Found,
  } from "#lib/api/index.ts";
  import type { Line } from "#lib/files/actions.ts";
  import Empty from "#lib/files/Empty.svelte";
  import type { Part } from "#lib/files/entries.ts";
  import Files from "#lib/files/Files.svelte";
  import FilterBar from "#lib/files/FilterBar.svelte";
  import Offers from "#lib/files/Offers.svelte";
  import SavedSearches from "#lib/files/SavedSearches.svelte";
  import {
    askedIn,
    canBeInside,
    canBeSimilar,
    growing,
    isNarrow,
    namesOf,
    searchFor,
  } from "#lib/files/search.ts";
  import SearchField from "#lib/files/SearchField.svelte";
  import ViewSwitch from "#lib/files/ViewSwitch.svelte";
  import { countOf } from "#lib/size.ts";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  const asked = $derived(askedIn(page.url.searchParams));
  const text = $derived(asked.text ?? "");
  const folder = $derived(asked.in);
  /** With only a folder there is nothing to look for yet. */
  const isAsked = $derived(!!text || isNarrow({ ...asked, in: undefined }));

  const found = createInfiniteQuery(() => ({
    ...namesOf(asked),
    enabled: isAsked && !asked.like,
    placeholderData: keepPreviousData,
    select: ({ pages }: { pages: Found[][] }) => pages.flat(),
  }));
  const hasInside = $derived(canBeInside(asked));
  const inside = createSearchInside(
    () => asked,
    () => growing(hasInside),
  );
  const similar = createSearchSimilar(
    () => asked,
    () => growing(canBeSimilar(asked)),
  );
  const narrow = createSearchFilters(
    () => asked,
    () => ({ query: { placeholderData: keepPreviousData } }),
  );
  const offers = createSearchOffers(
    () => asked,
    () => ({ query: { enabled: !!text, placeholderData: keepPreviousData } }),
  );

  // While they type, the last answer stays until the next one is there. But "nothing" was only the
  // answer to the last question.
  const names = $derived.by(() => {
    if (asked.like) return [];
    return found.isPlaceholderData && !found.data?.length ? undefined : found.data;
  });
  /** Those that are not above already. */
  function others(query: typeof inside, isOn: boolean, above: Line[]) {
    const ids = new Set(above.map(({ id }) => id));
    return (isOn && query.data?.files.filter(({ id }) => !ids.has(id))) || [];
  }
  const isPending = (query: typeof inside, lines: Line[]) =>
    query.isPending || (query.isPlaceholderData && !lines.length);
  const texts = $derived(others(inside, hasInside, names ?? []));
  const waitsForTexts = $derived(!names || (hasInside && isPending(inside, texts)));
  // They come last, so nothing moves them down.
  const alike = $derived(
    waitsForTexts ? [] : others(similar, canBeSimilar(asked), [...names!, ...texts]),
  );
  const coming = $derived.by(() => {
    if (names && waitsForTexts) return m.inside_files();
    return names && canBeSimilar(asked) && isPending(similar, alike) ? m.similar() : undefined;
  });

  /** Many folders with this name would hide the files below them. */
  const FEW = 5;
  const parts = $derived.by((): Part[] => {
    const isOld = found.isPlaceholderData;
    const folders = names?.filter(({ isFolder }) => isFolder) ?? [];
    const hasMany = folders.length > FEW + 1 && asked.type !== "folder";
    const all = {
      text: m.all_folders(),
      run: () => void goto(searchFor({ type: "folder" }), { reset: false }),
    };
    const more = {
      text: m.more_files(),
      run: () => void (found.isFetchingNextPage || found.fetchNextPage()),
      // Something else that is asked for again stops it. Then it begins once more.
      isEndless: !found.isFetching,
    };
    const hasNext = found.hasNextPage && !isOld;
    const isOnlyFolders = asked.type === "folder";
    return [
      {
        id: "folders",
        lines: hasMany ? folders.slice(0, FEW) : folders,
        isOld,
        more: hasMany ? all : isOnlyFolders && hasNext ? more : undefined,
      },
      {
        id: "files",
        lines: names?.filter(({ isFolder }) => !isFolder) ?? [],
        isOld,
        more: !isOnlyFolders && hasNext ? more : undefined,
      },
      { id: "inside", lines: texts, isOld: inside.isPlaceholderData },
      { id: "similar", lines: alike, isOld: similar.isPlaceholderData },
    ];
  });

  // With less, the server only looks at how a name begins.
  const isShort = $derived(!!text && !text.split(/\s+/).some((word) => [...word].length > 2));

  const unread = $derived(
    (hasInside && inside.data?.unread) || (asked.like && similar.data?.unread),
  );

  const saved = createMySearches();
  const own = $derived(saved.data?.find(({ id }) => id === page.url.searchParams.get("saved")));
  let searches: SavedSearches;
  let isSaving = $state(false);
  const nameForIt = $derived(
    line([text, ...(narrow.data?.active.map(({ label }) => label) ?? [])], ", ").slice(0, 50),
  );

  /** So much more is found without this folder. */
  const elsewhere = $derived.by(() => {
    const all = narrow.data?.active.find(({ filter }) => filter === "in")?.without ?? 0;
    return narrow.data && !narrow.isPlaceholderData ? all - narrow.data.count : 0;
  });
  const ways = $derived.by(() => {
    const all = narrow.isPlaceholderData ? [] : (narrow.data?.active ?? []);
    return all.filter(({ without }) => without && (text || all.length > 1));
  });
</script>

{#snippet note(classes: string)}
  {#if hasInside && inside.error}
    <div class={["flex flex-wrap items-center gap-x-4 gap-y-2", classes]}>
      <Trouble text={m.inside_trouble()} />
      <Button onclick={() => inside.refetch()}>{m.try_again()}</Button>
    </div>
  {:else if unread}
    <p class={["text-mute", classes]} role="status">{m.inside_unread({ count: unread })}</p>
  {/if}
{/snippet}

<!-- What was found keeps its order: the best ones come first. -->
<Files
  name={own?.name ?? m.search_short()}
  items={isAsked ? (names ?? (found.error ? [] : undefined)) : []}
  {parts}
  isWhole={!found.hasNextPage}
  {coming}
  keepsOrder
>
  {#snippet head()}
    <Title text={own?.name ?? m.search_short()}>
      {#if own}
        {const it = $derived(own)}
        <IconButton
          icon={EllipsisVertical}
          label={m.more({ name: it.name })}
          aria-haspopup="menu"
          class="max-tablet:-me-3 max-tablet:outline-offset-[-3px] max-tablet:outline-bar-ink tablet:hover:bg-soft"
          onclick={({ currentTarget }) => searches.open(it, currentTarget)}
        />
      {:else if isAsked}
        <span class="max-tablet:hidden">
          <Button onclick={() => (isSaving = true)}>
            <BookmarkPlus size={18} strokeWidth={1.75} aria-hidden="true" />
            {m.search_save()}
          </Button>
        </span>
        <IconButton
          icon={BookmarkPlus}
          label={m.search_save()}
          class="-me-3 outline-offset-[-3px] outline-bar-ink tablet:hidden"
          onclick={() => (isSaving = true)}
        />
      {/if}
      <span class="max-tablet:hidden"><ViewSwitch /></span>
    </Title>
    <div
      class="sticky top-[calc(3.5rem+var(--safe-top))] z-5 -mx-4 -mt-6 mb-3 bg-bar px-4 pt-0.5 pb-4 tablet:hidden"
    >
      <SearchField />
    </div>
    <SavedSearches bind:this={searches} isList={!isAsked} class="mb-3 tablet:mt-3" />
    <div class="grid gap-1 tablet:mt-3">
      <FilterBar {asked} narrow={narrow.data} />
      {#if isAsked}
        <!-- One line that is always there, so what comes late moves nothing. -->
        <div class="flex min-h-11 min-w-0 items-center gap-4">
          {#if text && offers.data?.length}
            <Offers offers={offers.data} isOld={offers.isPlaceholderData} />
          {:else if narrow.data}
            <p role="status" class={["text-mute", elsewhere > 0 && "shrink-0"]}>
              {alike.length && !narrow.data.count
                ? m.found_no_words()
                : m.found_count({ count: countOf(narrow.data.count, narrow.data.isMore) })}
            </p>
            {#if elsewhere > 0}
              <a
                href={searchFor({ in: "" })}
                data-sveltekit-reset={false}
                class="reach truncate font-medium text-accent hover:underline"
              >
                {m.found_elsewhere({ count: countOf(elsewhere, narrow.data.isMore) })}
              </a>
            {/if}
          {/if}
        </div>
      {/if}
    </div>
  {/snippet}
  {#snippet empty()}
    <Empty
      title={
        !isAsked
          ? m.search_hint()
          : asked.like && !ways.length
            ? m.similar_none()
            : !text || ways.length
              ? m.search_none_filters()
              : isShort
                ? m.search_none_short({ text })
                : hasInside && inside.error
                  ? m.search_none_name({ text })
                  : m.search_none({ text })
      }
      error={isAsked ? found.error : undefined}
      again={found.refetch}
    >
      {#if isAsked}
        {#if isShort && !ways.length}<p>{m.search_short_text()}</p>{/if}
        {@render note("mt-2 justify-center")}
      {/if}
      {#snippet action()}
        <!-- Never a dead end: what is there without one of the filters. -->
        <div class="flex flex-wrap justify-center gap-2">
          {#each ways as { filter, label, without } (filter)}
            <Button href={searchFor({ [filter]: "" })} data-sveltekit-reset={false}>
              {m.search_without({ name: label, count: countOf(without, narrow.data!.isMore) })}
            </Button>
          {/each}
        </div>
      {/snippet}
    </Empty>
  {/snippet}
  {#snippet foot()}
    {#if names?.length || texts.length || alike.length}{@render note("mt-5")}{/if}
  {/snippet}
</Files>

{#if isSaving && (narrow.data || narrow.error)}
  {#await import("#lib/files/SaveSearch.svelte") then { default: SaveSearch }}
    <SaveSearch
      filters={searchFor({}).split("?")[1]}
      name={nameForIt}
      onclose={() => (isSaving = false)}
    />
  {/await}
{/if}
