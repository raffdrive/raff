<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { m } from "#lib/paraglide/messages.js";
  import IconButton from "#lib/ui/IconButton.svelte";
  import type { Reading } from "./reading.svelte.ts";

  let {
    reading,
    found,
    onsearch,
    onmove,
  }: {
    reading: Reading;
    /** Nothing while it looks for them. */
    found?: { current: number; total: number };
    /** Without words it is over. */
    onsearch: (words: string) => void;
    /** To the next one, or to the one before. */
    onmove: (isBack: boolean) => void;
  } = $props();

  let words = $state("");
  // "autofocus" does nothing where a dialog already has the keyboard.
  const focus = (field: HTMLElement) => field.focus();
  function close() {
    reading.isSearching = false;
    words = "";
    onsearch("");
  }
</script>

<!-- The browser itself only finds words where something is drawn already. -->
<svelte:window
  onkeydown={(event) => {
    if (!(event.ctrlKey || event.metaKey) || event.key !== "f") return;
    event.preventDefault();
    reading.isSearching = true;
  }}
/>

{#if reading.isSearching}
  <form
    role="search"
    onsubmit={(event) => {
      event.preventDefault();
      onmove(false);
    }}
    class="flex flex-wrap items-center gap-x-1 border-y border-line bg-paper px-4 py-1.5"
  >
    <Search size={19} strokeWidth={1.75} class="shrink-0 text-mute" aria-hidden="true" />
    <input
      type="search"
      {@attach focus}
      aria-label={m.pdf_search()}
      placeholder={m.pdf_search()}
      bind:value={words}
      oninput={() => onsearch(words)}
      onkeydown={(event) => {
        if (event.key === "Enter" && event.shiftKey) {
          event.preventDefault();
          onmove(true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          close();
        }
      }}
      class="h-11.5 min-w-16 flex-1 bg-transparent px-2 outline-none [&::-webkit-search-cancel-button]:hidden"
    />
    <p role="status" class="shrink-0 text-mute">
      {#if words && found}
        {found.total ? m.pdf_found(found) : m.pdf_not_found()}
      {:else if words}
        <span class="transition-opacity delay-300 starting:opacity-0">{m.pdf_searching()}</span>
      {/if}
    </p>
    <IconButton
      icon={ChevronUp}
      label={m.pdf_found_before()}
      disabled={!found?.total}
      onclick={() => onmove(true)}
    />
    <IconButton
      icon={ChevronDown}
      label={m.pdf_found_next()}
      disabled={!found?.total}
      onclick={() => onmove(false)}
    />
    <IconButton icon={X} label={m.close()} onclick={close} />
  </form>
{/if}
