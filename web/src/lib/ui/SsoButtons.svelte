<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { leave, type SsoButton, type Why } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    all,
    why,
    to,
    invitation,
  }: { all: SsoButton[]; why: Why; to: string; invitation?: string } = $props();

  // It stays busy after the answer, because the browser is on its way to the SSO.
  let gone = $state<string>();
  const go = createMutation(() => ({
    mutationFn: (id: string) => leave(id, { why, to, invitation }),
    onSuccess: ({ url }: { url: string }, id: string) => {
      gone = id;
      location.assign(url);
    },
  }));
</script>

{#each all as { id, name } (id)}
  <Button
    type="button"
    busy={gone === id || (go.isPending && go.variables === id)}
    onclick={() => go.mutate(id)}
  >
    {why === "connect" ? m.sso_connect({ name }) : m.sso_continue({ name })}
  </Button>
{/each}
<Trouble error={go.error} />
