<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Users from "@lucide/svelte/icons/users";
  import { page } from "$app/state";
  import { createShowVersions, createWho } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { locale } from "#lib/locale.ts";
  import Button from "#lib/ui/Button.svelte";
  import { size } from "#lib/size.ts";
  import { exactly } from "#lib/when.ts";
  import { download, type Line } from "./actions.ts";
  import { isLink, may, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import { isDrawn } from "./kinds.ts";

  let {
    item,
    place,
    isOpen = false,
  }: {
    item: Line;
    place: Place;
    /** It is the folder that is open already. */
    isOpen?: boolean;
  } = $props();

  const home = $derived(place.homeOf(item));
  const level = $derived(item.level ?? place.level);
  const mayShare = $derived(!place.isVisitor && may(level, "manage"));

  // Whoever walks through a list with the arrow keys does not want an answer for every line.
  let settled = $state<string>();
  $effect(() => {
    const { id } = item;
    const wait = setTimeout(() => (settled = id), 150);
    return () => clearTimeout(wait);
  });
  const isSettled = $derived(settled === item.id);
  const versions = createShowVersions(
    () => item.id,
    () => ({ query: { enabled: isSettled && !item.isFolder && !place.isVisitor } }),
  );
  const access = createWho(
    () => item.id,
    () => ({ query: { enabled: isSettled && mayShare } }),
  );

  const isPublic = $derived(!!access.data?.some(isLink));
  const seenBy = $derived.by(() => {
    if (!access.data) return "";
    const others = access.data.filter((it) => it.person !== page.data.me?.id && !isLink(it));
    const names = [...new Set(others.map(({ name }) => name))];
    if (!names.length) return isPublic ? "" : m.only_you();
    if (names.length > 3) return m.you_and_others({ count: names.length });
    return new Intl.ListFormat(locale).format([m.you(), ...names]);
  });
  const check = $derived(
    item.scan === "clean"
      ? m.check_clean()
      : item.scan === "infected"
        ? m.check_virus()
        : item.scan === "not_scannable"
          ? m.check_impossible()
          : page.data.scansFiles
            ? m.check_waiting()
            : "",
  );
  let broken = $state<string>();
  const hasPicture = $derived(
    broken !== item.id && isDrawn(item.name) && item.bytes < 10e6 && item.scan !== "infected",
  );
</script>

{#snippet fact(name: string, value: string)}
  <dt class="text-mute">{name}</dt>
  <dd class="min-h-[1.4em] wrap-anywhere">{value}</dd>
{/snippet}

<div class="p-4">
  {#if !item.isFolder}
    <div
      class="mb-4 grid h-57.5 place-items-center overflow-hidden rounded-card border border-line bg-paper"
    >
      {#if hasPicture}
        <img
          src={place.source.file(item.id)}
          alt=""
          class="size-full object-contain"
          onerror={() => (broken = item.id)}
        />
      {:else}
        <span class="w-20"><FileIcon {...item} /></span>
      {/if}
    </div>
  {/if}
  <div class="flex items-center gap-3">
    <span class="w-8 shrink-0"><FileIcon {...item} /></span>
    <h2 class="min-w-0 text-subtitle font-semibold wrap-anywhere"><bdi>{item.name}</bdi></h2>
  </div>
  <div class="mt-4 flex flex-wrap gap-2">
    {#if !isOpen}
      <span class="grid flex-1"><Button onclick={() => place.open(item)}>{m.open()}</Button></span>
    {/if}
    {#if mayShare}
      <span class="grid flex-1">
        <Button onclick={() => place.ask("share", [item])}>
          <Users size={18} strokeWidth={1.75} aria-hidden="true" />
          {m.share()}
        </Button>
      </span>
    {/if}
    <Button
      aria-label={m.download()}
      title={m.download()}
      onclick={() => download([item], place.source)}
    >
      <Download size={18} strokeWidth={1.75} aria-hidden="true" />
    </Button>
  </div>
  <dl class="mt-5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-5 gap-y-2.5">
    {#if !isOpen}
      {@render fact(
        m.changed(),
        item.changedBy
          ? m.when_by({ when: exactly(item.changedAt), name: item.changedBy })
          : exactly(item.changedAt),
      )}
    {/if}
    {#if !item.isFolder}{@render fact(m.size(), size(item.bytes))}{/if}
    {#if home}{@render fact(m.place(), home)}{/if}
    {#if !item.isFolder && !place.isVisitor}
      <dt class="text-mute">{m.versions()}</dt>
      <dd class="min-h-[1.4em]">
        {#if versions.data}
          <button
            type="button"
            class="rounded-icon font-semibold text-accent hover:underline"
            onclick={() => place.ask("versions", [item])}
          >
            {m.versions_count({ count: versions.data.length })}
          </button>
        {/if}
      </dd>
    {/if}
    {#if item.sharedBy}{@render fact(m.shared_by(), item.sharedBy)}{/if}
    {#if mayShare}
      <dt class="text-mute">{m.seen_by()}</dt>
      <dd class="min-h-[1.4em] wrap-anywhere">
        {#if isPublic}<p class="font-medium">{m.anyone_with_link()}</p>{/if}
        {seenBy}
      </dd>
    {/if}
    {#if check && !item.isFolder && !place.isVisitor}{@render fact(m.virus_check(), check)}{/if}
  </dl>
</div>
