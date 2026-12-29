<script lang="ts">
  import "../app.css";
  import { QueryClientProvider } from "@tanstack/svelte-query";
  import { onMount } from "svelte";
  import { keepChoices } from "#lib/choices.svelte.ts";
  import { client } from "#lib/client.ts";
  import Hints from "#lib/ui/Hints.svelte";

  let { children } = $props();

  keepChoices();
  // From app.html. Now there is something real to show.
  onMount(() => document.getElementById("frame")?.remove());
</script>

<!-- "Back" can bring an old page as it was, with a dead button or somebody who logged out. -->
<svelte:window onpageshow={({ persisted }) => persisted && location.reload()} />

<QueryClientProvider {client}>
  {@render children()}
</QueryClientProvider>
<Hints />
