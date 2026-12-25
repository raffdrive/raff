<script lang="ts">
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";

  let { text }: { text: string } = $props();
</script>

<svelte:head>
  <title>{text} – Raff</title>
</svelte:head>

<!-- The name of the screen. On the phone it is the blue bar at the top, which stays there. -->
<h1
  class="text-title font-semibold max-tablet:sticky max-tablet:top-0 max-tablet:z-5 max-tablet:-mx-4 max-tablet:-mt-6 max-tablet:mb-6 max-tablet:flex max-tablet:h-[calc(3.5rem+var(--safe-top))] max-tablet:items-center max-tablet:bg-bar max-tablet:px-4 max-tablet:pt-(--safe-top) max-tablet:text-bar-ink"
>
  {text}
</h1>
<!-- Back from the SSO, where they proved who they are. What they wanted to do is not done yet. -->
{#if page.url.searchParams.has("proved")}
  <p role="status" class="mt-4 max-w-160 rounded-control bg-panel p-3">{m.prove_done()}</p>
{/if}
