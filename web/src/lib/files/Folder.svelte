<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import type { Snippet } from "svelte";
  import { page } from "$app/state";
  import { createMyDrives } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Title from "#lib/ui/Title.svelte";
  import type { Line } from "./actions.ts";
  import Details from "./Details.svelte";
  import { uploadEntries } from "./adding.svelte.ts";
  import Empty, { isNo } from "./Empty.svelte";
  import { may, type Place } from "./entries.ts";
  import Files from "./Files.svelte";
  import { type Crumb, folderOf, guess, nameOfTop } from "./folder.ts";
  import SearchLink from "./SearchLink.svelte";
  import ViewSwitch from "./ViewSwitch.svelte";

  let {
    id,
    button,
    below,
  }: {
    id: string;
    /** In the bar at the top of the phone, instead of the one for searching. */
    button?: Snippet;
    /** Between the title and the list. */
    below?: Snippet;
  } = $props();

  const folder = createQuery(() => folderOf(id));
  // It was deleted, or it is not shared with them any more. Then what they saw before goes too.
  const isGone = $derived(isNo(folder.error));
  const known = $derived(isGone ? undefined : folder.data);
  const drives = createMyDrives();

  const mine = $derived(page.data.me?.folder);
  // Whoever comes from a list knows the name already.
  const way = $derived((isGone ? undefined : (known ?? guess(id)))?.way ?? []);
  const nameOf = (one: { id: string; name: string }) => one.name || nameOfTop(one.id, drives.data);
  const name = $derived(id === mine ? m.my_files() : way.length ? nameOf(way.at(-1)!) : undefined);
  const crumbs = $derived.by(() => {
    const above = way.slice(0, -1).map((one): Crumb => {
      const href = one.id === mine ? "/" : `/folder/${one.id}`;
      return { href, name: nameOf(one), folder: one.id };
    });
    const isMine = id === mine || !way.length || way[0]!.id === mine;
    return isMine ? above : [{ href: "/shared", name: m.shared() }, ...above];
  });

  /** The open folder itself, for the panel beside the list. */
  const itself = $derived.by(() => {
    if (way.length < 2 || !known) return undefined;
    return { id, name: way.at(-1)!.name, isFolder: true, level: known.level } as Line;
  });
</script>

<Files
  name={name ?? ""}
  items={known?.items ?? (folder.error ? [] : undefined)}
  at={id}
  level={known?.level}
  isWhole={!known?.next}
>
  {#snippet head()}
    <Title text={name ?? (folder.error ? m.files() : undefined)} way={crumbs}>
      {#if button}{@render button()}{:else}<SearchLink />{/if}
      <span class="max-tablet:hidden"><ViewSwitch /></span>
    </Title>
    {@render below?.()}
  {/snippet}
  {#snippet empty()}
    {#if known && may(known.level, "edit")}
      <Empty title={m.empty_title()}>
        <!-- Nobody drops files on a phone. -->
        <span class="max-tablet:hidden">{m.empty_text()}</span>
        {#snippet action()}
          <div class="flex flex-wrap justify-center gap-2">
            {#each uploadEntries(id) as { icon: Icon, text, run } (text)}
              <Button onclick={run}>
                <Icon size={18} strokeWidth={1.75} aria-hidden="true" />
                {text}
              </Button>
            {/each}
          </div>
        {/snippet}
      </Empty>
    {:else if known}
      <Empty title={m.empty_title()} text={m.empty_text_view()} />
    {:else}
      <Empty title={m.folder_gone()} error={folder.error} again={folder.refetch}>
        {m.folder_gone_text()}
      </Empty>
    {/if}
  {/snippet}
  {#snippet beside(place: Place)}
    {#if itself}
      <Details item={itself} {place} isOpen />
    {:else if known?.items.length}
      <p class="p-6 text-mute">{m.select_hint()}</p>
    {/if}
  {/snippet}
</Files>
