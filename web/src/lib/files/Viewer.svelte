<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import CodeXml from "@lucide/svelte/icons/code-xml";
  import CropIcon from "@lucide/svelte/icons/crop";
  import Download from "@lucide/svelte/icons/download";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import LetterText from "@lucide/svelte/icons/letter-text";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Search from "@lucide/svelte/icons/search";
  import ShieldQuestion from "@lucide/svelte/icons/shield-question-mark";
  import X from "@lucide/svelte/icons/x";
  import ZoomIn from "@lucide/svelte/icons/zoom-in";
  import ZoomOut from "@lucide/svelte/icons/zoom-out";
  import { untrack } from "svelte";
  import { MediaQuery } from "svelte/reactivity";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { getAboutPhotoQueryOptions, getRecentQueryKey, opened } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { line, m } from "#lib/texts.ts";
  import { part } from "#lib/part.ts";
  import Button from "#lib/ui/Button.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { size } from "#lib/size.ts";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { download, type Line, mine } from "./actions.ts";
  import Coming from "./Coming.svelte";
  import Details from "./Details.svelte";
  import { entriesFor, may, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import FirstPage from "./FirstPage.svelte";
  import type { Moment } from "./film.ts";
  import { isCode, isEditable, isMarkdown, isShown, isSlides, kindOf } from "./kinds.ts";
  import Photo from "./Photo.svelte";
  import Picture from "./Picture.svelte";
  import { largeOf, smallOf } from "./pictures.ts";
  import SidePanel from "./SidePanel.svelte";
  import { MOST } from "./text.ts";
  import TableFile from "./TableFile.svelte";
  import TextFile from "./TextFile.svelte";
  import { Reading } from "./reading.svelte.ts";
  import { Zoom } from "./zoom.svelte.ts";

  let {
    id,
    files: list,
    isWhole,
    place,
  }: { id: string; files: Line[]; isWhole: boolean; place: Place } = $props();

  // Opening a file moves it to the front of "Recent". The way through them stays as it was.
  const order = new Set<string>();
  const files = $derived.by(() => {
    const now = new Map(list.map((file) => [file.id, file]));
    for (const each of now.keys()) order.add(each);
    return [...order].flatMap((each) => now.get(each) ?? []);
  });
  /** What somebody changes right now. */
  let editing = $state<string>();
  const isEditing = $derived(editing === id);
  const index = $derived(files.findIndex((file) => file.id === id));
  /** Whoever writes keeps their text, also when somebody else just deleted the file. */
  let last = $state.raw<Line>();
  const isKept = $derived(isEditing && !!last && kindOf(last) === "text");
  const item = $derived(files[index] ?? (isKept ? last : undefined));
  const src = $derived(place.source.file(id, item?.version));
  const kind = $derived(item && kindOf(item));
  const isFilm = $derived(kind === "video" || kind === "sound");
  /** Why it cannot be shown, in the words of the server if it has some. */
  let problem = $state.raw<{ id: string; text: string; isFile?: boolean }>();
  const now = $derived(problem?.id === id ? problem : undefined);
  const isBlocked = $derived(!!now || item?.scan === "infected");
  const mayDownload = $derived(item?.scan !== "infected" && (!now || now.isFile));

  /** Tables and code go from edge to edge, so nothing may lie on them. */
  const isFull = $derived(
    !!item &&
      !isBlocked &&
      (kind === "sheet" ? isShown(item, place.source) : kind === "text" && isCode(item)),
  );
  const reason = $derived(
    item && place.source.isInside && isShown(item, mine) ? m.zip_no_preview() : m.no_preview(),
  );

  function hrefOf(file?: Line) {
    const url = new URL(page.url.href);
    if (file) url.searchParams.set("open", file.id);
    else url.searchParams.delete("open");
    return url;
  }
  const goBy = (steps: number) => {
    const next = files[index + steps];
    if (next) void goto(hrefOf(next), { replace: true, reset: false, state: page.state });
  };
  // "Back" closes it too, so the way back never leads through ten files.
  function close() {
    if (page.state.isOnTop) history.back();
    else void goto(hrefOf(), { replace: true, reset: false });
  }

  // It was just deleted or moved. Then the next one comes, like in every photo app.
  let before = 0;
  $effect(() => {
    if (index >= 0) {
      before = index;
      last = files[index];
    } else if (isKept) {
      return; // until they are done with it
    } else if (shown) {
      if (isEditing) tell({ text: m.file_gone() });
      editing = undefined;
      const next = files[before] ?? files[before - 1];
      if (next) void goto(hrefOf(next), { replace: true, reset: false, state: page.state });
      else close();
    }
    shown = index >= 0;
  });
  let shown = false;

  // For the list of what was opened last. Nothing depends on it, so it may fail in silence.
  const recent = () => client.invalidateQueries({ queryKey: getRecentQueryKey() });
  // It changes "Recent", and with that this item. Only another file may count as opened again.
  const seen = $derived(item && !place.isVisitor ? id : undefined);
  $effect(() => {
    if (seen) void opened(seen).then(recent, () => undefined);
  });

  // The details of a photo too, so they do not jump from one to the next.
  $effect(() => {
    if (!hasDetails || place.isVisitor) return;
    for (const next of [files[index + 1], files[index - 1]]) {
      if (next && kindOf(next) === "picture") {
        void client.prefetchQuery({ ...getAboutPhotoQueryOptions(next.id), staleTime: 60_000 });
      }
    }
  });

  // The pictures before and after this one are there before somebody asks for them.
  $effect(() => {
    for (const next of [files[index + 1], files[index - 1]]) {
      const large = next && (next.hasLarge || next.bytes < 10e6) && largeOf(next, place.source);
      if (large) new Image().src = large;
    }
  });

  const zoom = new Zoom();
  const isKnown = $derived(!!item);
  const reading = $derived.by(() => {
    void [id, isKnown];
    return new Reading(
      untrack(() => item),
      () => isEditing,
    );
  });
  const where = $derived(
    reading.page && item && (isSlides(item) ? m.slide_of(reading.page) : m.pdf_page(reading.page)),
  );
  /** Markdown is shown as it is meant, until somebody wants to see how it is written. */
  let isFormatted = $state(true);
  const mayEdit = $derived(
    !!item &&
      !isBlocked &&
      !place.isVisitor &&
      (isEditable(item) || (kind === "text" && item.bytes <= MOST)) &&
      may(item.level ?? place.level, "edit"),
  );
  const editor = () =>
    kind === "text" ? import("./EditText.svelte") : import("./EditPhoto.svelte");
  /** Only a text asks before it goes away. */
  let changing = $state<object>();
  $effect(() => {
    if (mayEdit) editor().catch(() => undefined);
  });
  function endEdit(became?: string) {
    editing = problem = undefined; // maybe it arrived meanwhile
    const next = became !== id && files.find((file) => file.id === became);
    if (next) void goto(hrefOf(next), { replace: true, reset: false, state: page.state });
    dialog.focus();
  }

  /** Where somebody was in a film that failed. "Try again" goes on from there. */
  let stopped = $state.raw<Moment & { id: string }>();
  async function fail(why?: string, isBusy = false, moment?: Moment) {
    const failed = id;
    if (moment) stopped = { ...moment, id };
    if (why || isBusy) {
      return void (problem = { id: failed, text: why || m.problem_server(), isFile: !isBusy });
    }
    const answer = await fetch(src, { headers: { range: "bytes=0-0" } }).catch(() => undefined);
    if (answer?.ok) return void (problem = { id: failed, text: m.preview_broken(), isFile: true });
    const said = await answer?.json().catch(() => undefined);
    const text = answer ? (said?.message ?? m.problem_server()) : m.problem_no_answer();
    problem = { id: failed, text };
  }

  /** A part of Raff itself may not arrive either. */
  const bring = <T>(load: () => Promise<T>) =>
    part(load).catch(() => {
      editing = undefined;
      void fail(m.problem_no_answer(), true);
      return new Promise<never>(() => undefined);
    });

  function tryAgain() {
    problem = undefined;
    dialog.focus(); // the button is gone
  }

  let dialog: HTMLDialogElement;
  const across = ["ArrowLeft", "ArrowRight"];
  const down = ["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"];
  /** Is it bigger than the screen? Then the keys move it, wherever the keyboard was. */
  function scrolls(key: string, target: Element) {
    const box = dialog.querySelector<HTMLElement>("[data-scrolls]");
    if (!box) return false;
    const isBigger =
      (across.includes(key) && box.scrollWidth > box.clientWidth) ||
      ((down.includes(key) || (key === " " && !target.closest("button"))) &&
        box.scrollHeight > box.clientHeight);
    if (isBigger && !box.contains(target)) box.focus({ preventScroll: true, focusVisible: false });
    return isBigger;
  }
  function onkeydown(event: KeyboardEvent) {
    if (isEditing) return;
    const target = event.target as Element;
    // Nothing has the keyboard any more when a page of a PDF is drawn again.
    if (target !== document.body && !dialog.contains(target)) return;
    // Whoever has the keyboard may use these for something else.
    if (event.defaultPrevented || target.closest("input, [role=menu], [role=slider]")) return;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (down.includes(event.key) && target.closest("aside")) return;
    if (scrolls(event.key, target)) return;
    const forward = document.documentElement.dir === "rtl" ? "ArrowLeft" : "ArrowRight";
    const back = forward === "ArrowLeft" ? "ArrowRight" : "ArrowLeft";
    if (event.key === forward) goBy(1);
    else if (event.key === back) goBy(-1);
    else if (event.key === "+" || event.key === "=") zoom.in();
    else if (event.key === "-") zoom.out();
    else if (event.key === "0") zoom.fit();
  }

  let touch: { x: number; y: number } | undefined;
  const fingers = ({ touches }: TouchEvent) => touches.length;
  function ontouchstart(event: TouchEvent) {
    const [finger] = event.touches;
    // Two fingers make it bigger, and then one finger moves the picture.
    const isOne = fingers(event) === 1 && (visualViewport?.scale ?? 1) < 1.05 && zoom.now === 1;
    // In a film, a finger also pulls the time.
    const isBusy =
      document.fullscreenElement || (event.target as Element).closest("media-time-slider");
    touch = isOne && finger && !isBusy ? { x: finger.clientX, y: finger.clientY } : undefined;
  }
  function ontouchend(event: TouchEvent) {
    const [finger] = event.changedTouches;
    if (!touch || !finger) return;
    const [x, y] = [finger.clientX - touch.x, Math.abs(finger.clientY - touch.y)];
    const side = document.documentElement.dir === "rtl" ? 1 : -1;
    if (Math.abs(x) > 60 && y < 50) goBy(Math.sign(x) * side);
  }

  const showMenu = ({ currentTarget: at }: { currentTarget: Element }) => {
    if (item) menu.now = { at, title: item.name, entries: entriesFor([item], here) };
  };

  /** The details stay beside the file, also while somebody goes to the next one. */
  let hasDetails = $state(false);
  let asks = $state(0);
  const isWide = new MediaQuery("min-width: 1100px");
  const here: Place = $derived({
    ...place,
    ask: (what, items, other) => {
      if (what !== "details" || !isWide.current) return place.ask(what, items, other);
      hasDetails = true;
      asks += 1;
    },
  });
  function hideDetails() {
    hasDetails = false;
    asks = 0;
    dialog.focus();
  }
  function open(box: HTMLDialogElement) {
    dialog = box;
    dialog.showModal();
    dialog.focus(); // so the arrow keys work at once, and no button looks pressed
  }
</script>

{#snippet arrow(steps: number, Icon: typeof X, label: string, side: string)}
  <button
    type="button"
    aria-label={label}
    onclick={() => goBy(steps)}
    class={[
      "absolute top-1/2 z-1 grid size-12 -translate-y-1/2 place-items-center rounded-control border border-line bg-paper text-ink shadow-float transition-opacity hover:bg-soft max-tablet:hidden rtl:-scale-x-100",
      // Nothing is on top of a film while somebody only watches it.
      "group-has-[media-controls-content:not([data-visible])]/stage:not-focus-visible:not-hover:opacity-0",
      side,
    ]}
  >
    <Icon size={22} strokeWidth={1.75} aria-hidden="true" />
  </button>
{/snippet}

<svelte:window {onkeydown} />

{#snippet cover()}
  {#if item}
    <Picture
      {item}
      source={place.source}
      icon="w-20"
      class="aspect-square w-[clamp(4rem,100dvh-17rem,15rem)] rounded-card object-cover"
    />
  {/if}
{/snippet}

{#snippet step(steps: number, icon: typeof X, label: string)}
  <IconButton
    {icon}
    size={21}
    {label}
    disabled={!files[index + steps]}
    class="hover:bg-soft"
    onclick={() => goBy(steps)}
  />
{/snippet}

{#snippet tool(icon: typeof X, label: string, onclick: () => void)}
  <IconButton {icon} size={20} {label} class="hover:bg-soft" {onclick} />
{/snippet}

<dialog
  {@attach open}
  aria-label={item?.name}
  oncancel={(event) => {
    event.preventDefault();
    if (!isEditing) close();
    else if (changing && "leave" in changing) (changing.leave as () => void)();
    else endEdit();
  }}
  tabindex="-1"
  class="m-0 flex h-dvh max-h-none w-screen max-w-none flex-col bg-panel text-ink transition-opacity starting:opacity-0"
>
  {#if isEditing && item}
    {#await bring(editor) then { default: Edit }}
      <Edit bind:this={changing} {item} source={place.source} onclose={endEdit} />
    {/await}
  {/if}
  <div
    inert={isEditing}
    class="flex min-h-[calc(3.5rem+var(--safe-top))] flex-wrap items-center gap-x-1 bg-paper px-2 pt-(--safe-top) tablet:min-h-19 tablet:px-4"
  >
    <IconButton icon={X} size={21} label={m.close()} class="hover:bg-soft" onclick={close} />
    {#if item}
      <span class="w-7 shrink-0"><FileIcon {...item} /></span>
      <div class="ms-2 min-w-14 flex-1">
        <h2 class="truncate text-name font-semibold"><bdi>{item.name}</bdi></h2>
        <p class="truncate text-small text-mute">
          {line([size(item.bytes), where], ", ")}
        </p>
      </div>
      {#if zoom.isOn}
        <!-- Fingers do this without buttons. -->
        <div class="flex items-center max-tablet:hidden">
          {@render tool(ZoomOut, m.zoom_out(), zoom.out)}
          <button
            type="button"
            title={m.zoom_fit()}
            onclick={zoom.fit}
            class="h-11.5 w-15 rounded-control text-mute hover:bg-soft hover:text-ink"
          >
            {m.zoom_percent({ percent: Math.round(zoom.now * 100) })}
          </button>
          {@render tool(ZoomIn, m.zoom_in(), zoom.in)}
        </div>
      {/if}
      {#if isFull}
        <div class="flex max-tablet:hidden rtl:[&_svg]:-scale-x-100">
          {@render step(-1, ChevronLeft, m.previous())}
          {@render step(1, ChevronRight, m.next())}
        </div>
      {/if}
      {#if ((kind === "pdf" || kind === "doc") && zoom.isOn) || kind === "text" || isFull}
        {@render tool(Search, m.pdf_search(), () => {
          reading.isSearching = !reading.isSearching;
        })}
      {/if}
      {#if isMarkdown(item) && !isBlocked}
        {@render tool(
          isFormatted ? CodeXml : LetterText,
          isFormatted ? m.text_plain() : m.text_formatted(),
          () => {
            isFormatted = !isFormatted;
          },
        )}
      {/if}
      {#if mayEdit}
        {#if kind === "text"}
          {@render tool(Pencil, m.edit_text(), () => (editing = id))}
        {:else}
          {@render tool(CropIcon, m.edit_picture(), () => (editing = id))}
        {/if}
      {/if}
      {@render tool(Download, m.download(), () => download([item], place.source))}
      <IconButton
        icon={EllipsisVertical}
        size={20}
        label={m.more({ name: item.name })}
        aria-haspopup="menu"
        class="hover:bg-soft"
        onclick={showMenu}
      />
    {/if}
  </div>
  {#if item?.scan === "not_scannable"}
    <p class="flex items-center gap-2.5 border-y border-line bg-paper px-4 py-2.5">
      <ShieldQuestion size={19} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
      {m.not_checked_warning()}
    </p>
  {/if}
  <div inert={isEditing} class="flex min-h-0 flex-1">
    <!-- svelte-ignore a11y_no_static_element_interactions (a swipe, with buttons and keys for the same) -->
    <div
      class="group/stage relative flex min-w-0 flex-1 flex-col pb-(--safe-bottom)"
      {ontouchstart}
      {ontouchend}
    >
      {#if index > 0 && !isFull}
        {@render arrow(-1, ChevronLeft, m.previous(), "start-4")}
      {/if}
      {#if index >= 0 && index < files.length - 1 && !isFull}
        {@render arrow(1, ChevronRight, m.next(), "end-4")}
      {/if}
      {#key id}
        {#if !item && !isWhole}
          <div class="mx-auto max-w-220 p-4 tablet:p-8">
            <Skeleton><span class="bone h-[60dvh] rounded-card!"></span></Skeleton>
          </div>
        {:else if !item}
          <p class="grid h-full place-content-center p-6 text-center text-mute">{m.file_gone()}</p>
        {:else if isBlocked || !isShown(item, place.source)}
          <div class="grid h-full place-content-center justify-items-center gap-4 p-6 text-center">
            <span class="w-20"><FileIcon {...item} /></span>
            <p class="max-w-[44ch] text-balance" role={isBlocked ? "alert" : undefined}>
              {item.scan === "infected" ? m.virus_text() : (now?.text ?? reason)}
            </p>
            {#if mayDownload}
              <Button look="main" onclick={() => download([item], place.source)}>
                <Download size={18} strokeWidth={1.75} aria-hidden="true" />
                {m.download()}
              </Button>
            {:else if now}
              <Button look="main" onclick={tryAgain}>{m.try_again()}</Button>
            {/if}
          </div>
        {:else if isFilm}
          {#await bring(() => import("./Player.svelte"))}
            <div class={["absolute inset-0", kind === "video" && "bg-night"]}></div>
          {:then { default: Player }}
            <Player
              original={src}
              converted={(from, all) => place.source.film!(id, item.version, from, all)}
              start={stopped?.id === id ? stopped : undefined}
              poster={item.hasLarge ? largeOf(item, place.source) : undefined}
              scenes={item.version ? place.source.scenes?.(id, item.version) : undefined}
              cover={kind === "sound" ? cover : undefined}
              onfail={fail}
            />
          {/await}
        {:else if kind === "pdf" || kind === "doc"}
          {#await bring(() => import("./Pdf.svelte")) then { default: Pdf }}
            <Pdf
              src={kind === "doc" ? place.source.pdf!(id, item.version ?? "") : src}
              {reading}
              {zoom}
              onfail={fail}
            />
          {/await}
          {#if !reading.isReady}
            <FirstPage src={smallOf(item, place.source)} isSlide={isSlides(item)} />
            <Coming coming={reading.coming} isMade={kind === "doc"} />
          {/if}
        {:else if kind === "text"}
          <TextFile
            {src}
            name={item.name}
            bytes={item.bytes}
            {reading}
            isFormatted={isFormatted && isMarkdown(item)}
            onfail={fail}
          />
        {:else if kind === "sheet"}
          <TableFile
            src={(sheet) => place.source.table!(id, item.version ?? "", sheet)}
            name={item.name}
            {reading}
            onfail={fail}
          />
        {:else}
          <Photo {item} source={place.source} {zoom} onfail={fail} />
        {/if}
      {/key}
    </div>
    {#if hasDetails && item}
      <SidePanel
        {asks}
        onclose={hideDetails}
        class="border-s border-line bg-paper max-desktop:hidden"
      >
        <Details {item} place={here} isBeside onclose={hideDetails} />
      </SidePanel>
    {/if}
  </div>
  <Notice />
</dialog>
