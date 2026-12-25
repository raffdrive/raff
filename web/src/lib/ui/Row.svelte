<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import Trouble from "./Trouble.svelte";

  let {
    icon: Icon,
    name,
    text,
    error,
    children,
  }: {
    icon: Component;
    name: string;
    text?: string;
    /** What went wrong with one of its buttons. */
    error?: Error | null;
    children?: Snippet;
  } = $props();
</script>

<!-- One line of a list: what it is, more about it, and what you can do with it. -->
<li class="grid gap-2 border-b border-line py-2.5 last:border-0">
  <div class="flex min-h-11.5 items-center gap-4">
    <Icon size={21} strokeWidth={1.75} class="shrink-0 text-mute" aria-hidden="true" />
    <div class="min-w-0 flex-1">
      <p class="text-name font-medium wrap-anywhere" dir="auto">{name}</p>
      {#if text}<p class="text-mute wrap-anywhere">{text}</p>{/if}
    </div>
    {@render children?.()}
  </div>
  <Trouble {error} />
</li>
