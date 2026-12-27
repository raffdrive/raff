<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import Trouble from "./Trouble.svelte";

  let {
    icon: Icon,
    name,
    text,
    error,
    trouble,
    children,
  }: {
    /** Without one it belongs to the line above. */
    icon?: Component;
    name: string;
    text?: string;
    /** What went wrong with one of its buttons. */
    error?: Error | null;
    /** Or with what it is about, in words. */
    trouble?: string | null;
    children?: Snippet;
  } = $props();
</script>

<!-- One line of a list: what it is, more about it, and what you can do with it. -->
<li class={["grid gap-2 border-line py-2.5", Icon && "border-t first:border-0"]}>
  <!-- With large letters the button goes below, so the words keep their room. -->
  <div class="flex min-h-11.5 flex-wrap items-center gap-x-1 gap-y-2">
    <span class="me-3 size-5.25 shrink-0 text-mute">
      {#if Icon}<Icon size={21} strokeWidth={1.75} aria-hidden="true" />{/if}
    </span>
    <div class="min-w-[min(5.5rem,80%)] flex-1">
      <p class="text-name font-medium wrap-anywhere"><bdi>{name}</bdi></p>
      {#if text}<p class="text-mute wrap-anywhere">{text}</p>{/if}
    </div>
    <!-- The words of its button end where the lines end. -->
    {#if children}
      <div class="-me-3 ms-auto flex max-w-full flex-wrap">{@render children()}</div>
    {/if}
  </div>
  <Trouble {error} text={trouble ?? undefined} />
</li>
