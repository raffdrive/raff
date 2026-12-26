<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    title,
    text,
    yes,
    no = m.cancel(),
    busy = false,
    error,
    onyes,
    onclose,
  }: {
    title: string;
    text: string;
    /** What happens, in a word or two. */
    yes: string;
    no?: string;
    busy?: boolean;
    error?: Error | null;
    onyes: () => void;
    onclose: () => void;
  } = $props();
</script>

<!-- Before something that cannot be taken back. -->
<Dialog {title} {onclose}>
  <p class="text-mute">{text}</p>
  <div class="mt-5 grid gap-4">
    <Trouble {error} />
    <div class="flex flex-wrap gap-3 *:flex-1">
      <Button onclick={onclose}>{no}</Button>
      <Button look="danger" {busy} onclick={onyes}>{yes}</Button>
    </div>
  </div>
</Dialog>
