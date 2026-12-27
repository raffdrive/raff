<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import type { Line } from "./actions.ts";
  import Details from "./Details.svelte";
  import type { Place } from "./entries.ts";

  let { items, place, onclose }: { items: Line[]; place: Place; onclose: () => void } = $props();
</script>

<!-- The same as beside the list, where there is no room beside it. -->
<Dialog kind="drawer" title={m.details_of({ name: items[0]!.name })} {onclose}>
  <div class="-mx-4"><Details item={items[0]!} {place} /></div>
  <div class="mt-3 grid"><Button onclick={onclose}>{m.close()}</Button></div>
</Dialog>
