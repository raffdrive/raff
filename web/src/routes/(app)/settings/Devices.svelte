<script lang="ts">
  import Monitor from "@lucide/svelte/icons/monitor";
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
        <Row
          icon={/Android|iPhone|iPad/.test(device.name) ? Smartphone : Monitor}
          name={device.name}
          text={line([
            device.current ? m.this_device() : m.used({ when: ago(device.lastUsedAt) }),
            device.lastIp,
          ])}
        >
          {#if !device.current}
            <Button
              look="plain"
              aria-label="{m.log_out()}: {device.name}"
              onclick={() => (ending = device)}
            >
              {m.log_out()}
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
    text={m.log_out_device_text()}
    yes={m.log_out()}
    busy={endOthers.isPending}
    error={endOthers.error}
    onyes={() => endOthers.mutate(undefined, { onSuccess: close })}
    onclose={close}
  />
{:else if ending}
  <Confirm
    title={m.log_out_device_title({ name: ending.name })}
    text={m.log_out_device_text()}
    yes={m.log_out()}
    busy={end.isPending}
    error={end.error}
    onyes={() => end.mutate({ id: ending!.id }, { onSuccess: close })}
    onclose={close}
  />
{/if}
