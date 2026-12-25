<script lang="ts">
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Copy from "#lib/ui/Copy.svelte";

  let { name, link, onclose }: { name: string; link: string; onclose: () => void } = $props();

  // Phones share a link directly to a chat. Whoever changes their mind there did nothing wrong.
  const share = () => navigator.share({ url: link }).catch(() => {});
</script>

<!-- The dialog has something new to say, so a screen reader goes on here. -->
<p class="mb-4 text-mute outline-none" tabindex="-1" {@attach (text) => text.focus()}>
  {m.link_text({ name })}
</p>
<Copy text={link} label={m.link()} />
<div class="mt-5 flex flex-wrap gap-3 *:flex-1">
  <Button onclick={onclose}>{m.close()}</Button>
  {#if "share" in navigator}<Button look="main" onclick={share}>{m.share()}</Button>{/if}
</div>
