<script lang="ts" generics="T extends string">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { menu } from "#lib/menu.svelte.ts";

  let {
    label,
    value,
    options,
    disabled = false,
    onchange,
  }: {
    /** For a screen reader, and as a title on the phone. */
    label: string;
    value: T;
    options: { value: T; text: string }[];
    disabled?: boolean;
    onchange: (value: T) => void;
  } = $props();

  const text = $derived(options.find((one) => one.value === value)?.text ?? "");

  function open({ currentTarget: at }: MouseEvent) {
    const entries = options.map((one) => ({
      text: one.text,
      isOn: one.value === value,
      run: () => one.value !== value && onchange(one.value),
    }));
    menu.now = { at: at as Element, title: label, entries: [entries] };
  }
</script>

<button
  type="button"
  aria-haspopup="menu"
  aria-label="{label}: {text}"
  {disabled}
  onclick={open}
  class="inline-flex min-h-11.5 max-w-full min-w-0 items-center gap-1.5 rounded-control ps-3 pe-2.5 font-semibold text-accent hover:bg-soft disabled:opacity-45"
>
  <bdi class="truncate">{text}</bdi>
  <ChevronDown size={16} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
</button>
