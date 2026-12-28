<script lang="ts">
  import Mail from "@lucide/svelte/icons/mail";
  import {
    createMailSettings,
    createRemoveMail,
    createSaveMail,
    createTestMail,
    type MailServer,
  } from "#lib/api/index.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";

  let { email }: { /** The test goes there. */ email: string } = $props();

  // A mail server can take a while to answer.
  const request = { patience: 60_000 };
  const settings = createMailSettings();
  const save = createSaveMail(() => ({ request }));
  const test = createTestMail(() => ({ request }));
  const remove = createRemoveMail();

  let isOpen = $state(false);
  let isRemoving = $state(false);
  let data = $state({
    host: "",
    port: "",
    security: "tls" as MailServer["security"] & string,
    user: "",
    password: "",
    from: "",
  });
  const usual = { tls: "465", starttls: "587", none: "25" };
  const kinds = [
    { value: "tls", name: "TLS" },
    { value: "starttls", name: "STARTTLS" },
    { value: "none", name: m.mail_unsafe() },
  ] as const;

  function open(old?: MailServer | null) {
    save.reset();
    isRemoving = false;
    data = {
      host: old?.host ?? "",
      port: old?.port ? String(old.port) : "",
      security: old?.security ?? "tls",
      user: old?.user ?? "",
      password: "",
      from: old?.from ?? "",
    };
    isOpen = true;
  }
  const close = () => (isOpen = false);
  const sent = () => tell({ text: m.mail_sent({ email }) });
</script>

<Section title={m.mail()} text={m.mail_text()}>
  <Loaded name="mail" query={settings} rows={1}>
    {#snippet children({ server, isFixed, trouble })}
      <ul>
        <Row
          icon={Mail}
          name={server?.from ?? m.mail_none()}
          text={
            server
              ? [server.host, isFixed && m.sso_fixed()].filter(Boolean).join(" · ")
              : m.mail_none_text()
          }
          error={test.error}
          trouble={test.error || !trouble ? null : m.mail_trouble({ why: trouble })}
        >
          {#if server}
            <Button
              look="plain"
              busy={test.isPending}
              onclick={() => test.mutate(undefined, { onSuccess: sent })}
            >
              {m.mail_test()}
            </Button>
          {/if}
          {#if !isFixed}
            <Button
              look="plain"
              aria-label="{server ? m.change() : m.set_up()}: {m.mail()}"
              onclick={() => open(server)}
            >
              {server ? m.change() : m.set_up()}
            </Button>
          {/if}
        </Row>
      </ul>
    {/snippet}
  </Loaded>
</Section>

{#if isOpen}
  <Dialog title={m.mail()} onclose={close}>
    {#if isRemoving}
      <Form
        button={m.remove()}
        busy={remove.isPending}
        error={remove.error}
        onsend={() => remove.mutate(undefined, { onSuccess: close })}
        oncancel={() => (isRemoving = false)}
      >
        <p>{m.mail_remove_text()}</p>
      </Form>
    {:else}
      <Form
        button={m.mail_save()}
        busy={save.isPending}
        error={save.error}
        onsend={() =>
          save.mutate(
            {
              data: {
                ...data,
                port: data.port ? Number(data.port) : null,
                password: data.password || null,
              },
            },
            {
              onSuccess: () => {
                close();
                sent();
              },
            },
          )
        }
        oncancel={close}
      >
        <Field
          label={m.mail_from()}
          hint={m.mail_from_hint()}
          type="email"
          autocomplete="off"
          required
          bind:value={data.from}
        />
        <Field
          label={m.mail_host()}
          placeholder="smtp.example.com"
          autocomplete="off"
          autocapitalize="none"
          spellcheck={false}
          required
          bind:value={data.host}
        />
        <OneOf label={m.mail_security()} options={kinds} bind:value={data.security} />
        <Field
          label={m.mail_port()}
          placeholder={usual[data.security]}
          type="number"
          min="1"
          max="65535"
          inputmode="numeric"
          bind:value={data.port}
        />
        <Field
          label={m.mail_user()}
          autocomplete="off"
          autocapitalize="none"
          spellcheck={false}
          bind:value={data.user}
        />
        <Field
          label={m.password()}
          hint={settings.data?.server?.user ? m.sso_secret_stays() : undefined}
          type="password"
          autocomplete="off"
          bind:value={data.password}
        />
      </Form>
      {#if settings.data?.server}
        <div class="mt-6 grid border-t border-line pt-5">
          <Button look="danger" onclick={() => (isRemoving = true)}>{m.remove()}</Button>
        </div>
      {/if}
    {/if}
  </Dialog>
{/if}
