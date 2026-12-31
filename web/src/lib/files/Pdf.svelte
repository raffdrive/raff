<script module lang="ts">
  import css from "./pdf.css?inline";

  // Every page would load it as a file, also those without a PDF.
  const looks = new CSSStyleSheet();
  looks.replaceSync(css);
  document.adoptedStyleSheets.push(looks);
</script>

<script lang="ts">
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
  import { Refused } from "#lib/ask.ts";
  import { m } from "#lib/texts.ts";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import type { Reading } from "./reading.svelte.ts";
  import SearchBar from "./SearchBar.svelte";
  import type { Zoom } from "./zoom.svelte.ts";

  let {
    src,
    reading,
    zoom,
    onfail,
  }: { src: string; reading: Reading; zoom: Zoom; onfail: () => void } = $props();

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
  loading.onProgress = ({ loaded, total }: { loaded: number; total: number }) =>
    (reading.coming = { here: loaded, all: total });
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
    reading.isReady = true;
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

  /** It always moves what it found to the top, also if everybody can see it already. */
  class Finder extends PDFFindController {
    override scrollMatchIntoView(match: {
      element: HTMLElement;
      pageIndex: number;
      matchIndex: number;
    }) {
      const { container: box } = viewer;
      const { scrollTop, scrollLeft } = box;
      const [there, seen] = [match.element, box].map((it) => it?.getBoundingClientRect());
      super.scrollMatchIntoView(match);
      if (there && seen && there.top > seen.top && there.bottom < seen.bottom)
        box.scrollTo({ top: scrollTop, left: scrollLeft });
    }
  }

  let viewer: PDFViewer;
  /** So big is a page that is as wide as there is room, and not wider than a sheet on a table. */
  let fit = 1;
  function pages(box: HTMLDivElement) {
    const how = {
      container: box,
      eventBus: bus,
      linkService: links,
      findController: new Finder({ eventBus: bus, linkService: links }),
      annotationMode: AnnotationMode.ENABLE, // links and notes, but nothing to fill in
      abortSignal: ended.signal, // forgotten in its types
    };
    viewer = new PDFViewer(how);
    links.setViewer(viewer);
    const turn = ({ pageNumber: number }: { pageNumber: number }) =>
      (reading.page = { number, count: viewer.pagesCount });
    bus.on("pagesinit", () => {
      measure();
      box.scrollTop = 0; // it goes to the first page, and leaves out the margin above it
      if (reading.at) viewer.currentPageNumber = reading.at;
      turn({ pageNumber: viewer.currentPageNumber });
      isThere = true;
    });
    bus.on("pagechanging", turn);
    // Before that, the page is only white.
    bus.on("pagerendered", () => (reading.isReady = true));
    type Matches = { matchesCount: NonNullable<typeof found>; state?: number };
    const count = ({ matchesCount, state = FindState.PENDING }: Matches) => {
      if (state !== FindState.PENDING || matchesCount.total) found = matchesCount;
    };
    bus.on("updatefindmatchescount", count);
    bus.on("updatefindcontrolstate", count);
    loading.promise
      .then((pdf) => {
        unlock = undefined;
        reading.isReady = false;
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

  let words: string[] = [];
  const search = (more: { type?: string; findPrevious?: boolean } = {}) =>
    bus.dispatch("find", {
      source: links,
      query: words.length > 1 ? words : (words[0] ?? ""),
      highlightAll: true,
      type: "",
      ...more,
    });
  const another = (findPrevious: boolean) => search({ type: "again", findPrevious });
</script>

{#if isThere}
  <SearchBar
    {reading}
    {found}
    onsearch={(now) => {
      words = now;
      found = undefined;
      search();
    }}
    onmove={another}
  />
{/if}

<div class="relative min-h-0 flex-1">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (the pages can be scrolled with the keyboard) -->
  <div
    tabindex="0"
    data-scrolls
    class="absolute inset-0 touch-pan-x touch-pan-y overflow-auto overscroll-contain outline-offset-[-3px]"
    {@attach pages}
    {@attach isThere && zoom.begin({ show, least: 0.5 })}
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
          error={isWrong ? new Refused(403, m.pdf_wrong_password()) : null}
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
  {/if}
</div>
