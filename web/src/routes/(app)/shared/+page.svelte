<script lang="ts">
  import { createMyDrives, createSharedWithMe } from "#lib/api/index.ts";
  import FileIcon from "#lib/files/FileIcon.svelte";
  import List from "#lib/files/List.svelte";
  import { m } from "#lib/paraglide/messages.js";

  const files = createSharedWithMe();
  const drives = createMyDrives();
  // Both come at once. Otherwise what is there already would move down.
  const isReady = $derived(!files.isPending && !drives.isPending);
  const shared = $derived(isReady ? (drives.data?.filter(({ isMine }) => !isMine) ?? []) : []);
</script>

<List
  title={m.shared()}
  query={files}
  about="shared"
  {isReady}
  noneTitle={m.empty_shared()}
  noneText={m.empty_shared_text()}
>
  {#if shared.length}
    <h2 class="mt-3 mb-2 font-medium text-mute max-tablet:mt-0">{m.shared_drives()}</h2>
    <ul class="mb-3 grid grid-cols-[repeat(auto-fill,minmax(min(12rem,100%),1fr))] gap-2.5">
      {#each shared as { id, folder, name } (id)}
        <li>
          <a
            href="/folder/{folder}"
            class="flex min-h-12 items-center gap-2.5 rounded-card border border-line px-2.5 hover:bg-panel"
          >
            <span class="w-7 shrink-0"><FileIcon {name} isFolder /></span>
            <bdi class="min-w-0 truncate text-name font-medium">{name}</bdi>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</List>
