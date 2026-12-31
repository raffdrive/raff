<script lang="ts">
  import FolderSearch from "@lucide/svelte/icons/folder-search";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Trash from "@lucide/svelte/icons/trash-2";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    createMySearches,
    getMySearchesQueryKey,
    removeSearch,
    saveSearch,
    type SavedSearch,
  } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { menu, whereOf } from "#lib/menu.svelte.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/texts.ts";
  import Skeleton from "#lib/ui/Skeleton.svelte";

  let {
    isList = true,
    class: classes = "",
  }: {
    /** Without the list it is only there for {@link open}. */
    isList?: boolean;
    class?: string;
  } = $props();

  const all = createMySearches();
  // Most people have none. The place is only kept if there were some before.
  const MEMORY = "had searches";
  const wasThere = localStorage.getItem(MEMORY) === "true";
  $effect(() => {
    if (all.data) localStorage.setItem(MEMORY, String(all.data.length > 0));
  });
  let changing = $state.raw<SavedSearch>();

  /** What can be done with one of them. */
  export function open(one: SavedSearch, at: Element | { x: number; y: number }) {
    const rename = { icon: Pencil, text: m.rename(), run: () => (changing = one) };
    const forget = { icon: Trash, text: m.remove(), isDanger: true, run: () => void remove(one) };
    menu.now = { at, title: one.name, entries: [[rename], [forget]] };
  }

  const again = () => client.invalidateQueries({ queryKey: getMySearchesQueryKey() });

  /** It goes away at once, and comes back if the server says no. */
  async function remove({ id, name, filters }: SavedSearch) {
    const before = client.getQueryData<SavedSearch[]>(getMySearchesQueryKey());
    client.setQueryData<SavedSearch[]>(getMySearchesQueryKey(), (known) =>
      known?.filter((one) => one.id !== id),
    );
    if (page.url.searchParams.get("saved") === id) void goto("/search", { replace: true });
    const back = () => saveSearch({ name, filters }).then(again, (error: Error) => tell({ error }));
    try {
      await removeSearch(id);
      tell({
        text: m.search_removed({ name }),
        action: { text: m.undo(), run: () => void back() },
      });
    } catch (error) {
      client.setQueryData(getMySearchesQueryKey(), before);
      tell({ error: error as Error });
    }
    void again();
  }
</script>

<!-- They open like a folder, and what is in them is always up to date. -->
{#if isList && all.data?.length}
  <ul
    aria-label={m.searches()}
    class={[
      "flex gap-2 overflow-x-auto [scrollbar-width:none] max-tablet:-mx-4 max-tablet:px-4",
      classes,
    ]}
  >
    {#each all.data as one (one.id)}
      <li class="shrink-0">
        <a
          href="/search?{one.filters}&saved={one.id}"
          oncontextmenu={(event) => {
            event.preventDefault();
            open(one, whereOf(event));
          }}
          class="flex h-11 max-w-60 items-center gap-2 rounded-control bg-panel px-3.5 font-medium outline-offset-[-3px] hover:bg-soft"
        >
          <FolderSearch
            size={18}
            strokeWidth={1.75}
            class="shrink-0 text-accent"
            aria-hidden="true"
          />
          <bdi class="truncate">{one.name}</bdi>
        </a>
      </li>
    {/each}
  </ul>
{:else if isList && all.isPending && wasThere}
  <div class={classes}>
    <Skeleton>
      <div class="flex gap-2">
        {#each [8, 6.5] as width (width)}
          <span class="bone h-11 rounded-control!" style:width="{width}rem"></span>
        {/each}
      </div>
    </Skeleton>
  </div>
{/if}
{#if changing}
  {#await import("./SaveSearch.svelte") then { default: SaveSearch }}
    <SaveSearch id={changing.id} name={changing.name} onclose={() => (changing = undefined)} />
  {/await}
{/if}
