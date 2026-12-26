<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { short } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import { dateOf, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import { isDrawn } from "./kinds.ts";
  import Mark from "./Mark.svelte";
  import Name from "./Name.svelte";
  import State from "./State.svelte";

  let { item, isPicked, place }: { item: Line; isPicked: boolean; place: Place } = $props();

  /** Until the server makes small pictures, only what is small already. */
  const SMALL = 2_000_000;
  const isReady = $derived(item.scan ? item.scan !== "infected" : !page.data.scansFiles);
  let isBroken = $state(false);
  const hasPicture = $derived(!isBroken && isReady && item.bytes <= SMALL && isDrawn(item.name));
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
      class="relative grid h-31.5 shrink-0 place-items-center overflow-hidden rounded-control bg-panel"
    >
      {#if hasPicture}
        <img
          src={place.source.file(item.id)}
          alt=""
          loading="lazy"
          decoding="async"
          draggable="false"
          class="size-full object-cover"
          onerror={() => (isBroken = true)}
        />
      {:else}
        <span class="w-14"><FileIcon {...item} /></span>
      {/if}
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
