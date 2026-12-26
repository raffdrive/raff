<script lang="ts">
  import { keepPreviousData } from "@tanstack/svelte-query";
  import User from "@lucide/svelte/icons/user";
  import Users from "@lucide/svelte/icons/users";
  import type { Snippet } from "svelte";
  import { createSomebody, type Somebody } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Field from "./Field.svelte";

  let {
    label,
    known,
    onlyPeople = false,
    typed = $bindable(""),
    onpick,
    children,
  }: {
    label: string;
    /** The IDs of those who are in the list below already. */
    known: (string | null)[];
    onlyPeople?: boolean;
    typed?: string;
    onpick: (somebody: Somebody) => void;
    /** Beside the field. */
    children?: Snippet;
  } = $props();

  // Asks once somebody stops typing, not for every letter.
  let text = $state("");
  $effect(() => {
    const next = typed.trim();
    const wait = setTimeout(() => (text = next), 150);
    return () => clearTimeout(wait);
  });
  const found = createSomebody(
    () => ({ text }),
    () => ({ query: { enabled: !!text, placeholderData: keepPreviousData } }),
  );
  const news = $derived(
    found.data?.filter(({ id, isGroup }) => !known.includes(id) && !(onlyPeople && isGroup)) ?? [],
  );

  function pick(somebody: Somebody) {
    onpick(somebody);
    typed = "";
  }
</script>

<div class="flex flex-wrap items-end gap-2">
  <div class="min-w-[min(12rem,100%)] flex-1">
    <Field
      {label}
      placeholder={m.share_search()}
      type="search"
      autocomplete="off"
      bind:value={typed}
    />
  </div>
  {@render children?.()}
</div>
{#if typed.trim() && found.data}
  <ul class="mt-2 rounded-control bg-panel p-1" aria-label={m.share_found()}>
    {#each news.slice(0, 6) as somebody (somebody.id)}
      {const Icon = $derived(somebody.isGroup ? Users : User)}
      <li>
        <button
          type="button"
          onclick={() => pick(somebody)}
          class="flex min-h-11.5 w-full items-center gap-3 rounded-control px-2.5 text-start hover:bg-selected"
        >
          <Icon size={19} strokeWidth={1.75} class="shrink-0 text-mute" aria-hidden="true" />
          <span class="min-w-0 flex-1 wrap-anywhere">
            <bdi class="font-medium">{somebody.name}</bdi>
            <span class="block text-small text-mute">{somebody.email ?? m.group()}</span>
          </span>
          <span class="font-semibold text-accent" aria-hidden="true">{m.add()}</span>
        </button>
      </li>
    {:else}
      <li class="px-2.5 py-3 text-mute">{m.share_nobody()}</li>
    {/each}
  </ul>
{/if}
