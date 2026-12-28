<script lang="ts">
  import { untrack } from "svelte";
  import { type Code, type Found, lookFor, lookOn, replace, show } from "./code.ts";
  import { isCode } from "./kinds.ts";
  import type { Reading } from "./reading.svelte.ts";
  import SearchBar from "./SearchBar.svelte";

  let { text, name, onwrite, reading }: Omit<Code, "isCode" | "onfound"> & { reading: Reading } =
    $props();

  let view: ReturnType<typeof show>;
  /** What stands there now. */
  export const read = () => view.state.sliceDoc();

  let found = $state.raw<Found>();
  const tellFound = (now: Found) => (found = now);
  const open = (box: HTMLElement) =>
    untrack(() => {
      view = show(box, { text, name, isCode: isCode({ name }), onwrite, onfound: tellFound });
      if (onwrite) view.focus();
      return () => view.destroy();
    });
</script>

<div class="flex h-full min-h-0 flex-1 flex-col">
  <SearchBar
    {reading}
    {found}
    onsearch={(words, isExact) => lookFor(view, words, isExact)}
    onmove={(isBack) => lookOn(view, isBack)}
    onreplace={onwrite && ((words, isAll) => replace(view, words, isAll))}
  />
  <!-- An iPhone makes the whole page bigger when somebody writes in smaller letters. -->
  <div
    {@attach open}
    dir="ltr"
    class={["min-h-0 flex-1 text-small", onwrite && "max-tablet:text-[1rem]"]}
  ></div>
</div>
