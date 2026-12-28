<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import { m } from "#lib/paraglide/messages.js";
  import { part } from "#lib/part.ts";
  import Skeleton from "#lib/ui/Skeleton.svelte";
  import { isCode } from "./kinds.ts";
  import type { Reading } from "./reading.svelte.ts";
  import { MOST, textAt } from "./text.ts";

  let {
    src,
    name,
    bytes,
    isFormatted,
    reading,
    onfail,
  }: {
    src: string;
    name: string;
    bytes: number;
    /** Markdown, and somebody wants to see it as it is meant. */
    isFormatted: boolean;
    reading: Reading;
    onfail: (why?: string, isBusy?: boolean) => void;
  } = $props();

  const text = createQuery(() => textAt(src, bytes));
  $effect(() => {
    if (text.error) onfail();
  });
  const isNumbered = $derived(isCode({ name }));
  const bring = <T>(load: () => Promise<T>) =>
    part(load).catch(() => {
      onfail(m.problem_no_answer(), true);
      return new Promise<never>(() => undefined);
    });
</script>

{#snippet waiting()}
  <Skeleton>
    {#each [70, 90, 55, 80, 35] as width (width)}
      <span class="bone mb-3 h-3" style:width="{width}%"></span>
    {/each}
  </Skeleton>
{/snippet}

{#snippet end()}
  {#if bytes > MOST}<p class="mt-5 text-mute">{m.text_more()}</p>{/if}
{/snippet}

{#if isNumbered && text.data}
  {#await bring(() => import("./Code.svelte"))}
    <div class="p-4 tablet:p-8">{@render waiting()}</div>
  {:then { default: Code }}
    <Code text={text.data.text} {name} {reading} />
    {#if bytes > MOST}<div class="bg-paper px-5 pb-4">{@render end()}</div>{/if}
  {/await}
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (a long text can be scrolled with the keyboard) -->
  <div
    tabindex="0"
    data-scrolls
    class="h-full overflow-auto overscroll-contain p-4 outline-offset-[-3px] tablet:p-8"
  >
    <div class="mx-auto max-w-220 rounded-card bg-paper p-5">
      {#if !text.data}
        {@render waiting()}
      {:else if isFormatted}
        {#await bring(() => import("./Markdown.svelte"))}
          {@render waiting()}
        {:then { default: Markdown }}
          <Markdown text={text.data.text} />
          {@render end()}
        {/await}
      {:else}
        <pre dir="auto" class="font-mono text-small whitespace-pre-wrap wrap-anywhere">{
          text.data.text
        }</pre>
        {@render end()}
      {/if}
    </div>
  </div>
{/if}
