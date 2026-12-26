<script lang="ts">
  import type { Snippet } from "svelte";
  import Trouble from "./Trouble.svelte";

  let { error, children }: { error?: Error | null; children: Snippet } = $props();
</script>

<!-- The last line of a list: a button for one more, or for all of them. -->
<li class="border-t border-line py-2.5 first:border-0">
  <div class="-ms-3 flex [&>button]:gap-4">{@render children()}</div>
  <Trouble {error} />
</li>
