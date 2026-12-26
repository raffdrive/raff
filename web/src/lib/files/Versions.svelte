<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import HistoryIcon from "@lucide/svelte/icons/history";
  import { createRestoreVersion, createShowVersions } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { size } from "#lib/size.ts";
  import { exactly } from "#lib/when.ts";
  import type { Line } from "./actions.ts";
  import { may, type Place } from "./entries.ts";
  import { askNow } from "./live.svelte.ts";

  let { items, place, onclose }: { items: Line[]; place: Place; onclose: () => void } = $props();

  // svelte-ignore state_referenced_locally (one dialog is about one file)
  const item = items[0]!;
  const versions = createShowVersions(() => item.id);
  const restore = createRestoreVersion(() => ({ mutation: { onSuccess: askNow } }));
  const mayRestore = $derived(may(item.level ?? place.level, "edit"));
</script>

<Dialog title={m.versions()} {onclose}>
  <p class="-mt-2 mb-3 text-mute wrap-anywhere"><bdi>{item.name}</bdi></p>
  <Loaded name="versions" query={versions} rows={2}>
    {#snippet children(versions)}
      <ul>
        {#each versions as { id, isNewest, createdAt, createdBy, bytes } (id)}
          <Row
            icon={HistoryIcon}
            name={isNewest ? m.version_now() : exactly(createdAt)}
            text={[isNewest && exactly(createdAt), createdBy, size(bytes)]
              .filter(Boolean)
              .join(" · ")}
            error={restore.variables?.version === id ? restore.error : undefined}
          >
            <a
              href="{place.source.file(item.id)}?version={id}"
              download={item.name}
              aria-label="{m.download()}: {exactly(createdAt)}"
              title={m.download()}
              class="grid size-11.5 place-items-center rounded-control text-accent hover:bg-soft"
            >
              <Download size={19} strokeWidth={1.75} aria-hidden="true" />
            </a>
            {#if !isNewest && mayRestore}
              <Button
                look="plain"
                aria-label="{m.restore()}: {exactly(createdAt)}"
                busy={restore.isPending && restore.variables.version === id}
                onclick={() => restore.mutate({ id: item.id, version: id })}
              >
                {m.restore()}
              </Button>
            {/if}
          </Row>
        {/each}
      </ul>
    {/snippet}
  </Loaded>
  <div class="mt-4 grid"><Button onclick={onclose}>{m.close()}</Button></div>
</Dialog>
