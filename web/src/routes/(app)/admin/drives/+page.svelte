<script lang="ts">
  import { keepPreviousData } from "@tanstack/svelte-query";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import Plus from "@lucide/svelte/icons/plus";
  import User from "@lucide/svelte/icons/user";
  import { createListDrives, type DriveDetails } from "#lib/api/index.ts";
  import Share from "#lib/files/Share.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import { size } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Drive from "./Drive.svelte";

  let typed = $state("");
  let text = $state("");
  // Asks once somebody stops typing, not for every letter.
  $effect(() => {
    const next = typed.trim();
    const wait = setTimeout(() => (text = next), 200);
    return () => clearTimeout(wait);
  });
  const drives = createListDrives(
    () => ({ text }),
    () => ({ query: { placeholderData: keepPreviousData } }),
  );
  const MOST = 100;

  let open = $state.raw<DriveDetails | "new">();
  let sharing = $state.raw<{ id: string; name: string }>();

  function about({ usedBytes, limitBytes }: DriveDetails) {
    const used = size(usedBytes);
    return limitBytes ? m.used_of({ used, limit: size(limitBytes) }) : m.used_only({ used });
  }
</script>

<div class="mt-6 flex max-w-160 flex-wrap items-end gap-3">
  <div class="min-w-[min(13rem,100%)] flex-1">
    <Field label={m.drive_search()} type="search" autocomplete="off" bind:value={typed} />
  </div>
  <Button look="main" onclick={() => (open = "new")}>
    <Plus size={19} strokeWidth={1.75} aria-hidden="true" />
    {m.drive_add()}
  </Button>
</div>

<div class="mt-3 max-w-160">
  <Loaded name="drives" query={drives} rows={6}>
    {#snippet children(drives)}
      <ul>
        {#each drives.slice(0, MOST) as drive (drive.id)}
          <Row icon={drive.isShared ? HardDrive : User} name={drive.name} text={about(drive)}>
            {#if drive.isShared}
              <Button
                look="plain"
                aria-label={m.people_of(drive)}
                onclick={() => (sharing = { id: drive.folder, name: drive.name })}
              >
                {m.drive_people()}
              </Button>
            {/if}
            <Button
              look="plain"
              aria-label="{m.change()}: {drive.name}"
              onclick={() => (open = drive)}
            >
              {m.change()}
            </Button>
          </Row>
        {/each}
      </ul>
      {#if !drives.length}
        <p class="py-6 text-mute">{m.drive_none()}</p>
      {:else if drives.length > MOST}
        <p class="py-4 text-mute">{m.drive_more()}</p>
      {/if}
    {/snippet}
  </Loaded>
</div>

{#if open}
  <!-- Nobody can open a new one yet, so the next question is: who? -->
  <Drive
    drive={open === "new" ? undefined : open}
    onclose={() => (open = undefined)}
    onmade={(made) => (sharing = made)}
  />
{/if}
{#if sharing}<Share items={[sharing]} isDrive onclose={() => (sharing = undefined)} />{/if}
