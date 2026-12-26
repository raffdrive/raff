<script lang="ts">
  import { createStarred } from "#lib/api/index.ts";
  import List from "#lib/files/List.svelte";
  import { m } from "#lib/paraglide/messages.js";

  const files = createStarred();
</script>

<List
  title={m.starred()}
  query={files}
  noneTitle={m.empty_starred()}
  noneText={m.empty_starred_text()}
/>
