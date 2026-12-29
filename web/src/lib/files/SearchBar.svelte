<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import Replace from "@lucide/svelte/icons/replace";
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { onMount, untrack } from "svelte";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import type { Reading } from "./reading.svelte.ts";

  let {
    reading,
    found,
    onsearch,
    onmove,
    onreplace,
  }: {
    reading: Reading;
    /** Nothing while it looks for them. */
    found?: { current: number; total: number };
    /** Any of these. Without words it is over. */
    onsearch: (words: string[], isExact: boolean) => void;
    /** To the next one, or to the one before. */
    onmove: (isBack: boolean) => void;
    /** Only where somebody can write. */
    onreplace?: (words: string, isAll: boolean) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (somebody can write something else there)
  let words = $state(reading.wanted.join(" "));
  let other = $state("");
  let isExact = $state(false);
  // An iPhone makes the whole page bigger when somebody writes in smaller letters.
  const field =
    "h-11.5 flex-1 bg-transparent px-2 outline-none max-tablet:text-[1rem] [&::-webkit-search-cancel-button]:hidden";
  // "autofocus" does nothing where a dialog already has the keyboard.
  // What a search found needs no keyboard, and on the phone that would cover it.
  const focus = (box: HTMLElement) => untrack(() => !words && box.focus()) as void;
  const look = () => onsearch(words ? [words] : [], isExact);
  onMount(() => {
    if (reading.wanted.length) onsearch(reading.wanted, isExact);
  });
  function close() {
    reading.isSearching = false;
    words = "";
    look();
  }
</script>

<!-- The browser itself only finds words where something is drawn already. -->
<svelte:window
  onkeydown={(event) => {
    if (!(event.ctrlKey || event.metaKey) || event.key !== "f") return;
    if (reading.isCovered()) return;
    event.preventDefault();
    reading.isSearching = true;
  }}
/>

{#if reading.isSearching}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (keys for what the buttons do) -->
  <form
    role="search"
    onsubmit={(event) => {
      event.preventDefault();
      onmove(false);
    }}
    onkeydown={(event) => {
      if (event.key === "Enter" && event.shiftKey) onmove(true);
      else if (event.key === "Escape") close();
      else return;
      event.preventDefault();
      event.stopPropagation();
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
      oninput={look}
      class={[field, "min-w-16"]}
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
    {#if onreplace}
      <div class="flex basis-full flex-wrap items-center gap-x-1">
        <Replace size={19} strokeWidth={1.75} class="shrink-0 text-mute" aria-hidden="true" />
        <input
          type="text"
          aria-label={m.replace_with()}
          placeholder={m.replace_with()}
          bind:value={other}
          class={[field, "min-w-24"]}
        />
        <button
          type="button"
          title={m.match_case()}
          aria-label={m.match_case()}
          aria-pressed={isExact}
          onclick={() => {
            isExact = !isExact;
            look();
          }}
          class="grid tap place-items-center rounded-control font-semibold text-mute hover:bg-soft aria-pressed:bg-selected aria-pressed:text-ink"
        >
          Aa
        </button>
        <Button look="plain" disabled={!found?.total} onclick={() => onreplace(other, false)}>
          {m.replace()}
        </Button>
        <Button look="plain" disabled={!found?.total} onclick={() => onreplace(other, true)}>
          {m.replace_all()}
        </Button>
      </div>
    {/if}
  </form>
{/if}
