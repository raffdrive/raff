<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Title from "#lib/ui/Title.svelte";
</script>

<Title text={m.my_files()} />
<div class="grid min-h-[50dvh] place-content-center text-center">
  <h2 class="text-subtitle font-semibold">{m.no_files_title()}</h2>
  <p class="mt-2 max-w-[44ch] text-balance text-mute">{m.no_files_text()}</p>
</div>
