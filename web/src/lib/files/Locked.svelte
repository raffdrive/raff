<script lang="ts">
  import { Refused } from "#lib/ask.ts";
  import { m } from "#lib/texts.ts";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";

  let {
    isWrong,
    busy,
    onsend,
  }: { isWrong: boolean; busy: boolean; onsend: (password: string) => void } = $props();

  let password = $state("");

  // "autofocus" does nothing where a dialog already has the keyboard.
  const focus = (field: HTMLElement) => field.focus();
</script>

<div class="absolute inset-0 grid overflow-y-auto bg-panel p-6">
  <div class="m-auto w-full max-w-90">
    <h3 class="mb-5 text-subtitle font-semibold">{m.pdf_locked()}</h3>
    <Form
      button={m.open()}
      {busy}
      error={isWrong && !busy ? new Refused(423, m.pdf_wrong_password()) : null}
      onsend={() => onsend(password)}
    >
      <Field
        label={m.password()}
        type="password"
        autocomplete="off"
        required
        maxlength={1000}
        {@attach focus}
        bind:value={password}
      />
    </Form>
  </div>
</div>
