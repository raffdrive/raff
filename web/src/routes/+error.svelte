<script lang="ts">
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";

  const missing = $derived(page.status === 404);
  const [title, text] = $derived.by(() => {
    if (missing) return [m.not_found_title(), m.not_found_text()];
    if (page.error?.message === "broken") return [m.broken_title(), m.broken_text()];
    return [m.no_answer_title(), m.no_answer_text()];
  });
</script>

<svelte:head>
  <title>{title} – Raff</title>
</svelte:head>

<main class="grid min-h-dvh place-content-center justify-items-center px-4 text-center">
  <h1 class="text-title font-semibold">{title}</h1>
  <p class="mt-2 mb-6 max-w-[44ch] text-balance text-mute">
    {text}
  </p>
  {#if missing}
    <a
      href="/"
      class="flex min-h-11.5 items-center rounded-control bg-button px-4.25 font-semibold text-button-ink hover:brightness-90"
    >
      {m.not_found_button()}
    </a>
  {:else}
    <Button look="main" onclick={() => location.reload()}>{m.try_again()}</Button>
  {/if}
</main>
