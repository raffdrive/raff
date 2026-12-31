<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { afterNavigate, goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createMyDrives, createMyTags, type Level } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { isBusy, keysOf, type Shortcut, shortcutOf } from "#lib/keys.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { part } from "#lib/part.ts";
  import Button from "#lib/ui/Button.svelte";
  import { type At, copy, type Line, mine, move, remove, setStar, type Source } from "./actions.ts";
  import { dropped } from "./adding.svelte.ts";
  import { clipboard } from "./clipboard.svelte.ts";
  import Details from "./Details.svelte";
  import { type About, entriesFor, may, type Part, type Place, type Question } from "./entries.ts";
  import { type Crumb, crumbOf, sorted } from "./folder.ts";
  import Head from "./Head.svelte";
  import { isZip, kindOf } from "./kinds.ts";
  import { Picked } from "./picked.svelte.ts";
  import PickedBar from "./PickedBar.svelte";
  import Row from "./Row.svelte";
  import Shapes from "./Shapes.svelte";
  import SidePanel from "./SidePanel.svelte";
  import Tile from "./Tile.svelte";
  import { uploads } from "./uploads.svelte.ts";
  import Virtual from "./Virtual.svelte";

  let {
    name,
    items,
    at,
    level,
    source = mine,
    isVisitor = false,
    zip,
    about,
    keepsOrder = false,
    isWhole = true,
    parts,
    coming,
    head,
    empty,
    foot,
  }: {
    /** What this list is, for a screen reader. */
    name: string;
    /** Nothing if it is still on its way. */
    items?: Line[];
    /** The open folder. A search or a list of stars has none, and shows where each file is. */
    at?: At;
    level?: Level;
    source?: Source;
    isVisitor?: boolean;
    /** The list shows what is in this zip. */
    zip?: string;
    about?: About;
    /** The order means something, such as the last ones first. */
    keepsOrder?: boolean;
    /** Nothing more of it is on its way. */
    isWhole?: boolean;
    /** Or a list in parts, for example by why a search found them. */
    parts?: Part[];
    /** The search is still looking for this part of it. */
    coming?: string;
    /** The title, and whatever else stands above the list. */
    head: Snippet<[Place]>;
    /** Instead of a list without lines. */
    empty: Snippet;
    /** Below the list. */
    foot?: Snippet;
  } = $props();

  const first = $derived(
    keepsOrder || !items ? (items ?? []) : sorted(items, choices.sort, choices.down),
  );
  const all = $derived(parts ? parts.flatMap(({ lines }) => lines) : first);
  /** It leads to another list, and nothing opens on top of this one. */
  const isPlace = (item: Line) => item.isFolder || (!zip && isZip(item));
  const files = $derived(all.filter((item) => !isPlace(item)));
  /** In the bin and where it is about the space, a picture says nothing. */
  const hasViews = $derived(about !== "trash" && about !== "storage");
  const view = $derived(hasViews ? choices.view : "list");
  const isList = $derived(view === "list");
  const isTrash = $derived(about === "trash");

  // Showing some files takes a lot of code. It is there before somebody opens the first one.
  const kinds = $derived(new Set(files.map(kindOf)));
  $effect(() => {
    if (kinds.has("pdf") || kinds.has("doc")) void import("./Pdf.svelte");
    if (kinds.has("video") || kinds.has("sound")) void import("./Player.svelte");
  });

  let width = $state(0);
  // On the phone always two beside each other. The name of a folder stands next to its icon, so it
  // needs more room than a file.
  const fits = (tile: number) => Math.max(2, Math.floor((width + 10) / (tile + 10)));

  /** What stands below each other, each with its own kind of lines. */
  const blocks = $derived.by(() => {
    const rows = { isRows: true, across: 1 };
    const looks = {
      all: { ...rows, height: "var(--row)", title: "" },
      folders: {
        ...(isList
          ? { ...rows, height: "var(--row)" }
          : { isRows: false, across: fits(220), height: "3.625rem" }),
        title: m.folders(),
      },
      files: {
        ...(isList
          ? { ...rows, height: "var(--row)" }
          : { isRows: false, across: fits(170), height: "13rem" }),
        title: m.files(),
      },
      inside: { ...rows, height: "var(--row-text)", title: m.inside_files() },
      similar: { ...rows, height: "var(--row-text)", title: m.similar() },
    };
    const own: Part[] = isList
      ? [{ id: "all", lines: first }]
      : [
          { id: "folders", lines: first.filter((item) => item.isFolder) },
          { id: "files", lines: first.filter((item) => !item.isFolder) },
        ];
    let count = 0;
    return (parts ?? own)
      .filter(({ lines }) => lines.length)
      .map((one) => ({
        ...one,
        ...looks[one.id],
        from: (count += one.lines.length) - one.lines.length,
      }));
  });

  // svelte-ignore state_referenced_locally (it asks again each time)
  const picked = new Picked(() => all);
  // Another folder or search begins without a selection. A file that opens on top of it changes nothing.
  const search = $derived([...page.url.searchParams].filter(([key]) => key !== "open").join());
  const list = $derived(at ?? page.url.pathname + search);
  $effect(() => {
    void list;
    picked.clear();
    asked = undefined;
    picked.active = undefined;
  });
  const active = $derived(all.findIndex(({ id }) => id === picked.active));

  const isAny = $derived(picked.items.length > 0);
  /** Pale until they are pasted somewhere else. */
  const cut = $derived(
    new Set(clipboard.now?.isCut ? clipboard.now.items.map(({ id }) => id) : undefined),
  );
  /** Somebody asked for the details of something that is not selected, for example in quick access. */
  let asked = $state.raw<{ id: string; other?: Place }>();
  const askedLine = $derived.by(() => {
    if (!asked || isAny) return undefined;
    const { id, other } = asked;
    return other?.lineOf ? other.lineOf(id) : all.find((item) => item.id === id);
  });
  $effect(() => {
    if (isAny) asked = undefined;
  });

  // One question for the whole list, and not one for every line.
  const tags = createMyTags(() => ({
    query: { enabled: !isVisitor && (all.some((item) => item.tags.length > 0) || !!asked) },
  }));
  const tagsOf = (item: Line) =>
    item.tags.length ? (tags.data?.filter(({ id }) => item.tags.includes(id)) ?? []) : [];

  // The panel makes the list narrower. Whoever opens a file with two clicks does not want to see
  // that, and whoever opens a menu with the right button wants nothing to move below it.
  let hasPanel = $state(false);
  let isByMenu = $state(false);
  const isWanted = $derived((isAny && !isByMenu) || !!askedLine);
  $effect(() => {
    const change = setTimeout(() => (hasPanel = isWanted), isWanted ? 300 : 0);
    return () => clearTimeout(change);
  });
  $effect(() => {
    if (!hasPanel) asks = 0;
  });
  let asks = $state(0);

  let room = $state(0);
  /** As in the class of the panel. */
  const hasRoom = () =>
    room >= 60 * Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  function showDetails(item: Line, other?: Place) {
    // An open file is on top of the list, and with it the panel.
    if (!hasRoom() || opened) return void (question = { what: "details", items: [item], other });
    if (other || isFinger) {
      picked.clear();
      asked = { id: item.id, other };
    } else picked.only(item.id);
    isByMenu = false;
    hasPanel = true;
    asks += 1;
  }
  function closePanel() {
    picked.clear();
    asked = undefined;
    grid?.focus({ preventScroll: true });
  }

  /** Also for what was cut: it stays where it is. */
  function close() {
    if (clipboard.now?.isCut) clipboard.now = undefined;
    typed = "";
    closePanel();
  }

  let question = $state.raw<{ what: Question; items: Line[]; other?: Place }>();
  const opened = $derived(page.url.searchParams.get("open"));
  const place: Place = $derived({
    about,
    at,
    opened: opened ?? at,
    level,
    source,
    isVisitor,
    hrefOf,
    homeOf,
    tagsOf,
    open,
    ask: (what, these, other) => {
      if (what === "details") showDetails(these[0]!, other);
      else question = { what, items: these, other };
    },
  });

  const drives = createMyDrives(() => ({ query: { enabled: !isVisitor } }));
  function homeOf({ folder }: Line): Crumb | undefined {
    if (isVisitor || isTrash) return undefined;
    if (folder) return crumbOf(folder, drives.data);
    // Lines of the open folder do not say where they are. The others are in one that is not shared.
    if (folder === undefined && at) return crumbOf({ id: at, name });
    return { href: "/shared", name: m.shared() };
  }

  /** A file opens on top of this list, which stays as it is. */
  function hrefOf(item: Line) {
    const { id, isFolder } = item;
    if (isPlace(item) && !isVisitor) return `/${isFolder ? "folder" : "zip"}/${id}`;
    const url = new URL(page.url.href);
    url.search = "";
    if (!isPlace(item)) url.search = page.url.search;
    else if (!isFolder) url.searchParams.set("zip", id);
    else if (zip && page.url.searchParams.has("zip")) url.searchParams.set("zip", zip);
    if (isPlace(item) && !isFolder) return url.pathname + url.search + url.hash;
    // What comes after the "#" of a public link is its key, and stays.
    url.searchParams.set(isFolder ? "folder" : "open", id);
    return url.pathname + url.search + url.hash;
  }
  function open(item: Line) {
    // Nobody looks at what is in the bin. But they can take it out.
    if (isTrash) return showMenu(item, document.getElementById(`line-${item.id}`)!);
    void goto(hrefOf(item), isPlace(item) ? {} : { reset: false, state: { isOnTop: true } });
  }
  // After a file is closed, the arrow keys go on where they were.
  let grid = $state<HTMLElement>();
  afterNavigate(({ from, to }) => {
    // A link in the details can lead to the very list they are over.
    if (question?.what === "details") question = undefined;
    const [before, now] = [from, to].map((it) => it?.url.searchParams.has("open"));
    if (before && !now) grid?.focus({ preventScroll: true });
  });

  /** What an action is about: everything selected, if this line is a part of it. */
  const withOthers = (item: Line) => (picked.ids.has(item.id) ? picked.items : [item]);

  function showMenu(item: Line, where: Element | { x: number; y: number }) {
    const these = withOthers(item);
    const title = these.length > 1 ? m.selected({ count: these.length }) : item.name;
    menu.now = { at: where, title, entries: entriesFor(these, place) };
  }

  const lineOf = (event: Event) => {
    const line = (event.target as Element).closest<HTMLElement>("[data-id]");
    return all.find(({ id }) => id === line?.dataset.id);
  };
  const isOn = (event: Event, what: string) => (event.target as Element).closest(`[data-${what}]`);

  // A finger opens with a tap and selects by staying. After that every tap selects.
  let isFinger = false;
  let staying: ReturnType<typeof setTimeout> | undefined;
  let hasStayed = false;
  /** With the second click the panel can be there, and another line under the mouse. */
  let clicked: Line | undefined;

  function onpointerdown(event: PointerEvent) {
    isFinger = event.pointerType === "touch";
    hasStayed = false;
    const item = lineOf(event);
    if (!isFinger || !item || isOn(event, "menu")) return;
    staying = setTimeout(() => {
      hasStayed = true;
      navigator.vibrate?.(10);
      picked.toggle(item.id);
    }, 450);
  }
  const leave = () => clearTimeout(staying);

  function onclick(event: MouseEvent) {
    isByMenu = false;
    const isSecond = event.detail > 1 && !isFinger;
    const item = isSecond ? clicked : lineOf(event);
    clicked = item;
    const button = isOn(event, "menu");
    if (!item) return;
    if (hasStayed) return event.preventDefault();
    if (button) return showMenu(item, button);
    if (isOn(event, "pick") || (isFinger && isAny)) {
      event.preventDefault();
      return event.shiftKey ? picked.until(item.id) : picked.toggle(item.id);
    }
    if (event.shiftKey || event.ctrlKey || event.metaKey) {
      event.preventDefault();
      getSelection()?.removeAllRanges();
      return event.shiftKey ? picked.until(item.id) : picked.toggle(item.id);
    }
    if (isOn(event, "open")) {
      // To a folder the link goes by itself.
      if (isPlace(item)) return;
      event.preventDefault();
      return open(item);
    }
    if (isFinger) return open(item);
    picked.only(item.id);
  }

  /** The middle button opens another tab. On a name that is a link, and the browser does it. */
  function onauxclick(event: MouseEvent) {
    const item = lineOf(event);
    if (event.button !== 1 || !item || isTrash || isOn(event, "open")) return;
    event.preventDefault();
    window.open(hrefOf(item), "_blank", "noopener");
  }

  /** A click on nothing. */
  function unselect({ target }: MouseEvent) {
    if ((target as Element).closest("[data-id], a, button, aside, dialog")) return;
    picked.clear();
    asked = undefined;
  }

  function oncontextmenu(event: MouseEvent) {
    // From the keyboard it is about the line that the keyboard is at.
    const item = lineOf(event) ?? all[active];
    if (!item) return;
    event.preventDefault();
    if (isFinger) return;
    if (!picked.ids.has(item.id)) {
      isByMenu = !hasPanel;
      picked.only(item.id);
    }
    const line = document.getElementById(`line-${item.id}`);
    const isMouse = !!lineOf(event);
    showMenu(item, isMouse || !line ? { x: event.clientX, y: event.clientY } : line);
  }

  function whenNear(box: Element, run: () => void) {
    const watcher = new IntersectionObserver(([it]) => it?.isIntersecting && run(), {
      rootMargin: "1000px",
    });
    watcher.observe(box);
    return () => watcher.disconnect();
  }

  let lists: (ReturnType<typeof Virtual> | undefined)[] = $state([]);
  const blockOf = (index: number) =>
    blocks.findIndex(({ from, lines }) => index < from + lines.length);

  /** One line up or down, also from one block into the next. */
  function step(index: number, down: number): number {
    const number = blockOf(index);
    const block = blocks[number];
    if (!block) return index;
    const { from, lines, across } = block;
    const next = index + down * across;
    const end = from + lines.length - 1;
    if (next >= from && next <= end) return next;
    // The last line can be shorter than the one above.
    const isLast = Math.floor((index - from) / across) === Math.floor((end - from) / across);
    if (down > 0 && !isLast) return end;
    const other = blocks[number + down];
    if (!other) return index;
    const last = other.lines.length - 1;
    const start = down > 0 ? 0 : last - (last % other.across);
    const column = Math.min((index - from) % across, other.across - 1);
    return other.from + Math.min(start + column, last);
  }

  function goTo(index: number, isMore: boolean) {
    const wanted = Math.max(0, Math.min(index, all.length - 1));
    const item = all[wanted];
    if (!item) return;
    if (isMore) picked.until(item.id);
    else picked.only(item.id);
    const isWide = innerWidth >= 600;
    const margin = { top: isWide ? 130 : 70, bottom: isWide ? 60 : 130 };
    const number = blockOf(wanted);
    lists[number]?.show(wanted - blocks[number]!.from, margin);
  }

  // Typing the first letters goes to the file that begins with them.
  let typed = "";
  let typedAt = 0;
  function find(letter: string, now: number) {
    typed = now - typedAt < 800 ? typed + letter : letter;
    typedAt = now;
    const wanted = typed.toLocaleLowerCase();
    const index = all.findIndex((item) => item.name.toLocaleLowerCase().startsWith(wanted));
    if (index >= 0) goTo(index, false);
  }

  /** What the keyboard can do with the selected files. Nothing for what is not possible here. */
  const actions = $derived.by((): Partial<Record<Shortcut, () => void>> => {
    const these = picked.items;
    const ask = (what: Question) => () => place.ask(what, these);
    const mayEdit = !isVisitor && these.every((item) => may(item.level ?? level, "edit"));
    if (isTrash) return isAny && may(level, "manage") ? { remove: ask("end") } : {};
    return {
      ...(isAny && { details: ask("details") }),
      ...(isAny &&
        !isVisitor && {
          copy: () => keep(false),
          tags: ask("tags"),
          star: () => void setStar(these, !these.every(({ isStarred }) => isStarred), at),
        }),
      ...(isAny &&
        mayEdit && {
          cut: () => keep(true),
          move: ask("move"),
          remove: () => void remove(these, at),
          ...(these.length === 1 && { rename: ask("rename") }),
        }),
    };
  });

  /** Set while the computer copies too. */
  let isKeeping = false;
  function keep(isCut: boolean) {
    isKeeping = true;
    setTimeout(() => (isKeeping = false));
    const these = picked.items;
    clipboard.now = { items: these, isCut, at };
    const words = { count: these.length, name: these[0]!.name, keys: keysOf("paste").join("+") };
    tell({ text: isCut ? m.ready_to_move(words) : m.ready_to_paste(words) });
  }

  function onkeep(event: ClipboardEvent) {
    if (isKeeping && clipboard.write(event)) event.preventDefault();
  }

  /** What was copied in Raff, or files from this computer. */
  function onpaste(event: ClipboardEvent) {
    if (isBusy(event) || isVisitor || opened) return;
    const { clipboardData: data } = event;
    const kept = clipboard.read(event);
    if (!data?.files.length && !kept) return;
    if (!at) return tell({ text: m.paste_where() });
    if (!level) return;
    if (!may(level, "edit")) return tell({ text: `${m.view_only()}.` });
    if (data?.files.length) return void uploads.add(at, dropped(data), false);
    if (!kept) return;
    const to = { id: at, name };
    if (!kept.isCut) return void copy(kept.items, to);
    clipboard.now = undefined;
    void move(kept.items, to, kept.at);
  }

  function onkeydown(event: KeyboardEvent) {
    // Links and buttons inside of a line are for the mouse. The list itself has the keyboard.
    const { key, shiftKey, altKey } = event;
    const isCommand = event.ctrlKey || event.metaKey;
    isByMenu = false;
    const now = Math.max(active, 0);
    const item = all[active];
    const side = document.documentElement.dir === "rtl" ? -1 : 1;
    const screen = Math.max(1, Math.floor(innerHeight / (isList ? 60 : 260)));
    const pages = (down: number) =>
      Array.from({ length: screen }).reduce<number>((from) => step(from, down), now);
    const targets: Record<string, () => number> = {
      ArrowDown: () => (active < 0 ? 0 : step(now, 1)),
      ArrowUp: () => step(now, -1),
      Home: () => 0,
      End: () => all.length - 1,
      PageDown: () => pages(1),
      PageUp: () => pages(-1),
      ...(!isList && { ArrowRight: () => now + side, ArrowLeft: () => now - side }),
    };
    const run: Partial<Record<Shortcut, () => void>> = {
      ...actions,
      all: () => picked.all(),
      ...((isAny || asked || clipboard.now?.isCut) && { close }),
      ...(item && { pick: () => picked.toggle(item.id), open: () => open(item) }),
    };
    const what = shortcutOf(event);
    if (what && run[what]) {
      run[what]();
      // Otherwise the computer would not copy the names.
      if (what === "copy" || what === "cut") return;
    }
    // The others are for the whole page.
    else if (what) return;
    else if (!altKey && targets[key]) goTo(targets[key](), shiftKey);
    else if (!altKey && !isCommand && key.length === 1) find(key, event.timeStamp);
    else return;
    event.preventDefault();
  }

  // Lines can be pulled into a folder of this list, or into one of those above it.
  const OURS = "application/x-raff";
  function ondragstart(event: DragEvent) {
    const item = lineOf(event);
    if (!item || !event.dataTransfer || !may(item.level ?? level, "edit") || isVisitor || isTrash)
      return event.preventDefault();
    if (!picked.ids.has(item.id)) picked.only(item.id);
    event.dataTransfer.setData(OURS, "");
    event.dataTransfer.effectAllowed = "move";
    isPulling = true;
  }
  let isPulling = $state(false);
  let over: HTMLElement | undefined;
  const target = (event: DragEvent) => {
    if (!isPulling) return;
    const box = (event.target as Element).closest?.<HTMLElement>("[data-folder]");
    return box && !picked.ids.has(box.dataset.folder!) ? box : undefined;
  };
  function ondragover(event: DragEvent) {
    const box = target(event);
    if (box !== over) {
      over?.removeAttribute("data-over");
      box?.setAttribute("data-over", "");
      over = box;
    }
    if (box) event.preventDefault();
  }
  function ondrop(event: DragEvent) {
    const box = target(event);
    if (!box) return;
    event.preventDefault();
    const to = { id: box.dataset.folder!, name: box.dataset.name! };
    void move(picked.items, to, at);
    picked.clear();
  }
  function ondragend() {
    isPulling = false;
    over?.removeAttribute("data-over");
    over = undefined;
  }

  // Loaded while nobody waits for them, so each is there at once. Without a connection too.
  onMount(() => {
    if (!isVisitor) for (const load of Object.values(loadQuestion)) void load();
  });
  const loadQuestion = {
    rename: () => import("./Rename.svelte"),
    move: () => import("./Move.svelte"),
    copy: () => import("./CopyTo.svelte"),
    share: () => import("./Share.svelte"),
    tags: () => import("./Tags.svelte"),
    versions: () => import("./Versions.svelte"),
    details: () => import("./DetailsDialog.svelte"),
    end: () => import("./DeleteForever.svelte"),
  };
  const bring = (what: keyof typeof loadQuestion) =>
    part(async () => loadQuestion[what]()).catch((error: Error) => {
      question = undefined;
      tell({ error });
      return new Promise<never>(() => undefined);
    });
</script>

<svelte:document
  {ondragover}
  {ondrop}
  {ondragend}
  {onpaste}
  oncopy={onkeep}
  oncut={onkeep}
  onclick={unselect}
/>

{#snippet line(item: Line, index: number, isRow: boolean)}
  {const isPicked = $derived(picked.ids.has(item.id))}
  <div
    role="row"
    tabindex="-1"
    id="line-{item.id}"
    aria-rowindex={index + 1}
    aria-selected={isPicked}
    data-id={item.id}
    data-folder={item.isFolder ? item.id : undefined}
    data-name={item.name}
    data-active={picked.active === item.id || undefined}
    data-cut={cut.has(item.id) || undefined}
    draggable={!isVisitor && !isTrash}
    class={[
      "group/line flex min-w-0 items-center outline-offset-[-3px] outline-accent select-none hover:bg-panel aria-selected:bg-selected data-cut:opacity-50 data-over:bg-selected data-over:outline-3 group-focus-visible/list:data-active:outline-3",
      isRow
        ? "relative -mx-3 gap-3.5 rounded-control ps-3 after:absolute after:start-14.5 after:end-3 after:bottom-0 after:h-px after:bg-line aria-selected:after:hidden max-tablet:after:start-17"
        : item.isFolder
          ? "mb-2.5 rounded-card border border-line"
          : "mb-2 rounded-panel",
    ]}
  >
    {#if isRow}
      <Row {item} {isPicked} {place} />
    {:else}
      <Tile {item} {isPicked} {place} />
    {/if}
  </div>
{/snippet}

<!-- The panel comes with a selection or by its name, and only if the list keeps enough room.
     On a phone it never does, and there the bar for what is selected belongs to the whole screen. -->
<div bind:clientWidth={room} class="tablet:@container/files">
  <div class="flex items-start gap-7">
    <div bind:clientWidth={width} class="min-w-0 flex-1 tablet:@container">
      {@render head(place)}
      {#if !items}
        <Shapes {view} />
      {:else if !all.length && !coming}
        {@render empty()}
      {:else}
        <Head {keepsOrder} {view} {hasViews} {place}>
          {#if isAny}<PickedBar {picked} {place} />{/if}
        </Head>
      {/if}
      {#if items && all.length}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (the whole list is one stop for the keyboard) -->
        <div
          bind:this={grid}
          role="grid"
          tabindex="0"
          aria-label={name}
          aria-multiselectable="true"
          aria-rowcount={all.length}
          aria-activedescendant={picked.active ? `line-${picked.active}` : undefined}
          class="group/list scroll-my-[100dvh] outline-none"
          onfocus={() => active < 0 && (picked.active = all[0]?.id)}
          {onclick}
          {onauxclick}
          onmousedown={(event) => event.button === 1 && event.preventDefault() /* or it scrolls */}
          ondblclick={(event) => {
            if (clicked && !isOn(event, "menu") && !isOn(event, "pick")) open(clicked);
          }}
          {onkeydown}
          {oncontextmenu}
          {onpointerdown}
          onpointerup={leave}
          onpointercancel={leave}
          onpointermove={(event) =>
            Math.abs(event.movementX) + Math.abs(event.movementY) > 6 && leave()
          }
          {ondragstart}
        >
          {#each
            blocks as { id, lines, from, isRows, across, height, title, isOld, more }, number (id)
          }
            {#if title}
              <div class="mb-1 font-medium text-mute not-first:mt-4" aria-hidden="true">
                {title}
              </div>
            {/if}
            <div
              role={title ? "rowgroup" : "presentation"}
              aria-label={title || undefined}
              aria-busy={isOld || undefined}
              class={[
                "aria-busy:opacity-50 aria-busy:transition-opacity aria-busy:delay-150",
                !isRows && (id === "folders" ? "-me-2.5 pt-1 [&_[role=row]]:me-2.5" : "-mx-2"),
              ]}
            >
              <Virtual
                bind:this={lists[number]}
                items={lines}
                columns={across}
                {height}
                stays={active - from}
              >
                {#snippet children(item, index)}
                  {@render line(item, from + index, isRows)}
                {/snippet}
              </Virtual>
            </div>
            {#if more}
              <div
                class="-ms-3"
                {@attach (box) => {
                  // At the very end nobody has to press it.
                  if (number === blocks.length - 1 && more.isEndless)
                    return whenNear(box, more.run);
                }}
              >
                <Button look="plain" onclick={more.run}>{more.text}</Button>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
      {#if items && coming}
        <!-- Another part has a skeleton of its own, and the one from before does not move. -->
        {#key coming}
          <div class={all.length ? "mt-4" : undefined}><Shapes title={coming} /></div>
        {/key}
      {/if}
      {@render foot?.()}
    </div>

    {#if hasPanel && (isAny || askedLine)}
      <SidePanel
        {asks}
        onclose={closePanel}
        class="sticky top-[calc(var(--bar)+0.75rem)] hidden h-[calc(100dvh-var(--bar)-1.75rem)] rounded-panel bg-panel @min-[60rem]/files:block"
      >
        {#if picked.items.length > 1 || isTrash}
          <PickedBar {picked} {place} isPanel />
        {:else}
          <Details
            item={picked.items[0] ?? askedLine!}
            place={(!isAny && asked?.other) || place}
            onclose={closePanel}
          />
        {/if}
      </SidePanel>
    {/if}
  </div>
</div>

{#if opened}
  {#await import("./Viewer.svelte") then { default: Viewer }}
    <Viewer id={opened} {files} {isWhole} {place} />
  {/await}
{/if}
{#if question}
  {#key question}
    {const { what, items, other } = $derived(question)}
    {#await bring(what) then { default: Question }}
      <Question {items} place={other ?? place} onclose={() => (question = undefined)} />
    {/await}
  {/key}
{/if}
