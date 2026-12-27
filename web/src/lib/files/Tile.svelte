<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { m } from "#lib/paraglide/messages.js";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { short } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import { dateOf, type Place } from "./entries.ts";
  import { isPage } from "./kinds.ts";
  import Mark from "./Mark.svelte";
  import Name from "./Name.svelte";
  import Picture from "./Picture.svelte";
  import State from "./State.svelte";

  let { item, isPicked, place }: { item: Line; isPicked: boolean; place: Place } = $props();
</script>

{#snippet more()}
  <IconButton
    icon={EllipsisVertical}
    label={m.more({ name: item.name })}
    tabindex={-1}
    data-menu
    aria-haspopup="menu"
  />
{/snippet}

{#if item.isFolder}
  <span role="gridcell" class="flex w-full min-w-0 items-center gap-2.5 ps-2.5">
    <span class="w-7 shrink-0"><Mark {item} {isPicked} /></span>
    <span class="min-w-0 flex-1">
      <Name {item} {place} />
      <span class="flex items-center gap-2 text-small text-mute empty:hidden">
        <State {item} {place} isShort />
      </span>
    </span>
    {@render more()}
  </span>
{:else}
  <span role="gridcell" class="flex h-full w-full min-w-0 flex-col p-2">
    <span
      class="relative grid h-31.5 shrink-0 grid-rows-1 place-items-center overflow-hidden rounded-control bg-panel"
    >
      <!-- The title of a page is at the top. -->
      <Picture
        {item}
        source={place.source}
        icon="w-14"
        class={[
          "size-full rounded-control border border-line object-cover",
          isPage(item.name) && "object-top",
        ]}
      />
    </span>
    <span class="flex min-w-0 flex-1 items-center gap-2">
      <span class="w-6.5 shrink-0"><Mark {item} {isPicked} /></span>
      <span class="min-w-0 flex-1">
        <Name {item} {place} />
        <span
          class="flex items-center gap-2 truncate text-small text-mute group-aria-selected/line:text-ink"
        >
          <bdi class="truncate">{short(dateOf(item, place))}</bdi>
          <State {item} {place} isShort />
        </span>
      </span>
      <span class="-me-3">{@render more()}</span>
    </span>
  </span>
{/if}
