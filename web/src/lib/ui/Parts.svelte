<script lang="ts">
  import { m } from "#lib/texts.ts";
  import { size } from "#lib/size.ts";

  let {
    parts,
    free,
  }: {
    parts: { name: string; bytes: number; colour: string; href?: string }[];
    /** What is left, if there is a limit. */
    free?: number | null;
  } = $props();

  const whole = $derived(
    Math.max(
      parts.reduce((all, { bytes }) => all + bytes, free ?? 0),
      1,
    ),
  );
</script>

{#snippet dot(colour: string)}
  <span class="size-3 shrink-0 rounded-progress {colour}" aria-hidden="true"></span>
{/snippet}

<!-- What takes the space: one bar, and below it what its colours are. -->
<div class="flex h-3 gap-0.5 overflow-hidden rounded-full bg-track" aria-hidden="true">
  {#each parts.filter(({ bytes }) => bytes) as { name, bytes, colour } (name)}
    <div class="{colour} min-w-1" style:width="{(bytes / whole) * 100}%"></div>
  {/each}
</div>
<ul class="mt-3 flex flex-wrap gap-x-6 gap-y-1.5">
  {#each parts as { name, bytes, colour, href } (name)}
    <li class="flex items-center gap-2">
      {@render dot(colour)}
      {#if href}
        <a {href} class="reach rounded-icon font-semibold text-accent hover:underline">{name}</a>
      {:else}
        {name}
      {/if}
      <span class="text-mute">{size(bytes)}</span>
    </li>
  {/each}
  {#if free !== null && free !== undefined}
    <li class="flex items-center gap-2">
      {@render dot("bg-track")}
      {m.storage_free()} <span class="text-mute">{size(free)}</span>
    </li>
  {/if}
</ul>
