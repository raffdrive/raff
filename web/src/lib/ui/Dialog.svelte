<script lang="ts">
  import type { Snippet } from "svelte";
  import Sheet from "./Sheet.svelte";

  let {
    children,
    ...rest
  }: {
    title: string;
    onclose: () => void;
    kind?: "drawer" | "middle";
    stays?: boolean;
    hasX?: boolean;
    isWide?: boolean;
    children: Snippet;
  } = $props();
</script>

<Sheet {...rest}>
  <div class="overflow-y-auto px-6 pt-2 pb-6">{@render children()}</div>
</Sheet>
