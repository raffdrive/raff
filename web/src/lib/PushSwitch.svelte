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
  const isApple = /iPhone|iPad/.test(navigator.userAgent);
  const hint = $derived.by(() => {
    if (!push.isPossible) return isApple ? m.push_apple() : m.push_not_here();
    return push.isForbidden ? m.push_forbidden() : m.push_text();
  });
</script>

<!-- Messages on this device, also while Raff is not open. -->
<Check
  label={m.push()}
  {hint}
  disabled={!push.isPossible || push.isForbidden}
  bind:checked={() => isOn, (on) => change.mutate(on)}
/>
<Trouble text={change.error ? m.push_failed({ why: change.error.message }) : undefined} />
