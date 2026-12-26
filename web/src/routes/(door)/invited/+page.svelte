<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { accept, createInvited } from "#lib/api/index.ts";
  import { Refused } from "#lib/ask.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import SsoButtons from "#lib/ui/SsoButtons.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { data } = $props();
  let password = $state("");

  // The browser never sends what comes after the #, so no log on the way can contain it.
  const key = page.url.hash.slice(1);
  const who = createInvited();
  const find = () => who.mutate({ data: { key } });
  find();
  const choose = createMutation(() => ({
    mutationFn: () => accept({ key, password }),
    onSuccess: () => goto("/"),
  }));
</script>

<!-- Another link in the same tab changes only what comes after the #, so nothing loads by itself. -->
<svelte:window onhashchange={() => location.reload()} />
<svelte:head>
  <title>{m.invited_title()} – Raff</title>
</svelte:head>

{#if who.data}
  <h1 class="text-title font-semibold">{m.invited_hello({ name: who.data.name })}</h1>
  <p class="mt-2 text-mute">{data.onlySso ? m.invited_text_sso() : m.invited_text()}</p>
  {#if data.me}
    <p class="mt-4 rounded-control bg-panel p-3">{m.invited_other({ name: data.me.name })}</p>
  {/if}
  {#if !data.onlySso}
    <div class="mt-7">
      <Form
        button={m.log_in()}
        busy={choose.isPending}
        error={choose.error}
        onsend={() => choose.mutate()}
      >
        <!-- So the browser saves the password for the right email. -->
        <Field label={m.email()} autocomplete="username" readonly value={who.data.email} />
        <Field
          label={m.password_new()}
          hint={m.password_rule()}
          type="password"
          autocomplete="new-password"
          minlength={10}
          maxlength={200}
          required
          bind:value={password}
        />
      </Form>
    </div>
  {/if}
  <div class={["grid gap-3", data.onlySso ? "mt-7" : "mt-3"]}>
    <SsoButtons all={data.sso} only={data.onlySso} why="logIn" to="/" invitation={key} />
  </div>
{:else if who.error}
  <h1 class="text-title font-semibold">{m.invited_title()}</h1>
  <div class="mt-4 mb-6"><Trouble error={who.error} /></div>
  {#if who.error instanceof Refused}
    <a href="/login" class="font-medium text-accent underline">{m.log_in()}</a>
  {:else}
    <Button onclick={find}>{m.try_again()}</Button>
  {/if}
{:else}
  <Skeleton>
    <span class="bone h-7 w-3/5"></span>
    <span class="bone mt-4 h-3 w-full"></span>
    {#each { length: 2 }}
      <span class="bone mt-7 h-3 w-24"></span>
      <span class="bone mt-2.5 h-11.5 rounded-control"></span>
    {/each}
    <span class="bone mt-7 h-11.5 rounded-control"></span>
  </Skeleton>
{/if}
