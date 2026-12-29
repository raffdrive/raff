<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { untrack } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { getSearchOffersQueryKey, type Offer } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { m } from "#lib/texts.ts";
  import { askedIn, names, searchFor, searchWith } from "./search.ts";

  let { folder }: { /** The search begins in this one. */ folder?: { id: string; name: string } } =
    $props();

  const isHere = $derived(page.url.pathname === "/search");
  // What stands in the address counts, also after "back".
  let typed = $derived(isHere ? (page.url.searchParams.get("text") ?? "") : "");
  const text = $derived(folder ? m.search_in({ name: folder.name }) : m.search());
  let wait: ReturnType<typeof setTimeout>;

  /** Searches while somebody types, but not for every letter. */
  function look(after: number) {
    clearTimeout(wait);
    wait = setTimeout(() => {
      const wanted = typed.trim();
      if (!isHere && !wanted) return;
      if (folder) names.set(`in${folder.id}`, folder.name);
      const to = searchFor({ text: wanted, ...(folder && { in: folder.id }) });
      void goto(to, { replace: isHere, reset: false });
    }, after);
  }

  /** "Tab" takes the filter that these words could be. If there is none, it goes on as always. */
  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Tab" || event.shiftKey || !isHere) return;
    const asked = askedIn(page.url.searchParams);
    if (typed.trim() !== (asked.text ?? "")) return;
    const [offer] = client.getQueryData<Offer[]>(getSearchOffersQueryKey(asked)) ?? [];
    if (!offer) return;
    event.preventDefault();
    void goto(searchWith(offer), { reset: false });
  }
</script>

<form
  role="search"
  class="relative min-w-0 flex-1 text-mute"
  onsubmit={(event) => {
    event.preventDefault();
    look(0);
  }}
>
  <Search
    size={19}
    strokeWidth={1.75}
    class="pointer-events-none absolute inset-y-0 start-3.5 my-auto"
    aria-hidden="true"
  />
  <input
    type="search"
    aria-label={text}
    placeholder={text}
    autocomplete="off"
    enterkeyhint="search"
    bind:value={typed}
    oninput={() => look(150)}
    {onkeydown}
    {@attach (field) => {
      // On the phone this page is only for searching.
      const isEmpty = () => !typed && !page.url.searchParams.has("saved");
      if (isHere && untrack(isEmpty)) field.focus();
    }}
    class="h-11.5 w-full truncate rounded-control border border-field bg-paper ps-11 pe-3 text-ink caret-accent max-tablet:border-0 max-tablet:text-[1rem]"
  />
</form>
