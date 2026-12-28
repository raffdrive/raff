<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";

  let isSlow = $state(false);
  $effect(() => {
    const later = setTimeout(() => (isSlow = true), 4000);
    return () => clearTimeout(later);
  });
</script>

<!-- After a while somebody wants to know that it still goes on. -->
{#if isSlow}
  <p
    role="status"
    class="absolute inset-x-4 bottom-8 z-1 mx-auto w-fit rounded-card bg-paper px-4 py-2.5 text-center shadow-float transition-opacity starting:opacity-0"
  >
    {m.pages_slow()}
  </p>
{/if}
