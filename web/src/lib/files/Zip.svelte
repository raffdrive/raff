<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import PackageOpen from "@lucide/svelte/icons/package-open";
  import { createQuery } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createMyDrives, getRecentQueryKey, opened } from "#lib/api/index.ts";
  import { Refused } from "#lib/ask.ts";
  import { client } from "#lib/client.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { explain } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Title from "#lib/ui/Title.svelte";
  import { download, type Line, mine, sourceAt, unpack } from "./actions.ts";
  import Empty, { isNo } from "./Empty.svelte";
  import { entriesFor, type Place } from "./entries.ts";
  import Files from "./Files.svelte";
  import { type Crumb, nameOfTop } from "./folder.ts";
  import SearchLink from "./SearchLink.svelte";
  import ViewSwitch from "./ViewSwitch.svelte";
  import { insideOf, linesOf } from "./zip.ts";

  let {
    id,
    link,
  }: {
    id: string;
    /** Somebody looks at it through this public link. */
    link?: string;
  } = $props();

  const at = $derived(page.url.searchParams.get("folder") ?? "");
  const inside = createQuery(() => insideOf(id, at, link));
  const known = $derived(isNo(inside.error) ? undefined : inside.data);
  const zip = $derived(known?.zip as Line | undefined);
  const from = $derived(link ? sourceAt(`/api/links/${link}`) : mine);
  const drives = createMyDrives(() => ({ query: { enabled: !link } }));

  const recent = () => client.invalidateQueries({ queryKey: getRecentQueryKey() });
  // It counts as opened, like every other file.
  $effect(() => {
    if (!link) void opened(id).then(recent, () => undefined);
  });

  /** Another folder of the zip, or one of those above it. */
  function hrefOf(folder: string) {
    const url = new URL(page.url.href);
    if (folder) url.searchParams.set("folder", folder);
    else url.searchParams.delete("folder");
    return url.pathname + url.search + url.hash;
  }
  const names = $derived(at.split("/").filter(Boolean));
  const crumbs = $derived.by((): Crumb[] => {
    const outside = (known?.way ?? []).map((one): Crumb => {
      if (link) return { href: `/s?folder=${one.id}${page.url.hash}`, name: one.name };
      const isMine = one.id === page.data.me?.folder;
      const name = one.name || nameOfTop(one.id, drives.data);
      return { href: isMine ? "/" : `/folder/${one.id}`, name, folder: one.id };
    });
    const above = names.map((name, index) => ({
      href: hrefOf(names.slice(0, index).join("/") + (index ? "/" : "")),
      name: names[index - 1] ?? zip?.name ?? "",
    }));
    return [...outside, ...above];
  });
  const isGone = $derived(inside.error instanceof Refused && inside.error.status === 404);
  const name = $derived(names.at(-1) ?? zip?.name);
  const home = $derived(known?.way.at(-1)?.id);

  /** The same menu as for its line in the folder above. */
  function showMenu(where: Element, item: Line, place: Place) {
    const here: Place = {
      ...place,
      at: home,
      level: known?.mayUnpack ? "edit" : undefined,
      source: from,
      isVisitor: !!link,
      opened: item.id,
      lineOf: () => zip,
      ask: (what, items) => place.ask(what, items, here),
    };
    const entries = entriesFor([item], here).map((group) =>
      group.map((entry) => {
        if (!entry.isDanger) return entry;
        // Nobody stays in a zip that is deleted.
        const run = () => (void goto(home ? `/folder/${home}` : "/"), entry.run?.());
        return { ...entry, run };
      }),
    );
    menu.now = { at: where, title: item.name, entries };
  }
</script>

<Files
  name={name ?? ""}
  items={zip && known ? linesOf(known) : inside.error ? [] : undefined}
  at={at || "/"}
  level="view"
  source={sourceAt(`${from.at}/files/${id}/inside`, true)}
  isVisitor
  zip={id}
>
  {#snippet head(place: Place)}
    <Title text={name ?? (inside.error ? m.files() : undefined)} way={crumbs}>
      {#if !link}<SearchLink />{/if}
      {#if zip}
        {#if known?.mayUnpack}
          <span class="max-tablet:hidden">
            <Button look="main" onclick={() => void unpack(zip)}>
              <PackageOpen size={18} strokeWidth={1.75} aria-hidden="true" />
              {m.unpack()}
            </Button>
          </span>
          <span class="tablet:hidden">
            <IconButton
              icon={PackageOpen}
              label={m.unpack()}
              class="max-tablet:outline-bar-ink"
              onclick={() => void unpack(zip)}
            />
          </span>
        {/if}
        {#if link}
          <IconButton
            icon={Download}
            label={m.download()}
            class="max-tablet:outline-bar-ink"
            onclick={() => download([zip], from)}
          />
        {:else}
          <IconButton
            icon={EllipsisVertical}
            label={m.more({ name: zip.name })}
            aria-haspopup="menu"
            class="max-tablet:-me-3 max-tablet:outline-offset-[-3px] max-tablet:outline-bar-ink tablet:hover:bg-soft"
            onclick={({ currentTarget }) => showMenu(currentTarget, zip, place)}
          />
        {/if}
      {/if}
      <span class="max-tablet:hidden"><ViewSwitch /></span>
    </Title>
  {/snippet}
  {#snippet empty()}
    <Empty
      title={isGone ? m.folder_gone() : inside.error ? m.zip_closed() : m.empty_title()}
      text={isGone ? m.folder_gone_text() : inside.error ? explain(inside.error) : m.zip_empty()}
      error={inside.error}
      again={inside.refetch}
    />
  {/snippet}
  {#snippet foot()}
    {#if known && !known.isWhole}<p class="mt-4 text-mute">{m.zip_more()}</p>{/if}
  {/snippet}
</Files>
