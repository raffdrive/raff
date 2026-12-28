<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { m } from "#lib/paraglide/messages.js";
  import { size } from "#lib/size.ts";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { short } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import { dateOf, type Place } from "./entries.ts";
  import Excerpt from "./Excerpt.svelte";
  import Mark from "./Mark.svelte";
  import Name from "./Name.svelte";
  import State from "./State.svelte";

  let { item, isPicked, place }: { item: Line; isPicked: boolean; place: Place } = $props();

  const isShared = $derived(place.about === "shared");
  /** Where it is, if that is not the open folder, or who it is from. */
  const from = $derived(isShared ? item.sharedBy : place.homeOf(item));
  const date = $derived(short(dateOf(item, place)));
  /** Only where it is about the space, a folder has a size too. */
  const bytes = $derived(item.isFolder && !item.bytes ? "" : size(item.bytes));
  const about = $derived(
    [bytes, isShared && from ? m.from_name({ name: from }) : from, date].filter(Boolean).join(", "),
  );
</script>

<!-- One line of the list. On the phone everything about it is below its name. -->
<span role="gridcell" class="w-8 shrink-0 max-tablet:w-10.5">
  <Mark {item} {isPicked} source={place.source} />
</span>
<span role="gridcell" class="min-w-0 flex-1">
  <Name {item} {place} />
  <span class="flex items-center gap-2 truncate text-small text-mute tablet:hidden">
    <bdi class="truncate">{about}</bdi>
    <State {item} {place} />
  </span>
  {#if item.text}<Excerpt pieces={item.text} />{/if}
</span>
<span
  role="gridcell"
  class="flex shrink-0 items-center gap-3 text-mute group-aria-selected/line:text-ink max-tablet:hidden"
>
  <State {item} {place} />
</span>
{#if !place.at}
  <span role="gridcell" class="w-32 shrink-0 truncate text-mute max-tablet:hidden @max-2xl:hidden">
    <bdi>{from}</bdi>
  </span>
{/if}
<span
  role="gridcell"
  title={item.changedBy && place.about !== "recent" ? m.by({ name: item.changedBy }) : undefined}
  class="w-26 shrink-0 truncate text-mute group-aria-selected/line:text-ink max-tablet:hidden @max-md:hidden"
>
  {date}
</span>
<span
  role="gridcell"
  class="w-18 shrink-0 text-end text-mute group-aria-selected/line:text-ink max-tablet:hidden @max-sm:hidden"
>
  {bytes}
</span>
<span role="gridcell" class="shrink-0">
  <IconButton
    icon={EllipsisVertical}
    label={m.more({ name: item.name })}
    tabindex={-1}
    data-menu
    aria-haspopup="menu"
  />
</span>
