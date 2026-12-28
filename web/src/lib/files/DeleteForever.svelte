<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Confirm from "#lib/ui/Confirm.svelte";
  import { deleteForever, type Line } from "./actions.ts";

  let { items, onclose }: { items: Line[]; onclose: () => void } = $props();

  let busy = $state(false);
  let error = $state.raw<Error>();
  async function end() {
    busy = true;
    error = await deleteForever(items);
    busy = false;
    if (!error) onclose();
  }
</script>

<Confirm
  title={m.delete_title({ count: items.length, name: items[0]!.name })}
  text={m.delete_text()}
  yes={m.delete()}
  {busy}
  {error}
  onyes={end}
  {onclose}
/>
