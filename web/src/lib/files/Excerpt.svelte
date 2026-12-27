<script lang="ts">
  let { pieces }: { pieces: string[] } = $props();
</script>

<!-- What is written around the words of a search. Every second piece is one of them. -->
<p
  dir="auto"
  class="line-clamp-2 text-start text-small text-mute wrap-anywhere group-aria-selected/line:text-ink tablet:line-clamp-1"
>
  {#each pieces as piece, index (index)}
    {#if index % 2}
      <mark class="bg-transparent font-semibold text-ink">{piece}</mark>
    {:else}
      {piece}
    {/if}
  {/each}
</p>
