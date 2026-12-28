<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  let {
    look = "quiet",
    busy = false,
    children,
    ...rest
  }: {
    look?: keyof typeof looks;
    busy?: boolean;
    /** It leads somewhere. Then it is a link that looks the same. */
    href?: string;
  } & HTMLButtonAttributes = $props();

  const looks = {
    main: "px-4.25 bg-button text-button-ink hover:brightness-90",
    quiet: "px-4.25 bg-soft text-soft-ink hover:bg-selected",
    danger: "px-4.25 bg-soft text-danger hover:bg-selected",
    /** Only words, for the many buttons of a list. */
    plain: "px-3 text-accent hover:bg-soft",
    plainDanger: "px-3 text-danger hover:bg-soft",
  };
</script>

<!-- Breathes while it works. Words and width stay, so nothing around it moves. -->
<svelte:element
  this={rest.href ? "a" : "button"}
  class="inline-flex min-h-11.5 items-center justify-center gap-2 rounded-control font-semibold transition disabled:opacity-45 aria-busy:breathing aria-busy:cursor-progress {looks[
    look
  ]}"
  aria-busy={busy}
  {...rest}
  onclick={busy ? (event: Event) => event.preventDefault() : rest.onclick}
>
  {@render children?.()}
</svelte:element>
