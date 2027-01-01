<script lang="ts">
  import { onDestroy } from "svelte";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/texts.ts";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import { type Line, rename } from "./actions.ts";
  import type { Place } from "./entries.ts";
  import { split } from "./kinds.ts";

  let { items, place, onclose }: { items: Line[]; place: Place; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally (one dialog is about one file)
  const item = items[0]!;
  let name = $state(item.name);
  let error = $state.raw<Error>();

  // The new name shows at once, and nobody waits. Only if it is taken, the question comes back.
  let isSent = $state(false);
  let isHere = true;
  onDestroy(() => (isHere = false));

  async function send() {
    const wanted = name.trim();
    if (!wanted || wanted === item.name) return onclose();
    isSent = true;
    error = await rename(item, wanted, place.at);
    if (!isHere) return void (error && tell({ error }));
    isSent = false;
    if (!error) onclose();
  }

  /** Without the ending, because nobody wants to change that. Safari puts the cursor somewhere itself, a moment after the focus. */
  function selectName({ currentTarget: field }: { currentTarget: HTMLInputElement }) {
    const end = item.isFolder ? name.length : split(name)[0].length;
    requestAnimationFrame(() => field.setSelectionRange(0, end));
  }
</script>

{#if !isSent}
  <Dialog title={m.rename_title({ name: item.name })} {onclose}>
    <Form button={m.rename()} busy={false} {error} onsend={send} oncancel={onclose}>
      <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
      <Field
        label={m.name()}
        autocomplete="off"
        required
        maxlength={255}
        dir="auto"
        autofocus
        onfocus={selectName}
        bind:value={name}
      />
    </Form>
  </Dialog>
{/if}
