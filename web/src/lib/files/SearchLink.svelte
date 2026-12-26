<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { m } from "#lib/paraglide/messages.js";
</script>

<!-- The phone has no room for a field on every screen. -->
<a
  href="/search"
  aria-label={m.search()}
  class="-me-3 grid size-11.5 shrink-0 place-items-center rounded-control outline-offset-[-3px] outline-bar-ink tablet:hidden"
>
  <Search size={21} strokeWidth={1.75} aria-hidden="true" />
</a>
