<script lang="ts">
  import Bug from "@lucide/svelte/icons/bug";
  import CalendarClock from "@lucide/svelte/icons/calendar-clock";
  import CalendarX from "@lucide/svelte/icons/calendar-x";
  import Eye from "@lucide/svelte/icons/eye";
  import Link from "@lucide/svelte/icons/link";
  import Lock from "@lucide/svelte/icons/lock";
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import ShieldQuestion from "@lucide/svelte/icons/shield-question-mark";
  import Star from "@lucide/svelte/icons/star";
  import TagIcon from "@lucide/svelte/icons/tag";
  import Users from "@lucide/svelte/icons/users";
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";
  import { short } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import type { Place } from "./entries.ts";

  let {
    item,
    place,
    isShort = false,
  }: {
    item: Line;
    place: Place;
    /** There is only room for the icons. */
    isShort?: boolean;
  } = $props();

  const tags = $derived(place.tagsOf(item).map(({ name }) => name));

  const checks = $derived(page.data.scansFiles && !item.isFolder && !item.scan);
</script>

{#snippet state(Icon: typeof Link, text: string, isHidden = isShort)}
  <span class="flex items-center gap-1.5" title={isHidden ? text : undefined}>
    <Icon size={16} strokeWidth={1.75} aria-hidden="true" class="shrink-0" />
    <span class={isHidden ? "sr-only" : undefined}>{text}</span>
  </span>
{/snippet}

<!-- What is special about a file, if anything. -->
{#if tags.length}
  {const all = $derived(`${m.tags()}: ${tags.join(", ")}`)}
  {#if isShort}
    {@render state(TagIcon, all)}
  {:else}
    <span class="flex min-w-0 items-center gap-1.5" title={all}>
      <TagIcon size={16} strokeWidth={1.75} aria-hidden="true" class="shrink-0" />
      <span class="sr-only">{all}</span>
      <bdi class="max-w-32 truncate" aria-hidden="true">{tags[0]}</bdi>
      {#if tags.length > 1}<span aria-hidden="true">+{tags.length - 1}</span>{/if}
    </span>
  {/if}
{/if}
{#if item.scan === "infected"}
  <span class="font-medium text-danger">{@render state(Bug, m.state_virus())}</span>
{:else if checks}
  {@render state(ShieldCheck, m.state_checking())}
{:else if item.scan === "not_scannable"}
  {@render state(ShieldQuestion, m.state_not_checked())}
{/if}
{#if item.isStarred}{@render state(Star, m.state_starred(), true)}{/if}
{#if place.about === "links" && item.link}
  <!-- All of them are public here. What differs is how open they are. -->
  {const { hasPassword, expiresAt, opened } = $derived(item.link)}
  {#if opened}{@render state(Eye, m.times({ count: opened }))}{/if}
  {#if hasPassword}{@render state(Lock, m.password())}{/if}
  {#if expiresAt && Date.parse(expiresAt) < Date.now()}
    <span class="font-medium text-danger">{@render state(CalendarX, m.link_expired())}</span>
  {:else if expiresAt}
    {@render state(CalendarClock, m.link_until({ day: short(expiresAt) }))}
  {/if}
{:else if item.hasLink}
  {@render state(Link, m.state_public())}
{/if}
{#if item.sharedWith}
  <span class="flex items-center gap-1.5">
    <Users size={16} strokeWidth={1.75} aria-hidden="true" class="shrink-0" />
    <span aria-hidden="true">{item.sharedWith}</span>
    <span class="sr-only">{m.state_shared({ count: item.sharedWith })}</span>
  </span>
{/if}
