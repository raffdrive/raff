<script lang="ts">
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import Server from "@lucide/svelte/icons/server";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import { createMutation } from "@tanstack/svelte-query";
  import { page } from "$app/state";
  import { letIn, logout, prove } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  // The app on a phone opens this page in the browser. Whoever is logged in here lets it in.
  let { data } = $props();
  const secret = page.url.searchParams.get("secret") ?? "";
  /** The app is logged in, and only wants to be sure who holds the phone. */
  const proves = page.url.searchParams.get("prove");
  const isProof = proves !== null;
  /** The app only takes it from the account that is logged in there. */
  const isSomebodyElse = $derived(isProof && proves !== data.me?.id);
  const phone = page.url.searchParams.get("phone") ?? m.app_a_phone();

  /** Only our app listens to this address, and only the one that asked can use the code. */
  const goBack = ({ code }: { code: string }) =>
    location.assign(`app.raffdrive:/login?code=${code}`);
  const enter = createMutation(() => ({
    mutationFn: () => (isProof ? prove({ secret }) : letIn({ secret, name: phone })),
    onSuccess: goBack,
  }));
  const change = createMutation(() => ({
    mutationFn: () => logout(),
    onSuccess: () => {
      const here = encodeURIComponent(page.url.pathname + page.url.search);
      location.assign(`/login?another&to=${here}`);
    },
  }));
</script>

<svelte:head>
  <title>{isProof ? m.prove_title() : m.log_in()} – Raff</title>
</svelte:head>

{#if !secret}
  <h1 class="text-title font-semibold">{m.app_only_title()}</h1>
  <p class="mt-2 text-mute">{m.app_only_text()}</p>
{:else if enter.data}
  <h1 class="text-title font-semibold">{isProof ? m.app_proof_done() : m.app_done_title()}</h1>
  <p class="mt-2 mb-7 text-mute">{m.app_done_text()}</p>
  <!-- Some browsers go to an app only when a finger says so. -->
  <Button look="main" onclick={() => enter.data && goBack(enter.data)}>{m.app_back()}</Button>
{:else}
  <h1 class="text-title font-semibold">{isProof ? m.prove_title() : m.app_title()}</h1>
  {#if isProof}
    <p class="mt-2 text-mute">{isSomebodyElse ? m.app_proof_other() : m.app_proof_text()}</p>
  {/if}
  <ul class="mt-4 mb-7">
    <Row icon={CircleUser} name={data.me?.name ?? ""} text={data.me?.email} />
    <Row icon={Smartphone} name={phone} text={isProof ? undefined : m.app_text()} />
    <Row icon={Server} name={location.host} text={m.app_server()} />
  </ul>
  <div class="grid gap-3">
    {#if !isSomebodyElse}
      <Button look="main" busy={enter.isPending} onclick={() => enter.mutate()}>
        {isProof ? m.go_on() : m.log_in()}
      </Button>
    {/if}
    {#if !isProof || isSomebodyElse}
      <Button busy={change.isPending} onclick={() => change.mutate()}>{m.app_other()}</Button>
    {/if}
    <Trouble error={enter.error ?? change.error} />
  </div>
{/if}
