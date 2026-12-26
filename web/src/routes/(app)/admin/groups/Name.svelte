<script lang="ts">
  import { createAddGroup, createRenameGroup, type Group } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";

  let {
    group,
    onclose,
    onmade,
  }: {
    /** Without one, a new group is made. */
    group?: Group;
    onclose: () => void;
    onmade?: (id: string) => void;
  } = $props();

  // svelte-ignore state_referenced_locally (the dialog starts with this name)
  let name = $state(group?.name ?? "");
  const add = createAddGroup();
  const rename = createRenameGroup();
  const change = $derived(group ? rename : add);

  function send() {
    if (group) return rename.mutate({ id: group.id, data: { name } }, { onSuccess: onclose });
    const onSuccess = ({ id }: { id: string }) => {
      onclose();
      onmade?.(id);
    };
    add.mutate({ data: { name } }, { onSuccess });
  }
</script>

<Dialog title={group ? m.group_rename() : m.group_add()} {onclose}>
  <Form
    button={group ? m.save() : m.add()}
    busy={change.isPending}
    error={change.error}
    onsend={send}
    oncancel={onclose}
  >
    <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
    <Field
      label={m.name()}
      autocomplete="off"
      required
      maxlength={200}
      autofocus
      bind:value={name}
    />
  </Form>
</Dialog>
