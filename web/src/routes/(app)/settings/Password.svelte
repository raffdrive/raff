<script lang="ts">
  import KeyRound from "@lucide/svelte/icons/key-round";
  import { createChangePassword } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Row from "#lib/ui/Row.svelte";

  let { isSet, email }: { isSet: boolean; email: string } = $props();

  let open = $state(false);
  let old = $state("");
  let fresh = $state("");
  const change = createChangePassword();

  function start() {
    old = fresh = "";
    change.reset();
    open = true;
  }
</script>

<Row icon={KeyRound} name={m.password()} text={isSet ? m.is_set() : m.is_not_set()}>
  <Button
    look="plain"
    aria-label="{isSet ? m.change() : m.choose()}: {m.password()}"
    onclick={start}
  >
    {isSet ? m.change() : m.choose()}
  </Button>
  {#if open}
    <Dialog title={m.password_new()} onclose={() => (open = false)}>
      <Form
        button={m.save()}
        busy={change.isPending}
        error={change.error}
        onsend={() =>
          change.mutate(
            { data: { old: isSet ? old : undefined, new: fresh } },
            { onSuccess: () => (open = false) },
          )
        }
        oncancel={() => (open = false)}
      >
        <!-- For the password manager of the browser: whose password this is. -->
        <input class="hidden" autocomplete="username" value={email} readonly />
        {#if isSet}
          <Field
            label={m.password_old()}
            type="password"
            autocomplete="current-password"
            required
            bind:value={old}
          />
        {/if}
        <Field
          label={m.password_new()}
          hint="{m.password_rule()} {m.password_others()}"
          type="password"
          autocomplete="new-password"
          minlength={10}
          maxlength={200}
          required
          bind:value={fresh}
        />
      </Form>
    </Dialog>
  {/if}
</Row>
