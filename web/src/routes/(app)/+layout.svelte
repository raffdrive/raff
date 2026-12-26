<script lang="ts">
  import Folder from "@lucide/svelte/icons/folder";
  import PanelLeft from "@lucide/svelte/icons/panel-left";
  import Settings from "@lucide/svelte/icons/settings";
  import Users from "@lucide/svelte/icons/users";
  import { onMount } from "svelte";
  import { beforeNavigate, preloadData } from "$app/navigation";
  import { page } from "$app/state";
  import { createStart } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { waiting } from "#lib/prove.svelte.ts";
  import Logo from "#lib/ui/Logo.svelte";
  import Prove from "#lib/ui/Prove.svelte";

  let { children, data } = $props();

  const start = createStart(() => ({ query: { refetchOnWindowFocus: "always" } }));
  const me = $derived(start.data?.me);
  // Somebody logged out, or logged in as somebody else, maybe in another tab. Nothing of the last
  // person may stay, also not which page they saw.
  $effect(() => {
    if (start.data && !me) location.assign("/login");
    else if (start.data && me?.id !== data.me.id) location.reload();
  });

  const places = $derived([
    { href: "/", icon: Folder, name: m.my_files(), short: m.files_short() },
    ...(me?.isAdmin ? [{ href: "/admin", icon: Users, name: m.admin(), short: m.admin() }] : []),
    { href: "/settings", icon: Settings, name: m.settings(), short: m.settings() },
  ]);
  const prove = $derived(waiting());
  // The question belongs to the screen that asked it, unless they leave for the SSO to answer it.
  beforeNavigate(({ willUnload }) => willUnload || prove?.(false));
  const wide = $derived(choices.sideBar === "wide");
  // Loads all places while nobody waits for them, so each opens at once.
  onMount(() => places.forEach(({ href }) => void preloadData(href)));
  const isHere = (href: string) =>
    href === "/" ? page.url.pathname === "/" : page.url.pathname.startsWith(href);
</script>

<a
  href="#content"
  class="absolute -top-20 z-10 rounded-control bg-button px-4 py-3 text-button-ink focus:start-4 focus:top-4"
>
  {m.skip_to_content()}
</a>

<!-- Phone: places at the bottom, and below the gesture line only their paper. Tablet: slim side bar.
     Desktop: slim or wide, as chosen. -->
<div
  class="flex min-h-dvh flex-col max-tablet:pb-[calc(3.5rem+1px+var(--safe-bottom))] tablet:flex-row"
>
  <nav
    aria-label={m.places()}
    data-wide={wide}
    class="group z-5 flex border-line bg-paper px-2 text-mute transition-[width] max-tablet:fixed max-tablet:inset-x-0 max-tablet:bottom-[calc(env(safe-area-inset-bottom,0px)-var(--safe-bottom))] max-tablet:border-t max-tablet:pb-(--safe-bottom) tablet:sticky tablet:top-0 tablet:h-dvh tablet:w-26 tablet:flex-col tablet:gap-1 tablet:bg-bar tablet:py-5 tablet:text-bar-ink desktop:data-[wide=true]:w-60 desktop:data-[wide=true]:px-4"
  >
    <div
      class="hidden justify-center pb-5 tablet:flex desktop:group-data-[wide=true]:justify-start desktop:group-data-[wide=true]:ps-2"
    >
      <Logo />
    </div>
    {#each places as { href, icon: Icon, name, short } (href)}
      <a
        {href}
        aria-current={isHere(href) ? "page" : undefined}
        class="group/place flex h-14 flex-1 flex-col items-center justify-center gap-0.5 rounded-control text-small outline-offset-[-3px] aria-[current=page]:font-semibold max-tablet:aria-[current=page]:text-ink tablet:h-15.5 tablet:flex-none tablet:gap-1 tablet:outline-bar-ink tablet:hover:bg-bar-ink/10 tablet:aria-[current=page]:bg-bar-on tablet:aria-[current=page]:text-bar-on-ink tablet:aria-[current=page]:outline-bar-on-ink desktop:group-data-[wide=true]:h-11 desktop:group-data-[wide=true]:flex-row desktop:group-data-[wide=true]:justify-start desktop:group-data-[wide=true]:gap-3 desktop:group-data-[wide=true]:px-3 desktop:group-data-[wide=true]:text-body"
      >
        <span
          class="max-tablet:rounded-full max-tablet:px-4.5 max-tablet:py-1 max-tablet:transition-colors max-tablet:group-aria-[current=page]/place:bg-selected max-tablet:group-aria-[current=page]/place:text-accent"
        >
          <Icon size={21} strokeWidth={1.75} aria-hidden="true" />
        </span>
        <span class="desktop:group-data-[wide=true]:hidden">{short}</span>
        <span class="hidden desktop:group-data-[wide=true]:inline">{name}</span>
      </a>
    {/each}
  </nav>

  <div class="flex min-w-0 flex-1 flex-col">
    <div class="hidden h-19 items-center px-8 desktop:flex">
      <button
        class="grid size-11.5 place-items-center rounded-control bg-soft text-soft-ink hover:bg-selected"
        aria-label={wide ? m.side_bar_slim() : m.side_bar_wide()}
        aria-expanded={wide}
        onclick={() => (choices.sideBar = wide ? "slim" : "wide")}
      >
        <PanelLeft size={20} strokeWidth={1.75} aria-hidden="true" class="rtl:-scale-x-100" />
      </button>
    </div>
    <main id="content" tabindex="-1" class="flex-1 px-4 py-6 outline-none tablet:px-8 desktop:pt-3">
      {@render children()}
    </main>
  </div>
</div>

{#if prove}<Prove done={prove} {...start.data ?? data} />{/if}
