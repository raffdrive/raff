<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import Building from "@lucide/svelte/icons/building";
  import Fingerprint from "@lucide/svelte/icons/fingerprint";
  import {
    createDisconnect,
    createRemovePasskey,
    createWays,
    type Me,
    type Passkey,
    type SsoButton,
  } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import { addPasskey, passkeysWork } from "#lib/passkey.ts";
  import { createTrip } from "#lib/sso.svelte.ts";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { ago, day } from "#lib/when.ts";
  import Codes from "./Codes.svelte";
  import Password from "./Password.svelte";

  let { me, sso, onlySso }: { me: Me; sso: SsoButton[]; onlySso: boolean } = $props();

  const ways = createWays();
  const add = createMutation(() => ({ mutationFn: addPasskey }));
  const remove = createRemovePasskey();
  let removing = $state<Passkey>();
  const disconnect = createDisconnect();
  const connect = createTrip(() => ({ why: "connect", to: "/settings" }));
</script>

<!-- All the ways to log in. -->
<Loaded name="ways" query={ways} rows={3}>
  {#snippet children(ways)}
    <ul>
      {#if !onlySso}
        <Password isSet={ways.hasPassword} email={me.email} />
        {#if ways.hasPassword}
          <Codes isOn={ways.hasCodes} left={ways.recoveryCodesLeft} />
        {/if}
        {#if passkeysWork() || ways.passkeys.length}
          <Row icon={Fingerprint} name={m.passkeys()} error={add.error}>
            {#if passkeysWork()}
              <Button
                look="plain"
                aria-label={m.passkey_add()}
                busy={add.isPending}
                onclick={() => add.mutate()}
              >
                {m.add()}
              </Button>
            {/if}
          </Row>
        {/if}
        {#each ways.passkeys as passkey (passkey.id)}
          <Row
            name={passkey.name}
            text={line([
              passkey.lastUsedAt ? m.used({ when: ago(passkey.lastUsedAt) }) : m.not_used(),
              m.added({ day: day(passkey.createdAt) }),
            ])}
          >
            <Button
              look="plain"
              aria-label="{m.remove()}: {m.passkey_of(passkey)}"
              onclick={() => {
                remove.reset();
                removing = passkey;
              }}
            >
              {m.remove()}
            </Button>
          </Row>
        {/each}
      {/if}
      {#each sso as { id, name } (id)}
        {const isMine = $derived(ways.sso.includes(id))}
        {const mayDisconnect = $derived(!onlySso || ways.sso.length > 1)}
        <Row
          icon={Building}
          {name}
          text={isMine && !mayDisconnect ? m.connected() : undefined}
          error={
            disconnect.variables?.id === id
              ? disconnect.error
              : connect.last === id
                ? connect.error
                : null
          }
        >
          {#if !isMine}
            <Button
              look="plain"
              aria-label={m.sso_connect({ name })}
              busy={connect.isOnTheWayTo(id)}
              onclick={() => connect.to(id)}
            >
              {m.connect()}
            </Button>
          {:else if mayDisconnect}
            <Button
              look="plain"
              aria-label="{m.disconnect()}: {name}"
              busy={disconnect.isPending && disconnect.variables.id === id}
              onclick={() => disconnect.mutate({ id })}
            >
              {m.disconnect()}
            </Button>
          {/if}
        </Row>
      {/each}
    </ul>
  {/snippet}
</Loaded>

{#if removing}
  <Dialog title={m.passkey_remove_title()} onclose={() => (removing = undefined)}>
    <Form
      button={m.remove()}
      busy={remove.isPending}
      error={remove.error}
      onsend={() =>
        remove.mutate({ id: removing!.id }, { onSuccess: () => (removing = undefined) })
      }
      oncancel={() => (removing = undefined)}
    >
      <p>{m.passkey_remove_text(removing)}</p>
    </Form>
  </Dialog>
{/if}
