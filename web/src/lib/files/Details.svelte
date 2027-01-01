<script lang="ts">
  import Bug from "@lucide/svelte/icons/bug";
  import Download from "@lucide/svelte/icons/download";
  import Shield from "@lucide/svelte/icons/shield";
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import ShieldQuestion from "@lucide/svelte/icons/shield-question-mark";
  import Users from "@lucide/svelte/icons/users";
  import X from "@lucide/svelte/icons/x";
  import { page } from "$app/state";
  import { createShowVersions, createWho } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import { locale } from "#lib/locale.ts";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";
  import { size } from "#lib/size.ts";
  import { exactly } from "#lib/when.ts";
  import Activity from "./Activity.svelte";
  import { copyLink, download, type Line } from "./actions.ts";
  import { isLink, may, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import { kindOf } from "./kinds.ts";
  import PhotoFacts from "./PhotoFacts.svelte";
  import Picture from "./Picture.svelte";

  let {
    item,
    place,
    isBeside = false,
    onclose,
  }: {
    item: Line;
    place: Place;
    /** The file itself is open right beside it, with a bar that downloads it. */
    isBeside?: boolean;
    onclose: () => void;
  } = $props();

  const parts = [
    { value: "details", name: m.details() },
    { value: "activity", name: m.activity() },
  ] as const;
  /** Stays the same while somebody goes on to the next file. */
  let part = $state<(typeof parts)[number]["value"]>("details");

  let height = $state(0);

  const home = $derived(place.homeOf(item));
  const level = $derived(item.level ?? place.level);
  const mayShare = $derived(!place.isVisitor && may(level, "manage"));

  // Whoever walks through a list with the arrow keys does not want an answer for every line.
  const id = $derived(item.id);
  let settled = $state<string>();
  $effect(() => {
    const now = id;
    const wait = setTimeout(() => (settled = now), 150);
    return () => clearTimeout(wait);
  });
  const isSettled = $derived(settled === id);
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
  const check = $derived.by(() => {
    if (item.scan === "clean")
      return { icon: ShieldCheck, text: m.check_clean(), look: "text-second" };
    if (item.scan === "infected") return { icon: Bug, text: m.check_virus(), look: "text-danger" };
    if (item.scan === "not_scannable")
      return { icon: ShieldQuestion, text: m.check_impossible(), look: "" };
    return place.source.scansFiles
      ? { icon: Shield, text: m.check_waiting(), look: "" }
      : undefined;
  });
</script>

{#snippet fact(name: string, value: string)}
  <dt class="text-mute">{name}</dt>
  <dd class="min-h-[1.4em] wrap-anywhere">{value}</dd>
{/snippet}

<div class="p-4">
  <div class="flex items-center gap-3">
    <span class="w-8 shrink-0"><FileIcon {...item} /></span>
    <h2 class="min-w-0 flex-1 text-subtitle font-semibold wrap-anywhere">
      <bdi>{item.name}</bdi>
    </h2>
    <!-- On the phone it is pulled down, and only a screen reader finds the button. -->
    <span class="-my-1.5 -me-2 shrink-0 self-start max-tablet:sr-only">
      <IconButton icon={X} label={m.close()} onclick={onclose} />
    </span>
  </div>
  {#if !isBeside || mayShare}
    <div class="mt-4 flex flex-wrap gap-2">
      {#if item.id !== place.opened}
        <span class="grid flex-1">
          <Button onclick={() => place.open(item)}>{m.open()}</Button>
        </span>
      {/if}
      {#if mayShare}
        <span class="grid flex-1">
          <Button onclick={() => place.ask("share", [item])}>
            <Users size={18} strokeWidth={1.75} aria-hidden="true" />
            {m.share()}
          </Button>
        </span>
      {/if}
      {#if !isBeside}
        <Button
          aria-label={m.download()}
          title={m.download()}
          onclick={() => download([item], place.source)}
        >
          <Download size={18} strokeWidth={1.75} aria-hidden="true" />
        </Button>
      {/if}
    </div>
  {/if}
  {#if !place.isVisitor}
    <div class="mt-4">
      <OneOf label={m.show_what()} isLabelHidden options={parts} bind:value={part} />
    </div>
  {/if}
  {#if part === "activity"}
    <!-- As high as the other one, so a drawer does not jump. -->
    <div class="mt-2" style:min-height="{height}px"><Activity id={item.id} {isSettled} /></div>
  {:else}
    <div bind:offsetHeight={height} class="pt-4">
      {#if !isBeside && !item.isFolder}
        <div
          class="mb-4 grid h-57.5 place-items-center overflow-hidden rounded-card border border-line bg-paper"
        >
          <Picture
            {item}
            source={place.source}
            icon="w-20"
            class="max-h-full max-w-full data-waits:size-full"
          />
        </div>
      {/if}
      <dl class="grid grid-cols-[fit-content(45%)_minmax(0,1fr)] gap-x-5 gap-y-2.5">
        <dt class="text-mute">{m.changed()}</dt>
        <dd class="wrap-anywhere">
          {item.changedBy
            ? m.when_by({ when: exactly(item.changedAt), name: item.changedBy })
            : exactly(item.changedAt)}
        </dd>
        {#if !item.isFolder || item.bytes}{@render fact(m.size(), size(item.bytes))}{/if}
        {#if home}
          <dt class="text-mute">{m.place()}</dt>
          <dd>
            <a
              href={home.href}
              class="reach block w-fit max-w-full rounded-icon font-semibold text-accent wrap-anywhere hover:underline"
            >
              <bdi>{home.name}</bdi>
            </a>
          </dd>
        {/if}
        {#if !place.isVisitor}
          <dt class="text-mute">{m.tags()}</dt>
          <dd class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            {#each place.tagsOf(item) as { id, name } (id)}
              <a
                href="/tags/{id}"
                class="reach max-w-full rounded-icon bg-soft px-2 py-0.5 text-soft-ink hover:underline"
              >
                <bdi class="block truncate">{name}</bdi>
              </a>
            {/each}
            <button
              type="button"
              class="reach rounded-icon font-semibold text-accent hover:underline"
              onclick={() => place.ask("tags", [item])}
            >
              {item.tags.length ? m.change() : m.add()}
            </button>
          </dd>
        {/if}
        {#if item.sharedBy}{@render fact(m.shared_by(), item.sharedBy)}{/if}
        {#if mayShare}
          <dt class="text-mute">{m.seen_by()}</dt>
          <dd class="min-h-[1.4em] wrap-anywhere">
            {#if isPublic}
              <p class="flex flex-wrap gap-x-3 font-medium">
                {m.anyone_with_link()}
                <button
                  type="button"
                  class="reach rounded-icon font-semibold text-accent hover:underline"
                  onclick={() => void copyLink(item, () => place.ask("share", [item]))}
                >
                  {m.copy_link()}
                </button>
              </p>
            {/if}
            {seenBy}
          </dd>
        {/if}
        {#if check && !item.isFolder && !place.isVisitor}
          {const { icon: Icon, text, look } = $derived(check)}
          <dt class="text-mute">{m.virus_check()}</dt>
          <dd class={["flex gap-1.5", look]}>
            <Icon size={18} strokeWidth={1.75} class="mt-px shrink-0" aria-hidden="true" />
            {text}
          </dd>
        {/if}
        {#if versions.data && versions.data.length > 1}
          <!-- Below what is there from the start, because it comes a moment later. -->
          <dt class="text-mute">{m.versions()}</dt>
          <dd>
            <button
              type="button"
              class="reach rounded-icon font-semibold text-accent hover:underline"
              onclick={() => place.ask("versions", [item])}
            >
              {m.versions_count({ count: versions.data.length })}
            </button>
          </dd>
        {/if}
        {#if kindOf(item) === "picture" && !item.isFolder && !place.isVisitor}
          <!-- Last, because it comes a moment later, and nothing may move for it. -->
          <PhotoFacts {item} {isSettled} />
        {/if}
      </dl>
    </div>
  {/if}
</div>
