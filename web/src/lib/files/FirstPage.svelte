<script lang="ts">
  import Skeleton from "#lib/ui/Skeleton.svelte";

  /** A small picture of the first page. */
  let { src, isSlide }: { src?: string; isSlide: boolean } = $props();

  let isThere = $state(false);
</script>

<!-- Stands exactly where the first page of a PDF will be. -->
<div class="pointer-events-none absolute inset-x-3 top-3 mx-auto max-w-220">
  {#if src}
    <img
      {src}
      alt=""
      class={["w-full bg-white shadow-float", !isThere && "invisible absolute"]}
      onload={() => (isThere = true)}
    />
  {/if}
  {#if !isThere}
    <Skeleton>
      <span class={["bone rounded-none!", isSlide ? "aspect-video" : "aspect-[1/1.414]"]}></span>
    </Skeleton>
  {/if}
</div>
