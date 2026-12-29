<script lang="ts">
  import Eye from "@lucide/svelte/icons/eye";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Search from "@lucide/svelte/icons/search";
  import type { HTMLInputAttributes } from "svelte/elements";
  import { m } from "#lib/texts.ts";

  let {
    label,
    hint,
    value = $bindable(),
    type = "text",
    ...rest
  }: { label: string; hint?: string; value: string } & HTMLInputAttributes = $props();

  const id = $props.id();
  let visible = $state(false);
  let wrong = $state<string>();

  /** The same as the browser would say, but in Raff's language and look. */
  function oninvalid(event: Event & { currentTarget: HTMLInputElement }) {
    event.preventDefault();
    const { currentTarget: field } = event;
    const { valueMissing, tooShort, typeMismatch } = field.validity;
    wrong = valueMissing
      ? m.field_missing()
      : tooShort
        ? m.field_short({ count: field.minLength })
        : typeMismatch && type === "email"
          ? m.field_email()
          : typeMismatch
            ? m.field_address()
            : m.field_number();
    if (field.form?.querySelector("input:invalid") === field) field.focus();
  }
</script>

<div>
  <label for={id} class="font-medium">{label}</label>
  <div class="relative mt-1.5">
    {#if type === "search"}
      <Search
        size={19}
        strokeWidth={1.75}
        class="pointer-events-none absolute inset-y-0 start-3.5 my-auto text-mute"
        aria-hidden="true"
      />
    {/if}
    <input
      {id}
      type={visible ? "text" : type}
      bind:value
      aria-invalid={!!wrong}
      aria-describedby={wrong || hint ? `${id}-hint` : undefined}
      {oninvalid}
      oninputcapture={() => (wrong = undefined)}
      class={[
        "h-11.5 w-full rounded-control border border-field bg-paper px-3 text-name caret-accent max-tablet:text-[1rem]",
        type === "password" && "pe-12",
        type === "search" && "ps-11",
      ]}
      {...rest}
    />
    {#if type === "password"}
      <button
        type="button"
        class="absolute inset-y-0 end-0 grid w-11.5 place-items-center rounded-control text-mute hover:text-ink"
        aria-label={visible ? m.password_hide() : m.password_show()}
        onclick={() => (visible = !visible)}
      >
        {#if visible}
          <EyeOff size={19} strokeWidth={1.75} />
        {:else}
          <Eye size={19} strokeWidth={1.75} />
        {/if}
      </button>
    {/if}
  </div>
  {#if wrong || hint}
    <p id="{id}-hint" class={["mt-1.5 text-small", wrong ? "text-danger" : "text-mute"]}>
      {wrong ?? hint}
    </p>
  {/if}
</div>
