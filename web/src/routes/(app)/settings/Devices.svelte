<script lang="ts">
  import { createDevices, createEndOtherDevices } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import More from "#lib/ui/More.svelte";
  import DeviceRow from "./DeviceRow.svelte";
  import { isProgram } from "./program.ts";

  const devices = createDevices();
  const endOthers = createEndOtherDevices();

  let endsOthers = $state(false);
  function close() {
    endsOthers = false;
    endOthers.reset();
  }
</script>

<Loaded name="devices" query={devices} rows={2}>
  {#snippet children(devices)}
    <ul>
      <!-- Programs stand under "Network drive". -->
      {#each devices.filter((it) => !isProgram(it)) as device (device.id)}
        <DeviceRow {device} />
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
{/if}
