<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import Building from "@lucide/svelte/icons/building";
  import Fingerprint from "@lucide/svelte/icons/fingerprint";
  import {
    createDisconnect,
    createRemovePasskey,
    createWays,
    type Me,
    type SsoButton,
  } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { addPasskey, passkeysWork } from "#lib/passkey.ts";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { ago } from "#lib/when.ts";
  import Codes from "./Codes.svelte";
  import Password from "./Password.svelte";

  let { me, sso }: { me: Me; sso: SsoButton[] } = $props();

  const ways = createWays();
  const add = createMutation(() => ({ mutationFn: addPasskey }));
  const remove = createRemovePasskey();
  const disconnect = createDisconnect();
</script>

<!-- All the ways to log in. -->
<Loaded query={ways} rows={2}>
  {#snippet children(ways)}
    <ul>
      <Password isSet={ways.hasPassword} email={me.email} />
      {#if ways.hasPassword}
        <Codes isOn={ways.hasCodes} left={ways.recoveryCodesLeft} />
      {/if}
      {#each ways.passkeys as { id, name, lastUsedAt } (id)}
        <Row
          icon={Fingerprint}
          name={m.passkey_of({ name })}
          text={lastUsedAt ? m.used({ when: ago(lastUsedAt) }) : m.not_used()}
          error={remove.variables?.id === id ? remove.error : null}
        >
          <Button
            aria-label="{m.remove()}: {m.passkey_of({ name })}"
            busy={remove.isPending && remove.variables.id === id}
            onclick={() => remove.mutate({ id })}
          >
            {m.remove()}
          </Button>
        </Row>
      {/each}
      {#each sso as { id, name } (id)}
        {#if ways.sso.includes(id)}
          <Row
            icon={Building}
            {name}
            text={m.connected()}
            error={disconnect.variables?.id === id ? disconnect.error : null}
          >
            <Button
              aria-label="{m.disconnect()}: {name}"
              busy={disconnect.isPending && disconnect.variables.id === id}
              onclick={() => disconnect.mutate({ id })}
            >
              {m.disconnect()}
            </Button>
          </Row>
        {/if}
      {/each}
    </ul>
    <div class="mt-4 grid gap-3 tablet:justify-items-start">
      <Trouble error={add.error} />
      {#if passkeysWork()}
        <Button busy={add.isPending} onclick={() => add.mutate()}>
          <Fingerprint size={19} strokeWidth={1.75} aria-hidden="true" />
          {m.passkey_add()}
        </Button>
      {/if}
      <SsoButtons
        all={sso.filter(({ id }) => !ways.sso.includes(id))}
        why="connect"
        to="/settings"
      />
    </div>
  {/snippet}
</Loaded>
