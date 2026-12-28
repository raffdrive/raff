<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import type { Snippet } from "svelte";
  import { page } from "$app/state";
  import type { Crumb } from "#lib/files/folder.ts";
  import { m } from "#lib/texts.ts";

  let {
    text,
    way = [],
    children,
  }: {
    /** Nothing if it is still on its way. */
    text?: string;
    /** The folders above this one. */
    way?: Crumb[];
    /** Buttons at the end of the line. */
    children?: Snippet;
  } = $props();

  const up = $derived(way.at(-1));
</script>

<svelte:head>
  <title>{text ? `${text} – Raff` : "Raff"}</title>
</svelte:head>

<!-- The name of the screen. On the phone it is the blue bar at the top, which stays there. -->
<div
  class="flex min-h-11.5 items-center gap-x-3 max-tablet:sticky max-tablet:top-0 max-tablet:z-5 max-tablet:-mx-4 max-tablet:-mt-6 max-tablet:mb-6 max-tablet:h-[calc(3.5rem+var(--safe-top))] max-tablet:bg-bar max-tablet:px-4 max-tablet:pt-(--safe-top) max-tablet:text-bar-ink"
>
  {#if up}
    <a
      href={up.href}
      aria-label={m.back_to({ name: up.name })}
      class="-ms-3 grid tap place-items-center rounded-control outline-offset-[-3px] outline-bar-ink tablet:hidden"
    >
      <ArrowLeft size={21} strokeWidth={1.75} class="rtl:-scale-x-100" aria-hidden="true" />
    </a>
  {/if}
  <div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 text-title max-tablet:flex-nowrap">
    {#if way.length}
      <nav aria-label={m.folders_above()} class="contents max-tablet:hidden">
        {#each way as { href, name, folder } (href)}
          <a
            {href}
            data-folder={folder}
            data-name={name}
            class="max-w-full truncate rounded-icon text-mute hover:text-ink data-over:bg-selected"
          >
            <bdi>{name}</bdi>
          </a>
          <!-- In a language from right to left the browser turns this one by itself. -->
          <span class="text-mute" aria-hidden="true">›</span>
        {/each}
      </nav>
    {/if}
    <h1 class="min-w-0 font-semibold wrap-anywhere max-tablet:truncate">
      {#if text}
        <bdi>{text}</bdi>
      {:else}
        <span class="skeleton block">
          <span class="bone h-6 w-40 max-tablet:bg-bar-ink/30"></span>
        </span>
        <span class="sr-only">{m.loading()}</span>
      {/if}
    </h1>
  </div>
  {@render children?.()}
</div>
<!-- Back from the SSO, where they proved who they are. What they wanted to do is not done yet. -->
{#if page.url.searchParams.has("proved")}
  <p role="status" class="mt-4 max-w-160 rounded-control bg-panel p-3">{m.prove_done()}</p>
{/if}
