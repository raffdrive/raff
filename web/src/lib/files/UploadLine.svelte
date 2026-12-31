<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import FileX from "@lucide/svelte/icons/file-x";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import X from "@lucide/svelte/icons/x";
  import { untrack } from "svelte";
  import { line, m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Mosaic from "#lib/ui/Mosaic.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { size } from "#lib/size.ts";
  import { roughly } from "#lib/when.ts";
  import { live } from "./live.svelte.ts";
  import { uploads } from "./uploads.svelte.ts";

  let { folder }: { /** The one that is open, if it is one. */ folder?: string } = $props();

  let isStopping = $state(false);
  let showsFailed = $state(false);

  const failed = $derived(uploads.failed.length);
  const same = $derived(uploads.same.length);
  const arrived = $derived(uploads.done - same - uploads.skipped);
  const part = $derived(
    uploads.isOver ? (uploads.all ? uploads.done / uploads.all : 1) : uploads.part,
  );
  const text = $derived.by(() => {
    const { all, done, isOver, isReading, newFolders, folders } = uploads;
    if (!isOver && !all) return m.upload_folders_now({ count: folders });
    if (isReading) return m.upload_reading({ count: all });
    if (!isOver) return m.upload_now({ done, all });
    if (arrived) return m.upload_done({ count: arrived });
    if (newFolders) return m.upload_folders({ count: newFolders });
    return same === all ? m.upload_nothing() : m.upload_none();
  });
  const more = $derived.by(() => {
    const { isPaused, isWaiting, secondsLeft, isOver, skipped, all, newFolders } = uploads;
    if (isOver) {
      return line(
        [
          arrived && newFolders && m.upload_new_folders({ count: newFolders }),
          skipped && m.upload_skipped({ count: skipped }),
          same && same < all && m.upload_same({ count: same }),
        ],
        ", ",
      );
    }
    if (isPaused) return m.upload_paused();
    if (isWaiting) return live.isOffline ? m.upload_offline() : m.upload_again();
    return secondsLeft === undefined ? "" : m.upload_left({ time: roughly(secondsLeft) });
  });

  const sizes = $derived.by(() => {
    const { bytes, bytesArrived } = uploads;
    return bytes ? m.upload_size({ arrived: size(bytesArrived), all: size(bytes) }) : "";
  });

  // Nothing to do and nothing to read any more: it goes away by itself.
  $effect(() => {
    if (!uploads.isOver || failed) return;
    const time = setTimeout(() => uploads.clear(), same || uploads.isWithoutEmpty ? 12_000 : 6000);
    return () => clearTimeout(time);
  });

  // Most uploads are over in a moment. Nobody has to read about those.
  let isLong = $state(false);
  $effect(() => {
    if (!uploads.isBusy) return;
    const time = setTimeout(() => (isLong = true), 500);
    return () => {
      clearTimeout(time);
      isLong = false;
    };
  });
  // Whoever still has the folder open sees the files in it. Only a screen reader needs the words.
  let isSeen = $state(false);
  $effect.pre(() => {
    const isWhole = !failed && !same && !uploads.skipped && !uploads.isWithoutEmpty;
    const isOver = uploads.isOver;
    isSeen = isOver && isWhole && untrack(() => uploads.to.every((id) => id === folder));
  });

  function close() {
    if (uploads.isOver) uploads.clear();
    else isStopping = true;
  }
</script>

<!-- Closing the page would stop it. The browser asks with its own words. -->
<svelte:window onbeforeunload={(event) => uploads.isBusy && event.preventDefault()} />

{#if uploads.isOver && isSeen}
  <p class="sr-only" role="status">{text}</p>
{:else if uploads.isOver || isLong}
  <section
    aria-label={m.upload()}
    class="border-t border-line bg-paper px-4 pt-1 pb-3.5 transition-opacity tablet:px-8 starting:opacity-0"
  >
    <div class="flex min-h-11 flex-wrap items-center gap-x-1">
      <div class="min-w-0 flex-1">
        <div class="flex gap-x-2">
          <p
            class="min-w-0 flex-1 truncate font-semibold"
            role={uploads.isOver ? "status" : undefined}
          >
            {text}
          </p>
          <p class="min-w-0 truncate text-mute">{more}</p>
        </div>
        {#if uploads.isOver}
          {#if uploads.isWithoutEmpty}
            <!-- A finger cannot drop anything, so this would only be in its way. -->
            <p class="mb-1.5 text-small text-mute pointer-coarse:hidden">
              {m.upload_no_empty()}
              {m.upload_drop_instead()}
            </p>
          {/if}
        {:else}
          <div class="flex h-lh justify-between gap-x-2 text-small whitespace-nowrap text-mute">
            <p class="min-w-0 truncate">{sizes}</p>
            {#if uploads.speed !== undefined}
              <p>{m.upload_speed({ size: size(uploads.speed) })}</p>
            {/if}
          </div>
        {/if}
      </div>
      {#if failed}
        <!-- The phone has no room beside it. -->
        <div class="max-tablet:order-last max-tablet:-ms-3 max-tablet:basis-full">
          <Button look="plainDanger" onclick={() => (showsFailed = true)}>
            <CircleAlert size={18} strokeWidth={1.75} aria-hidden="true" />
            {m.upload_failed({ count: failed })}
          </Button>
        </div>
      {/if}
      {#if uploads.isOver && same && same === uploads.all}
        <Button look="plain" onclick={() => uploads.sendSame()}>{m.upload_same_anyway()}</Button>
      {/if}
      <span class="-me-3 flex shrink-0">
        {#if !uploads.isOver}
          <IconButton
            icon={uploads.isPaused ? Play : Pause}
            label={uploads.isPaused ? m.upload_go_on() : m.upload_pause()}
            onclick={() => (uploads.isPaused ? uploads.goOn() : uploads.pause())}
          />
        {/if}
        <IconButton icon={X} label={uploads.isOver ? m.close() : m.upload_stop()} onclick={close} />
      </span>
    </div>
    <Mosaic label={m.upload()} {part} text={uploads.isOver ? text : line([text, sizes], ", ")} />
  </section>
{/if}

{#if isStopping && !uploads.isOver}
  <Confirm
    title={m.upload_stop_title()}
    text={m.upload_stop_text()}
    yes={m.upload_stop()}
    no={m.upload_keep()}
    onyes={() => {
      isStopping = false;
      uploads.cancel();
    }}
    onclose={() => (isStopping = false)}
  />
{/if}

{#if uploads.question}
  {#key uploads.question}
    {const { paths, answer } = $derived(uploads.question)}
    {const names = $derived(paths.map((path) => path.slice(path.lastIndexOf("/") + 1)))}
    <Dialog
      title={m.taken_title({ count: names.length, name: names[0] ?? "" })}
      onclose={() => answer("skip")}
    >
      {#if names.length > 1}
        <p class="-mt-2 mb-3 text-mute wrap-anywhere">
          <bdi>{line(names.slice(0, 3), ", ")}{names.length > 3 ? " …" : ""}</bdi>
        </p>
      {/if}
      <div class="-mx-3 grid">
        {#each
          [
            { how: "newVersion", name: m.taken_new_version() },
            { how: "keepBoth", name: m.taken_both() },
            { how: "skip", name: m.taken_skip() },
          ] as const as { how, name } (how)
        }
          <button
            type="button"
            onclick={() => answer(how)}
            class="min-h-11.5 rounded-control px-3 py-2.5 text-start font-semibold text-accent hover:bg-soft"
          >
            {name}
          </button>
        {/each}
      </div>
    </Dialog>
  {/key}
{/if}

{#if showsFailed && failed}
  <Dialog
    kind="drawer"
    title={m.upload_failed({ count: failed })}
    onclose={() => (showsFailed = false)}
  >
    <ul>
      {#each uploads.failed.slice(0, 200) as { path, why }, index (index)}
        <Row icon={FileX} name={path} text={why} />
      {/each}
    </ul>
    <div class="mt-4 flex flex-wrap gap-3 *:flex-1">
      <Button onclick={() => (showsFailed = false)}>{m.close()}</Button>
      {#if uploads.failed.some(({ upload }) => upload)}
        <Button
          look="main"
          onclick={() => {
            showsFailed = false;
            uploads.tryAgain();
          }}
        >
          {m.try_again()}
        </Button>
      {/if}
    </div>
  </Dialog>
{/if}
