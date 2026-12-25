<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
</script>

<svelte:head>
  <title>{m.my_files()} – Raff</title>
</svelte:head>

<h1 class="text-title font-semibold">{m.my_files()}</h1>
<div class="grid min-h-[50dvh] place-content-center text-center">
  <h2 class="text-subtitle font-semibold">{m.no_files_title()}</h2>
  <p class="mt-2 max-w-[44ch] text-balance text-mute">{m.no_files_text()}</p>
</div>
