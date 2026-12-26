<script lang="ts">
  import { onMount } from "svelte";
  import { preloadData } from "$app/navigation";
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";
  import Title from "#lib/ui/Title.svelte";

  let { children } = $props();

  const parts = [
    { href: "/admin", name: m.people() },
    { href: "/admin/groups", name: m.groups() },
    { href: "/admin/drives", name: m.drives_short() },
    { href: "/admin/server", name: m.server() },
  ];
  onMount(() => parts.forEach(({ href }) => void preloadData(href)));
</script>

<Title text={m.admin()} />
<nav
  aria-label={m.admin()}
  class="mt-5 flex max-w-160 flex-wrap rounded-control bg-soft p-1 text-soft-ink"
>
  {#each parts as { href, name } (href)}
    <a
      {href}
      aria-current={page.url.pathname === href ? "page" : undefined}
      class="flex min-h-11 flex-1 items-center justify-center rounded-[7px] px-2 text-center aria-[current=page]:bg-button aria-[current=page]:font-semibold aria-[current=page]:text-button-ink"
    >
      {name}
    </a>
  {/each}
</nav>
{@render children()}
