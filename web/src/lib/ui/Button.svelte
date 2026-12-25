<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  let {
    look = "quiet",
    busy = false,
    children,
    ...rest
  }: { look?: "main" | "quiet" | "danger"; busy?: boolean } & HTMLButtonAttributes = $props();

  const looks = {
    main: "bg-button text-button-ink hover:brightness-90",
    quiet: "bg-soft text-soft-ink hover:bg-selected",
    danger: "bg-soft text-danger hover:bg-selected",
  };
</script>

<!-- Breathes while it works. Words and width stay, so nothing around it moves. -->
<button
  class="inline-flex min-h-11.5 items-center justify-center gap-2 rounded-control px-4.25 font-semibold transition disabled:opacity-45 aria-busy:breathing aria-busy:cursor-progress {looks[
    look
  ]}"
  aria-busy={busy}
  {...rest}
  onclick={busy ? (event) => event.preventDefault() : rest.onclick}
>
  {@render children?.()}
</button>
