<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import Bell from "#lib/Bell.svelte";
  import type { Place } from "#lib/files/entries.ts";
  import Folder from "#lib/files/Folder.svelte";
  import QuickAccess from "#lib/files/QuickAccess.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Badge from "#lib/ui/Badge.svelte";

  let { data } = $props();
</script>

<Folder id={data.me.folder}>
  {#snippet button()}
    <Bell isOnBar />
    <a
      href="/settings"
      aria-label={m.settings()}
      class="grid tap place-items-center rounded-control outline-bar-ink tablet:hidden"
    >
      <Badge name={data.me.name} />
    </a>
  {/snippet}
  {#snippet below(place: Place)}
    <a
      href="/search"
      class="-mx-4 -mt-6 mb-4 block bg-bar px-4 pt-0.5 pb-4 outline-offset-[-3px] outline-bar-ink tablet:hidden"
    >
      <span class="flex h-12 items-center gap-3 rounded-control bg-paper px-3.5 text-mute">
        <Search size={20} strokeWidth={1.75} aria-hidden="true" />
        {m.search()}
      </span>
    </a>
    <QuickAccess {place} />
  {/snippet}
</Folder>
