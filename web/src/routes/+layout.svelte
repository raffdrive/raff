<script lang="ts">
  import "../app.css";
  import { QueryClientProvider } from "@tanstack/svelte-query";
  import { keepChoices } from "#lib/choices.svelte.ts";
  import { client } from "#lib/client.ts";
  import { getLocale, getTextDirection } from "#lib/paraglide/runtime.js";

  let { children } = $props();

  keepChoices();
  document.documentElement.lang = getLocale();
  document.documentElement.dir = getTextDirection();
</script>

<QueryClientProvider {client}>
  {@render children()}
</QueryClientProvider>
