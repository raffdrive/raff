<script lang="ts">
  import Bell from "@lucide/svelte/icons/bell";
  import { page } from "$app/state";
  import { live } from "#lib/files/live.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";

  let { isOnBar = false }: { /** On the blue bar of the phone. */ isOnBar?: boolean } = $props();

  const many = $derived(live.unseen > 99 ? "99+" : String(live.unseen));
</script>

<!-- How many are new, and the way to them. -->
<a
  href="/notifications"
  aria-label={live.unseen ? m.news_unseen({ count: live.unseen }) : m.news()}
  aria-current={page.url.pathname === "/notifications" ? "page" : undefined}
  class={[
    "relative tap shrink-0 place-items-center rounded-control",
    isOnBar
      ? "-me-1 grid outline-offset-[-3px] outline-bar-ink tablet:hidden"
      : "hidden bg-soft text-soft-ink hover:bg-selected aria-[current=page]:bg-selected tablet:grid",
  ]}
>
  <Bell size={isOnBar ? 21 : 20} strokeWidth={1.75} aria-hidden="true" />
  {#if live.unseen}
    <span
      aria-hidden="true"
      class="absolute end-0.5 top-0.5 grid h-4.5 min-w-4.5 place-items-center rounded-full bg-gold px-1 text-[0.6875rem] leading-none font-bold text-gold-ink"
    >
      {many}
    </span>
  {/if}
</a>
