<script lang="ts">
  import TagIcon from "@lucide/svelte/icons/tag";
  import { createMyTags } from "#lib/api/index.ts";
  import Empty from "#lib/files/Empty.svelte";
  import { m } from "#lib/paraglide/messages.js";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Title from "#lib/ui/Title.svelte";

  const tags = createMyTags();
</script>

<Title text={m.tags()} />
<div class="mt-3">
  <Loaded name="all tags" query={tags} rows={3}>
    {#snippet children(tags)}
      <ul>
        {#each tags as { id, name, count } (id)}
          <li class="border-t border-line first:border-0">
            <a
              href="/tags/{id}"
              class="-mx-3 flex min-h-(--row) items-center gap-3.5 rounded-control px-3 hover:bg-panel"
            >
              <TagIcon
                size={21}
                strokeWidth={1.75}
                class="shrink-0 text-accent"
                aria-hidden="true"
              />
              <bdi class="min-w-0 flex-1 truncate text-name font-medium">{name}</bdi>
              <span class="shrink-0 text-mute">{m.tag_count({ count })}</span>
            </a>
          </li>
        {/each}
      </ul>
      {#if !tags.length}<Empty title={m.empty_tags()} text={m.empty_tags_text()} />{/if}
    {/snippet}
  </Loaded>
</div>
