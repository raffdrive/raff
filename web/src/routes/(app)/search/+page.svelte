<script lang="ts">
  import { keepPreviousData } from "@tanstack/svelte-query";
  import { page } from "$app/state";
  import { createSearch } from "#lib/api/index.ts";
  import Empty from "#lib/files/Empty.svelte";
  import Files from "#lib/files/Files.svelte";
  import SearchField from "#lib/files/SearchField.svelte";
  import ViewSwitch from "#lib/files/ViewSwitch.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Title from "#lib/ui/Title.svelte";

  const text = $derived(page.url.searchParams.get("text") ?? "");
  const found = createSearch(
    () => ({ text }),
    () => ({ query: { enabled: !!text, placeholderData: keepPreviousData } }),
  );
  // With less, the server only looks at how a name begins.
  const isShort = $derived(!text.split(/\s+/).some((word) => [...word].length > 2));
</script>

<!-- What was found keeps its order: the best ones come first. -->
<Files
  name={m.search_short()}
  items={text ? (found.data ?? (found.error ? [] : undefined)) : []}
  keepsOrder
>
  {#snippet head()}
    <Title text={m.search_short()}>
      <span class="max-tablet:hidden"><ViewSwitch /></span>
    </Title>
    <div
      class="sticky top-[calc(3.5rem+var(--safe-top))] z-5 -mx-4 -mt-6 mb-3 bg-bar px-4 pt-0.5 pb-4 tablet:hidden"
    >
      <SearchField />
    </div>
  {/snippet}
  {#snippet empty()}
    <Empty
      title={
        !text ? m.search_hint() : isShort ? m.search_none_short({ text }) : m.search_none({ text })
      }
      text={text && isShort ? m.search_short_text() : undefined}
      error={text ? found.error : undefined}
      again={found.refetch}
    />
  {/snippet}
</Files>
