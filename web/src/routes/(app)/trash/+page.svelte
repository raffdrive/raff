<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Trash from "@lucide/svelte/icons/trash-2";
  import {
    createDelete,
    createEmpty,
    createMyDrives,
    takeBack,
    type Trash as Bin,
    type TrashItem,
  } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import Empty from "#lib/files/Empty.svelte";
  import { may } from "#lib/files/entries.ts";
  import FileIcon from "#lib/files/FileIcon.svelte";
  import { trashOf } from "#lib/files/folder.ts";
  import { askNow } from "#lib/files/live.svelte.ts";
  import Shapes from "#lib/files/Shapes.svelte";
  import Virtual from "#lib/files/Virtual.svelte";
  import { type Menu, menu, whereOf } from "#lib/menu.svelte.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { size } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Select from "#lib/ui/Select.svelte";
  import Title from "#lib/ui/Title.svelte";
  import { exactly, short } from "#lib/when.ts";

  const drives = createMyDrives();
  // Every drive has its own bin, for everybody who may delete something there.
  const all = $derived(drives.data?.filter(({ level }) => may(level, "edit")) ?? []);
  let chosen = $state<string>();
  const drive = $derived(all.find(({ id, isMine }) => (chosen ? id === chosen : isMine)));
  const top = $derived(drive?.isMine ? m.my_files() : (drive?.name ?? ""));
  const mayEnd = $derived(may(drive?.level, "manage"));

  const bin = createQuery(() => ({ ...trashOf(drive?.id ?? ""), enabled: !!drive }));
  let ending = $state.raw<TrashItem>();
  let isEmptying = $state(false);

  /** It is gone from the list at once. If the server says no, the list is asked again. */
  function hide(ids: string[]) {
    const { queryKey } = trashOf(drive!.id);
    client.setQueryData<Bin>(
      queryKey,
      (known) => known && { ...known, items: known.items.filter(({ id }) => !ids.includes(id)) },
    );
    return () => client.invalidateQueries({ queryKey });
  }

  async function restore({ id }: TrashItem) {
    const askAgain = hide([id]);
    try {
      const { name } = await takeBack(id);
      tell({ text: m.restored({ name }) });
      void askNow();
    } catch (error) {
      tell({ error: error as Error });
      void askAgain();
    }
  }

  function showMenu(item: TrashItem, at: Menu["at"]) {
    const back = { icon: RotateCcw, text: m.restore(), run: () => void restore(item) };
    const end = { icon: Trash, text: m.delete(), isDanger: true, run: () => (ending = item) };
    menu.now = { at, title: item.name, entries: [[back], mayEnd ? [end] : []] };
  }

  const end = createDelete(() => ({
    mutation: {
      onSuccess: () => {
        hide([ending!.id]);
        ending = undefined;
      },
    },
  }));
  const empty = createEmpty(() => ({ mutation: { onSuccess: () => (isEmptying = false) } }));
</script>

<Title text={m.trash()} />
<div class="flex min-h-11.5 flex-wrap items-center gap-x-4 text-mute">
  {#if bin.data?.items.length}
    <p class="py-1">{m.trash_text({ days: bin.data.days })}</p>
    {#if mayEnd}
      <span class="-mx-3">
        <Button look="plainDanger" onclick={() => (isEmptying = true)}>{m.trash_empty()}</Button>
      </span>
    {/if}
  {/if}
  {#if all.length > 1}
    <span class="-mx-3 ms-auto">
      <Select
        label={m.trash_of()}
        value={drive?.id ?? ""}
        options={all.map(({ id, name, isMine }) => ({
          value: id,
          text: isMine ? m.my_files() : name,
        }))}
        onchange={(id) => (chosen = id)}
      />
    </span>
  {/if}
</div>

{#if bin.data?.items.length}
  <div class="@container">
    <div
      class="sticky top-(--bar) z-4 flex h-11 items-center gap-3.5 bg-paper font-medium text-mute max-tablet:hidden"
      aria-hidden="true"
    >
      <span class="flex-1 ps-11.5">{m.name()}</span>
      <span class="w-32 @max-2xl:hidden">{m.place()}</span>
      <span class="w-26 @max-xl:hidden">{m.deleted_at()}</span>
      <span class="w-18 text-end @max-lg:hidden">{m.size()}</span>
      <span class="w-36"></span>
    </div>
    <div role="list" aria-label={m.trash()}>
      <Virtual items={bin.data.items} height="var(--row)">
        {#snippet children(item)}
          {const folder = $derived(item.folder || top)}
          {const by = $derived(
            item.trashedBy
              ? m.deleted_when_by({ when: exactly(item.trashedAt), name: item.trashedBy })
              : m.deleted_when({ when: exactly(item.trashedAt) }),
          )}
          <div
            role="listitem"
            oncontextmenu={(event) => {
              event.preventDefault();
              showMenu(item, whereOf(event));
            }}
            class="relative flex items-center gap-3.5 after:absolute after:start-11.5 after:end-0 after:bottom-0 after:h-px after:bg-line max-tablet:after:start-14"
          >
            <span class="w-8 shrink-0 max-tablet:w-10.5"><FileIcon {...item} /></span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-name font-medium" title={item.name}><bdi>{item.name}</bdi></p>
              <p class="truncate text-small text-mute tablet:hidden">
                <bdi>
                  {[item.isFolder ? "" : size(item.bytes), folder, short(item.trashedAt)]
                    .filter(Boolean)
                    .join(", ")}
                </bdi>
              </p>
            </div>
            <span class="w-32 shrink-0 truncate text-mute @max-2xl:hidden">
              <bdi>{folder}</bdi>
            </span>
            <span
              class="w-26 shrink-0 truncate text-mute max-tablet:hidden @max-xl:hidden"
              title={by}
            >
              {short(item.trashedAt)}
            </span>
            <span class="w-18 shrink-0 text-end text-mute max-tablet:hidden @max-lg:hidden">
              {item.isFolder ? "" : size(item.bytes)}
            </span>
            <span class="flex shrink-0 justify-end tablet:w-36">
              <span class="max-tablet:hidden">
                <Button
                  look="plain"
                  aria-label="{m.restore()}: {item.name}"
                  onclick={() => restore(item)}
                >
                  {m.restore()}
                </Button>
              </span>
              <IconButton
                icon={EllipsisVertical}
                label={m.more({ name: item.name })}
                aria-haspopup="menu"
                onclick={({ currentTarget }) => showMenu(item, currentTarget)}
              />
            </span>
          </div>
        {/snippet}
      </Virtual>
    </div>
  </div>
{:else if bin.data}
  <Empty title={m.empty_trash()} text={m.empty_trash_text({ days: bin.data.days })} />
{:else if bin.error ?? drives.error}
  <Empty
    title={m.empty_trash()}
    error={bin.error ?? drives.error}
    again={() => (drive ? bin : drives).refetch()}
  />
{:else}
  <Shapes view="list" />
{/if}

{#if ending}
  <Confirm
    title={m.delete_title({ name: ending.name })}
    text={m.delete_text()}
    yes={m.delete()}
    busy={end.isPending}
    error={end.error}
    onyes={() => end.mutate({ id: ending!.id })}
    onclose={() => (ending = undefined)}
  />
{/if}
{#if isEmptying && drive}
  <Confirm
    title={m.trash_empty_title()}
    text={m.trash_empty_text()}
    yes={m.trash_empty()}
    busy={empty.isPending}
    error={empty.error}
    onyes={() => empty.mutate({ id: drive.id })}
    onclose={() => (isEmptying = false)}
  />
{/if}
