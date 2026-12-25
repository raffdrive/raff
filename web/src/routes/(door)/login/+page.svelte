<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createLogin, createLoginWithCode } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { logInWithPasskey, passkeysWork } from "#lib/passkey.ts";
  import { explainSso } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { data } = $props();
  let email = $state("");
  let password = $state("");
  let code = $state("");

  // Back to where they wanted to go, but only inside this Raff.
  const to = page.url.searchParams.get("to") ?? "/";
  const inside = new URL(to, location.origin).origin === location.origin ? to : "/";
  const onSuccess = () => goto(inside);

  const login = createLogin(() => ({
    mutation: { onSuccess: ({ needsCode }) => (needsCode ? undefined : onSuccess()) },
  }));
  const withCode = createLoginWithCode(() => ({ mutation: { onSuccess } }));
  const withPasskey = createMutation(() => ({ mutationFn: logInWithPasskey, onSuccess }));
  const needsCode = $derived(login.data?.needsCode);
</script>

<svelte:head>
  <title>{m.log_in()} – Raff</title>
</svelte:head>

{#if needsCode}
  <h1 class="text-title font-semibold">{m.code_title()}</h1>
  <form
    class="mt-7 grid gap-5"
    onsubmit={(event) => {
      event.preventDefault();
      withCode.mutate({ data: { code } });
    }}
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
    <Trouble error={withCode.error} />
    <Button look="main" busy={withCode.isPending}>{m.log_in()}</Button>
    <Button type="button" onclick={() => login.reset()}>{m.back()}</Button>
  </form>
{:else}
  <h1 class="text-title font-semibold">{m.log_in()}</h1>
  <form
    class="mt-7 grid gap-5"
    onsubmit={(event) => {
      event.preventDefault();
      login.mutate({ data: { email, password } });
    }}
  >
    <Trouble text={login.isIdle ? explainSso(page.url.searchParams.get("problem")) : undefined} />
    <Field label={m.email()} type="email" autocomplete="username" required bind:value={email} />
    <Field
      label={m.password()}
      type="password"
      autocomplete="current-password"
      required
      bind:value={password}
    />
    <Trouble error={login.error} />
    <Button look="main" busy={login.isPending}>{m.log_in()}</Button>
  </form>
  <div class="mt-3 grid gap-3">
    {#if passkeysWork()}
      <Button type="button" busy={withPasskey.isPending} onclick={() => withPasskey.mutate()}>
        {m.passkey_use()}
      </Button>
    {/if}
    <SsoButtons all={data.sso} why="logIn" to={inside} />
    <Trouble error={withPasskey.error} />
  </div>
{/if}
