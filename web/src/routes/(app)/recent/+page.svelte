<script lang="ts">
  import { createRecent } from "#lib/api/index.ts";
  import List from "#lib/files/List.svelte";
  import { m } from "#lib/paraglide/messages.js";

  const files = createRecent();
</script>

<List
  title={m.recent()}
  query={files}
  about="recent"
  keepsOrder
  noneTitle={m.empty_recent()}
  noneText={m.empty_recent_text()}
/>
