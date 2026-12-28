<script lang="ts">
  import { untrack } from "svelte";
  import { type Code, setSearch, show } from "./code.ts";
  import { isCode } from "./kinds.ts";

  import type { Reading } from "./reading.svelte.ts";

  let { text, name, onwrite, reading }: Omit<Code, "isCode" | "onsearch"> & { reading?: Reading } =
    $props();

  let view: ReturnType<typeof show>;
  /** What stands there now. */
  export const read = () => view.state.sliceDoc();

  const onsearch = (isOpen: boolean) => {
    if (reading) reading.isSearching = isOpen;
  };
  $effect(() => {
    if (reading) setSearch(view, reading.isSearching);
  });

  const open = (box: HTMLElement) =>
    untrack(() => {
      view = show(box, { text, name, isCode: isCode({ name }), onwrite, onsearch });
      if (onwrite) view.focus();
      return () => view.destroy();
    });
</script>

<!-- An iPhone makes the whole page bigger when somebody writes in smaller letters. -->
<div
  {@attach open}
  dir="ltr"
  class={["h-full min-h-0 flex-1 text-small", onwrite && "max-tablet:text-[1rem]"]}
></div>
