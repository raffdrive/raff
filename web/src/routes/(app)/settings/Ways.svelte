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
  import { m } from "#lib/paraglide/messages.js";
  import { addPasskey, passkeysWork } from "#lib/passkey.ts";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { ago, day } from "#lib/when.ts";
  import Codes from "./Codes.svelte";
  import Password from "./Password.svelte";

  let { me, sso }: { me: Me; sso: SsoButton[] } = $props();

  const ways = createWays();
  const add = createMutation(() => ({ mutationFn: addPasskey }));
  const remove = createRemovePasskey();
  let removing = $state<Passkey>();
  const disconnect = createDisconnect();
</script>

<!-- All the ways to log in. -->
<Loaded name="ways" query={ways} rows={3}>
  {#snippet children(ways)}
    <ul>
      <Password isSet={ways.hasPassword} email={me.email} />
      {#if ways.hasPassword}
        <Codes isOn={ways.hasCodes} left={ways.recoveryCodesLeft} />
      {/if}
      {#each ways.passkeys as passkey (passkey.id)}
        <Row
          icon={Fingerprint}
          name={m.passkey_of(passkey)}
          text="{passkey.lastUsedAt
            ? m.used({ when: ago(passkey.lastUsedAt) })
            : m.not_used()} · {m.added({
            day: day(passkey.createdAt),
          })}"
        >
          <Button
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
