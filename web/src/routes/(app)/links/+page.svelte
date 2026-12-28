<script lang="ts">
  import { createLinked } from "#lib/api/index.ts";
  import List from "#lib/files/List.svelte";
  import { m } from "#lib/texts.ts";

  const files = createLinked();
</script>

<List
  title={m.links()}
  query={files}
  about="links"
  noneTitle={m.empty_links()}
  noneText={m.empty_links_text()}
/>
