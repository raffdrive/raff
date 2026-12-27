<script lang="ts">
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import { goto } from "$app/navigation";
  import { createRecent } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { mine } from "./actions.ts";
  import Picture from "./Picture.svelte";

  const recent = createRecent();
  const some = $derived(recent.data?.slice(0, 4));

  // Whoever never opened a file has none of this. Its place is only kept if it was there before.
  const MEMORY = "had quick access";
  const wasThere = localStorage.getItem(MEMORY) === "true";
  $effect(() => {
    if (some) localStorage.setItem(MEMORY, String(some.length > 0));
  });

  function open(event: MouseEvent, id: string) {
    if (event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    void goto(`/recent?open=${id}`, { state: { isOnTop: true } });
  }
</script>

{#if some ? some.length : wasThere}
  <section aria-label={m.quick_access()} class="mb-3 tablet:mt-3">
    <button
      type="button"
      aria-expanded={choices.quick}
      onclick={() => (choices.quick = !choices.quick)}
      class="-ms-2 flex min-h-11 items-center gap-1.5 rounded-control px-2 font-medium text-mute hover:text-ink"
    >
      {m.quick_access()}
      <ChevronUp
        size={17}
        strokeWidth={1.75}
        class={["transition-[rotate]", !choices.quick && "rotate-180"]}
        aria-hidden="true"
      />
    </button>
    {#if choices.quick}
      <!-- One row and never more: what has no room is cut off, or on the phone further to the side. -->
      <div
        class="h-17 overflow-hidden max-tablet:-mx-4 max-tablet:overflow-x-auto max-tablet:px-4 max-tablet:[scrollbar-width:none]"
      >
        {#if some}
          <ul
            class="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-3 max-tablet:w-max max-tablet:grid-flow-col max-tablet:auto-cols-[12rem] max-tablet:grid-cols-none"
          >
            {#each some as item (item.id)}
              <li>
                <a
                  href="/recent?open={item.id}"
                  data-sveltekit-preload-data="off"
                  onclick={(event) => open(event, item.id)}
                  class="flex h-17 items-center gap-3 rounded-panel bg-panel px-3 outline-offset-[-3px] hover:bg-soft"
                >
                  <span class="w-9 shrink-0">
                    <Picture {item} source={mine} />
                  </span>
                  <span class="min-w-0">
                    <bdi class="block truncate font-medium">{item.name}</bdi>
                    <bdi class="block truncate text-small text-mute">
                      {item.folder?.name || m.my_files()}
                    </bdi>
                  </span>
                </a>
              </li>
            {/each}
          </ul>
        {:else}
          <Skeleton>
            <div class="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-3">
              {#each { length: 4 }}<span class="bone h-17 rounded-panel!"></span>{/each}
            </div>
          </Skeleton>
        {/if}
      </div>
    {/if}
  </section>
{/if}
