<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import X from "@lucide/svelte/icons/x";
  import { goto } from "$app/navigation";
  import { Filter, type Narrow } from "#lib/api/index.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { countOf } from "#lib/size.ts";
  import { m } from "#lib/texts.ts";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { type Asked, names, searchFor } from "./search.ts";

  let { asked, narrow }: { asked: Asked; /** Nothing yet. */ narrow?: Narrow } = $props();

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
    return said?.label ?? names.get(filter + value);
  }

  const go = (href: string) => void goto(href, { reset: false });
  function choose(filter: Filter, value: string, label?: string) {
    if (label) names.set(filter + value, label);
    go(searchFor({ [filter]: value }));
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
    const own = { text: m.days_own(), run: () => (days = filter) };
    const hasDays = filter === "date" || filter === "opened";
    menu.now = { at, title: texts[filter](), entries: [entries, hasDays ? [own] : []] };
  }

  const chip = "flex h-11 shrink-0 items-center rounded-control outline-offset-[-3px]";
</script>

<!-- One row. On the phone it goes on at the side. -->
<div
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
        onclick={({ currentTarget }) => open(filter, currentTarget)}
        class="h-full min-w-0 truncate rounded-control ps-3.5"
      >
        {#if name}
          <bdi>{name}</bdi>
        {:else}
          <Skeleton><span class="bone h-3 w-16"></span></Skeleton>
        {/if}
      </button>
      <button
        type="button"
        aria-label={m.filter_remove({ name: name ?? texts[filter]() })}
        onclick={() => go(searchFor({ [filter]: "" }))}
        class="grid h-full w-10 shrink-0 place-items-center rounded-control text-mute hover:text-ink"
      >
        <X size={16} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  {/each}
  {#each off as { filter } (filter)}
    <button
      type="button"
      aria-haspopup={filter === "starred" ? undefined : "menu"}
      onclick={({ currentTarget }) => open(filter, currentTarget)}
      class={[chip, "gap-1.5 border border-line px-3 text-mute hover:bg-soft hover:text-ink"]}
    >
      {texts[filter]()}
      {#if filter !== "starred"}
        <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" />
      {/if}
    </button>
  {/each}
  {#if !narrow}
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
