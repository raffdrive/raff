<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import { page } from "$app/state";
  import { createMyDrives, createSharedWithMe } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import { copy, type Line, move } from "./actions.ts";
  import { may, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import { folderOf, nameOfTop } from "./folder.ts";
  import NewFolder from "./NewFolder.svelte";

  let {
    items,
    place,
    isCopy = false,
    onclose,
  }: { items: Line[]; place: Place; isCopy?: boolean; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally (one dialog is about these files)
  const from = place.at ?? items[0]?.folder?.id;
  const ids = $derived(new Set(items.map(({ id }) => id)));
  /** Nothing means: all drives. */
  let here = $state<string | undefined>(from ?? page.data.me?.folder);
  let isNaming = $state(false);

  const folder = createQuery(() => ({ ...folderOf(here ?? ""), enabled: !!here }));
  const drives = createMyDrives();
  const shared = createSharedWithMe();
  const way = $derived(folder.data?.way ?? []);
  const name = $derived(
    here ? way.at(-1)?.name || nameOfTop(way[0]?.id ?? here, drives.data) : m.all_drives(),
  );
  const inside = $derived(
    folder.data?.items
      .filter(({ id, isFolder }) => isFolder && !ids.has(id))
      .map((one) => ({ id: one.id, name: one.name })) ?? [],
  );
  const tops = $derived(
    drives.data
      ?.filter(({ level }) => may(level, "edit"))
      .map((one) => ({ id: one.folder, name: one.isMine ? m.my_files() : one.name })) ?? [],
  );
  /** Folders of other people, where they let me add something. */
  const others = $derived(
    shared.data?.filter(
      ({ id, isFolder, level }) => isFolder && may(level, "edit") && !ids.has(id),
    ) ?? [],
  );
  const mayGoUp = $derived(!!here && (way.length > 1 || tops.length + others.length > 1));

  function send() {
    const to = { id: here!, name };
    if (isCopy) void copy(items, to);
    else void move(items, to, place.at);
    onclose();
  }
</script>

{#snippet lines(folders: { id: string; name: string }[])}
  <ul>
    {#each folders as { id, name } (id)}
      <li>
        <button
          type="button"
          onclick={() => (here = id)}
          class="flex min-h-11.5 w-full items-center gap-3 rounded-control px-2 text-start hover:bg-panel"
        >
          <span class="w-7 shrink-0"><FileIcon {name} isFolder /></span>
          <bdi class="min-w-0 flex-1 truncate font-medium">{name}</bdi>
          <ChevronRight
            size={18}
            strokeWidth={1.75}
            class="shrink-0 text-mute rtl:-scale-x-100"
            aria-hidden="true"
          />
        </button>
      </li>
    {:else}
      <li class="px-2 py-4 text-mute">{m.no_folders_here()}</li>
    {/each}
  </ul>
{/snippet}

<Dialog
  kind="drawer"
  title={(isCopy ? m.copy_title : m.move_title)({ count: items.length, name: items[0]!.name })}
  {onclose}
>
  <div class="flex items-center gap-1">
    <IconButton
      icon={ArrowUp}
      label={m.folder_up()}
      disabled={!mayGoUp}
      class="-ms-3 text-mute hover:bg-soft"
      onclick={() => (here = way.at(-2)?.id)}
    />
    <p class="min-w-0 flex-1 truncate font-semibold" aria-live="polite"><bdi>{name}</bdi></p>
    {#if here && may(folder.data?.level, "edit")}
      <Button look="plain" onclick={() => (isNaming = true)}>
        <FolderPlus size={18} strokeWidth={1.75} aria-hidden="true" />
        {m.new_folder()}
      </Button>
    {/if}
  </div>
  <div class="mt-1 h-72 overflow-y-auto overscroll-contain border-y border-line py-1">
    {#if here}
      {#key here}
        <Loaded name="move" query={folder} rows={4}>
          {#snippet children()}{@render lines(inside)}{/snippet}
        </Loaded>
      {/key}
    {:else}
      {@render lines(tops)}
      {#if others.length}
        <h3 class="mt-3 mb-1 px-2 font-medium text-mute">{m.shared()}</h3>
        {@render lines(others)}
      {/if}
    {/if}
  </div>
  <div class="mt-5 flex flex-wrap gap-3 *:flex-1">
    <Button onclick={onclose}>{m.cancel()}</Button>
    <Button
      look="main"
      disabled={!here || (here === from && !isCopy) || !may(folder.data?.level, "edit")}
      onclick={send}
    >
      {isCopy ? m.copy_here() : m.move_here()}
    </Button>
  </div>
</Dialog>
{#if isNaming && here}
  <NewFolder at={here} onclose={() => (isNaming = false)} onmade={(id) => (here = id)} />
{/if}
