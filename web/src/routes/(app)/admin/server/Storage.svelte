<script lang="ts">
  import Archive from "@lucide/svelte/icons/archive";
  import Database from "@lucide/svelte/icons/database";
  import Gauge from "@lucide/svelte/icons/gauge";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import {
    createListKeeps,
    createOwnStorage,
    createRemoveKeep,
    createSetLimit,
    createStorageSettings,
    type Keep,
  } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import { inGb, size, toBytes } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Parts from "#lib/ui/Parts.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";
  import { day } from "#lib/when.ts";

  const storage = createStorageSettings();
  const own = createOwnStorage();
  const setLimit = createSetLimit();
  let isAsking = $state(false);
  let limit = $state("");

  const holds = createListKeeps();
  const release = createRemoveKeep();
  let releasing = $state.raw<Keep>();
  const nameOf = ({ name, drive }: Keep) => (name ? m.hold_of({ name, drive }) : drive);

  function about({ reason, createdAt, createdBy }: Keep) {
    if (!createdBy) return m.hold_since({ reason, day: day(createdAt) });
    return m.hold_by({ reason, day: day(createdAt), name: createdBy });
  }
</script>

<Section title={m.storage()}>
  <Loaded name="storage" query={storage} rows={2}>
    {#snippet children({ limitBytes, isFixed, diskFree, diskBytes })}
      <ul>
        <Row
          icon={HardDrive}
          name={m.storage_disk()}
          text={m.storage_disk_free({ free: size(diskFree), all: size(diskBytes) })}
        />
        <Row
          icon={Gauge}
          name={m.storage_limit()}
          text={line([
            limitBytes ? size(limitBytes) : m.storage_limit_none(),
            m.storage_limit_text(),
          ])}
        >
          {#if isFixed}
            <span class="px-3 text-mute">{m.sso_fixed()}</span>
          {:else}
            <Button
              look="plain"
              aria-label="{m.change()}: {m.storage_limit()}"
              onclick={() => {
                limit = inGb(limitBytes);
                isAsking = true;
              }}
            >
              {m.change()}
            </Button>
          {/if}
        </Row>
      </ul>
    {/snippet}
  </Loaded>
  <!-- By itself, because it takes longer. -->
  <Loaded name="own-storage" query={own} rows={1}>
    {#snippet children({ database, words, meanings, previews })}
      {const parts = $derived([
        { name: m.storage_database(), bytes: database, colour: "bg-accent" },
        { name: m.storage_words(), bytes: words, colour: "bg-second" },
        { name: m.task_learning(), bytes: meanings, colour: "bg-number" },
        { name: m.storage_previews(), bytes: previews, colour: "bg-mute" },
      ])}
      <ul>
        <Row
          icon={Database}
          name={m.storage_own()}
          text={size(database + words + meanings + previews)}
        />
        <li class="ps-9.25 pb-3.5"><Parts {parts} /></li>
      </ul>
    {/snippet}
  </Loaded>
</Section>

<Section title={m.holds()} text={m.holds_text()}>
  <Loaded name="holds" query={holds} rows={1}>
    {#snippet children(holds)}
      <ul>
        {#each holds as hold (hold.id)}
          <Row icon={Archive} name={nameOf(hold)} text={about(hold)}>
            <Button
              look="plain"
              aria-label="{m.hold_remove()}: {nameOf(hold)}"
              onclick={() => (releasing = hold)}
            >
              {m.hold_remove()}
            </Button>
          </Row>
        {:else}
          <li class="py-4 text-mute">{m.hold_none()}</li>
        {/each}
      </ul>
    {/snippet}
  </Loaded>
</Section>

{#if isAsking}
  <Dialog title={m.storage_limit()} onclose={() => (isAsking = false)}>
    <Form
      button={m.save()}
      busy={setLimit.isPending}
      error={setLimit.error}
      onsend={() =>
        setLimit.mutate(
          { data: { limitBytes: toBytes(limit) } },
          { onSuccess: () => (isAsking = false) },
        )
      }
      oncancel={() => (isAsking = false)}
    >
      <Field
        label={m.storage_limit_gb()}
        hint={m.storage_limit_hint()}
        type="number"
        min="0.1"
        step="any"
        inputmode="decimal"
        bind:value={limit}
      />
    </Form>
  </Dialog>
{/if}
{#if releasing}
  <Confirm
    title={m.hold_remove_title({ name: nameOf(releasing) })}
    text={m.hold_remove_text()}
    yes={m.hold_remove()}
    busy={release.isPending}
    error={release.error}
    onyes={() =>
      release.mutate({ id: releasing!.id }, { onSuccess: () => (releasing = undefined) })
    }
    onclose={() => (releasing = undefined)}
  />
{/if}
