<script lang="ts">
  import type { ComponentProps } from "svelte";
  import Move from "./Move.svelte";

  let props: ComponentProps<typeof Move> = $props();
</script>

<!-- The same way to choose a folder as for moving. -->
<Move {...props} isCopy />
