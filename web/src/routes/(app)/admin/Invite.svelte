<script lang="ts">
  import { createInvite } from "#lib/api/index.ts";
  import { MAILS } from "#lib/ask.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Check from "#lib/ui/Check.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Invited from "./Invited.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let data = $state({ name: "", email: "", isAdmin: false });
  const invite = createInvite(() => ({ request: MAILS }));
</script>

<Dialog title={m.invite_title()} {onclose}>
  {#if invite.data}
    <Invited name={data.name} email={data.email} {...invite.data} {onclose} />
  {:else}
    <Form
      button={m.invite()}
      busy={invite.isPending}
      error={invite.error}
      onsend={() => invite.mutate({ data })}
      oncancel={onclose}
    >
      <Field label={m.name()} autocomplete="off" maxlength={200} required bind:value={data.name} />
      <Field label={m.email()} type="email" autocomplete="off" required bind:value={data.email} />
      <Check label={m.is_admin()} hint={m.is_admin_hint()} bind:checked={data.isAdmin} />
    </Form>
  {/if}
</Dialog>
