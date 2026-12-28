<script lang="ts">
  import Bug from "@lucide/svelte/icons/bug";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import LogIn from "@lucide/svelte/icons/log-in";
  import ShieldAlert from "@lucide/svelte/icons/shield-alert";
  import Users from "@lucide/svelte/icons/users";
  import { createInfiniteQuery } from "@tanstack/svelte-query";
  import { SvelteSet } from "svelte/reactivity";
  import type { News } from "#lib/api/index.ts";
  import Empty from "#lib/files/Empty.svelte";
  import { sawNews } from "#lib/files/live.svelte.ts";
  import { allNews } from "#lib/news.ts";
  import Offer from "./Offer.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { exactly, short } from "#lib/when.ts";
  import { placeOf, textOf, titleOf } from "#lib/words.ts";

  let { data } = $props();

  const parts = createInfiniteQuery(() => ({
    ...allNews,
    select: ({ pages }: { pages: { news: News[] }[] }) => pages.flatMap(({ news }) => news),
  }));

  // Whatever is on the screen counts as seen. It still looks new until they leave.
  const fresh = new SvelteSet<string>();
  $effect(() => {
    const unseen = parts.data?.filter(({ isSeen }) => !isSeen) ?? [];
    unseen.forEach(({ id }) => fresh.add(id));
    if (unseen[0]) sawNews(unseen[0].id);
  });

  const icons: Record<News["kind"], typeof Bug> = {
    shared: Users,
    newDevice: LogIn,
    virus: Bug,
    diskLow: HardDrive,
    diskFull: HardDrive,
    damaged: TriangleAlert,
    scannerGone: ShieldAlert,
  };
</script>

<Title text={m.news()} />

<div class="mt-2 max-w-160">
  <Offer person={data.me.id} />
  <Loaded name="news" query={parts} rows={6}>
    {#snippet children(news)}
      {#if news.length}
        <ul class="-mx-3">
          {#each news as it (it.id)}
            {const Icon = $derived(icons[it.kind])}
            {const text = $derived(textOf(it))}
            {const href = $derived(placeOf(it))}
            {const isNew = $derived(fresh.has(it.id) || !it.isSeen)}
            <li>
              <svelte:element
                this={href ? "a" : "div"}
                {href}
                class={[
                  "flex gap-3.5 rounded-control px-3 py-3 outline-offset-[-3px]",
                  href && "hover:bg-soft",
                ]}
              >
                <span
                  class={[
                    "mt-0.5 grid size-9 shrink-0 place-items-center rounded-icon",
                    ["shared", "newDevice"].includes(it.kind)
                      ? "bg-soft text-soft-ink"
                      : "bg-soft text-danger",
                  ]}
                >
                  <Icon size={20} strokeWidth={1.75} aria-hidden="true" />
                </span>
                <div class="min-w-0 flex-1">
                  <p class={["wrap-anywhere", isNew ? "font-semibold" : "font-medium"]}>
                    {titleOf(it)}
                  </p>
                  {#if text}<p class="text-mute">{text}</p>{/if}
                  <p class="text-small text-mute">
                    <time datetime={it.at} title={exactly(it.at)}>{short(it.at)}</time>
                    {#if it.ip}· {m.news_from({ ip: it.ip })}{/if}
                  </p>
                </div>
                {#if isNew}
                  <span class="mt-2 size-2.5 shrink-0 rounded-full bg-accent">
                    <span class="sr-only">{m.news_new()}</span>
                  </span>
                {/if}
              </svelte:element>
            </li>
          {/each}
        </ul>
        <Trouble error={parts.isFetchNextPageError ? parts.error : undefined} />
        {#if parts.hasNextPage}
          <Button
            look="plain"
            busy={parts.isFetchingNextPage}
            onclick={() => void parts.fetchNextPage()}
          >
            {m.show_more()}
          </Button>
        {/if}
      {:else}
        <Empty title={m.news_none()} text={m.news_none_text()} />
      {/if}
    {/snippet}
  </Loaded>
</div>
