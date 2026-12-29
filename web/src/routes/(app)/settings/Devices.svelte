<script lang="ts">
  import Monitor from "@lucide/svelte/icons/monitor";
  import Network from "@lucide/svelte/icons/network";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import {
    createDevices,
    createEndDevice,
    createEndOtherDevices,
    type Device,
  } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import More from "#lib/ui/More.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { ago } from "#lib/when.ts";

  const isProgram = ({ kind }: Device) => kind === "webdav";
  /** What the button does, in a word. A program does not log in again, it is out for good. */
  const word = (device: Device) => (isProgram(device) ? m.remove() : m.log_out());
  const used = (device: Device) => {
    // Until then the address is the one of the browser that made the password.
    if (isProgram(device) && device.lastUsedAt === device.createdAt) return m.program_unused();
    const when = device.current ? m.this_device() : m.used({ when: ago(device.lastUsedAt) });
    return line([when, device.lastIp]);
  };
  const icon = (device: Device) =>
    isProgram(device) ? Network : /Android|iPhone|iPad/.test(device.name) ? Smartphone : Monitor;

  const devices = createDevices();
  // A lost device is only gone from the list when it is really logged out.
  const end = createEndDevice();
  const endOthers = createEndOtherDevices();

  let ending = $state.raw<Device>();
  let endsOthers = $state(false);
  function close() {
    ending = undefined;
    endsOthers = false;
    end.reset();
    endOthers.reset();
  }
</script>

<Loaded name="devices" query={devices} rows={2}>
  {#snippet children(devices)}
    <ul>
      {#each devices as device (device.id)}
        <Row icon={icon(device)} name={device.name} text={used(device)}>
          {#if !device.current}
            <Button
              look="plain"
              aria-label="{word(device)}: {device.name}"
              onclick={() => (ending = device)}
            >
              {word(device)}
            </Button>
          {/if}
        </Row>
      {/each}
      {#if devices.length > 2}
        <More>
          <Button look="plainDanger" onclick={() => (endsOthers = true)}>
            {m.log_out_others()}
          </Button>
        </More>
      {/if}
    </ul>
  {/snippet}
</Loaded>

{#if endsOthers}
  <Confirm
    title={m.log_out_others_title()}
    text={m.log_out_others_text()}
    yes={m.log_out()}
    busy={endOthers.isPending}
    error={endOthers.error}
    onyes={() => endOthers.mutate(undefined, { onSuccess: close })}
    onclose={close}
  />
{:else if ending}
  <Confirm
    title={
      isProgram(ending)
        ? m.program_remove_title({ name: ending.name })
        : m.log_out_device_title({ name: ending.name })
    }
    text={isProgram(ending) ? m.program_remove_text() : m.log_out_device_text()}
    yes={word(ending)}
    busy={end.isPending}
    error={end.error}
    onyes={() => end.mutate({ id: ending!.id }, { onSuccess: close })}
    onclose={close}
  />
{/if}
