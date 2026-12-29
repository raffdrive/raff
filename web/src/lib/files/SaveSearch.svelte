<script lang="ts">
  import { goto } from "$app/navigation";
  import { changeSearch, getMySearchesQueryKey, saveSearch } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { m } from "#lib/texts.ts";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";

  let {
    id,
    filters = "",
    name: before,
    onclose,
  }: {
    /** One that is there already gets another name. */
    id?: string;
    /** Or this is a new one. */
    filters?: string;
    name: string;
    onclose: () => void;
  } = $props();

  /** Until somebody writes something else, it is the name that was there, or what the filters say. */
  let typed = $state<string>();
  const name = $derived(typed ?? before);
  let busy = $state(false);
  let error = $state.raw<Error>();

  async function send() {
    busy = true;
    error = undefined;
    try {
      const saved = id
        ? void (await changeSearch(id, { name }))
        : await saveSearch({ name, filters });
      await client.invalidateQueries({ queryKey: getMySearchesQueryKey() });
      onclose();
      if (saved) void goto(`/search?${filters}&saved=${saved.id}`, { replace: true, reset: false });
    } catch (problem) {
      error = problem as Error;
    }
    busy = false;
  }
</script>

<Dialog title={id ? m.rename_title({ name: before }) : m.search_save()} {onclose}>
  <Form button={id ? m.rename() : m.save()} {busy} {error} onsend={send} oncancel={onclose}>
    <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
    <Field
      label={m.name()}
      hint={id ? undefined : m.search_save_text()}
      autocomplete="off"
      required
      maxlength={50}
      dir="auto"
      autofocus
      onfocus={({ currentTarget }) => currentTarget.select()}
      bind:value={() => name, (now) => (typed = now)}
    />
  </Form>
</Dialog>
