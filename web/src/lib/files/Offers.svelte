<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import { goto } from "$app/navigation";
  import type { Offer } from "#lib/api/index.ts";
  import { countOf } from "#lib/size.ts";
  import { line, m } from "#lib/texts.ts";
  import { searchWith } from "./search.ts";

  let {
    offers,
    isOld,
  }: { offers: Offer[]; /** For the words from a moment ago. */ isOld: boolean } = $props();
</script>

<!-- Words that could be filters. Until somebody takes one, they are only words. -->
<div
  role="group"
  aria-label={m.offers()}
  aria-busy={isOld || undefined}
  class="flex min-w-0 items-center gap-2 overflow-x-auto [scrollbar-width:none] max-tablet:-me-4 max-tablet:pe-4 aria-busy:opacity-50 aria-busy:transition-opacity aria-busy:delay-150"
>
  <span class="shrink-0 text-mute max-tablet:hidden">{m.offers()}</span>
  {#each offers as offer, index (offer.filters.map(({ filter, value }) => filter + value).join())}
    <!-- The field for searching says the first one, because "Tab" takes it. -->
    <button
      type="button"
      id={index ? undefined : "offer"}
      onclick={() => goto(searchWith(offer), { reset: false })}
      class="flex h-11 shrink-0 items-center gap-1.5 rounded-control border border-dashed border-field px-3 font-medium outline-offset-[-3px] hover:bg-soft"
    >
      <Plus size={16} strokeWidth={2} class="text-accent" aria-hidden="true" />
      <bdi>
        {line(
          offer.filters.map(({ label }) => label),
          ", ",
        )}
      </bdi>
      <span class="ps-1 font-normal text-mute">{countOf(offer.count, offer.isMore)}</span>
      {#if !index}
        <kbd
          class="ms-1 rounded-icon border border-line px-1.5 font-sans text-small font-normal text-mute max-tablet:hidden pointer-coarse:hidden"
        >
          Tab
        </kbd>
      {/if}
    </button>
  {/each}
</div>
