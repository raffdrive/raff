<script lang="ts">
  import type { ClassValue } from "svelte/elements";
  import type { Line, Source } from "./actions.ts";
  import FileIcon from "./FileIcon.svelte";
  import { isPage } from "./kinds.ts";
  import { smallOf } from "./pictures.ts";

  let {
    item,
    source,
    icon = "contents",
    class: look,
  }: {
    item: Line;
    source: Source;
    icon?: string;
    /** Without it, the picture is as small as an icon. */
    class?: ClassValue;
  } = $props();

  // Another try as soon as the server says something new about this file.
  let broken = $state.raw<Line>();
  const isPlain = $derived(broken === item || (!look && isPage(item.name)));
  const src = $derived(isPlain ? undefined : smallOf(item, source));
  let isThere = $state(false);
</script>

<!-- What is in a file, small. Whatever has no picture shows its icon. Many drawings are black on
     nothing, so it is white behind them, in the dark too. -->
{#if src}
  <img
    {src}
    alt=""
    loading="lazy"
    decoding="async"
    draggable="false"
    data-waits={!isThere || undefined}
    class={[
      "bg-white data-waits:skeleton data-waits:bg-line",
      look ?? "aspect-square w-full rounded-icon object-cover",
    ]}
    onload={() => (isThere = true)}
    onerror={() => (broken = item)}
  />
{:else}
  <span class={icon}><FileIcon {...item} /></span>
{/if}
