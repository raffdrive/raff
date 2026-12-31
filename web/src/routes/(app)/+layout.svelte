<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import Clock from "@lucide/svelte/icons/clock";
  import CloudOff from "@lucide/svelte/icons/cloud-off";
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import Folder from "@lucide/svelte/icons/folder";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import Link from "@lucide/svelte/icons/link";
  import PanelLeft from "@lucide/svelte/icons/panel-left";
  import Plus from "@lucide/svelte/icons/plus";
  import Settings from "@lucide/svelte/icons/settings";
  import ShieldUser from "@lucide/svelte/icons/shield-user";
  import Star from "@lucide/svelte/icons/star";
  import Tag from "@lucide/svelte/icons/tag";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Upload from "@lucide/svelte/icons/upload";
  import Users from "@lucide/svelte/icons/users";
  import { onMount } from "svelte";
  import { beforeNavigate, preloadCode, preloadData } from "$app/navigation";
  import { page } from "$app/state";
  import Bell from "#lib/Bell.svelte";
  import { createMyDrives, createStart } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { adding, newFolder, uploadEntries } from "#lib/files/adding.svelte.ts";
  import DropZone from "#lib/files/DropZone.svelte";
  import { may } from "#lib/files/entries.ts";
  import { insideOf } from "#lib/files/zip.ts";
  import { folderOf, nameOfTop } from "#lib/files/folder.ts";
  import { followChanges, live } from "#lib/files/live.svelte.ts";
  import NewFolder from "#lib/files/NewFolder.svelte";
  import SearchField from "#lib/files/SearchField.svelte";
  import UploadLine from "#lib/files/UploadLine.svelte";
  import { help } from "#lib/help.svelte.ts";
  import { isBusy, shortcutOf } from "#lib/keys.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { followPresses, lookAtPush } from "#lib/push.svelte.ts";
  import { waiting } from "#lib/prove.svelte.ts";
  import { usedOf } from "#lib/size.ts";
  import Badge from "#lib/ui/Badge.svelte";
  import Button from "#lib/ui/Button.svelte";
  import Logo from "#lib/ui/Logo.svelte";
  import Menu from "#lib/ui/Menu.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import Prove from "#lib/ui/Prove.svelte";
  import Shortcuts from "#lib/ui/Shortcuts.svelte";

  let { children, data } = $props();

  const start = createStart(() => ({ query: { refetchOnWindowFocus: "always" } }));
  const me = $derived(start.data?.me);
  // Somebody logged out, or logged in as somebody else, maybe in another tab. Nothing of the last
  // person may stay, also not which page they saw.
  $effect(() => {
    if (start.data && !me) location.assign("/login");
    else if (start.data && me?.id !== data.me.id) location.reload();
  });
  // The start page asks for this folder before the app is there, see first.js.
  $effect(() => localStorage.setItem("home", data.me.folder));
  followChanges();

  const drives = createMyDrives();
  const mine = $derived(drives.data?.find(({ isMine }) => isMine));

  const places = $derived([
    { href: "/", icon: Folder, name: m.my_files(), short: m.files_short() },
    { href: "/shared", icon: Users, name: m.shared(), short: m.shared_short() },
    { href: "/recent", icon: Clock, name: m.recent(), short: m.recent() },
    { href: "/starred", icon: Star, name: m.starred(), short: m.starred() },
    { href: "/tags", icon: Tag, name: m.tags(), short: m.tags() },
    { href: "/links", icon: Link, name: m.links(), short: m.links_short() },
    { href: "/trash", icon: Trash, name: m.trash(), short: m.trash_short() },
    ...((me ?? data.me).isAdmin
      ? [{ href: "/admin", icon: ShieldUser, name: m.admin(), short: m.admin() }]
      : []),
  ]);
  /** The phone has room for three. The others are behind "More". */
  const ON_PHONE = 3;

  // Which folder is open, and may this person put something into it? Elsewhere there is no upload:
  // nobody would see where it went.
  const folder = createQuery(() => ({
    ...folderOf(page.data.folder ?? data.me.folder),
    enabled: !!page.data.folder,
  }));
  // A zip belongs to the place of the folder it is in. The page itself asks the same.
  const zip = createQuery(() => ({
    ...insideOf(page.params.id ?? "", page.url.searchParams.get("folder") ?? ""),
    enabled: page.url.pathname.startsWith("/zip/"),
  }));
  const target = $derived(page.data.folder ?? data.me.folder);
  const mayAdd = $derived(!page.data.folder || !folder.data || may(folder.data.level, "edit"));
  const nameOfTarget = $derived.by(() => {
    const [top, ...way] = page.data.folder ? (folder.data?.way ?? []) : [];
    return way.at(-1)?.name || top?.name || nameOfTop(target, drives.data);
  });

  const path = $derived(page.url.pathname);
  /** From an open folder, the search begins in it. */
  const searched = $derived(
    path.startsWith("/folder/") && target !== data.me.folder && nameOfTarget
      ? { id: target, name: nameOfTarget }
      : undefined,
  );
  const isFolder = $derived(path === "/" || path.startsWith("/folder/"));
  const here = $derived.by(() => {
    const isZip = path.startsWith("/zip/");
    if (!isZip && !path.startsWith("/folder/")) {
      return places.find(({ href }) => isHere(href))?.href;
    }
    const top = (isZip ? zip.data : folder.data)?.way[0]?.id;
    return !top || top === data.me.folder ? "/" : "/shared";
  });
  const isHere = (href: string) => (href === "/" ? path === "/" : path.startsWith(href));

  const prove = $derived(waiting());
  // The question belongs to the screen that asked it, unless they leave for the SSO to answer it.
  beforeNavigate(({ willUnload }) => willUnload || prove?.(false));
  const wide = $derived(choices.sideBar === "wide");
  // Loads all places while nobody waits for them, so each opens at once. The viewer too.
  onMount(followPresses);
  onMount(() => {
    for (const { href } of places) void preloadData(href);
    void preloadData("/settings");
    void preloadData("/notifications");
    void lookAtPush(data.me.id);
    void preloadCode("/(app)/folder/[id]");
    void import("#lib/files/Viewer.svelte");
  });

  function onkeydown(event: KeyboardEvent) {
    if (isBusy(event)) return;
    const [files] = uploadEntries(target);
    const run = {
      search: () => document.querySelector<HTMLInputElement>("[role=search] input")?.focus(),
      help: () => (help.isOpen = true),
      ...(isFolder &&
        mayAdd && { newFolder: () => (adding.folderIn = target), upload: files?.run }),
    }[shortcutOf(event) as "help"];
    if (!run) return;
    event.preventDefault();
    run();
  }

  function showMore({ currentTarget: at }: { currentTarget: Element }) {
    const storage = { icon: HardDrive, text: m.storage(), href: "/storage" };
    const settings = { icon: Settings, text: m.settings(), href: "/settings" };
    const others = places.slice(ON_PHONE);
    const entries = [
      ...others.map(({ icon, name: text, href }) => ({ icon, text, href })),
      storage,
      settings,
    ];
    menu.now = { at, title: m.more_places(), entries: [entries] };
  }
  function showAdd({ currentTarget: at }: { currentTarget: Element }) {
    menu.now = {
      at,
      title: m.add_menu(),
      entries: [[newFolder(target), ...uploadEntries(target)]],
    };
  }
  function showUpload({ currentTarget: at }: { currentTarget: Element }) {
    menu.now = { at, title: m.upload(), entries: [uploadEntries(target)] };
  }
</script>

<svelte:window {onkeydown} />
<a
  href="#content"
  class="absolute -top-20 z-10 rounded-control bg-button px-4 py-3 text-button-ink focus:start-4 focus:top-4"
>
  {m.skip_to_content()}
</a>

{#snippet mark(Icon: typeof Folder)}
  <span
    class="max-tablet:rounded-full max-tablet:px-4.5 max-tablet:py-1 max-tablet:transition-colors max-tablet:group-aria-[current=page]/place:bg-selected max-tablet:group-aria-[current=page]/place:text-accent"
  >
    <Icon size={21} strokeWidth={1.75} aria-hidden="true" />
  </span>
{/snippet}

<!-- Phone: places at the bottom, and below the gesture line only their paper. Tablet: slim side bar.
     Desktop: slim or wide, as chosen. -->
<div class="flex min-h-dvh flex-col max-tablet:pb-(--places) tablet:flex-row">
  <nav
    aria-label={m.places()}
    data-wide={wide}
    class="group z-6 flex border-line bg-paper px-2 text-mute transition-[width] max-tablet:fixed max-tablet:inset-x-0 max-tablet:bottom-[calc(env(safe-area-inset-bottom,0px)-var(--safe-bottom))] max-tablet:border-t max-tablet:pb-(--safe-bottom) tablet:sticky tablet:top-0 tablet:h-dvh tablet:w-26 tablet:shrink-0 tablet:flex-col tablet:gap-1 tablet:overflow-y-auto tablet:bg-bar tablet:py-5 tablet:text-bar-ink tablet:[scrollbar-width:none] desktop:data-[wide=true]:w-60 desktop:data-[wide=true]:px-4"
  >
    <div
      class="hidden justify-center pb-5 tablet:flex desktop:group-data-[wide=true]:justify-start desktop:group-data-[wide=true]:ps-2"
    >
      <Logo />
    </div>
    {#each places as { href, icon, name, short }, index (href)}
      <a
        {href}
        aria-current={here === href ? "page" : undefined}
        class={["place group/place", index >= ON_PHONE && "max-tablet:hidden"]}
      >
        {@render mark(icon)}
        <span class="desktop:group-data-[wide=true]:hidden">{short}</span>
        <span class="hidden truncate desktop:group-data-[wide=true]:inline">{name}</span>
      </a>
    {/each}
    <!-- The wide side bar shows below how much is used. -->
    <a
      href="/storage"
      aria-current={isHere("/storage") ? "page" : undefined}
      class="place group/place max-tablet:hidden desktop:group-data-[wide=true]:hidden"
    >
      {@render mark(HardDrive)}
      {m.storage()}
    </a>
    <button
      type="button"
      aria-haspopup="menu"
      aria-current={
        places.findIndex(({ href }) => href === here) >= ON_PHONE ||
        isHere("/settings") ||
        isHere("/storage")
          ? "page"
          : undefined
      }
      onclick={showMore}
      class="place group/place tablet:hidden"
    >
      {@render mark(Ellipsis)}
      {m.more_places()}
    </button>

    <!-- Always there, also if a low screen has no room for all places. -->
    <div class="sticky bottom-0 mt-auto -mb-5 hidden bg-bar pt-4 pb-5 tablet:block">
      {#if mine}
        <a
          href="/storage"
          aria-current={isHere("/storage") ? "page" : undefined}
          class="mb-1 hidden rounded-control px-3 py-3 text-small outline-offset-[-3px] outline-bar-ink hover:bg-bar-ink/10 aria-[current=page]:font-semibold desktop:group-data-[wide=true]:block"
        >
          {#if mine.limitBytes}
            <div class="mb-2 h-1.5 overflow-hidden rounded-full bg-bar-ink/25">
              <div
                class="h-full bg-gold"
                style:width="{Math.min((mine.usedBytes / mine.limitBytes) * 100, 100)}%"
              ></div>
            </div>
          {/if}
          {usedOf(mine)}
        </a>
      {/if}
      <a
        href="/settings"
        aria-label={m.settings()}
        title={m.settings()}
        aria-current={isHere("/settings") ? "page" : undefined}
        class="flex min-h-14 items-center justify-center gap-3 rounded-control outline-offset-[-3px] outline-bar-ink hover:bg-bar-ink/10 aria-[current=page]:bg-bar-on aria-[current=page]:text-bar-on-ink aria-[current=page]:outline-bar-on-ink desktop:group-data-[wide=true]:justify-start desktop:group-data-[wide=true]:px-3"
      >
        <Badge name={(me ?? data.me).name} />
        <span class="hidden min-w-0 truncate font-medium desktop:group-data-[wide=true]:block">
          <bdi>{(me ?? data.me).name}</bdi>
        </span>
      </a>
    </div>
  </nav>

  <div class="flex min-w-0 flex-1 flex-col">
    <header class="sticky top-0 z-5 hidden h-(--bar) items-center gap-2 bg-paper px-8 tablet:flex">
      <button
        class="hidden tap place-items-center rounded-control bg-soft text-soft-ink hover:bg-selected desktop:grid"
        aria-label={wide ? m.side_bar_slim() : m.side_bar_wide()}
        title={wide ? m.side_bar_slim() : m.side_bar_wide()}
        aria-expanded={wide}
        onclick={() => (choices.sideBar = wide ? "slim" : "wide")}
      >
        <PanelLeft size={20} strokeWidth={1.75} aria-hidden="true" class="rtl:-scale-x-100" />
      </button>
      <div class="flex max-w-125 flex-1"><SearchField folder={searched} /></div>
      <span class="ms-auto"></span>
      {#if isFolder}
        <div class="flex shrink-0 gap-2" title={mayAdd ? undefined : m.view_only()}>
          <Button
            disabled={!mayAdd}
            aria-label={m.new_folder()}
            onclick={() => (adding.folderIn = target)}
          >
            <FolderPlus size={19} strokeWidth={1.75} aria-hidden="true" />
            <span class="max-desktop:hidden">{m.new_folder()}</span>
          </Button>
          <Button look="main" disabled={!mayAdd} aria-haspopup="menu" onclick={showUpload}>
            <Upload size={19} strokeWidth={1.75} aria-hidden="true" />
            {m.upload()}
          </Button>
        </div>
      {/if}
      <Bell />
    </header>
    <main
      id="content"
      tabindex="-1"
      class={[
        "flex-1 px-4 py-6 outline-none tablet:px-8 tablet:pt-3",
        isFolder && "max-tablet:pb-24", // so the last line is not below the add button
      ]}
    >
      {@render children()}
      {#if menu.now}
        {#key menu.now}<Menu {...menu.now} />{/key}
      {/if}
    </main>

    <!-- What stays at the bottom while the page scrolls. -->
    <div class="sticky bottom-(--places) z-5">
      <div class="absolute inset-x-0 bottom-full">
        <div class="relative">
          <Notice />
          {#if live.isOffline}
            <p
              role="status"
              class="absolute inset-x-4 bottom-4 mx-auto flex w-fit max-tablet:bottom-22 items-center gap-2.5 rounded-control bg-ink px-4 py-3 text-paper shadow-float transition-opacity starting:opacity-0"
            >
              <CloudOff size={19} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
              {m.offline()}
            </p>
          {/if}
          {#if isFolder && mayAdd}
            <button
              type="button"
              aria-label={m.add_menu()}
              aria-haspopup="menu"
              onclick={showAdd}
              class="absolute end-4 bottom-4 grid size-[60px] place-items-center rounded-add bg-gold text-gold-ink shadow-float outline-ink tablet:hidden"
            >
              <Plus size={26} strokeWidth={2} aria-hidden="true" />
            </button>
          {/if}
        </div>
      </div>
      <UploadLine folder={isFolder ? target : undefined} />
    </div>
  </div>
</div>

<DropZone folder={isFolder && mayAdd ? target : undefined} name={nameOfTarget} />
{#if adding.folderIn}
  <NewFolder at={adding.folderIn} onclose={() => (adding.folderIn = undefined)} />
{/if}
{#if help.isOpen}<Shortcuts onclose={() => (help.isOpen = false)} />{/if}
{#if prove}<Prove done={prove} {...start.data ?? data} />{/if}
