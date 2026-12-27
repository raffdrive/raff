<script lang="ts">
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import Download from "@lucide/svelte/icons/download";
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import ShieldQuestion from "@lucide/svelte/icons/shield-question-mark";
  import X from "@lucide/svelte/icons/x";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { getRecentQueryKey, opened } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { size } from "#lib/size.ts";
  import IconButton from "#lib/ui/IconButton.svelte";
  import { download, type Line } from "./actions.ts";
  import { entriesFor, type Place } from "./entries.ts";
  import FileIcon from "./FileIcon.svelte";
  import { isDrawn, isShown, kindOf } from "./kinds.ts";
  import Picture from "./Picture.svelte";
  import { largeOf, smallOf } from "./pictures.ts";
  import TextFile from "./TextFile.svelte";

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
  const index = $derived(files.findIndex((file) => file.id === id));
  const item = $derived(files[index]);
  const src = $derived(place.source.file(id));
  const kind = $derived(item && kindOf(item.name));
  /** Why it cannot be shown, in the words of the server if it has some. */
  let problem = $state.raw<{ id: string; text: string; isFile?: boolean }>();
  const now = $derived(problem?.id === id ? problem : undefined);
  const isBlocked = $derived(!!now || item?.scan === "infected");
  const mayDownload = $derived(item?.scan !== "infected" && (!now || now.isFile));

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
    if (index >= 0) before = index;
    else if (shown) {
      const next = files[before] ?? files[before - 1];
      if (next) void goto(hrefOf(next), { replace: true, reset: false, state: page.state });
      else close();
    }
    shown = index >= 0;
  });
  let shown = false;

  // For the list of what was opened last. Nothing depends on it, so it may fail in silence.
  const recent = () => client.invalidateQueries({ queryKey: getRecentQueryKey() });
  $effect(() => {
    if (item && !place.isVisitor) void opened(id).then(recent, () => undefined);
  });

  // The pictures before and after this one are there before somebody asks for them.
  $effect(() => {
    for (const next of [files[index + 1], files[index - 1]]) {
      const large = next && (next.hasLarge || next.bytes < 10e6) && largeOf(next, place.source);
      if (large) new Image().src = large;
    }
  });

  /** Whose large picture is not there. Then the file itself has to do. */
  let lost = $state<string>();
  /** Whose picture is there. Until then the small one is in its place. */
  let drawn = $state<string>();
  const large = $derived(item && lost !== id ? largeOf(item, place.source) : src);
  const small = $derived(item && smallOf(item, place.source));
  /** How wide the picture is, if its height is 1. The small one already knows it. */
  let form = $state.raw<{ id: string; ratio: number }>();
  const ratio = $derived(form?.id === id ? form.ratio : undefined);
  function measure({ currentTarget }: Event) {
    const { naturalWidth, naturalHeight } = currentTarget as HTMLImageElement;
    if (!ratio) form = { id, ratio: naturalWidth / naturalHeight || 1 };
  }

  /**
   * Some browsers turn a circle on a film until it is loaded, so its buttons come together with it.
   * An iPhone loads nothing before somebody presses one of them.
   */
  function showButtons(film: HTMLVideoElement) {
    const show = () => (film.controls = true);
    film.addEventListener("loadeddata", show);
    const late = setTimeout(show, navigator.vendor.startsWith("Apple") ? 0 : 4000);
    return () => clearTimeout(late);
  }

  async function fail() {
    const failed = id;
    const answer = await fetch(src, { headers: { range: "bytes=0-0" } }).catch(() => undefined);
    if (answer?.ok) return void (problem = { id: failed, text: m.preview_broken(), isFile: true });
    const reason = await answer?.json().catch(() => undefined);
    const text = answer ? (reason?.message ?? m.problem_server()) : m.problem_no_answer();
    problem = { id: failed, text };
  }

  function onkeydown(event: KeyboardEvent) {
    // A video or a text that has the keyboard uses these itself.
    if ((event.target as Element).closest("video, audio, [role=menu]")) return;
    const forward = document.documentElement.dir === "rtl" ? "ArrowLeft" : "ArrowRight";
    const back = forward === "ArrowLeft" ? "ArrowRight" : "ArrowLeft";
    if (event.key === forward) goBy(1);
    else if (event.key === back) goBy(-1);
  }

  let touch: { x: number; y: number } | undefined;
  const fingers = ({ touches }: TouchEvent) => touches.length;
  function ontouchstart(event: TouchEvent) {
    const [finger] = event.touches;
    // Two fingers make it bigger, and then one finger moves the picture.
    const isOne = fingers(event) === 1 && (visualViewport?.scale ?? 1) < 1.05;
    touch = isOne && finger ? { x: finger.clientX, y: finger.clientY } : undefined;
  }
  function ontouchend(event: TouchEvent) {
    const [finger] = event.changedTouches;
    if (!touch || !finger || kind === "video") return;
    const [x, y] = [finger.clientX - touch.x, Math.abs(finger.clientY - touch.y)];
    const side = document.documentElement.dir === "rtl" ? 1 : -1;
    if (Math.abs(x) > 60 && y < 50) goBy(Math.sign(x) * side);
  }

  const showMenu = ({ currentTarget: at }: { currentTarget: Element }) => {
    if (!item) return;
    const own = entriesFor([item], place).map((group) =>
      group.filter(({ text }) => text !== m.open()),
    );
    menu.now = { at, title: item.name, entries: own };
  };
  function open(dialog: HTMLDialogElement) {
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
      "absolute top-1/2 z-1 grid size-12 -translate-y-1/2 place-items-center rounded-control bg-paper text-ink shadow-float hover:bg-soft max-tablet:hidden rtl:-scale-x-100",
      side,
    ]}
  >
    <Icon size={22} strokeWidth={1.75} aria-hidden="true" />
  </button>
{/snippet}

<dialog
  {@attach open}
  aria-label={item?.name}
  oncancel={(event) => {
    event.preventDefault();
    close();
  }}
  {onkeydown}
  tabindex="-1"
  class="m-0 flex h-dvh max-h-none w-screen max-w-none flex-col bg-panel text-ink transition-opacity starting:opacity-0"
>
  <div
    class="flex min-h-[calc(3.5rem+var(--safe-top))] items-center gap-1 bg-paper px-2 pt-(--safe-top) tablet:min-h-19 tablet:px-4"
  >
    <IconButton icon={X} size={21} label={m.close()} class="hover:bg-soft" onclick={close} />
    {#if item}
      <span class="w-7 shrink-0"><FileIcon {...item} /></span>
      <div class="ms-2 min-w-0 flex-1">
        <h2 class="truncate text-name font-semibold"><bdi>{item.name}</bdi></h2>
        <p class="truncate text-small text-mute">{size(item.bytes)}</p>
      </div>
      <IconButton
        icon={Download}
        size={20}
        label={m.download()}
        class="hover:bg-soft"
        onclick={() => download([item], place.source)}
      />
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
  <!-- svelte-ignore a11y_no_static_element_interactions (a swipe, with buttons and keys for the same) -->
  <div class="relative min-h-0 flex-1 pb-(--safe-bottom)" {ontouchstart} {ontouchend}>
    {#if index > 0}{@render arrow(-1, ChevronLeft, m.previous(), "start-4")}{/if}
    {#if index >= 0 && index < files.length - 1}
      {@render arrow(1, ChevronRight, m.next(), "end-4")}
    {/if}
    {#key id}
      {#if !item && !isWhole}
        <div class="mx-auto max-w-220 p-4 tablet:p-8">
          <Skeleton><span class="bone h-[60dvh] rounded-card!"></span></Skeleton>
        </div>
      {:else if !item}
        <p class="grid h-full place-content-center p-6 text-center text-mute">{m.file_gone()}</p>
      {:else if isBlocked || !isShown(item)}
        <div class="grid h-full place-content-center justify-items-center gap-4 p-6 text-center">
          <span class="w-20"><FileIcon {...item} /></span>
          <p class="max-w-[44ch] text-balance" role={isBlocked ? "alert" : undefined}>
            {item.scan === "infected" ? m.virus_text() : (now?.text ?? m.no_preview())}
          </p>
          {#if mayDownload}
            <Button look="main" onclick={() => download([item], place.source)}>
              <Download size={18} strokeWidth={1.75} aria-hidden="true" />
              {m.download()}
            </Button>
          {/if}
        </div>
      {:else if kind === "video"}
        <!-- svelte-ignore a11y_media_has_caption (it is somebody's own video) -->
        <video
          {src}
          poster={item.hasLarge ? large : undefined}
          {@attach showButtons}
          preload="metadata"
          playsinline
          class="absolute inset-0 size-full bg-night"
          onerror={fail}
        ></video>
      {:else if kind === "sound"}
        <div class="grid h-full place-content-center justify-items-center gap-6 p-6">
          <Picture
            {item}
            source={place.source}
            icon="w-20"
            class="aspect-square w-60 rounded-card object-cover"
          />
          <audio {src} controls class="w-[min(26rem,80vw)]" onerror={fail}></audio>
        </div>
      {:else if kind === "pdf"}
        {#await import("./Pdf.svelte") then { default: Pdf }}
          <Pdf {src} first={small} onfail={fail} />
        {/await}
      {:else if kind === "text"}
        <TextFile {src} bytes={item.bytes} onfail={fail} />
      {:else}
        <!-- As big as there is room, and white behind it, because many drawings are black on nothing. -->
        <div class="@container-size grid size-full place-items-center p-2">
          <div
            style:--ratio={ratio ?? 4 / 3}
            class={[
              "relative aspect-(--ratio) w-[min(100cqw,100cqh*var(--ratio))]",
              ratio && "bg-white",
            ]}
          >
            {#if !ratio}
              <Skeleton><span class="bone absolute inset-0"></span></Skeleton>
            {/if}
            {#if small && drawn !== id}
              <img src={small} alt="" class="absolute inset-0 size-full" onload={measure} />
            {/if}
            <img
              src={large}
              alt={item.name}
              class="absolute inset-0 size-full"
              onload={(event) => {
                measure(event);
                drawn = id;
              }}
              onerror={() => (large !== src && isDrawn(item.name) ? (lost = id) : fail())}
            />
          </div>
        </div>
      {/if}
    {/key}
  </div>
  <Notice />
</dialog>
