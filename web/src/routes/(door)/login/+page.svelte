<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createLogin } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let email = $state("");
  let password = $state("");

  // Back to where they wanted to go, but only inside this Raff.
  const to = page.url.searchParams.get("to") ?? "/";
  const inside = new URL(to, location.origin).origin === location.origin ? to : "/";
  const login = createLogin(() => ({ mutation: { onSuccess: () => goto(inside) } }));
</script>

<svelte:head>
  <title>{m.log_in()} – Raff</title>
</svelte:head>

<h1 class="text-title font-semibold">{m.log_in()}</h1>
<form
  class="mt-7 grid gap-5"
  onsubmit={(event) => {
    event.preventDefault();
    login.mutate({ data: { email, password } });
  }}
>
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
