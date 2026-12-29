<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import X from "@lucide/svelte/icons/x";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { size } from "#lib/size.ts";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { exactly } from "#lib/when.ts";
  import { entriesFor, type Place } from "./entries.ts";
  import type { Picked } from "./picked.svelte.ts";

  let {
    picked,
    place,
    isPanel = false,
  }: { picked: Picked; place: Place; isPanel?: boolean } = $props();

  const entries = $derived(entriesFor(picked.items, place));
  const text = $derived(m.selected({ count: picked.items.length }));
  /** Something in the bin has no other details than these. */
  const only = $derived(isPanel && picked.items.length === 1 ? picked.items[0] : undefined);
  // Nobody knows here how much is in a folder.
  const hasFolder = $derived(picked.items.some(({ isFolder }) => isFolder));
  const bytes = $derived(picked.items.reduce((sum, item) => sum + item.bytes, 0));
  /** On the phone only what is needed most. Everything else is in the menu. */
  const quick = $derived(
    entries
      .flat()
      .filter((entry) =>
        [m.download(), m.move(), m.remove_file(), m.restore(), m.delete_forever()].some(
          (it) => it === entry.text,
        ),
      ),
  );
  const onBar = "outline-offset-[-3px] outline-current hover:bg-current/10";
</script>

{#if isPanel}
  <div class="p-5">
    <div class="flex items-center justify-between">
      <div role="status" class="min-w-0">
        <h2 class="text-subtitle font-semibold wrap-anywhere"><bdi>{only?.name ?? text}</bdi></h2>
      </div>
      <span class="-my-3 -me-3">
        <IconButton icon={X} label={m.unselect()} onclick={() => picked.clear()} />
      </span>
    </div>
    {#if only?.trashedAt}
      {const when = $derived(exactly(only.trashedAt))}
      <p class="mt-1 text-mute">
        {only.trashedBy
          ? m.deleted_when_by({ when, name: only.trashedBy })
          : m.deleted_when({ when })}
      </p>
    {/if}
    {#if bytes && !hasFolder}<p class="text-mute">{size(bytes)}</p>{/if}
    <div class="-mx-3 mt-3 grid">
      {#each entries.flat() as { icon: Icon, text, run, isDanger } (text)}
        <button
          type="button"
          onclick={run}
          class={[
            "flex min-h-11.5 items-center gap-3.5 rounded-control px-3 text-start font-medium hover:bg-soft",
            isDanger && "text-danger",
          ]}
        >
          {#if Icon}<Icon size={19} strokeWidth={1.75} aria-hidden="true" />{/if}
          {text}
        </button>
      {/each}
    </div>
  </div>
{:else}
  <!-- Over the head of the list, so nothing moves. On the phone over the blue bar. -->
  <div
    class="flex items-center gap-1 bg-soft text-soft-ink max-tablet:fixed max-tablet:inset-x-0 max-tablet:top-0 max-tablet:z-6 max-tablet:h-[calc(3.5rem+var(--safe-top))] max-tablet:bg-bar max-tablet:px-2 max-tablet:pt-(--safe-top) max-tablet:text-bar-ink tablet:absolute tablet:inset-0 tablet:rounded-control @min-[60rem]/files:hidden"
  >
    <IconButton icon={X} label={m.unselect()} class={onBar} onclick={() => picked.clear()} />
    <p role="status" class="min-w-0 flex-1 truncate font-semibold">{text}</p>
    {#each quick as { icon, text, run } (text)}
      <IconButton icon={icon!} label={text} class={onBar} onclick={run} />
    {/each}
    <IconButton
      icon={EllipsisVertical}
      label={m.more({ name: text })}
      aria-haspopup="menu"
      class={onBar}
      onclick={({ currentTarget: at }) => (menu.now = { at, title: text, entries })}
    />
  </div>
{/if}
