<script lang="ts">
  import BookmarkPlus from "@lucide/svelte/icons/bookmark-plus";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { createInfiniteQuery, keepPreviousData } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    changeSearch,
    createMySearches,
    createSearchFilters,
    createSearchInside,
    createSearchOffers,
    createSearchSimilar,
    type Found,
    getMySearchesQueryKey,
    type SavedSearch,
  } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import type { Line } from "#lib/files/actions.ts";
  import Empty, { isNo } from "#lib/files/Empty.svelte";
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
    searchWith,
  } from "#lib/files/search.ts";
  import SearchField from "#lib/files/SearchField.svelte";
  import ViewSwitch from "#lib/files/ViewSwitch.svelte";
  import { menu } from "#lib/menu.svelte.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { countOf } from "#lib/size.ts";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  const asked = $derived(askedIn(page.url.searchParams));
  const text = $derived(asked.text ?? "");
  // Our own quotes stand around it already.
  const shown = $derived(text.replace(/^["“”„«]([^"“”„«»]+)["“”»]$/, "$1"));
  const noQuotes = $derived(
    text
      .replace(/["“”„«»]/g, " ")
      .trim()
      .replace(/\s+/g, " "),
  );
  const isQuoted = $derived(/["“”„«][^"“”„«»]+["“”»]/.test(text));
  const folder = $derived(asked.in);
  /** With only a folder there is nothing to look for yet. */
  const isAsked = $derived(!!text || isNarrow({ ...asked, in: undefined }));

  const found = createInfiniteQuery(() => ({
    ...namesOf(asked),
    enabled: isAsked && !asked.like,
    placeholderData: keepPreviousData,
    // Something new moves the others, and the last one of a page comes again on the next one.
    select: ({ pages }: { pages: Found[][] }) => [
      ...new Map(pages.flat().map((one) => [one.id, one])).values(),
    ],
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
      // Something else that is asked for again stops it. Then it begins once more. After trouble
      // somebody has to press it.
      isEndless: !found.isFetching && !found.isFetchNextPageError,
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
  const savedId = $derived(page.url.searchParams.get("saved"));
  const own = $derived(saved.data?.find(({ id }) => id === savedId));
  const title = $derived(own?.name ?? (savedId && saved.isPending ? undefined : m.search_short()));
  /** The one that was open before somebody changed something in it. */
  let before = $state.raw<SavedSearch>();
  $effect(() => {
    if (own || !isAsked) before = own;
  });
  let searches: SavedSearches;
  let isSaving = $state(false);
  function save(at: Element) {
    if (!before) return void (isSaving = true);
    const { id, name } = before;
    const change = async () => {
      const filters = searchFor({}).split("?")[1]!;
      await changeSearch(id, { filters });
      await client.invalidateQueries({ queryKey: getMySearchesQueryKey() });
      void goto(`/search?${filters}&saved=${id}`, { replace: true, reset: false });
    };
    const run = () => void change().catch((error: Error) => tell({ error }));
    const both = [
      { text: m.search_save_changes({ name }), run },
      { text: m.search_save_new(), run: () => (isSaving = true) },
    ];
    menu.now = { at, title: m.search_save(), entries: [both] };
  }
  const nameForIt = $derived(
    line([text, ...(narrow.data?.active.map(({ label }) => label) ?? [])], ", ").slice(0, 50),
  );

  /** So much more is found without this folder. */
  const elsewhere = $derived.by(() => {
    if (!narrow.data?.count) return 0;
    const all = narrow.data?.active.find(({ filter }) => filter === "in")?.without ?? 0;
    return narrow.isPlaceholderData ? 0 : all - narrow.data.count;
  });
  const ways = $derived.by(() => {
    const all = narrow.isPlaceholderData ? [] : (narrow.data?.active ?? []);
    return all.filter(({ without }) => without && (text || all.length > 1));
  });

  const isNothing = $derived(
    isAsked && !names?.length && !!names && !texts.length && !alike.length && !coming,
  );
  const gone = $derived(asked.like && isNo(similar.error));
  /** Something may be missing because of this. */
  const trouble = $derived(asked.like ? similar : found);
</script>

{#snippet note(classes: string)}
  {#if trouble.error && !isNo(trouble.error)}
    <div class={["flex flex-wrap items-center gap-x-4 gap-y-2", classes]}>
      <Trouble error={trouble.error} />
      <Button onclick={() => trouble.refetch()}>{m.try_again()}</Button>
    </div>
  {:else if hasInside && inside.error}
    <div class={["flex flex-wrap items-center gap-x-4 gap-y-2", classes]}>
      <Trouble text={m.inside_trouble()} />
      <Button onclick={() => inside.refetch()}>{m.try_again()}</Button>
    </div>
  {:else if unread}
    <p class={["text-mute", classes]} role="status">{m.inside_unread({ count: unread })}</p>
  {:else if texts.length && inside.data?.hasMore}
    <p class={["text-mute", classes]}>{m.inside_more()}</p>
  {/if}
{/snippet}

<!-- What was found keeps its order: the best ones come first. -->
<Files
  name={title ?? m.search_short()}
  items={isAsked ? (names ?? (found.error ? [] : undefined)) : []}
  {parts}
  isWhole={!found.hasNextPage}
  {coming}
  keepsOrder
>
  {#snippet head()}
    <Title text={title}>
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
          <Button onclick={({ currentTarget }) => save(currentTarget as Element)}>
            <BookmarkPlus size={18} strokeWidth={1.75} aria-hidden="true" />
            {m.search_save()}
          </Button>
        </span>
        <IconButton
          icon={BookmarkPlus}
          label={m.search_save()}
          class="-me-3 outline-offset-[-3px] outline-bar-ink tablet:hidden"
          onclick={({ currentTarget }) => save(currentTarget)}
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
      <FilterBar {asked} narrow={narrow.data} error={narrow.error} again={narrow.refetch} />
      {#if isAsked}
        <!-- One line that is always there, so what comes late moves nothing. -->
        <div class="flex min-h-11 min-w-0 items-center gap-4">
          {#if narrow.data && !isNothing}
            <p
              role="status"
              aria-busy={narrow.isPlaceholderData || undefined}
              class="min-w-fit text-mute aria-busy:opacity-50 aria-busy:transition-opacity aria-busy:delay-150"
            >
              {#if narrow.data.count}
                {m.found_count({ count: countOf(narrow.data.count, narrow.data.isMore) })}
              {:else if alike.length}
                {m.found_no_words()}
              {/if}
            </p>
            {#if text && offers.data?.length}
              <Offers offers={offers.data} isOld={offers.isPlaceholderData} />
            {:else if elsewhere > 0}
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
            ? gone
              ? m.file_gone()
              : m.similar_none()
            : !text || ways.length
              ? m.search_none_filters()
              : isShort
                ? m.search_none_short({ text: shown })
                : hasInside && inside.error
                  ? m.search_none_name({ text: shown })
                  : m.search_none({ text: shown })
      }
      error={isAsked ? trouble.error : undefined}
      again={trouble.refetch}
    >
      {#if isAsked}
        {#if isShort && !ways.length}<p>{m.search_short_text()}</p>{/if}
        {@render note("mt-2 justify-center")}
      {/if}
      {#snippet action()}
        <!-- Never a dead end: what is there without one of the filters. -->
        <div class="flex flex-wrap justify-center gap-2">
          {#if isAsked && isQuoted}
            <Button href={searchFor({ text: noQuotes })} data-sveltekit-reset={false}>
              {m.search_no_quotes()}
            </Button>
          {/if}
          {#each (text && !offers.isPlaceholderData && offers.data) || [] as offer, index (index)}
            <Button onclick={() => goto(searchWith(offer), { reset: false })}>
              {m.search_only({
                name: line(
                  offer.filters.map(({ label }) => label),
                  ", ",
                ),
                count: countOf(offer.count, offer.isMore),
              })}
            </Button>
          {/each}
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

{#if isSaving}
  {#await import("#lib/files/SaveSearch.svelte") then { default: SaveSearch }}
    <SaveSearch
      filters={searchFor({}).split("?")[1]}
      name={nameForIt}
      onclose={() => (isSaving = false)}
    />
  {/await}
{/if}
