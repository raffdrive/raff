<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { notices } from "#lib/notices.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { explain } from "#lib/problem.ts";
  import IconButton from "./IconButton.svelte";
  import Mosaic from "./Mosaic.svelte";

  const notice = $derived(notices.now);
  const words = $derived(
    [notice?.text, notice?.error && explain(notice.error)].filter(Boolean).join(" "),
  );
  let isRead = $state(false);

  // Whoever has the mouse or the keyboard on it is still reading. What went wrong stays longer.
  $effect(() => {
    if (!notice || isRead || notice.isGoingOn) return;
    const time = setTimeout(() => (notices.now = undefined), notice.error ? 15_000 : 8000);
    return () => clearTimeout(time);
  });
</script>

<!-- Always there, so a screen reader notices when something appears in it. -->
<div
  role={notice?.error ? "alert" : "status"}
  class="pointer-events-none absolute inset-x-4 bottom-4 z-20 grid max-tablet:bottom-22 justify-items-center"
>
  {#if notice && words}
    <!-- svelte-ignore a11y_no_static_element_interactions (it only waits a little longer) -->
    <div
      onpointerenter={() => (isRead = true)}
      onpointerleave={() => (isRead = false)}
      onfocusin={() => (isRead = true)}
      onfocusout={() => (isRead = false)}
      class="pointer-events-auto flex max-w-140 items-center gap-1 rounded-control bg-ink ps-4 text-paper shadow-float transition starting:[translate:0_0.5rem] starting:opacity-0"
    >
      <div class="flex-1 py-3">
        <p class="wrap-anywhere">{words}</p>
        {#if notice.isGoingOn}
          <div class="mt-2.5"><Mosaic label={notice.text ?? ""} part={notice.part} isOnInk /></div>
        {/if}
      </div>
      {#if notice.action}
        {const action = $derived(notice.action!)}
        <button
          class="min-h-11.5 shrink-0 rounded-control px-3 font-semibold underline underline-offset-3 outline-paper"
          onclick={() => {
            // Without this notice there is nothing left that could be run.
            const { run } = action;
            notices.now = undefined;
            run();
          }}
        >
          {action.text}
        </button>
      {/if}
      <IconButton
        icon={X}
        label={m.close()}
        class="outline-paper"
        onclick={() => {
          notice.onclose?.();
          notices.now = undefined;
        }}
      />
    </div>
  {/if}
</div>
