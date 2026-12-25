<script lang="ts">
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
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

<!-- Keeps its width while it works, so nothing around it moves. -->
<button
  class="relative min-h-11.5 rounded-control px-4.25 font-semibold transition disabled:opacity-45 {looks[
    look
  ]}"
  aria-busy={busy}
  {...rest}
  onclick={busy ? (event) => event.preventDefault() : rest.onclick}
>
  <span class={["inline-flex items-center gap-2", busy && "opacity-0"]}>
    {@render children?.()}
  </span>
  {#if busy}
    <span class="absolute inset-0 grid place-items-center">
      <LoaderCircle size={20} strokeWidth={2} class="animate-spin" aria-hidden="true" />
    </span>
  {/if}
</button>
