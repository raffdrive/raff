<script lang="ts">
  import { goto } from "$app/navigation";
  import { createSetup } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let data = $state({ code: "", name: "", email: "", password: "" });
  const setup = createSetup(() => ({ mutation: { onSuccess: () => goto("/") } }));
</script>

<svelte:head>
  <title>{m.setup_title()} – Raff</title>
</svelte:head>

<h1 class="text-title font-semibold">{m.setup_title()}</h1>
<p class="mt-2 text-mute">{m.setup_text()}</p>
<form
  class="mt-7 grid gap-5"
  onsubmit={(event) => {
    event.preventDefault();
    setup.mutate({ data });
  }}
>
  <div>
    <Field
      label={m.setup_code()}
      autocomplete="off"
      autocapitalize="none"
      spellcheck={false}
      placeholder="12345-abcde"
      required
      bind:value={data.code}
    />
    <p class="mt-1.5 text-small text-mute">
      {m.setup_code_where()}
      <code class="block w-fit rounded-control bg-panel px-2 py-1 text-ink select-all">
        docker compose logs raff
      </code>
    </p>
  </div>
  <Field label={m.name()} autocomplete="name" maxlength={200} required bind:value={data.name} />
  <Field label={m.email()} type="email" autocomplete="username" required bind:value={data.email} />
  <Field
    label={m.password()}
    hint={m.password_rule()}
    type="password"
    autocomplete="new-password"
    minlength={10}
    maxlength={200}
    required
    bind:value={data.password}
  />
  <Trouble error={setup.error} />
  <Button look="main" busy={setup.isPending}>{m.setup_button()}</Button>
</form>
