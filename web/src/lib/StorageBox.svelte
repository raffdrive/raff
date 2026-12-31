<script lang="ts">
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import { createMyDrives, createStorageSettings } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import { size, usedOf } from "#lib/size.ts";
  import Loaded from "#lib/ui/Loaded.svelte";

  let { isAdmin, isHere, wide }: { isAdmin: boolean; isHere: boolean; wide: boolean } = $props();

  const drives = createMyDrives();
  const mine = $derived(drives.data?.find(({ isMine }) => isMine));
  // Without a limit, only the disk of the server ends somewhere. How big it is only admins know.
  const needsDisk = $derived(isAdmin && !!mine && !mine.limitBytes);
  const disk = createStorageSettings(() => ({ query: { enabled: needsDisk } }));

  const box = $derived.by(() => {
    if (drives.isPending || (needsDisk && disk.isPending)) return undefined;
    if (!mine) return {};
    const { usedBytes, limitBytes } = mine;
    const used = size(usedBytes);
    if (limitBytes) return { used, text: usedOf(mine), part: Math.min(usedBytes / limitBytes, 1) };
    if (!needsDisk || !disk.data) return { used, text: usedOf(mine) };
    const { diskFree } = disk.data;
    // Not "of the whole disk": there is more on it than the files of one person.
    return {
      used,
      text: m.used_and_free({ used, free: size(diskFree) }),
      part: usedBytes / Math.max(usedBytes + diskFree, 1),
    };
  });
</script>

<!-- How full my drive is, at the bottom of the side bar. If nobody knows, it is still the way there.
     The slim one has only room for what is used, and says the rest to a mouse or a screen reader.
     The wide one has its whole width at once, so no line breaks while the bar is getting wide. -->
<a
  href="/storage"
  aria-current={isHere ? "page" : undefined}
  aria-label={wide ? undefined : [m.storage(), box?.text].filter(Boolean).join(": ")}
  title={wide ? undefined : (box?.text ?? m.storage())}
  class={[
    "mb-2 block rounded-control bg-bar-ink/10 outline-offset-[-3px] outline-bar-ink hover:bg-bar-ink/20 aria-[current=page]:bg-bar-on aria-[current=page]:text-bar-on-ink aria-[current=page]:outline-bar-on-ink",
    wide ? "w-52 p-3" : "px-3 py-2.5 text-center",
  ]}
>
  {#if wide}<span class="font-medium">{m.storage()}</span>{/if}
  <Loaded
    name="storage box {wide ? 'wide' : 'slim'}"
    query={{ data: box, error: null, refetch: drives.refetch }}
  >
    {#snippet shape()}
      <span class={["my-1.5 bone h-2.5 bg-current/25!", wide ? "w-4/5" : "mx-auto w-12"]}></span>
      <span class="mt-2.5 mb-1.25 bone h-1.5 rounded-full! bg-current/25!"></span>
    {/snippet}
    {#snippet children({ used, text, part })}
      {#if wide}
        <p class="text-small text-balance">{text}</p>
      {:else}
        <p class="font-semibold">{used ?? m.storage()}</p>
      {/if}
      {#if part !== undefined}
        <div
          class={["mt-1 flex items-center gap-2", wide ? "h-4" : "flex-col pt-1"]}
          aria-hidden="true"
        >
          <div class="h-1.5 w-full overflow-hidden rounded-full bg-current/25">
            <div class="h-full bg-gold" style:width="{part * 100}%"></div>
          </div>
          {#if part >= 0.9}<TriangleAlert size={16} strokeWidth={1.75} class="shrink-0" />{/if}
        </div>
      {/if}
    {/snippet}
  </Loaded>
</a>
