<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Sheet from "#lib/ui/Sheet.svelte";
  import type { Line } from "./actions.ts";
  import Details from "./Details.svelte";
  import type { Place } from "./entries.ts";

  let { items, place, onclose }: { items: Line[]; place: Place; onclose: () => void } = $props();

  const item = $derived(items[0]!);
</script>

<!-- The same as beside the list, where there is no room beside it. -->
<Sheet kind="side" title={m.details_of({ name: item.name })} {onclose}>
  {#snippet children(leave)}
    <div class="overflow-y-auto max-tablet:px-2 max-tablet:pb-6">
      <Details
        {item}
        {place}
        isBeside={!item.isFolder && item.id === place.opened}
        onclose={leave}
      />
      <div class="mt-3 grid px-4 tablet:hidden">
        <Button onclick={leave}>{m.close()}</Button>
      </div>
    </div>
  {/snippet}
</Sheet>
