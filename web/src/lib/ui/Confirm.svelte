<script lang="ts">
  import { m } from "#lib/texts.ts";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    title,
    text,
    yes,
    no = m.cancel(),
    look = "danger",
    busy = false,
    error,
    onyes,
    onclose,
  }: {
    title: string;
    text?: string;
    /** What happens, in a word or two. */
    yes: string;
    no?: string;
    look?: "danger" | "main";
    busy?: boolean;
    error?: Error | null;
    onyes: () => void;
    onclose: () => void;
  } = $props();
</script>

<!-- Before something that cannot be taken back, or that takes long. -->
<Dialog {title} {onclose}>
  {#if text}<p class="text-mute">{text}</p>{/if}
  <div class={["grid gap-4", text ? "mt-5" : "mt-3"]}>
    <Trouble {error} />
    <div class="flex flex-wrap gap-3 *:flex-1">
      <Button onclick={onclose}>{no}</Button>
      <Button {look} {busy} onclick={onyes}>{yes}</Button>
    </div>
  </div>
</Dialog>
