<script lang="ts">
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import List from "@lucide/svelte/icons/list";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";

  const change = () => (choices.view = choices.view === "list" ? "tiles" : "list");
</script>

<!-- One switch: a press anywhere on it changes the view. The phone shows only what you would get. -->
<button
  type="button"
  aria-label={choices.view === "list" ? m.view_tiles() : m.view_list()}
  onclick={change}
  class="flex shrink-0 rounded-control p-0.75 text-soft-ink max-tablet:size-11 max-tablet:place-content-center max-tablet:items-center tablet:bg-soft"
>
  {#each
    [
      { view: "list", Icon: List },
      { view: "tiles", Icon: LayoutGrid },
    ] as { view, Icon } (view)
  }
    <span
      data-on={choices.view === view}
      class="grid place-items-center rounded-[8px] transition-colors data-[on=true]:max-tablet:hidden tablet:h-10 tablet:w-11 tablet:data-[on=true]:bg-button tablet:data-[on=true]:text-button-ink"
    >
      <Icon size={19} strokeWidth={1.75} aria-hidden="true" />
    </span>
  {/each}
</button>
