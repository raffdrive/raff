<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createSetup } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { explainSso } from "#lib/problem.ts";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { data } = $props();
  let first = $state({ code: "", name: "", email: "", password: "" });
  const setup = createSetup(() => ({ mutation: { onSuccess: () => goto("/") } }));
</script>

<svelte:head>
  <title>{m.setup_title()} – Raff</title>
</svelte:head>

{#snippet code()}
  <div>
    <Field
      label={m.setup_code()}
      autocomplete="off"
      autocapitalize="none"
      spellcheck={false}
      placeholder="12345-abcde"
      required
      bind:value={first.code}
    />
    <p class="mt-1.5 text-small text-mute">
      {m.setup_code_where()}
      <code class="block w-fit rounded-control bg-panel px-2 py-1 text-ink select-all">
        docker compose logs raff
      </code>
    </p>
  </div>
{/snippet}

<h1 class="text-title font-semibold">{m.setup_title()}</h1>
<p class="mt-2 text-mute">{m.setup_text()}</p>
<div class="mt-7 grid gap-3">
  <Trouble text={explainSso(page.url.searchParams.get("problem"), data.onlySso)} />
  {#if data.onlySso}
    <div class="mb-2">{@render code()}</div>
  {:else}
    <Form
      button={m.setup_button()}
      busy={setup.isPending}
      error={setup.error}
      onsend={() => setup.mutate({ data: first })}
    >
      {@render code()}
      <Field
        label={m.name()}
        autocomplete="name"
        maxlength={200}
        required
        bind:value={first.name}
      />
      <Field
        label={m.email()}
        type="email"
        autocomplete="username"
        required
        bind:value={first.email}
      />
      <Field
        label={m.password()}
        hint={m.password_rule()}
        type="password"
        autocomplete="new-password"
        minlength={10}
        maxlength={200}
        required
        bind:value={first.password}
      />
    </Form>
  {/if}
  <SsoButtons all={data.sso} only={data.onlySso} why="setUp" to="/" code={first.code} />
</div>
