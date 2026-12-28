<script lang="ts">
  import {
    type Change,
    createChangePerson,
    createInviteAgain,
    type Person,
  } from "#lib/api/index.ts";
  import { MAILS } from "#lib/ask.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Check from "#lib/ui/Check.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Invited from "./Invited.svelte";

  let { person, isMe, onclose }: { person: Person; isMe: boolean; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally (the dialog starts with these values)
  const { id, name, email, isAdmin, isOff } = person;
  let data = $state({ name, email, isAdmin, isOff });
  // Only what is different here. Another admin may have changed the rest in the meantime.
  const changes: Change = $derived({
    name: data.name === name ? undefined : data.name,
    email: data.email === email ? undefined : data.email,
    isAdmin: data.isAdmin === isAdmin ? undefined : data.isAdmin,
    isOff: data.isOff === isOff ? undefined : data.isOff,
  });
  const isChanged = $derived(Object.values(changes).some((value) => value !== undefined));
  const change = createChangePerson();
  const link = createInviteAgain(() => ({ request: MAILS }));
</script>

<Dialog title={name} {onclose}>
  {#if link.data}
    <Invited {name} {email} {...link.data} {onclose} />
  {:else}
    <Form
      button={m.save()}
      busy={change.isPending}
      error={change.error}
      onsend={() =>
        isChanged ? change.mutate({ id, data: changes }, { onSuccess: onclose }) : onclose()
      }
      oncancel={onclose}
    >
      <Field label={m.name()} autocomplete="off" maxlength={200} required bind:value={data.name} />
      <Field label={m.email()} type="email" autocomplete="off" required bind:value={data.email} />
      <div class="grid gap-2">
        <Check
          label={m.is_admin()}
          hint={isMe ? m.not_yourself() : m.is_admin_hint()}
          disabled={isMe}
          bind:checked={data.isAdmin}
        />
        {#if !isMe}
          <Check label={m.is_off()} hint={m.is_off_hint()} bind:checked={data.isOff} />
        {/if}
      </div>
    </Form>
    {#if !isMe && !isOff}
      <div class="mt-6 grid gap-3 border-t border-line pt-5">
        <p class="text-mute">{isChanged ? m.link_new_save() : m.link_new_text()}</p>
        <Button disabled={isChanged} busy={link.isPending} onclick={() => link.mutate({ id })}>
          {m.link_new()}
        </Button>
        <Trouble error={link.error} />
      </div>
    {/if}
  {/if}
</Dialog>
