<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { m } from "#lib/paraglide/messages.js";
  import { size } from "#lib/size.ts";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { short } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import type { Place } from "./entries.ts";
  import Mark from "./Mark.svelte";
  import Name from "./Name.svelte";
  import State from "./State.svelte";

  let { item, isPicked, place }: { item: Line; isPicked: boolean; place: Place } = $props();

  /** Where it is, if that is not the open folder. */
  const folder = $derived(place.homeOf(item));
  const about = $derived(
    [item.isFolder ? undefined : size(item.bytes), folder, short(item.changedAt)]
      .filter(Boolean)
      .join(", "),
  );
</script>

<!-- One line of the list. On the phone everything about it is below its name. -->
<span role="gridcell" class="w-8 shrink-0 max-tablet:w-10.5">
  <Mark {item} {isPicked} />
</span>
<span role="gridcell" class="min-w-0 flex-1">
  <Name {item} {place} />
  <span class="flex items-center gap-2 truncate text-small text-mute tablet:hidden">
    <bdi class="truncate">{about}</bdi>
    <State {item} />
  </span>
</span>
<span
  role="gridcell"
  class="flex shrink-0 items-center gap-3 text-mute group-aria-selected/line:text-ink max-tablet:hidden"
>
  <State {item} />
</span>
{#if !place.at}
  <span role="gridcell" class="w-32 shrink-0 truncate text-mute max-tablet:hidden @max-2xl:hidden">
    <bdi>{folder}</bdi>
  </span>
{/if}
<span
  role="gridcell"
  title={item.changedBy ? m.by({ name: item.changedBy }) : undefined}
  class="w-26 shrink-0 truncate text-mute group-aria-selected/line:text-ink max-tablet:hidden @max-md:hidden"
>
  {short(item.changedAt)}
</span>
<span
  role="gridcell"
  class="w-18 shrink-0 text-end text-mute group-aria-selected/line:text-ink max-tablet:hidden @max-sm:hidden"
>
  {item.isFolder ? "" : size(item.bytes)}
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
