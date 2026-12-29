<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { m } from "#lib/texts.ts";
  import { names } from "./search.ts";

  let { folder }: { /** The search begins in this one. */ folder?: { id: string; name: string } } =
    $props();
</script>

<!-- The phone has no room for a field on every screen. -->
<a
  href={folder ? `/search?in=${folder.id}` : "/search"}
  aria-label={folder ? m.search_in({ name: folder.name }) : m.search()}
  onclick={() => folder && names.set(`in${folder.id}`, folder.name)}
  class="-me-3 grid tap place-items-center rounded-control outline-offset-[-3px] outline-bar-ink tablet:hidden"
>
  <Search size={21} strokeWidth={1.75} aria-hidden="true" />
</a>
