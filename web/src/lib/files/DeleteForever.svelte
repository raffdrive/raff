<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Confirm from "#lib/ui/Confirm.svelte";
  import { deleteForever, type Line } from "./actions.ts";

  let { items, onclose }: { items: Line[]; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally (one window is about these files)
  let left = $state.raw(items);
  let busy = $state(false);
  let error = $state.raw<Error>();
  async function end() {
    busy = true;
    const failed = await deleteForever(left);
    busy = false;
    if (!failed.length) return onclose();
    // Once more is only about these.
    left = failed.map(({ one }) => one);
    error = failed[0]!.error;
  }
</script>

<Confirm
  title={m.delete_title({ count: left.length, name: left[0]!.name })}
  text={m.delete_text()}
  yes={m.delete()}
  {busy}
  {error}
  onyes={end}
  {onclose}
/>
