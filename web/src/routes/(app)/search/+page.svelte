<script lang="ts">
  import { keepPreviousData, replaceEqualDeep } from "@tanstack/svelte-query";
  import { page } from "$app/state";
  import { createSearch, createSearchInside, type Inside } from "#lib/api/index.ts";
  import Empty from "#lib/files/Empty.svelte";
  import Files from "#lib/files/Files.svelte";
  import SearchField from "#lib/files/SearchField.svelte";
  import ViewSwitch from "#lib/files/ViewSwitch.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  const text = $derived(page.url.searchParams.get("text") ?? "");
  const found = createSearch(
    () => ({ text }),
    () => ({ query: { enabled: !!text, placeholderData: keepPreviousData } }),
  );
  // One letter is in every file, but in Chinese it is a whole word.
  const canBeInside = $derived([...text].length > 1 || /[^\0-\x7f]/.test(text));
  const inside = createSearchInside(
    () => ({ text }),
    () => ({
      query: {
        enabled: canBeInside,
        placeholderData: keepPreviousData,
        // What is still being read shows by itself as soon as it can be found.
        refetchInterval: ({ state }) => (state.data?.unread ? 5000 : false),
        structuralSharing: (before, now) => inOrder(before as Inside | undefined, now as Inside),
      },
    }),
  );

  /** Whatever comes later stands at the end, so no line moves away from under a finger. */
  function inOrder(before: Inside | undefined, now: Inside): Inside {
    if (!before?.unread) return replaceEqualDeep(before, now);
    const places = new Map(before.files.map(({ id }, index) => [id, index]));
    const placeOf = ({ id }: { id: string }) => places.get(id) ?? places.size;
    const files = now.files.toSorted((one, other) => placeOf(one) - placeOf(other));
    return replaceEqualDeep(before, { ...now, files });
  }

  // While they type, the last answer stays until the next one is there. But "nothing" was only the
  // answer to the last question.
  const names = $derived(found.isPlaceholderData && !found.data?.length ? undefined : found.data);
  const texts = $derived.by(() => {
    if (!canBeInside || !names) return [];
    const ids = new Set(names.map(({ id }) => id));
    return inside.data?.files.filter(({ id }) => !ids.has(id)) ?? [];
  });
  const isLooking = $derived(
    canBeInside && !!names && (inside.isPending || (inside.isPlaceholderData && !texts.length)),
  );

  // With less, the server only looks at how a name begins.
  const isShort = $derived(!text.split(/\s+/).some((word) => [...word].length > 2));
</script>

{#snippet note(classes: string)}
  {#if canBeInside && inside.error}
    <div class={["flex flex-wrap items-center gap-x-4 gap-y-2", classes]}>
      <Trouble text={m.inside_trouble()} />
      <Button onclick={() => inside.refetch()}>{m.try_again()}</Button>
    </div>
  {:else if canBeInside && inside.data?.unread}
    <p class={["text-mute", classes]} role="status">
      {m.inside_unread({ count: inside.data.unread })}
    </p>
  {/if}
{/snippet}

<!-- What was found keeps its order: the best ones come first. -->
<Files
  name={m.search_short()}
  items={text ? (names ?? (found.error ? [] : undefined)) : []}
  inside={texts}
  isOld={found.isPlaceholderData}
  isInsideOld={inside.isPlaceholderData}
  {isLooking}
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
        !text
          ? m.search_hint()
          : isShort
            ? m.search_none_short({ text })
            : canBeInside && inside.error
              ? m.search_none_name({ text })
              : m.search_none({ text })
      }
      error={text ? found.error : undefined}
      again={found.refetch}
    >
      {#if text}
        {#if isShort}<p>{m.search_short_text()}</p>{/if}
        {@render note("mt-2 justify-center")}
      {/if}
    </Empty>
  {/snippet}
  {#snippet foot()}
    {#if names?.length || texts.length}{@render note("mt-5")}{/if}
  {/snippet}
</Files>
