<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { m } from "#lib/paraglide/messages.js";
  import { push, switchOff, switchOn } from "#lib/push.svelte.ts";
  import Check from "#lib/ui/Check.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { person }: { person: string } = $props();

  const change = createMutation(() => ({
    mutationFn: (on: boolean) => (on ? switchOn(person) : switchOff()),
  }));
  const isOn = $derived(change.isPending ? change.variables : push.isOn);
  // An iPad says that it is a Mac, but no Mac has a screen to touch.
  const isApple =
    /iPhone|iPad/.test(navigator.userAgent) ||
    (/Mac/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
  const hint = $derived.by(() => {
    if (!isSecureContext) return m.push_https();
    if (!push.isPossible) return isApple ? m.push_apple() : m.push_not_here();
    return push.isForbidden ? m.push_forbidden() : m.push_text();
  });
</script>

<!-- Notifications on this device, also while Raff is not open. -->
<Check
  label={m.push()}
  {hint}
  disabled={!push.isPossible || push.isForbidden}
  bind:checked={() => isOn, (on) => change.mutate(on)}
/>
<Trouble text={change.error ? m.push_failed() : undefined} />
