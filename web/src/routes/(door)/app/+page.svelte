<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { page } from "$app/state";
  import { letIn, logout } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  // The app on a phone opens this page in the browser. Whoever is logged in here lets it in.
  let { data } = $props();
  const secret = page.url.searchParams.get("secret") ?? "";
  const phone = page.url.searchParams.get("phone") ?? m.app_a_phone();

  /** Only our app listens to this address, and only the one that asked can use the code. */
  const goBack = ({ code }: { code: string }) => location.assign(`app.raffdrive:/login?code=${code}`);
  const enter = createMutation(() => ({
    mutationFn: () => letIn({ secret, name: phone }),
    onSuccess: goBack,
  }));
  const change = createMutation(() => ({
    mutationFn: () => logout(),
    onSuccess: () => location.reload(),
  }));
</script>

<svelte:head>
  <title>{m.log_in()} – Raff</title>
</svelte:head>

{#if !secret}
  <h1 class="text-title font-semibold">{m.app_only_title()}</h1>
  <p class="mt-2 text-mute">{m.app_only_text()}</p>
{:else if enter.data}
  <h1 class="text-title font-semibold">{m.app_done_title()}</h1>
  <p class="mt-2 mb-7 text-mute">{m.app_done_text()}</p>
  <!-- Some browsers go to an app only when a finger says so. -->
  <Button look="main" onclick={() => enter.data && goBack(enter.data)}>{m.app_back()}</Button>
{:else}
  <h1 class="text-title font-semibold">{m.app_title()}</h1>
  <p class="mt-2 mb-7 text-mute">{m.app_text({ phone, name: data.me?.name ?? "" })}</p>
  <div class="grid gap-3">
    <Button look="main" busy={enter.isPending} onclick={() => enter.mutate()}>
      {m.log_in()}
    </Button>
    <Button busy={change.isPending} onclick={() => change.mutate()}>{m.app_other()}</Button>
    <Trouble error={enter.error ?? change.error} />
  </div>
{/if}
