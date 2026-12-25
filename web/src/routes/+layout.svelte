<script lang="ts">
  import "../app.css";
  import { keepChoices } from "#lib/choices.svelte.ts";
  import { getLocale, getTextDirection } from "#lib/paraglide/runtime.js";

  let { children } = $props();

  keepChoices();
  document.documentElement.lang = getLocale();
  document.documentElement.dir = getTextDirection();
</script>

{@render children()}
