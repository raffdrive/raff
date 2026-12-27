<script lang="ts">
  import {
    getDocument,
    GlobalWorkerOptions,
    type PDFDocumentProxy,
    type PDFPageProxy,
    TextLayer,
  } from "pdfjs-dist";
  import worker from "pdfjs-dist/build/pdf.worker.min.mjs?url";
  import { onDestroy } from "svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "#lib/ui/Skeleton.svelte";

  let {
    src,
    first,
    onfail,
  }: {
    src: string;
    /** A small picture of the first page, until it is drawn. */
    first?: string;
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
  onDestroy(() => void loading.destroy());

  interface Page {
    number: number;
    /** Its form, before it is drawn. Most of the time all pages have the one of the first. */
    ratio: number;
  }
  let shown: HTMLElement;
  let pdf = $state.raw<PDFDocumentProxy>();
  let pages = $state.raw<Page[]>([]);

  loading.promise
    .then(async (loaded) => {
      const { width, height } = (await loaded.getPage(1)).getViewport({ scale: 1 });
      pages = Array.from({ length: loaded.numPages }, (_, index) => ({
        number: index + 1,
        ratio: width / height,
      }));
      pdf = loaded;
    })
    .catch(() => loading.destroyed || onfail());

  /** Draws a page when it comes near the screen, and forgets it when it is far away again. */
  const draw = (number: number) => (box: HTMLElement) => {
    let task: ReturnType<PDFPageProxy["render"]> | undefined;
    let isNear = false;
    const watcher = new IntersectionObserver(
      async ([entry]) => {
        isNear = !!entry?.isIntersecting;
        if (!isNear || !pdf) {
          task?.cancel();
          return box.replaceChildren();
        }
        const page = await pdf.getPage(number);
        const form = page.getViewport({ scale: 1 });
        box.style.aspectRatio = String(form.width / form.height);
        const viewport = page.getViewport({ scale: box.clientWidth / form.width });
        const sharp = Math.min(devicePixelRatio, 2);
        const canvas = document.createElement("canvas");
        canvas.width = viewport.width * sharp;
        canvas.height = viewport.height * sharp;
        canvas.className = "size-full";
        task = page.render({ canvas, viewport, transform: [sharp, 0, 0, sharp, 0, 0] });
        try {
          await task.promise;
        } catch {
          return; // it is far away again
        }
        if (!isNear) return;
        // The words lie on top of the picture, so they can be selected and read aloud.
        const text = document.createElement("div");
        text.className = "pdf-text";
        text.style.setProperty("--total-scale-factor", String(viewport.scale));
        box.replaceChildren(canvas, text);
        const textContentSource = page.streamTextContent();
        await new TextLayer({ textContentSource, container: text, viewport })
          .render()
          .catch(() => {});
      },
      { root: shown, rootMargin: "100% 0px" },
    );
    watcher.observe(box);
    return () => {
      watcher.disconnect();
      task?.cancel();
    };
  };
</script>

<div bind:this={shown} class="h-full overflow-y-auto overscroll-contain">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (the pages can be scrolled with the keyboard) -->
  <div tabindex="0" class="mx-auto grid max-w-220 gap-3 p-3">
    {#if pdf}
      {#each pages as { number, ratio } (number)}
        <section
          aria-label={m.pdf_page({ number, count: pages.length })}
          style:aspect-ratio={ratio}
          style:background-image={number === 1 && first ? `url("${first}")` : undefined}
          class="relative overflow-hidden bg-white bg-cover shadow-float"
          {@attach draw(number)}
        ></section>
      {/each}
    {:else if first}
      <img src={first} alt="" class="w-full bg-white shadow-float" />
    {:else}
      <Skeleton><span class="bone aspect-[1/1.414] rounded-none!"></span></Skeleton>
    {/if}
  </div>
</div>
