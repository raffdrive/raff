<script lang="ts">
  import { createMutation } from "@tanstack/svelte-query";
  import { m } from "#lib/paraglide/messages.js";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import { makeFolder } from "./actions.ts";

  let {
    at,
    onclose,
    onmade,
  }: { at: string; onclose: () => void; onmade?: (id: string, name: string) => void } = $props();

  let name = $state("");
  const make = createMutation(() => ({
    mutationFn: () => makeFolder(name.trim(), at),
    meta: { isAboutFiles: true },
    onSuccess: (id) => {
      onmade?.(id, name.trim());
      onclose();
    },
  }));
</script>

<Dialog title={m.new_folder()} {onclose}>
  <Form
    button={m.create()}
    busy={make.isPending}
    error={make.error}
    onsend={() => make.mutate()}
    oncancel={onclose}
  >
    <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
    <Field
      label={m.name()}
      autocomplete="off"
      required
      maxlength={255}
      dir="auto"
      autofocus
      bind:value={name}
    />
  </Form>
</Dialog>
