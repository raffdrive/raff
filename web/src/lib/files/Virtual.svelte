<script lang="ts" generics="T extends { id: string }">
  import type { Snippet } from "svelte";

  let {
    items,
    columns = 1,
    height,
    children,
  }: {
    items: T[];
    columns?: number;
    /** Of one line, with the space below it. All are the same. In rem, so it grows with the letters. */
    height: string;
    children: Snippet<[T, number]>;
  } = $props();

  // Only the lines around the screen are drawn, so 10,000 files scroll like ten.
  const STEP = 8;
  let box: HTMLElement;
  let first = $state(0);
  let end = $state(24);
  const rows = $derived(Math.ceil(items.length / columns));
  const start = $derived(Math.min(first, Math.max(0, rows - STEP)));
  const shown = $derived(items.slice(start * columns, end * columns));

  function look() {
    const { top, height: whole } = box.getBoundingClientRect();
    if (!whole) return;
    const row = whole / rows;
    const more = innerHeight / 2;
    first = Math.max(0, Math.floor((-top - more) / row / STEP) * STEP);
    end = Math.max(STEP, Math.ceil((innerHeight - top + more) / row / STEP) * STEP);
  }
  // Something above it may have changed its place too.
  $effect(() => {
    void [rows, columns];
    look();
  });

  /** Scrolls only as far as needed. What covers the edges of the screen keeps free `margin`. */
  export function show(index: number, margin: { top: number; bottom: number }) {
    const { top, height: whole } = box.getBoundingClientRect();
    const row = whole / rows;
    const at = top + Math.floor(index / columns) * row;
    const under = at + row - (innerHeight - margin.bottom);
    if (at < margin.top) scrollBy(0, at - margin.top);
    else if (under > 0) scrollBy(0, under);
  }
</script>

<svelte:window onscroll={look} onresize={look} />

<div bind:this={box} role="presentation" style:height="calc({rows} * {height})">
  <div
    role="presentation"
    class="grid"
    style:grid-template-columns="repeat({columns}, minmax(0, 1fr))"
    style:grid-auto-rows={height}
    style:translate="0 calc({start} * {height})"
  >
    {#each shown as item, index (item.id)}
      {@render children(item, start * columns + index)}
    {/each}
  </div>
</div>
