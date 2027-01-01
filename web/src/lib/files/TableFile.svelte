<script module lang="ts">
  /** So that nobody gets what somebody else opened before with the right password. */
  let allTries = 0;
</script>

<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import { untrack } from "svelte";
  import type { Table } from "#lib/api/index.ts";
  import { ask, Refused } from "#lib/ask.ts";
  import { m } from "#lib/texts.ts";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { withPassword } from "./actions.ts";
  import Locked from "./Locked.svelte";
  import type { Reading } from "./reading.svelte.ts";
  import SearchBar from "./SearchBar.svelte";
  import Coming from "./Coming.svelte";
  import { find, lettersOf, placesOf } from "./table.ts";

  let {
    src,
    name,
    reading,
    onfail,
  }: { src: (sheet: number) => string; name: string; reading: Reading; onfail: () => void } =
    $props();

  let sheet = $state(0);
  /** What a search found can be on another sheet, until somebody chooses one. */
  let isLooking = true;
  /** What somebody typed. It is gone when the file is closed. */
  let password = $state.raw<string>();
  let tries = $state(0);
  const query = createQuery(() => ({
    queryKey: ["table", src(sheet), tries],
    queryFn: ({ signal }) =>
      ask<Table>(src(sheet), { signal, patience: 120_000, headers: withPassword(password) }),
    staleTime: Infinity, // a version never changes
    gcTime: tries ? 0 : 60_000,
    // The names of the sheets stay where they are.
    placeholderData: (before: Table | undefined) => before,
  }));
  const table = $derived(query.data);
  const isOther = $derived(query.isPlaceholderData);
  const isLocked = $derived(query.error instanceof Refused && query.error.status === 423);
  let isAsking = $state(false);
  $effect(() => {
    if (isLocked) isAsking = true;
    else if (query.error) onfail();
    else if (table) isAsking = false;
  });

  // The names of the columns stand above them all the time, and not a second time as the first line.
  const first = $derived(table?.hasHead ? 1 : 0);
  const count = $derived((table?.rows.length ?? 0) - first);
  const isEmpty = $derived(!table?.columns.length);

  // Only what can be seen is drawn, so 200,000 lines scroll like twenty.
  const HEIGHT = 2;
  let box = $state<HTMLElement>();
  let rem = $state(16);
  let seen = $state.raw({ top: 0, left: 0, width: 1200, height: 800 });
  const height = $derived(HEIGHT * rem);
  /** Where each column begins, and where the last one ends. */
  const places = $derived(placesOf(table?.columns ?? [], rem, seen.width));
  const side = $derived((String(table?.rows.length ?? 0).length * 0.6 + 1.5) * rem);
  function look() {
    if (!box) return;
    const { scrollTop: top, scrollLeft: left, clientWidth: width, clientHeight } = box;
    seen = { top, left, width, height: clientHeight };
  }
  const watch = (element: HTMLElement) => {
    box = element;
    rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
    const watcher = new ResizeObserver(look);
    watcher.observe(element);
    return () => watcher.disconnect();
  };
  const STEP = 8;
  const rows = $derived.by(() => {
    const more = seen.height / 2;
    const from = Math.max(0, Math.floor((seen.top - more) / height / STEP) * STEP);
    const to = Math.ceil((seen.top + seen.height + more) / height / STEP) * STEP;
    return { from, to: Math.min(count, to) };
  });
  const columns = $derived.by(() => {
    const [from, to] = [seen.left - 300, seen.left + seen.width + 300];
    const start = Math.max(0, places.findIndex((place) => place > from) - 1);
    const end = places.findIndex((place) => place > to);
    return { from: start, to: end < 0 ? places.length - 1 : end };
  });
  const across = $derived(
    Array.from({ length: columns.to - columns.from }, (_, at) => at + columns.from),
  );
  const down = $derived(Array.from({ length: rows.to - rows.from }, (_, at) => at + rows.from));

  /** The value that somebody pressed. Below the table stands all of it. */
  let active = $state.raw<{ row: number; column: number }>();
  const valueOf = (row: number, column: number) => table?.rows[row + first]?.[column] ?? "";
  const chosen = $derived(active && valueOf(active.row, active.column));
  const nameOf = (column: number) => (first ? valueOf(-1, column) : lettersOf(column));

  $effect(() => {
    void sheet;
    active = undefined;
    box?.scrollTo(0, 0);
  });

  const within = (at: number, most: number) => Math.max(0, Math.min(most - 1, at));
  function go(row: number, column: number) {
    active = { row, column };
    if (!box) return;
    const { scrollTop: top, scrollLeft: left } = box;
    const [high, wide] = [box.clientHeight - height, box.clientWidth - side];
    const [begin, end] = [places[column] ?? 0, places[column + 1] ?? 0];
    const at = row * height;
    // Far away it comes to the middle. Below it is room for the line with all of its text.
    const isFar = at < top - high || at > top + 2 * high;
    const isLow = at + 3 * height > top + high;
    box.scrollTo(
      begin < left ? begin : end > left + wide ? Math.min(begin, end - wide) : left,
      isFar ? at - high / 2 : at < top ? at : isLow ? at + 3 * height - high : top,
    );
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const page = Math.floor((seen.height - height) / height);
    const steps: Record<string, [number, number]> = {
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
      PageUp: [-page, 0],
      PageDown: [page, 0],
      Home: [0, -Infinity],
      End: [0, Infinity],
    };
    const step = steps[event.key];
    if (!step) return;
    event.preventDefault();
    // The first key only shows where somebody is.
    if (!active) {
      const column = places.findIndex((place) => place >= seen.left);
      return go(within(Math.ceil(seen.top / height), count), within(column, places.length - 1));
    }
    go(within(active.row + step[0], count), within(active.column + step[1], places.length - 1));
  }
  function oncopy(event: ClipboardEvent) {
    if (!chosen || getSelection()?.toString()) return;
    event.preventDefault();
    event.clipboardData?.setData("text/plain", chosen);
  }

  let words = $state.raw<string[]>([]);
  let matches = $state.raw<{ row: number; column: number }[]>();
  let at = $state(0);
  $effect(() => {
    const [wanted, lines] = [words, table?.rows];
    if (!wanted.length || !lines || isOther) return void (matches = undefined);
    // Not while somebody still writes.
    const later = setTimeout(() => {
      matches = find(lines, wanted, first);
      // From where somebody is, and not from the beginning.
      const top = untrack(() => Math.floor(seen.top / height));
      at = Math.max(
        0,
        matches.findIndex(({ row }) => row >= top),
      );
      const next = matches[at];
      if (next) {
        go(next.row, next.column);
        isLooking = false;
      } else if (isLooking && wanted === reading.wanted) {
        if (sheet + 1 < table!.sheets.length) sheet += 1;
        else [sheet, isLooking] = [0, false];
      }
    }, 200);
    return () => clearTimeout(later);
  });
  const found = $derived(
    matches && { current: matches.length ? at + 1 : 0, total: matches.length },
  );
  function another(isBack: boolean) {
    if (!matches?.length) return;
    at = (at + (isBack ? -1 : 1) + matches.length) % matches.length;
    const next = matches[at]!;
    go(next.row, next.column);
  }
  const isMatch = (value: string) =>
    words.some((word) => value.toLowerCase().includes(word.toLowerCase()));

  const edge = "shrink-0 border-e border-b border-line px-2 leading-8";
</script>

<SearchBar {reading} {found} onsearch={(now) => (words = now)} onmove={another} />

{#if isAsking}
  <div class="relative min-h-0 flex-1">
    <Locked
      isWrong={tries > 0}
      busy={!isLocked}
      onsend={(typed) => {
        password = typed;
        tries = ++allTries;
      }}
    />
  </div>
{:else if !table || isOther}
  <div class="relative min-h-0 flex-1 overflow-hidden bg-paper">
    <Skeleton>
      {#each { length: 30 }, line}
        <span class={["flex h-8", !line && "bg-panel"]}>
          <span class="w-12 shrink-0 border-e border-b border-line bg-panel"></span>
          {#each [9, 14, 11, 9, 14, 11, 9, 14] as width, at (at)}
            <span
              class="flex shrink-0 items-center border-e border-b border-line px-2"
              style:width="{width}rem"
            >
              <span class="bone h-2.5" style:width="{40 + ((line * 3 + at * 5) % 7) * 7}%"></span>
            </span>
          {/each}
        </span>
      {/each}
    </Skeleton>
    <Coming isMade />
  </div>
{:else if isEmpty}
  <p class="grid min-h-0 flex-1 place-content-center p-6 text-center text-mute">
    {m.table_empty()}
  </p>
{:else}
  <!-- Like every table program, from left to right. What is in it finds its own way. -->
  <div
    {@attach watch}
    dir="ltr"
    data-scrolls
    role="grid"
    tabindex="0"
    aria-label={name}
    aria-rowcount={count + 1}
    aria-colcount={places.length}
    aria-activedescendant={active && `cell-${active.row}-${active.column}`}
    onscroll={look}
    {onkeydown}
    {oncopy}
    class="min-h-0 flex-1 overflow-auto overscroll-contain bg-paper text-small outline-offset-[-3px]"
  >
    <div style:width="{side + places.at(-1)!}px" style:--side="{side}px">
      <div role="row" aria-rowindex={1} class="sticky top-0 z-2 flex bg-panel font-semibold">
        <span role="columnheader" class={[edge, "sticky left-0 z-1 w-(--side) bg-panel"]}>
          <span class="sr-only">{m.table_line()}</span>
        </span>
        <span role="presentation" class="shrink-0" style:width="{places[columns.from]}px"></span>
        {#each across as column (column)}
          <span
            role="columnheader"
            aria-colindex={column + 2}
            title={first ? nameOf(column) : undefined}
            style:width="{places[column + 1]! - places[column]!}px"
            class={[
              edge,
              "truncate",
              first ? table.columns[column]!.isNumber && "text-right" : "text-center text-mute",
            ]}
          >
            <bdi>{nameOf(column)}</bdi>
          </span>
        {/each}
      </div>
      <div role="presentation" style:height="{count * height}px">
        <div role="presentation" style:translate="0 {rows.from * height}px">
          {#each down as row (row)}
            <div role="row" aria-rowindex={row + 2} class="flex h-8">
              <span
                role="rowheader"
                class={[edge, "sticky left-0 z-1 w-(--side) bg-panel text-right text-mute"]}
              >
                {row + first + 1}
              </span>
              <span
                role="presentation"
                class="shrink-0"
                style:width="{places[columns.from]}px"
              ></span>
              {#each across as column (column)}
                {const value = $derived(valueOf(row, column))}
                <!-- svelte-ignore a11y_click_events_have_key_events (the arrow keys do the same) -->
                <span
                  role="gridcell"
                  id="cell-{row}-{column}"
                  tabindex="-1"
                  aria-colindex={column + 2}
                  aria-selected={active?.row === row && active.column === column}
                  onclick={() => {
                    active = { row, column };
                    box?.focus({ preventScroll: true }); // a line that is not drawn has no keyboard
                  }}
                  style:width="{places[column + 1]! - places[column]!}px"
                  class={[
                    edge,
                    "truncate outline-offset-[-2px] outline-accent aria-selected:outline-2",
                    table.columns[column]!.isNumber && "text-right",
                    isMatch(value) && "bg-gold/30",
                  ]}
                >
                  <bdi>{value}</bdi>
                </span>
              {/each}
            </div>
          {/each}
        </div>
      </div>
    </div>
  </div>
  {#if table.isCut}
    <p class="border-t border-line bg-paper px-4 py-2 text-mute">
      {m.table_more({ count: table.rows.length.toLocaleString() })}
    </p>
  {/if}
{/if}

{#if active}
  <!-- Always as high, so nothing moves while somebody goes through the table. -->
  <p
    dir="auto"
    aria-live="polite"
    class="h-17 shrink-0 overflow-auto border-t border-line bg-paper px-4 py-2 whitespace-pre-wrap wrap-anywhere"
  >
    {chosen}
  </p>
{/if}
{#if table && table.sheets.length > 1}
  <div
    role="group"
    aria-label={m.table_sheets()}
    class="flex shrink-0 overflow-x-auto border-t border-line bg-panel px-2 py-1"
  >
    {#each table.sheets as title, index (index)}
      <button
        type="button"
        aria-pressed={index === sheet}
        onclick={() => ([sheet, isLooking] = [index, false])}
        class="h-11 max-w-60 shrink-0 truncate rounded-control px-3.5 text-mute hover:text-ink aria-pressed:bg-paper aria-pressed:font-semibold aria-pressed:text-ink"
      >
        <bdi>{title}</bdi>
      </button>
    {/each}
  </div>
{/if}
