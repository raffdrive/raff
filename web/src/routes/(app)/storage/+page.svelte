<script lang="ts">
  import { createMyDrives, createStorageParts } from "#lib/api/index.ts";
  import Empty from "#lib/files/Empty.svelte";
  import { may } from "#lib/files/entries.ts";
  import Files from "#lib/files/Files.svelte";
  import { chosenDrive } from "#lib/files/drive.svelte.ts";
  import WhichDrive from "#lib/files/WhichDrive.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import { size, usedOf } from "#lib/size.ts";
  import Loaded from "#lib/ui/Loaded.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";
  import Title from "#lib/ui/Title.svelte";

  const drives = createMyDrives();
  const all = $derived(drives.data?.filter(({ level }) => may(level, "edit")) ?? []);
  const drive = $derived(chosenDrive(all));
  const storage = createStorageParts(
    () => drive?.id ?? "",
    () => ({ query: { enabled: !!drive } }),
  );
  const error = $derived(storage.error ?? drives.error);

  const kinds = [
    { value: "files", name: m.files() },
    { value: "folders", name: m.folders() },
  ] as const;
  let kind = $state<(typeof kinds)[number]["value"]>("files");
  const items = $derived(storage.data?.[kind] ?? (error ? [] : undefined));

  const parts = $derived.by(() => {
    if (!storage.data) return [];
    const { fileBytes, versionBytes, trashBytes } = storage.data;
    return [
      { name: m.files(), bytes: fileBytes, colour: "bg-accent" },
      { name: m.old_versions(), bytes: versionBytes, colour: "bg-second" },
      {
        name: m.trash(),
        bytes: trashBytes,
        colour: "bg-mute",
        href: drive?.isMine ? "/trash" : `/trash?drive=${drive?.id}`,
      },
    ];
  });
  const used = $derived(storage.data?.usedBytes ?? 0);
  /** Somebody can be above their limit. */
  const whole = $derived(Math.max(drive?.limitBytes ?? 0, used, 1));
  const free = $derived(drive?.limitBytes && Math.max(drive.limitBytes - used, 0));
  const about = $derived(usedOf({ usedBytes: used, limitBytes: drive?.limitBytes }));
</script>

{#key drive?.id}
  <Files name={m.storage()} {items} about="storage" keepsOrder level={drive?.level}>
    {#snippet head()}
      <Title text={m.storage()} />
      <div class="flex">
        <WhichDrive label={m.storage_of()} {all} {drive} />
      </div>
      {#if !error}
        <section class="mt-3 mb-6 rounded-panel bg-panel p-4" aria-label={m.storage_parts()}>
          <Loaded name="storage parts" query={storage}>
            {#snippet shape()}
              <span class="my-1 bone h-4.5 w-48"></span>
              <span class="mt-3 bone h-3 rounded-full"></span>
              <span class="mt-4 bone h-4 w-3/5"></span>
            {/snippet}
            {#snippet children({ versionBytes, trashBytes })}
              <h2 class="text-subtitle font-semibold">{about}</h2>
              <div
                class="mt-3 flex h-3 gap-0.5 overflow-hidden rounded-full bg-track"
                aria-hidden="true"
              >
                {#each parts.filter(({ bytes }) => bytes) as { name, bytes, colour } (name)}
                  <div class="{colour} min-w-1" style:width="{(bytes / whole) * 100}%"></div>
                {/each}
              </div>
              <ul class="mt-3 flex flex-wrap gap-x-6 gap-y-1.5">
                {#each parts as { name, bytes, colour, href } (name)}
                  <li class="flex items-center gap-2">
                    <span
                      class="size-3 shrink-0 rounded-progress {colour}"
                      aria-hidden="true"
                    ></span>
                    {#if href}
                      <a
                        {href}
                        class="reach rounded-icon font-semibold text-accent hover:underline"
                      >
                        {name}
                      </a>
                    {:else}
                      {name}
                    {/if}
                    <span class="text-mute">{size(bytes)}</span>
                  </li>
                {/each}
                {#if free !== null && free !== undefined}
                  <li class="flex items-center gap-2">
                    <span
                      class="size-3 shrink-0 rounded-progress bg-track"
                      aria-hidden="true"
                    ></span>
                    {m.storage_free()} <span class="text-mute">{size(free)}</span>
                  </li>
                {/if}
              </ul>
              {#if versionBytes || trashBytes}
                <p class="mt-3 max-w-[65ch] text-mute">
                  {#if versionBytes}{m.old_versions_text()}{/if}
                  {#if trashBytes}{m.storage_trash_text()}{/if}
                </p>
              {/if}
            {/snippet}
          </Loaded>
        </section>
      {/if}
      <div class="max-w-160">
        <OneOf label={m.storage_biggest()} options={kinds} bind:value={kind} />
      </div>
    {/snippet}
    {#snippet empty()}
      <Empty
        title={kind === "files" ? m.empty_storage() : m.empty_storage_folders()}
        {error}
        again={() => (drive ? storage : drives).refetch()}
      />
    {/snippet}
  </Files>
{/key}
