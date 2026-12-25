<script lang="ts">
  import Monitor from "@lucide/svelte/icons/monitor";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import { createDevices, createEndDevice, createEndOtherDevices } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { ago } from "#lib/when.ts";

  const devices = createDevices();
  // A lost device is only gone from the list when it is really logged out.
  const end = createEndDevice();
  const endOthers = createEndOtherDevices();
</script>

<Loaded name="devices" query={devices} rows={2}>
  {#snippet children(devices)}
    <ul>
      {#each devices as { id, name, current, lastUsedAt, lastIp } (id)}
        <Row
          icon={/Android|iPhone|iPad/.test(name) ? Smartphone : Monitor}
          {name}
          text="{current ? m.this_device() : m.used({ when: ago(lastUsedAt) })} · {lastIp}"
          error={end.variables?.id === id ? end.error : null}
        >
          {#if !current}
            <Button
              aria-label="{m.log_out()}: {name}"
              busy={end.isPending && end.variables.id === id}
              onclick={() => end.mutate({ id })}
            >
              {m.log_out()}
            </Button>
          {/if}
        </Row>
      {/each}
    </ul>
    {#if devices.length > 2}
      <div class="mt-4 grid gap-3 tablet:justify-items-start">
        <Button look="danger" busy={endOthers.isPending} onclick={() => endOthers.mutate()}>
          {m.log_out_others()}
        </Button>
        <Trouble error={endOthers.error} />
      </div>
    {/if}
  {/snippet}
</Loaded>
