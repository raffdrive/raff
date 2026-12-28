import { createMyTags, type Tag } from "#lib/api/index.ts";

/** Out of these words, those that somebody gave to it, in their order. Call it in a component. */
export function tagsOf(item: () => { tags: string[] }): () => Tag[] {
  const all = createMyTags(() => ({ query: { enabled: item().tags.length > 0 } }));
  return () => {
    const { tags } = item();
    return tags.length ? (all.data?.filter(({ id }) => tags.includes(id)) ?? []) : [];
  };
}
