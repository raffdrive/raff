<script lang="ts">
  import Monitor from "@lucide/svelte/icons/monitor";
  import Network from "@lucide/svelte/icons/network";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import { createEndDevice, type Device } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { ago } from "#lib/when.ts";
  import { isProgram } from "./program.ts";

  let { device }: { device: Device } = $props();

  /** What the button does, in a word. A program does not log in again, it is out for good. */
  const word = $derived(isProgram(device) ? m.remove() : m.log_out());
  const icon = $derived(
    isProgram(device) ? Network : /Android|iPhone|iPad/.test(device.name) ? Smartphone : Monitor,
  );
  const used = $derived.by(() => {
    // Until then the address is the one of the browser that made the password.
    if (isProgram(device) && device.lastUsedAt === device.createdAt) return m.program_unused();
    const when = device.current ? m.this_device() : m.used({ when: ago(device.lastUsedAt) });
    return line([when, device.lastIp]);
  });

  // A lost device is only gone from the list when it is really logged out.
  const end = createEndDevice();
  let isEnding = $state(false);
  function close() {
    isEnding = false;
    end.reset();
  }
</script>

<Row {icon} name={device.name} text={used}>
  {#if !device.current}
    <Button look="plain" aria-label="{word}: {device.name}" onclick={() => (isEnding = true)}>
      {word}
    </Button>
  {/if}
</Row>

{#if isEnding}
  <Confirm
    title={
      isProgram(device)
        ? m.program_remove_title({ name: device.name })
        : m.log_out_device_title({ name: device.name })
    }
    text={isProgram(device) ? m.program_remove_text() : m.log_out_device_text()}
    yes={word}
    busy={end.isPending}
    error={end.error}
    onyes={() => end.mutate({ id: device.id }, { onSuccess: close })}
    onclose={close}
  />
{/if}
