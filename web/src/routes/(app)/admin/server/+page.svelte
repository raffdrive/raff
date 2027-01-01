<script lang="ts">
  import Building from "@lucide/svelte/icons/building";
  import Globe from "@lucide/svelte/icons/globe";
  import Link from "@lucide/svelte/icons/link";
  import Plus from "@lucide/svelte/icons/plus";
  import {
    createGetAddress,
    createSsoSettings,
    createMoveHere,
    type SsoDetails,
  } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Mail from "./Mail.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import More from "#lib/ui/More.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";
  import OnlySso from "./OnlySso.svelte";
  import Sso from "./Sso.svelte";
  import Storage from "./Storage.svelte";
  import Tasks from "./Tasks.svelte";

  let { data } = $props();

  const address = createGetAddress();
  const move = createMoveHere();
  const sso = createSsoSettings();
  let open = $state<SsoDetails | "new">();
</script>

<Section title={m.address()} text={m.address_text()}>
  <Loaded name="address" query={address} rows={1}>
    {#snippet children({ address, links })}
      <ul>
        <Row icon={Globe} name={address} />
        {#if address !== location.origin}
          <Row name={location.origin} text={m.address_other()} error={move.error}>
            <Button look="plain" busy={move.isPending} onclick={() => move.mutate()}>
              {m.address_move()}
            </Button>
          </Row>
        {/if}
        {#if links}<Row icon={Link} name={links} text={line([m.links(), m.sso_fixed()])} />{/if}
      </ul>
    {/snippet}
  </Loaded>
</Section>

<Section title={m.sso()}>
  <Loaded name="sso" query={sso} rows={2}>
    {#snippet children(now)}
      <ul>
        {#each now.all as sso (sso.id)}
          {const isFixed = $derived(sso.id === now.fixed)}
          <Row
            icon={Building}
            name={sso.name}
            text={line([
              sso.issuer,
              isFixed && m.sso_fixed(),
              sso.isOn ? m.sso_people({ people: sso.people }) : m.sso_off(),
            ])}
          >
            {#if !isFixed}
              <Button
                look="plain"
                aria-label="{m.change()}: {sso.name}"
                onclick={() => (open = sso)}
              >
                {m.change()}
              </Button>
            {/if}
          </Row>
        {/each}
        {#if now.all.length || now.only}<OnlySso {...now} />{/if}
        <More>
          <Button look="plain" onclick={() => (open = "new")}>
            <Plus size={21} strokeWidth={1.75} aria-hidden="true" />
            {m.sso_add()}
          </Button>
        </More>
      </ul>
    {/snippet}
  </Loaded>
</Section>

<Mail email={data.me.email} />

<Storage />

<!-- At the end, because it changes all the time. -->
<Tasks />

{#if open}
  <Sso
    sso={open === "new" ? undefined : open}
    address={address.data?.address ?? location.origin}
    onclose={() => (open = undefined)}
  />
{/if}
