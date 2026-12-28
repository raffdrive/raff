<script lang="ts">
  import Search from "@lucide/svelte/icons/search";
  import X from "@lucide/svelte/icons/x";
  import { createQuery } from "@tanstack/svelte-query";
  import { beforeNavigate } from "$app/navigation";
  import { createWriteFile } from "#lib/api/index.ts";
  import { Refused } from "#lib/ask.ts";
  import { client } from "#lib/client.ts";
  import { tell } from "#lib/notices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import type { Line, Source } from "./actions.ts";
  import Code from "./Code.svelte";
  import { askNow } from "./live.svelte.ts";
  import { Reading } from "./reading.svelte.ts";
  import { textAt } from "./text.ts";

  let { item, source, onclose }: { item: Line; source: Source; onclose: () => void } = $props();

  // What somebody else saves meanwhile does not change what stands here.
  // svelte-ignore state_referenced_locally
  const first = item;
  let version = first.version!;
  const text = createQuery(() => textAt(source.file(first.id, version), first.bytes));

  let code = $state<ReturnType<typeof Code>>();
  const reading = new Reading();
  let isChanged = $state(false);
  /** Somebody closed it while it was being saved. That comes first. */
  let isLeaving = false;
  let question = $state<"leave" | "conflict">();

  const save = createWriteFile(() => ({
    mutation: {
      meta: { isAboutFiles: true },
      onError: (error) => {
        if (error instanceof Refused && error.status === 409) question = "conflict";
        else tell({ error });
      },
    },
  }));
  async function send() {
    if (save.isPending || !isChanged) return;
    const now = code!.read();
    isChanged = false;
    const data = new Blob([now]);
    const saved = await save
      .mutateAsync({ id: first.id, data, params: { version } })
      .catch(() => undefined);
    if (!saved) {
      isLeaving = false;
      return void (isChanged = true);
    }
    version = saved.version;
    // The viewer behind it has the new text already when this goes away.
    const { queryKey } = textAt(source.file(first.id, version), data.size);
    client.setQueryData(queryKey, { text: now, isUsual: true });
    tell({ text: m.edit_saved() });
    void askNow();
    if (isLeaving && !isChanged) onclose();
  }
  /** Theirs is not lost: it is the version before. */
  async function saveAnyway() {
    question = undefined;
    await askNow();
    version = item.version!;
    await send();
  }

  /** Nothing that somebody wrote goes away without a question. */
  export function leave() {
    if (isChanged) question = "leave";
    else if (save.isPending) isLeaving = true;
    else onclose();
  }
  let mayLeave = false;
  beforeNavigate(({ cancel, willUnload }) => {
    if ((!isChanged && !save.isPending) || mayLeave) return;
    cancel();
    if (!willUnload) question = "leave";
  });
  function giveUp() {
    mayLeave = true;
    onclose();
  }

  function onkeydown(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      void send();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Ctrl+S, with a button for the same) -->
<div
  role="group"
  aria-label={m.edit_text()}
  tabindex="-1"
  class="absolute inset-0 z-10 flex flex-col bg-paper outline-none"
  {onkeydown}
  {@attach (box) => box.focus()}
>
  <div
    class="flex min-h-[calc(3.5rem+var(--safe-top))] items-center gap-1 border-b border-line px-2 pt-(--safe-top) tablet:min-h-19 tablet:px-4"
  >
    <IconButton icon={X} size={21} label={m.close()} class="hover:bg-soft" onclick={leave} />
    <h2 class="ms-2 min-w-0 flex-1 truncate text-name font-semibold"><bdi>{first.name}</bdi></h2>
    <IconButton
      icon={Search}
      size={20}
      label={m.pdf_search()}
      class="hover:bg-soft"
      onclick={() => (reading.isSearching = !reading.isSearching)}
    />
    <Button
      look="main"
      disabled={!isChanged && !save.isPending}
      busy={save.isPending}
      onclick={send}
    >
      {m.save()}
    </Button>
  </div>
  {#if text.data?.isUsual}
    <Code
      bind:this={code}
      text={text.data.text}
      name={first.name}
      {reading}
      onwrite={() => (isChanged = true)}
    />
  {:else if text.data || text.error}
    <p role="alert" class="m-auto max-w-[44ch] p-6 text-center text-balance">
      {text.error ? m.problem_no_answer() : m.edit_text_old()}
    </p>
  {/if}
</div>

{#if question === "leave"}
  <Confirm
    title={m.edit_leave()}
    text={m.edit_leave_text()}
    yes={m.edit_discard()}
    no={m.edit_go_on()}
    onyes={giveUp}
    onclose={() => (question = undefined)}
  />
{:else if question === "conflict"}
  <Confirm
    title={m.edit_conflict()}
    text={m.edit_conflict_text()}
    yes={m.edit_conflict_save()}
    onyes={() => void saveAnyway()}
    onclose={() => (question = undefined)}
  />
{/if}
