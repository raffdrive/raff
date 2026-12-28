<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import { createEmpty, createMyDrives } from "#lib/api/index.ts";
  import type { Line } from "#lib/files/actions.ts";
  import Empty from "#lib/files/Empty.svelte";
  import { may } from "#lib/files/entries.ts";
  import Files from "#lib/files/Files.svelte";
  import { trashOf } from "#lib/files/folder.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Title from "#lib/ui/Title.svelte";
  import WhichDrive from "#lib/files/WhichDrive.svelte";

  const drives = createMyDrives();
  // Every drive has its own bin, for everybody who may delete something there.
  const all = $derived(drives.data?.filter(({ level }) => may(level, "edit")) ?? []);
  let chosen = $state<string>();
  const drive = $derived(all.find(({ id, isMine }) => (chosen ? id === chosen : isMine)));

  const bin = createQuery(() => ({ ...trashOf(drive?.id ?? ""), enabled: !!drive }));
  const error = $derived(bin.error ?? drives.error);
  const items = $derived(
    bin.data?.items.map((item): Line => ({
      ...item,
      folder: { id: drive!.folder, name: item.folder ?? "" },
      changedAt: item.trashedAt,
      changedBy: null,
      scan: null,
      sharedWith: 0,
      hasLink: false,
      isStarred: false,
      tags: [],
      version: null,
      hasSmall: false,
      hasLarge: false,
    })) ?? (error ? [] : undefined),
  );
  let isEmptying = $state(false);
  const empty = createEmpty(() => ({ mutation: { onSuccess: () => (isEmptying = false) } }));
</script>

{#key drive?.id}
  <Files name={m.trash()} {items} about="trash" keepsOrder level={drive?.level}>
    {#snippet head()}
      <Title text={m.trash()} />
      <div class="flex min-h-11.5 flex-wrap items-center gap-x-4 text-mute">
        {#if bin.data?.items.length}
          <p class="py-1">{m.trash_text({ days: bin.data.days })}</p>
          {#if may(drive?.level, "manage")}
            <span class="-mx-3">
              <Button look="plainDanger" onclick={() => (isEmptying = true)}>
                {m.trash_empty()}
              </Button>
            </span>
          {/if}
        {/if}
        <WhichDrive label={m.trash_of()} {all} {drive} onchange={(id) => (chosen = id)} />
      </div>
    {/snippet}
    {#snippet empty()}
      <Empty
        title={m.empty_trash()}
        text={bin.data && m.empty_trash_text({ days: bin.data.days })}
        {error}
        again={() => (drive ? bin : drives).refetch()}
      />
    {/snippet}
  </Files>
{/key}

{#if isEmptying && drive}
  <Confirm
    title={m.trash_empty_title()}
    text={m.trash_empty_text()}
    yes={m.trash_empty()}
    busy={empty.isPending}
    error={empty.error}
    onyes={() => empty.mutate({ id: drive.id })}
    onclose={() => (isEmptying = false)}
  />
{/if}
