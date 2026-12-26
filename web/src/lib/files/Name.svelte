<script lang="ts">
  import type { Line } from "./actions.ts";
  import type { Place } from "./entries.ts";
  import { split } from "./kinds.ts";

  let { item, place }: { item: Line; place: Place } = $props();

  // Of a long name the middle goes, not the ending: that says what it is.
  const [stem, ending] = $derived(item.isFolder ? [item.name, ""] : split(item.name));
</script>

<a
  href={place.hrefOf(item)}
  aria-label={item.name}
  title={item.name}
  tabindex="-1"
  draggable="false"
  data-open
  data-sveltekit-preload-data={item.isFolder ? undefined : "off"}
  class="flex w-fit max-w-full min-w-0 rounded-icon text-name font-medium hover:underline"
>
  <bdi class="flex min-w-0">
    <span class="truncate whitespace-pre">{stem}</span>
    <span class="shrink-0 whitespace-pre">{ending}</span>
  </bdi>
</a>
