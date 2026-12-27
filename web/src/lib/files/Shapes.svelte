<script lang="ts">
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "#lib/ui/Skeleton.svelte";

  let {
    view = choices.view,
    isInside = false,
  }: {
    view?: typeof choices.view;
    /** With a line of what is written in them. */
    isInside?: boolean;
  } = $props();

  const widths = [38, 52, 30, 46, 60, 34, 50, 42, 56, 36];
</script>

<!-- A list of files that is still on its way, in the view that somebody chose. -->
<Skeleton>
  {#if isInside}
    <div class="mb-1 font-medium text-mute" aria-hidden="true">{m.inside_files()}</div>
  {:else}
    <div class="flex h-11 items-center"><span class="bone h-3 w-16"></span></div>
  {/if}
  {#if isInside || view === "list"}
    {#each widths as width (width)}
      <div
        class={[
          "relative flex items-center gap-3.5 after:absolute after:start-11.5 after:end-0 after:bottom-0 after:h-px after:bg-line max-tablet:after:start-14",
          isInside ? "h-(--row-text)" : "h-(--row)",
        ]}
      >
        <span class="bone size-8 shrink-0 max-tablet:size-10.5"></span>
        <span class="grid flex-1 gap-2">
          <span class="bone h-3.5" style:width="{width}%"></span>
          <span class="bone h-2.5 w-24 tablet:hidden"></span>
          {#if isInside}<span class="bone h-2.5 w-11/12"></span>{/if}
        </span>
        <span class="bone h-3 w-14 max-tablet:hidden"></span>
      </div>
    {/each}
  {:else}
    <div class="grid grid-cols-[repeat(auto-fill,minmax(10.5rem,1fr))] gap-x-4 gap-y-6">
      {#each widths as width (width)}
        <span class="grid gap-3">
          <span class="bone h-31.5 rounded-control!"></span>
          <span class="bone h-3.5" style:width="{width + 30}%"></span>
        </span>
      {/each}
    </div>
  {/if}
</Skeleton>
