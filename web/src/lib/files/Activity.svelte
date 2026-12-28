<script lang="ts">
  import Bug from "@lucide/svelte/icons/bug";
  import Copy from "@lucide/svelte/icons/copy";
  import Eye from "@lucide/svelte/icons/eye";
  import FolderInput from "@lucide/svelte/icons/folder-input";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import History from "@lucide/svelte/icons/history";
  import Link from "@lucide/svelte/icons/link";
  import Link2Off from "@lucide/svelte/icons/link-2-off";
  import Pencil from "@lucide/svelte/icons/pencil";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Upload from "@lucide/svelte/icons/upload";
  import UserMinus from "@lucide/svelte/icons/user-minus";
  import Users from "@lucide/svelte/icons/users";
  import { createInfiniteQuery } from "@tanstack/svelte-query";
  import {
    type Above,
    activity,
    createMyDrives,
    type Did,
    type Done,
    getActivityQueryKey,
  } from "#lib/api/index.ts";
  import { locale } from "#lib/locale.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import { exactly, short } from "#lib/when.ts";
  import { nameOfTop } from "./folder.ts";

  let {
    id,
    isSettled,
  }: {
    id: string;
    /** Somebody stays with this one, and does not only walk past it. */
    isSettled: boolean;
  } = $props();

  // Its key begins like that of every question about this item, so news about it asks again.
  const parts = createInfiniteQuery(() => ({
    queryKey: [...getActivityQueryKey(id), "all"],
    queryFn: ({ pageParam: after, signal }) => activity(id, { after, most: 50 }, { signal }),
    enabled: isSettled,
    initialPageParam: undefined as string | undefined,
    getNextPageParam: ({ next }) => next ?? undefined,
    select: ({ pages }) => pages.flatMap(({ done }) => done),
  }));
  const drives = createMyDrives();

  const folder = ({ id: it, name }: Above) => name || nameOfTop(it, drives.data);
  const icons: Record<Did, typeof Bug> = {
    folderAdded: FolderPlus,
    fileAdded: Upload,
    fileSaved: History,
    moved: FolderInput,
    copied: Copy,
    renamed: Pencil,
    trashed: Trash,
    restored: RotateCcw,
    versionRestored: RotateCcw,
    deleted: Trash,
    trashEmptied: Trash,
    virusFound: Bug,
    accessGiven: Users,
    accessTaken: UserMinus,
    linkMade: Link,
    linkChanged: Link,
    linkRemoved: Link2Off,
    linkOpened: Eye,
  };
  const levels = {
    view: m.level_view(),
    edit: m.level_edit(),
    manage: m.level_manage(),
    owner: m.level_owner(),
  };
  const words: Record<Did, (it: Done) => string> = {
    folderAdded: () => m.did_create(),
    fileAdded: () => m.did_add(),
    fileSaved: () => m.did_save(),
    moved: ({ from, to }) =>
      to
        ? m.did_move_to({ folder: folder(to) })
        : from
          ? m.did_move_from({ folder: folder(from) })
          : m.did_move(),
    copied: () => m.did_copy(),
    renamed: ({ oldName, newName }) =>
      !newName
        ? m.did_rename()
        : oldName
          ? m.did_rename_from({ from: oldName, to: newName })
          : m.did_rename_to({ to: newName }),
    trashed: () => m.did_trash(),
    restored: () => m.did_restore(),
    versionRestored: () => m.did_restore_version(),
    deleted: () => m.did_delete(),
    trashEmptied: () => m.did_empty(),
    virusFound: () => m.state_virus(),
    accessGiven: ({ whom, level }) =>
      [whom ? m.did_share({ name: whom }) : m.did_share_somebody(), level && levels[level]]
        .filter(Boolean)
        .join(" · "),
    accessTaken: ({ whom }) => (whom ? m.did_unshare({ name: whom }) : m.did_unshare_somebody()),
    linkMade: () => m.did_link(),
    linkChanged: () => m.did_link_change(),
    linkRemoved: () => m.did_link_remove(),
    linkOpened: () => m.did_link_open(),
  };

  /** With what, if that is not the thing itself or in the words already. */
  function names({ did, count, items }: Done) {
    if (did === "renamed" || (count === 1 && items[0]?.id === id)) return "";
    const more = count - items.length;
    const all = [
      ...items.map(({ name }) => name),
      ...(more ? [m.count_more({ count: more })] : []),
    ];
    return new Intl.ListFormat(locale).format(all);
  }
  const who = ({ did, person }: Done) => person ?? (did === "linkOpened" ? m.did_visitor() : "");
</script>

<Loaded name="activity" query={parts} rows={3}>
  {#snippet children(done)}
    <ul>
      {#each done as it (`${it.at} ${it.did} ${it.items[0]?.id}`)}
        {const Icon = $derived(icons[it.did])}
        {const about = $derived(names(it))}
        <li class="flex gap-3 border-t border-line py-2.5 first:border-0">
          <span class="mt-0.5 shrink-0 text-mute">
            <Icon size={18} strokeWidth={1.75} aria-hidden="true" />
          </span>
          <div class="min-w-0 flex-1">
            <p class="font-medium wrap-anywhere">
              {words[it.did](it)}
              {#if it.count === 1 && it.times > 1}
                <span class="font-normal text-mute">· {m.times({ count: it.times })}</span>
              {/if}
            </p>
            {#if about}<p class="line-clamp-3 wrap-anywhere">{about}</p>{/if}
            <p class="text-small text-mute">
              {#if who(it)}<bdi>{who(it)}</bdi> ·{/if}
              <time datetime={it.at} title={exactly(it.at)}>{short(it.at)}</time>
            </p>
          </div>
        </li>
      {:else}
        <li class="py-2.5 text-mute">{m.did_nothing()}</li>
      {/each}
    </ul>
    {#if parts.hasNextPage}
      <div class="-ms-3">
        <Button look="plain" busy={parts.isFetchingNextPage} onclick={() => parts.fetchNextPage()}>
          {m.show_more()}
        </Button>
      </div>
    {/if}
  {/snippet}
</Loaded>
