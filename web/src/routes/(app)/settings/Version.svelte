<script lang="ts">
  import Server from "@lucide/svelte/icons/server";
  import { createVersions } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";

  const versions = createVersions();
</script>

<Loaded name="version" query={versions} rows={1}>
  {#snippet children({ server, newest })}
    {const newer = $derived(newest?.forServer ? newest : undefined)}
    <ul>
      <Row
        icon={Server}
        name="Raff {server}"
        text={newer ? m.version_newer(newer) : newest ? m.version_newest() : undefined}
      >
        {#if newer}
          <Button look="plain" href={newer.link}>{m.whats_new()}</Button>
        {/if}
      </Row>
    </ul>
  {/snippet}
</Loaded>
