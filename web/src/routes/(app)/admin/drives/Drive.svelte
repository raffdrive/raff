<script lang="ts">
  import {
    createAddDrive,
    createAddKeep,
    createChangeDrive,
    createRemoveDrive,
    createRemoveKeep,
    type DriveDetails,
  } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import { inGb, toBytes } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";

  let {
    drive,
    onclose,
    onmade,
  }: {
    /** Without one, a new shared drive is made. */
    drive?: DriveDetails;
    onclose: () => void;
    onmade: (made: { id: string; name: string }) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (the dialog starts with these values)
  let data = $state({ name: drive?.name ?? "", limit: inGb(drive?.limitBytes) });
  let reason = $state("");
  let asking = $state<"hold" | "release" | "remove">();

  const add = createAddDrive();
  const change = createChangeDrive();
  const remove = createRemoveDrive();
  const hold = createAddKeep();
  const release = createRemoveKeep();
  const saving = $derived(drive ? change : add);

  function send() {
    const { name } = data;
    const limitBytes = toBytes(data.limit);
    if (!drive) {
      const onSuccess = ({ folder }: { folder: string }) => {
        onclose();
        onmade({ id: folder, name });
      };
      return add.mutate({ data: { name, limitBytes } }, { onSuccess });
    }
    const changes = { limitBytes, name: drive.isShared ? name : undefined };
    change.mutate({ id: drive.id, data: changes }, { onSuccess: onclose });
  }
</script>

{#if drive && asking === "remove"}
  <Confirm
    title={m.drive_remove_title(drive)}
    text={m.drive_remove_text()}
    yes={m.drive_remove()}
    busy={remove.isPending}
    error={remove.error}
    onyes={() => remove.mutate({ id: drive.id }, { onSuccess: onclose })}
    onclose={() => (asking = undefined)}
  />
{:else if drive?.hold && asking === "release"}
  <Confirm
    title={m.hold_remove_title(drive)}
    text={m.hold_remove_text()}
    yes={m.hold_remove()}
    busy={release.isPending}
    error={release.error}
    onyes={() => release.mutate({ id: drive.hold! }, { onSuccess: onclose })}
    onclose={() => (asking = undefined)}
  />
{:else if drive && asking}
  <Dialog title={m.hold_add()} onclose={() => (asking = undefined)}>
    <p class="-mt-2 mb-4 text-mute">{m.hold_add_text(drive)}</p>
    <Form
      button={m.hold_add()}
      busy={hold.isPending}
      error={hold.error}
      onsend={() => hold.mutate({ data: { item: drive.folder, reason } }, { onSuccess: onclose })}
      oncancel={() => (asking = undefined)}
    >
      <Field
        label={m.hold_reason()}
        autocomplete="off"
        required
        maxlength={200}
        bind:value={reason}
      />
    </Form>
  </Dialog>
{:else}
  <Dialog title={drive?.name ?? m.drive_add()} {onclose}>
    {#if !drive}<p class="-mt-2 mb-4 text-mute">{m.drives_text()}</p>{/if}
    <Form
      button={drive ? m.save() : m.add()}
      busy={saving.isPending}
      error={saving.error}
      onsend={send}
      oncancel={onclose}
    >
      {#if !drive || drive.isShared}
        <Field
          label={m.name()}
          autocomplete="off"
          required
          maxlength={200}
          bind:value={data.name}
        />
      {/if}
      <Field
        label={m.drive_limit()}
        hint={m.drive_limit_hint()}
        type="number"
        min="0.1"
        step="any"
        inputmode="decimal"
        bind:value={data.limit}
      />
    </Form>
    {#if drive}
      <div class="-mx-3 mt-5 flex flex-wrap border-t border-line pt-3">
        {#if drive.hold}
          <Button look="plain" onclick={() => (asking = "release")}>{m.hold_remove()}</Button>
        {:else}
          <Button look="plain" onclick={() => (asking = "hold")}>{m.hold_add()}</Button>
        {/if}
        {#if drive.isShared}
          <Button look="plainDanger" onclick={() => (asking = "remove")}>
            {m.drive_remove()}
          </Button>
        {/if}
      </div>
    {/if}
  </Dialog>
{/if}
