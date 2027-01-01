<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { explainSso } from "#lib/problem.ts";
  import { tellProved } from "#lib/prove.svelte.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { data } = $props();
  // The window that was at the SSO. The page that waits for it is still open beside it.
  const trouble = $derived(explainSso(page.url, data));
  onMount(() => {
    if (trouble) return;
    tellProved();
    window.close();
  });
</script>

<svelte:head>
  <title>{m.prove_title()} – Raff</title>
</svelte:head>

<!-- Only for a browser that does not let it close itself, or if the SSO said no. -->
{#if trouble}
  <Trouble text={trouble} />
{:else}
  <p role="status">{m.prove_close()}</p>
{/if}
<div class="mt-5 grid"><Button onclick={() => window.close()}>{m.close()}</Button></div>
