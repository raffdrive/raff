<script lang="ts">
  import type { LucideProps } from "@lucide/svelte";
  import type { Component } from "svelte";
  import type { ClassValue, HTMLButtonAttributes } from "svelte/elements";

  let {
    icon: Icon,
    label,
    size = 19,
    class: classes = "text-mute hover:bg-soft hover:text-ink",
    ...rest
  }: {
    icon: Component<LucideProps>;
    /** What it does. A mouse shows it too. */
    label: string;
    size?: number;
    class?: ClassValue;
  } & HTMLButtonAttributes = $props();
</script>

<button
  type="button"
  aria-label={label}
  title={label}
  class={[
    "grid size-11.5 shrink-0 place-items-center rounded-control disabled:opacity-45",
    classes,
  ]}
  {...rest}
>
  <Icon {size} strokeWidth={1.75} aria-hidden="true" />
</button>
