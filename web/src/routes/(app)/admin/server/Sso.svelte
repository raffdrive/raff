<script lang="ts">
  import { createRemoveSso, createSaveSso, type SsoDetails } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Check from "#lib/ui/Check.svelte";
  import Copy from "#lib/ui/Copy.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";

  let { sso, address, onclose }: { sso?: SsoDetails; address: string; onclose: () => void } =
    $props();

  // svelte-ignore state_referenced_locally (the dialog starts with these values)
  const old = sso;
  let data = $state({
    name: old?.name ?? "",
    issuer: old?.issuer ?? "",
    clientId: old?.clientId ?? "",
    clientSecret: "",
    newPeople: old?.newPeople ?? false,
    isOn: old?.isOn ?? true,
  });
  let method = $state(old?.hasSecret === false ? "pkce" : "secret");
  const methods = [
    { value: "secret", name: m.sso_secret() },
    { value: "pkce", name: "PKCE" },
  ];
  let removing = $state(false);
  const save = createSaveSso();
  const remove = createRemoveSso();
</script>

<Dialog title={old?.name ?? m.sso_add()} {onclose}>
  {#if old && removing}
    <Form
      button={m.remove()}
      busy={remove.isPending}
      error={remove.error}
      onsend={() => remove.mutate({ id: old.id }, { onSuccess: onclose })}
      oncancel={() => (removing = false)}
    >
      <p>{m.sso_remove_text({ people: old.people })}</p>
    </Form>
  {:else}
    <p class="mb-1.5">{m.sso_callback()}</p>
    <Copy text="{address}/api/sso/callback" label={m.sso_callback()} />
    <div class="mt-6">
      <Form
        button={m.save()}
        busy={save.isPending}
        error={save.error}
        onsend={() =>
          save.mutate(
            {
              data: {
                ...data,
                clientSecret: data.clientSecret || undefined,
                withoutSecret: method === "pkce",
              },
            },
            { onSuccess: onclose },
          )
        }
        oncancel={onclose}
      >
        <Field label={m.name()} hint={m.sso_name_hint()} required bind:value={data.name} />
        <Field
          label={m.sso_issuer()}
          hint={data.issuer.startsWith("http://") ? m.sso_unsafe() : m.sso_issuer_hint()}
          type="url"
          readonly={!!old}
          required
          bind:value={data.issuer}
        />
        <Field
          label={m.sso_client()}
          autocomplete="off"
          autocapitalize="none"
          spellcheck={false}
          required
          bind:value={data.clientId}
        />
        <OneOf label={m.sso_method()} options={methods} bind:value={method} />
        {#if method === "pkce"}
          <p class="text-small text-mute">{m.sso_pkce_hint()}</p>
        {:else}
          <Field
            label={m.sso_secret()}
            hint={old && old.hasSecret !== false ? m.sso_secret_stays() : undefined}
            type="password"
            autocomplete="off"
            required={!old || old.hasSecret === false}
            bind:value={data.clientSecret}
          />
        {/if}
        <div class="grid gap-2">
          <Check
            label={m.sso_new_people()}
            hint={m.sso_new_people_hint()}
            bind:checked={data.newPeople}
          />
          <Check label={m.sso_is_on()} hint={m.sso_is_on_hint()} bind:checked={data.isOn} />
        </div>
      </Form>
    </div>
    {#if old}
      <div class="mt-6 grid border-t border-line pt-5">
        <Button look="danger" onclick={() => (removing = true)}>{m.remove()}</Button>
      </div>
    {/if}
  {/if}
</Dialog>
