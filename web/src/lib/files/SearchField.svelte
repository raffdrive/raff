<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { m } from "#lib/paraglide/messages.js";

  const isHere = $derived(page.url.pathname === "/search");
  // What stands in the address counts, also after "back".
  let typed = $derived(isHere ? (page.url.searchParams.get("text") ?? "") : "");
  let wait: ReturnType<typeof setTimeout>;

  /** Searches while somebody types, but not for every letter. */
  function look(after: number) {
    clearTimeout(wait);
    wait = setTimeout(() => {
      const text = typed.trim();
      if (!isHere && !text) return;
      const to = text ? `/search?text=${encodeURIComponent(text)}` : "/search";
      void goto(to, { replace: isHere, reset: false });
    }, after);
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
    aria-label={m.search()}
    placeholder={m.search()}
    autocomplete="off"
    enterkeyhint="search"
    bind:value={typed}
    oninput={() => look(150)}
    {@attach (field) => {
      // On the phone this page is only for searching.
      if (isHere && !typed) field.focus();
    }}
    class="h-11.5 w-full rounded-control border border-field bg-paper ps-11 pe-3 text-ink caret-accent max-tablet:border-0 max-tablet:text-[1rem]"
  />
</form>
