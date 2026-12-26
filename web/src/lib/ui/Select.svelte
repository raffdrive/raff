<script lang="ts" generics="T extends string">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";

  let {
    label,
    value,
    options,
    disabled = false,
    onchange,
  }: {
    /** Only for a screen reader: what it is about stands beside it. */
    label: string;
    value: T;
    options: { value: T; text: string }[];
    disabled?: boolean;
    onchange: (value: T) => void;
  } = $props();
</script>

<!-- The browser's own list, so it works like every other one on this device. -->
<span class="relative inline-flex max-w-full items-center">
  <select
    aria-label={label}
    {value}
    {disabled}
    onchange={({ currentTarget }) => onchange(currentTarget.value as T)}
    class="min-h-11.5 max-w-full cursor-pointer appearance-none text-ellipsis rounded-control bg-transparent ps-3 pe-8 font-semibold text-accent hover:bg-soft disabled:opacity-45 max-tablet:text-[1rem]"
  >
    {#each options as { value, text } (value)}<option {value}>{text}</option>{/each}
  </select>
  <ChevronDown
    size={16}
    strokeWidth={1.75}
    aria-hidden="true"
    class="pointer-events-none absolute end-2.5 text-accent"
  />
</span>
