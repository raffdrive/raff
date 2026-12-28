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
  import { isZip } from "#lib/files/kinds.ts";
  import { sawNews } from "#lib/files/live.svelte.ts";
  import { allNews } from "#lib/news.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Title from "#lib/ui/Title.svelte";
  import { exactly, short } from "#lib/when.ts";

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

  function hrefOf({ kind, item, isFolder, name }: News) {
    if (kind === "newDevice") return "/settings#devices";
    if (kind !== "shared") return kind === "virus" ? undefined : "/admin/server";
    if (!item) return undefined;
    if (isFolder) return `/folder/${item}`;
    return isZip({ name: name ?? "", isFolder }) ? `/zip/${item}` : `/shared?open=${item}`;
  }

  const looks: Record<
    News["kind"],
    { icon: typeof Bug; title: (it: News) => string; text?: string }
  > = {
    shared: {
      icon: Users,
      title: ({ by, name }) => m.news_shared({ who: by ?? m.news_somebody(), name: name ?? "" }),
    },
    newDevice: {
      icon: LogIn,
      title: ({ name }) => m.news_device({ device: name ?? "" }),
      text: m.news_device_text(),
    },
    virus: {
      icon: Bug,
      title: ({ name }) => m.news_virus({ name: name ?? "" }),
      text: m.news_virus_text(),
    },
    diskLow: { icon: HardDrive, title: () => m.news_disk_low(), text: m.news_disk_low_text() },
    diskFull: { icon: HardDrive, title: () => m.news_disk_full(), text: m.news_disk_full_text() },
    damaged: {
      icon: TriangleAlert,
      title: ({ count }) => m.news_damaged({ count: count ?? 1 }),
      text: m.news_damaged_text(),
    },
    scannerGone: {
      icon: ShieldAlert,
      title: () => m.news_scanner(),
      text: m.news_scanner_text(),
    },
  };
</script>

<Title text={m.news()} />

<div class="mt-2 max-w-160">
  <Loaded name="news" query={parts} rows={6}>
    {#snippet children(news)}
      {#if news.length}
        <ul class="-mx-3">
          {#each news as it (it.id)}
            {const { icon: Icon, title, text } = $derived(looks[it.kind])}
            {const href = $derived(hrefOf(it))}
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
                    {title(it)}
                  </p>
                  {#if text}<p class="text-mute">{text}</p>{/if}
                  <p class="text-small text-mute">
                    <time datetime={it.at} title={exactly(it.at)}>{short(it.at)}</time>
                    {#if it.ip}· {m.news_from({ ip: it.ip })}{/if}
                  </p>
                </div>
                {#if isNew}
                  <span class="mt-2 size-2.5 shrink-0 rounded-full bg-gold">
                    <span class="sr-only">{m.news_new()}</span>
                  </span>
                {/if}
              </svelte:element>
            </li>
          {/each}
        </ul>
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
