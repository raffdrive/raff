<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { push, switchOn } from "#lib/push.svelte.ts";
  import Button from "#lib/ui/Button.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { person }: { person: string } = $props();

  const on = createMutation(() => ({ mutationFn: () => switchOn(person) }));
  const isOffered = $derived(
    choices.offerPush && push.isPossible && !push.isForbidden && !push.isOn,
  );
</script>

<!-- Asked once. After that it is in the settings. -->
{#if isOffered}
  <div class="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-panel bg-panel px-4 py-3">
    <div class="grid min-w-[min(15rem,100%)] flex-1 gap-1">
      <p>{m.push_offer()}</p>
      <Trouble text={on.error ? m.push_failed() : undefined} />
    </div>
    <div class="flex gap-1">
      <Button look="plain" onclick={() => (choices.offerPush = false)}>{m.not_now()}</Button>
      <Button busy={on.isPending} onclick={() => on.mutate()}>{m.switch_on()}</Button>
    </div>
  </div>
{/if}
