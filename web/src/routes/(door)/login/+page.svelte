<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createLogin, createLoginWithCode } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import { logInWithPasskey, passkeysWork } from "#lib/passkey.ts";
  import { explainSso } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { data } = $props();
  let email = $state("");
  let password = $state("");
  let code = $state("");

  // Back to where they wanted to go, but only inside this Raff.
  const to = page.url.searchParams.get("to") ?? "/";
  const inside = URL.parse(to, location.origin)?.origin === location.origin ? to : "/";
  const another = page.url.searchParams.has("another");
  // The app is logged in already, and only wants to be sure who holds the phone.
  const isProof = /^\/app\?.*\bprove=/.test(to);
  const title = isProof ? m.prove_title() : m.log_in();
  const onSuccess = () => goto(inside);
  const problem = $derived(explainSso(page.url.searchParams.get("problem"), data.onlySso));

  const login = createLogin(() => ({
    mutation: { onSuccess: ({ needsCode }) => (needsCode ? undefined : onSuccess()) },
  }));
  const withCode = createLoginWithCode(() => ({ mutation: { onSuccess } }));
  const withPasskey = createMutation(() => ({ mutationFn: logInWithPasskey, onSuccess }));
  const needsCode = $derived(login.data?.needsCode);

  function back() {
    login.reset();
    withCode.reset();
    code = "";
  }
</script>

<svelte:head>
  <title>{title} – Raff</title>
</svelte:head>

{#if needsCode}
  <h1 class="text-title font-semibold">{m.code_title()}</h1>
  <div class="mt-7">
    <Form
      button={m.log_in()}
      busy={withCode.isPending}
      error={withCode.error}
      onsend={() => withCode.mutate({ data: { code } })}
      oncancel={back}
    >
      <!-- svelte-ignore a11y_autofocus (they just pressed the button that leads here) -->
      <Field
        label={m.code()}
        hint={m.code_or_recovery()}
        autocomplete="one-time-code"
        autocapitalize="none"
        spellcheck={false}
        autofocus
        required
        bind:value={code}
      />
    </Form>
  </div>
{:else if data.onlySso}
  <h1 class="text-title font-semibold">{title}</h1>
  {#if isProof}<p class="mt-2 text-mute">{m.app_proof_text()}</p>{/if}
  <div class="mt-7 grid gap-3">
    <Trouble text={problem} />
    <SsoButtons all={data.sso} only why="logIn" to={inside} {another} />
  </div>
{:else}
  <h1 class="text-title font-semibold">{title}</h1>
  {#if isProof}<p class="mt-2 text-mute">{m.app_proof_text()}</p>{/if}
  <div class="mt-7">
    <Form
      button={m.log_in()}
      busy={login.isPending}
      error={login.error}
      onsend={() => login.mutate({ data: { email, password } })}
    >
      <Trouble text={login.isIdle ? problem : undefined} />
      <Field label={m.email()} type="email" autocomplete="username" required bind:value={email} />
      <Field
        label={m.password()}
        type="password"
        autocomplete="current-password"
        required
        bind:value={password}
      />
    </Form>
  </div>
  <div class="mt-3 grid gap-3">
    {#if passkeysWork()}
      <Button type="button" busy={withPasskey.isPending} onclick={() => withPasskey.mutate()}>
        {m.passkey_use()}
      </Button>
    {/if}
    <SsoButtons all={data.sso} why="logIn" to={inside} {another} />
    <Trouble error={withPasskey.error} />
  </div>
{/if}
