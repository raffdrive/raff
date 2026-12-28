<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import { addTag, createMyTags, getMyTagsQueryKey, type Tag } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { type Line, setTag } from "./actions.ts";
  import type { Place } from "./entries.ts";

  let { items, place, onclose }: { items: Line[]; place: Place; onclose: () => void } = $props();

  const all = createMyTags();
  // svelte-ignore state_referenced_locally (one window is about these files)
  let lines = $state.raw(items);
  let typed = $state("");
  let error = $state.raw<Error>();
  let isAdding = $state(false);

  const words = $derived(typed.trim().toLocaleLowerCase());
  const known = $derived(all.data?.some(({ name }) => name.toLocaleLowerCase() === words));

  /** Shows at once. If the server says no, it goes back. */
  async function set(tag: string, isOn: boolean) {
    const before = lines;
    lines = lines.map((item) => {
      const others = item.tags.filter((id) => id !== tag);
      return { ...item, tags: isOn ? [...others, tag] : others };
    });
    const done = await setTag(before, lines, tag, isOn, place.at);
    if (done.length < before.length) lines = before;
  }

  async function add() {
    const name = typed.trim();
    if (!name || isAdding) return;
    isAdding = true;
    error = undefined;
    try {
      const { id } = await addTag({ name });
      const key = getMyTagsQueryKey();
      client.setQueryData<Tag[]>(key, (now = []) =>
        now.some((it) => it.id === id) ? now : [...now, { id, name, count: 0 }],
      );
      typed = "";
      void set(id, true);
    } catch (reason) {
      error = reason as Error;
    }
    isAdding = false;
  }
</script>

<!-- Every press counts at once, so there is nothing to save. -->
<Dialog kind="drawer" title={m.tags_title({ count: items.length, name: items[0]!.name })} {onclose}>
  <form
    onsubmit={(event) => {
      event.preventDefault();
      void add();
    }}
  >
    <Field label={m.tag_find()} autocomplete="off" maxlength={50} dir="auto" bind:value={typed} />
    <Trouble {error} />
    <div class="mt-2 h-60 overflow-y-auto overscroll-contain">
      <Loaded name="tags" query={all} rows={3}>
        {#snippet children(tags)}
          {#if words && !known}
            <button
              class="flex min-h-11.5 w-full items-center gap-3 rounded-control px-2 text-start font-semibold text-accent hover:bg-soft aria-busy:breathing"
              aria-busy={isAdding}
            >
              <Plus size={20} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
              <span class="wrap-anywhere">{m.tag_add({ name: typed.trim() })}</span>
            </button>
          {/if}
          {#each
            tags.filter(({ name }) => name.toLocaleLowerCase().includes(words)) as { id, name } (id)
          }
            {const count = $derived(lines.filter((item) => item.tags.includes(id)).length)}
            <label
              class="flex min-h-11.5 cursor-pointer items-center gap-3 rounded-control px-2 hover:bg-soft"
            >
              <input
                type="checkbox"
                class="size-5 shrink-0"
                checked={count === lines.length}
                indeterminate={count > 0 && count < lines.length}
                onchange={({ currentTarget }) => set(id, currentTarget.checked)}
              />
              <bdi class="wrap-anywhere">{name}</bdi>
            </label>
          {:else}
            {#if !words}<p class="px-2 py-3 text-mute">{m.tags_text()}</p>{/if}
          {/each}
        {/snippet}
      </Loaded>
    </div>
  </form>
  <div class="mt-4 grid"><Button onclick={onclose}>{m.done()}</Button></div>
</Dialog>
