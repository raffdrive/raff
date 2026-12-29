<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import X from "@lucide/svelte/icons/x";
  import { tick } from "svelte";
  import { goto } from "$app/navigation";
  import { Filter, type Narrow } from "#lib/api/index.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { countOf } from "#lib/size.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { isNo } from "./Empty.svelte";
  import { type Asked, names, searchFor } from "./search.ts";

  let {
    asked,
    narrow,
    error,
    again,
  }: {
    asked: Asked;
    /** Nothing yet. */
    narrow?: Narrow;
    /** Or it did not work. */
    error?: Error | null;
    again: () => unknown;
  } = $props();

  const texts: Record<Filter, () => string> = {
    in: m.place,
    type: m.filter_type,
    date: m.changed,
    opened: m.opened_at,
    by: m.changed_by,
    from: m.shared_by,
    tag: m.tags,
    size: m.size,
    starred: m.starred,
    like: m.similar_files,
  };
  const on = $derived(Object.values(Filter).filter((one) => asked[one]));
  const off = $derived(narrow?.menus.filter(({ filter }) => !asked[filter]) ?? []);

  /** As the server calls it. Until it answers, as it was called where somebody chose it. */
  function nameOf(filter: Filter) {
    const value = String(asked[filter]);
    const said = narrow?.active.find((one) => one.filter === filter && one.value === value);
    const known = said?.label ?? names.get(filter + value);
    return known ?? (error && !narrow ? texts[filter]() : undefined);
  }

  let row: HTMLElement;
  /** The button moved to another place, and the keyboard goes with it. */
  async function go(href: string, filter: Filter) {
    await goto(href, { reset: false });
    await tick();
    const goal = row.querySelector<HTMLElement>(`[data-filter=${filter}]`);
    (goal ?? row.querySelector("button"))?.focus({ focusVisible: false } as FocusOptions);
  }
  function choose(filter: Filter, value: string, label?: string) {
    if (label) names.set(filter + value, label);
    void go(searchFor({ [filter]: value }), filter);
  }

  let days = $state<Filter>();
  function open(filter: Filter, at: Element) {
    const choices = narrow?.menus.find((one) => one.filter === filter)?.choices ?? [];
    if (filter === "starred") return choose(filter, "true", m.starred());
    const entries = choices.map(({ value, label, count }) => ({
      text: label,
      count: countOf(count, narrow!.isMore),
      isOn: String(asked[filter]) === value,
      run: () => choose(filter, value),
    }));
    // It is still there if nothing fits, or if it is one of my own.
    const now = asked[filter] && String(asked[filter]);
    if (now && !choices.some(({ value }) => value === now)) {
      const same = { count: "", isOn: true, run: () => {} };
      entries.unshift({ text: nameOf(filter) ?? texts[filter](), ...same });
    }
    const own = { text: m.days_own(), run: () => (days = filter) };
    const hasDays = filter === "date" || filter === "opened";
    menu.now = { at, title: texts[filter](), entries: [entries, hasDays ? [own] : []] };
  }

  const chip = "flex h-11 shrink-0 items-center rounded-control outline-offset-[-3px]";
</script>

<!-- One row. On the phone it goes on at the side. -->
<div
  bind:this={row}
  role="group"
  aria-label={m.filters()}
  class="flex min-h-11 gap-2 max-tablet:-mx-4 max-tablet:overflow-x-auto max-tablet:px-4 max-tablet:[scrollbar-width:none] tablet:flex-wrap"
>
  {#each on as filter (filter)}
    {const name = $derived(nameOf(filter))}
    {const isFixed = filter === "starred" || filter === "like"}
    <span class={[chip, "max-w-96 bg-selected font-medium"]}>
      <button
        type="button"
        aria-haspopup={isFixed ? undefined : "menu"}
        disabled={isFixed || !narrow}
        data-filter={filter}
        onclick={({ currentTarget }) => open(filter, currentTarget)}
        class="h-full min-w-0 truncate rounded-control ps-3.5"
      >
        {#if name}
          <bdi>{name}</bdi>
        {:else if error}
          {texts[filter]()}
        {:else}
          <Skeleton><span class="bone h-3 w-16"></span></Skeleton>
        {/if}
      </button>
      <button
        type="button"
        aria-label={m.filter_remove({ name: name ?? texts[filter]() })}
        onclick={() => go(searchFor({ [filter]: "" }), filter)}
        class="grid h-full w-11 shrink-0 place-items-center rounded-control text-mute hover:text-ink"
      >
        <X size={16} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  {/each}
  {#each off as { filter } (filter)}
    <button
      type="button"
      aria-haspopup={filter === "starred" ? undefined : "menu"}
      data-filter={filter}
      onclick={({ currentTarget }) => open(filter, currentTarget)}
      class={[chip, "gap-1.5 border border-line px-3 text-mute hover:bg-soft hover:text-ink"]}
    >
      {texts[filter]()}
      {#if filter !== "starred"}
        <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" />
      {/if}
    </button>
  {/each}
  {#if !narrow && isNo(error)}
    <!-- What it was like is gone, and the page says so. -->
  {:else if !narrow && error}
    <span class="flex items-center gap-2 max-tablet:shrink-0">
      <Trouble {error} />
      <Button look="plain" onclick={again}>{m.try_again()}</Button>
    </span>
  {:else if !narrow}
    <Skeleton>
      <span class="flex gap-2">
        {#each [5, 6.5, 7, 5.5] as width (width)}
          <span class="bone h-11 rounded-control!" style:width="{width}rem"></span>
        {/each}
      </span>
    </Skeleton>
  {/if}
</div>

{#if days}
  {const filter = $derived(days)}
  {#await import("./Days.svelte") then { default: Days }}
    <Days
      value={asked[filter] as string | undefined}
      onchoose={(value) => choose(filter, value)}
      onclose={() => (days = undefined)}
    />
  {/await}
{/if}
