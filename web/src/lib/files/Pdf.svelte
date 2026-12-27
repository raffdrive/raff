<script module lang="ts">
  import css from "./pdf.css?inline";

  // Every page would load it as a file, also those without a PDF.
  const looks = new CSSStyleSheet();
  looks.replaceSync(css);
  document.adoptedStyleSheets.push(looks);
</script>

<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { AnnotationMode, getDocument, GlobalWorkerOptions, PasswordResponses } from "pdfjs-dist";
  import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";
  import {
    EventBus,
    FindState,
    LinkTarget,
    PDFFindController,
    PDFLinkService,
    PDFViewer,
  } from "pdfjs-dist/web/pdf_viewer.mjs";
  import { onDestroy } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import type { Zoom } from "./zoom.svelte.ts";

  let {
    src,
    first,
    zoom,
    isSearching = $bindable(),
    onpage,
    onfail,
  }: {
    src: string;
    /** A small picture of the first page, until it is drawn. */
    first?: string;
    zoom: Zoom;
    isSearching: boolean;
    onpage: (number: number, count: number) => void;
    onfail: () => void;
  } = $props();

  GlobalWorkerOptions.workerSrc = worker;
  // svelte-ignore state_referenced_locally (another file is another viewer)
  const loading = getDocument({
    url: src,
    // For letters and pictures that are not inside the file. They come only when one needs them.
    wasmUrl: "/pdf/wasm/",
    cMapUrl: "/pdf/cmaps/",
    iccUrl: "/pdf/iccs/",
    standardFontDataUrl: "/pdf/standard_fonts/",
  });
  const ended = new AbortController();
  onDestroy(() => {
    ended.abort();
    void loading.destroy();
  });

  /** It is locked. This goes on with what somebody typed. */
  let unlock = $state.raw<(password: string) => void>();
  let isWrong = $state(false);
  let password = $state("");
  loading.onPassword = (send: (password: string) => void, reason: number) => {
    isWrong = reason === PasswordResponses.INCORRECT_PASSWORD;
    unlock = send;
  };

  let isThere = $state(false);
  /** Nothing while it looks for them. */
  let found = $state.raw<{ current: number; total: number }>();
  const bus = new EventBus();
  const links = new PDFLinkService({
    eventBus: bus,
    externalLinkTarget: LinkTarget.BLANK,
    externalLinkRel: "noopener noreferrer",
  });

  let viewer: PDFViewer;
  /** So big is a page that is as wide as there is room, and not wider than a sheet on a table. */
  let fit = 1;
  function pages(box: HTMLDivElement) {
    const how = {
      container: box,
      eventBus: bus,
      linkService: links,
      findController: new PDFFindController({ eventBus: bus, linkService: links }),
      annotationMode: AnnotationMode.ENABLE, // links and notes, but nothing to fill in
      abortSignal: ended.signal, // forgotten in its types
    };
    viewer = new PDFViewer(how);
    links.setViewer(viewer);
    bus.on("pagesinit", () => {
      measure();
      box.scrollTop = 0; // it goes to the first page, and leaves out the margin above it
      onpage(1, viewer.pagesCount);
      isThere = true;
    });
    bus.on("pagechanging", ({ pageNumber }: { pageNumber: number }) =>
      onpage(pageNumber, viewer.pagesCount),
    );
    type Matches = { matchesCount: NonNullable<typeof found>; state?: number };
    const count = ({ matchesCount, state = FindState.PENDING }: Matches) => {
      if (state !== FindState.PENDING || matchesCount.total) found = matchesCount;
    };
    bus.on("updatefindmatchescount", count);
    bus.on("updatefindcontrolstate", count);
    loading.promise
      .then((pdf) => {
        unlock = undefined;
        viewer.setDocument(pdf);
        links.setDocument(pdf, null);
      })
      .catch(() => loading.destroyed || onfail());

    const measure = () => {
      const page = viewer.pagesCount && viewer.getPageView(0);
      if (!page) return;
      fit = (Math.min(880, box.clientWidth - 24) / page.width) * page.scale;
      viewer.currentScale = fit * zoom.now;
    };
    const watcher = new ResizeObserver(measure);
    watcher.observe(box);
    return () => watcher.disconnect();
  }

  function show(now: number, at: { clientX: number; clientY: number }) {
    if (!viewer.pagesCount) return;
    if (now === 1) return void (viewer.currentScale = fit);
    viewer.updateScale({
      scaleFactor: (fit * now) / viewer.currentScale,
      origin: [at.clientX, at.clientY],
      drawingDelay: 300, // until then, the pages that are there get bigger
    });
  }

  // "autofocus" does nothing where a dialog already has the keyboard.
  const focus = (field: HTMLElement) => field.focus();

  let words = $state("");
  const search = (more: { type?: string; findPrevious?: boolean } = {}) =>
    bus.dispatch("find", { source: links, query: words, highlightAll: true, type: "", ...more });
  const another = (findPrevious: boolean) => search({ type: "again", findPrevious });
  function searchNew() {
    found = undefined;
    search();
  }
  function closeSearch() {
    isSearching = false;
    words = "";
    searchNew();
  }
</script>

<!-- The browser itself only finds words on the pages that are drawn. -->
<svelte:window
  onkeydown={(event) => {
    if (!(event.ctrlKey || event.metaKey) || event.key !== "f") return;
    event.preventDefault();
    isSearching = true;
  }}
/>

{#if isSearching && isThere}
  <form
    role="search"
    onsubmit={(event) => {
      event.preventDefault();
      another(false);
    }}
    class="flex flex-wrap items-center gap-x-1 border-y border-line bg-paper px-4 py-1.5"
  >
    <Search size={19} strokeWidth={1.75} class="shrink-0 text-mute" aria-hidden="true" />
    <input
      type="search"
      {@attach focus}
      aria-label={m.pdf_search()}
      placeholder={m.pdf_search()}
      bind:value={words}
      oninput={searchNew}
      onkeydown={(event) => {
        if (event.key === "Enter" && event.shiftKey) {
          event.preventDefault();
          another(true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          closeSearch();
        }
      }}
      class="h-11.5 min-w-0 flex-1 bg-transparent px-2 outline-none [&::-webkit-search-cancel-button]:hidden"
    />
    <p role="status" class="shrink-0 text-mute">
      {#if words && found}
        {found.total ? m.pdf_found(found) : m.pdf_not_found()}
      {:else if words}
        <span class="transition-opacity delay-300 starting:opacity-0">{m.pdf_searching()}</span>
      {/if}
    </p>
    <IconButton
      icon={ChevronUp}
      label={m.pdf_found_before()}
      disabled={!found?.total}
      onclick={() => another(true)}
    />
    <IconButton
      icon={ChevronDown}
      label={m.pdf_found_next()}
      disabled={!found?.total}
      onclick={() => another(false)}
    />
    <IconButton icon={X} label={m.close()} onclick={closeSearch} />
  </form>
{/if}

<div class="relative min-h-0 flex-1">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (the pages can be scrolled with the keyboard) -->
  <div
    tabindex="0"
    class="absolute inset-0 touch-pan-x touch-pan-y overflow-auto overscroll-contain"
    {@attach pages}
    {@attach zoom.begin({ show, least: 0.5 })}
  >
    <div class="pdfViewer"></div>
  </div>
  {#if unlock}
    <div class="absolute inset-0 grid overflow-y-auto bg-panel p-6">
      <div class="m-auto w-full max-w-90">
        <h3 class="mb-5 text-subtitle font-semibold">{m.pdf_locked()}</h3>
        <Form
          button={m.open()}
          busy={false}
          error={isWrong ? new Error(m.pdf_wrong_password()) : null}
          onsend={() => unlock?.(password)}
        >
          <Field
            label={m.password()}
            type="password"
            autocomplete="off"
            required
            {@attach focus}
            bind:value={password}
          />
        </Form>
      </div>
    </div>
  {:else if !isThere}
    <div class="absolute inset-x-3 top-3 mx-auto max-w-220">
      {#if first}
        <img src={first} alt="" class="w-full bg-white shadow-float" />
      {:else}
        <Skeleton><span class="bone aspect-[1/1.414] rounded-none!"></span></Skeleton>
      {/if}
    </div>
  {/if}
</div>
