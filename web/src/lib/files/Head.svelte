<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowDownAZ from "@lucide/svelte/icons/arrow-down-a-z";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import CalendarArrowDown from "@lucide/svelte/icons/calendar-arrow-down";
  import CalendarArrowUp from "@lucide/svelte/icons/calendar-arrow-up";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import type { Snippet } from "svelte";
  import { choices } from "#lib/choices.svelte.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import type { Place } from "./entries.ts";
  import type { Sort } from "./folder.ts";
  import ViewSwitch from "./ViewSwitch.svelte";

  let {
    keepsOrder,
    view,
    hasViews,
    place,
    children,
  }: {
    keepsOrder: boolean;
    view: typeof choices.view;
    /** Somebody can choose between the list and tiles. */
    hasViews: boolean;
    place: Place;
    children?: Snippet;
  } = $props();

  const orders = [
    { by: "name", down: false, icon: ArrowDownAZ, text: m.sort_name() },
    { by: "changedAt", down: true, icon: CalendarArrowDown, text: m.sort_newest() },
    { by: "changedAt", down: false, icon: CalendarArrowUp, text: m.sort_oldest() },
    { by: "bytes", down: true, icon: HardDrive, text: m.sort_largest() },
  ] as const;
  const isNow = ({ by, down }: { by: Sort; down: boolean }) =>
    choices.sort === by && choices.down === down;
  const now = $derived(orders.find(isNow) ?? orders.find(({ by }) => by === choices.sort)!);

  function showOrders({ currentTarget: at }: { currentTarget: Element }) {
    const entries = orders.map(({ by, down, icon, text }) => ({
      icon,
      text,
      isOn: isNow({ by, down }),
      run: () => Object.assign(choices, { sort: by, down }),
    }));
    menu.now = { at, title: m.sort_by(), entries: [entries] };
  }

  /** The other way round, if it is sorted by this already. New things and big things come first. */
  function sort(by: Sort) {
    const down = choices.sort === by ? !choices.down : by !== "name";
    Object.assign(choices, { sort: by, down });
  }
  const isList = $derived(view === "list");
</script>

{#snippet order(classes: string)}
  {#if !keepsOrder}
    <button
      type="button"
      aria-haspopup="menu"
      aria-label="{m.sort_by()}: {now.text}"
      onclick={showOrders}
      class={[
        "-ms-2 flex min-h-11 items-center gap-1.5 rounded-control px-2 font-medium text-mute hover:text-ink",
        classes,
      ]}
    >
      {now.text}
      <ChevronDown size={16} strokeWidth={1.75} aria-hidden="true" />
    </button>
  {/if}
{/snippet}

{#snippet column(by: Sort, text: string, classes: string)}
  {const isIt = $derived(choices.sort === by && !keepsOrder)}
  <button
    type="button"
    disabled={keepsOrder}
    onclick={() => sort(by)}
    aria-label={isIt ? `${text}, ${choices.down ? m.sorted_down() : m.sorted_up()}` : text}
    class={[
      "flex min-h-11 items-center gap-1 rounded-control font-medium enabled:hover:text-ink",
      classes,
    ]}
  >
    {text}
    {#if isIt}
      {const Arrow = $derived(choices.down ? ArrowDown : ArrowUp)}
      <Arrow size={15} strokeWidth={1.75} aria-hidden="true" />
    {/if}
  </button>
{/snippet}

<div class="flex items-center justify-between tablet:hidden">
  {@render order("")}
  {#if hasViews}
    <span class="ms-auto -me-2"><ViewSwitch /></span>
  {/if}
</div>
<div class="sticky top-(--bar) z-4 flex h-11 items-center bg-paper text-mute max-tablet:contents">
  <div class={["flex min-w-0 flex-1 items-center gap-3.5 max-tablet:hidden", isList && "ps-11.5"]}>
    {#if isList}
      {@render column("name", m.name(), "me-auto")}
      {#if place.at === undefined}
        <span class="w-32 shrink-0 font-medium @max-2xl:hidden">
          {place.about === "shared" ? m.shared_by() : m.place()}
        </span>
      {/if}
      {@render column(
        "changedAt",
        { recent: m.opened_at(), trash: m.deleted_at() }[place.about as "trash"] ?? m.changed(),
        "w-26 shrink-0 @max-md:hidden",
      )}
      {@render column("bytes", m.size(), "w-18 shrink-0 justify-end @max-sm:hidden")}
      <span class="w-8 shrink-0"></span>
    {:else}
      {@render order("ms-auto")}
    {/if}
  </div>
  {@render children?.()}
</div>
