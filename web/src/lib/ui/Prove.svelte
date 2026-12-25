<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { page } from "$app/state";
  import { createConfirm, createWays, type SsoButton } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { passkeysWork, proveWithPasskey } from "#lib/passkey.ts";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import Field from "./Field.svelte";
  import Form from "./Form.svelte";
  import Loaded from "./Loaded.svelte";
  import SsoButtons from "./SsoButtons.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    done,
    sso,
    onlySso,
  }: { done: (proved: boolean) => void; sso: SsoButton[]; onlySso: boolean } = $props();

  let password = $state("");
  const ways = createWays();
  const onSuccess = () => done(true);
  const withPassword = createConfirm(() => ({ mutation: { onSuccess } }));
  const withPasskey = createMutation(() => ({ mutationFn: proveWithPasskey, onSuccess }));
</script>

<Dialog title={m.prove_title()} onclose={() => done(false)}>
  <p class="mb-5 text-mute">{m.prove_text()}</p>
  <Loaded name="prove" query={ways}>
    {#snippet shape()}
      <span class="bone h-3 w-24"></span>
      <span class="bone mt-2.5 h-11.5 rounded-control"></span>
      <span class="bone mt-5 h-11.5 rounded-control"></span>
    {/snippet}
    {#snippet children({ hasPassword, passkeys, sso: mine })}
      <!-- Whoever has no SSO yet still has to get to the button that connects one. -->
      {const others = $derived(!onlySso || !mine.length)}
      {#if others && hasPassword}
        <Form
          button={m.go_on()}
          busy={withPassword.isPending}
          error={withPassword.error}
          onsend={() => withPassword.mutate({ data: { password } })}
        >
          <Field
            label={m.password()}
            type="password"
            autocomplete="current-password"
            required
            bind:value={password}
          />
        </Form>
      {/if}
      <div class="mt-3 grid gap-3">
        {#if others && passkeys.length && passkeysWork()}
          <Button type="button" busy={withPasskey.isPending} onclick={() => withPasskey.mutate()}>
            {m.passkey_use()}
          </Button>
          <Trouble error={withPasskey.error} />
        {/if}
        {#if mine.length}
          <SsoButtons
            all={sso.filter(({ id }) => mine.includes(id))}
            why="confirm"
            to="{page.url.pathname}?proved"
          />
          <p class="text-small text-mute">{m.prove_sso()}</p>
        {/if}
      </div>
    {/snippet}
  </Loaded>
  <div class="mt-3 grid"><Button onclick={() => done(false)}>{m.cancel()}</Button></div>
</Dialog>
