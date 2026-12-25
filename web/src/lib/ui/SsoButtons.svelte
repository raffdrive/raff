<script lang="ts">
  import type { Leave, SsoButton } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { createTrip } from "#lib/sso.svelte.ts";
  import Button from "./Button.svelte";
  import Trouble from "./Trouble.svelte";

  let {
    all,
    only = false,
    ...how
  }: {
    all: SsoButton[];
    /** There is no other way on this screen. */
    only?: boolean;
  } & Leave = $props();

  const trip = createTrip(() => how);
</script>

{#each all as { id, name } (id)}
  <Button
    type="button"
    look={only ? "main" : "quiet"}
    busy={trip.isOnTheWayTo(id)}
    onclick={() => trip.to(id)}
  >
    {m.sso_continue({ name })}
  </Button>
{:else}
  {#if only}
    <p>{m.sso_missing()}</p>
    <Button type="button" onclick={() => location.reload()}>{m.try_again()}</Button>
  {/if}
{/each}
<Trouble error={trip.error} />
