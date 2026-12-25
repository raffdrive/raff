<script lang="ts">
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import { createOnlySso, type SsoSettings } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Row from "#lib/ui/Row.svelte";

  let { only, onlyIsFixed }: SsoSettings = $props();

  const save = createOnlySso();
  let asking = $state(false);
</script>

<Row
  icon={ShieldCheck}
  name={m.only_sso()}
  text="{only ? m.only_sso_on() : m.only_sso_off()}{onlyIsFixed ? ` · ${m.sso_fixed()}` : ''}"
  error={asking ? null : save.error}
>
  {#if !onlyIsFixed}
    <Button
      look="plain"
      aria-label="{only ? m.turn_off() : m.turn_on()}: {m.only_sso()}"
      busy={!asking && save.isPending}
      onclick={() => {
        save.reset();
        if (only) save.mutate({ data: { only: false } });
        else asking = true;
      }}
    >
      {only ? m.turn_off() : m.turn_on()}
    </Button>
  {/if}
</Row>

{#if asking}
  <Dialog title={m.only_sso_title()} onclose={() => (asking = false)}>
    <Form
      button={m.turn_on()}
      busy={save.isPending}
      error={save.error}
      onsend={() => save.mutate({ data: { only: true } }, { onSuccess: () => (asking = false) })}
      oncancel={() => (asking = false)}
    >
      <p>{m.only_sso_text()}</p>
      <p>{m.only_sso_without()}</p>
    </Form>
  </Dialog>
{/if}
