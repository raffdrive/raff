<script lang="ts">
  import Skeleton from "#lib/ui/Skeleton.svelte";

  /** A small picture of the first page. */
  let { src }: { src?: string } = $props();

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
    <Skeleton><span class="bone aspect-[1/1.414] rounded-none!"></span></Skeleton>
  {/if}
</div>
