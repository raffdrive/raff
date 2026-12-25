<script lang="ts">
  import Building from "@lucide/svelte/icons/building";
  import Plus from "@lucide/svelte/icons/plus";
  import {
    createGetAddress,
    createListSso,
    createMoveHere,
    type SsoDetails,
  } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Sso from "./Sso.svelte";

  const address = createGetAddress();
  const move = createMoveHere();
  const all = createListSso();
  let open = $state<SsoDetails | "new">();
</script>

<Section title={m.address()} text={m.address_text()}>
  <Loaded name="address" query={address}>
    {#snippet shape()}
      <div class="py-1"><span class="bone h-3.25 w-64 max-w-full"></span></div>
    {/snippet}
    {#snippet children({ address })}
      <p class="text-name font-medium wrap-anywhere">{address}</p>
      {#if address !== location.origin}
        <div class="mt-4 grid justify-items-start gap-3 rounded-control bg-panel p-4">
          <p>{m.address_other({ address: location.origin })}</p>
          <Button busy={move.isPending} onclick={() => move.mutate()}>{m.address_move()}</Button>
          <Trouble error={move.error} />
        </div>
      {/if}
    {/snippet}
  </Loaded>
</Section>

<Section title={m.sso()} text={m.sso_text()}>
  <Loaded name="sso" query={all}>
    {#snippet children(all)}
      <ul>
        {#each all as sso (sso.id)}
          <Row
            icon={Building}
            name={sso.name}
            text="{sso.issuer} · {sso.isOn ? m.sso_people({ people: sso.people }) : m.sso_off()}"
          >
            <Button aria-label="{m.change()}: {sso.name}" onclick={() => (open = sso)}>
              {m.change()}
            </Button>
          </Row>
        {/each}
      </ul>
      <div class="mt-4 grid tablet:justify-items-start">
        <Button onclick={() => (open = "new")}>
          <Plus size={19} strokeWidth={1.75} aria-hidden="true" />
          {m.sso_add()}
        </Button>
      </div>
    {/snippet}
  </Loaded>
</Section>

{#if open}
  <Sso
    sso={open === "new" ? undefined : open}
    address={address.data?.address ?? location.origin}
    onclose={() => (open = undefined)}
  />
{/if}
