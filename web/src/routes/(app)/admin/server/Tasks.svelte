<script lang="ts">
  import FileQuestion from "@lucide/svelte/icons/file-question-mark";
  import FileSearch from "@lucide/svelte/icons/file-search";
  import ScanText from "@lucide/svelte/icons/scan-text";
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import TextSearch from "@lucide/svelte/icons/text-search";
  import {
    createFailed,
    createTasks,
    createTryAgain,
    createTurnLearning,
    createTurnReading,
    type Task,
    type TaskWithSwitch,
  } from "#lib/api/index.ts";
  import { line, m } from "#lib/texts.ts";
  import { count, size } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { roughly } from "#lib/when.ts";

  const tasks = createTasks(() => ({ query: { refetchInterval: 2000 } }));
  let showsFailed = $state(false);
  const failed = createFailed(() => ({ query: { enabled: showsFailed } }));
  const again = createTryAgain();
  /** What is waiting takes long, so nobody begins or ends it by mistake. */
  let turning = $state<"learning" | "reading">();
  const choices = {
    learning: {
      icon: TextSearch,
      name: m.task_learning(),
      done: m.task_learning_done(),
      off: m.task_learning_off(),
      turn: createTurnLearning(),
      start: m.task_learning_start(),
      startText: m.task_learning_start_text,
      stop: m.task_learning_stop(),
      stopText: m.task_learning_stop_text,
    },
    reading: {
      icon: ScanText,
      name: m.task_reading(),
      done: m.task_reading_done(),
      off: m.task_reading_off(),
      turn: createTurnReading(),
      start: m.task_reading_start(),
      startText: m.task_reading_start_text,
      stop: m.task_reading_stop(),
      stopText: m.task_reading_stop_text,
    },
  };

  /** How many are left, how fast it is, and when it will be done. */
  function about({ left, perMinute, trouble }: Task, over: string) {
    if (!left) return over;
    const now = [m.task_left({ count: left })];
    if (perMinute) {
      now.push(
        perMinute < 1 ? m.task_slow() : m.task_speed({ count: count(Math.round(perMinute)) }),
      );
      now.push(m.upload_left({ time: roughly((left / perMinute) * 60) }));
    } else if (!trouble) now.push(m.task_started());
    return line(now);
  }
</script>

{#snippet bar({ done, left }: Task, name: string)}
  {#if left && done}
    {const part = $derived(done / (done + left))}
    <!-- Between two lines, so nothing moves when it comes and goes. -->
    <li class="relative">
      <div
        role="progressbar"
        aria-label={name}
        aria-valuenow={Math.floor(part * 100)}
        class="absolute start-9.25 end-0 bottom-0.5 h-1.5 overflow-hidden rounded-[2px] bg-track"
      >
        <div
          class="h-full origin-left bg-accent transition-transform duration-1000 ease-linear rtl:origin-right"
          style:transform="scaleX({part})"
        ></div>
      </div>
    </li>
  {/if}
{/snippet}

<!-- One that an admin can turn on and off. -->
{#snippet choice({ isOn, isFixed, task }: TaskWithSwitch, id: "learning" | "reading")}
  {const { icon, name, done, off, turn, start, startText, stop, stopText } = $derived(choices[id])}
  {const turnTo = $derived(() =>
    turn.mutate({ data: { isOn: !isOn } }, { onSettled: () => (turning = undefined) }),
  )}
  <Row
    {icon}
    {name}
    text={line([isOn ? about(task, done) : off, isFixed && m.sso_fixed()])}
    trouble={isOn ? task.trouble : null}
    error={turn.error}
  >
    {#if !isFixed}
      <Button
        look="plain"
        aria-label="{isOn ? m.turn_off() : m.turn_on()}: {name}"
        busy={turn.isPending}
        onclick={() => (task.left ? (turning = id) : turnTo())}
      >
        {isOn ? m.turn_off() : m.turn_on()}
      </Button>
    {/if}
  </Row>
  {#if isOn}{@render bar(task, name)}{/if}
  {#if turning === id}
    <Confirm
      title={isOn ? stop : start}
      text={(isOn ? stopText : startText)({ count: count(task.left) })}
      yes={isOn ? m.turn_off() : m.turn_on()}
      look="main"
      busy={turn.isPending}
      onyes={turnTo}
      onclose={() => (turning = undefined)}
    />
  {/if}
{/snippet}

<Section title={m.tasks()} text={m.tasks_text()}>
  <Loaded name="tasks" query={tasks} rows={2}>
    {#snippet children({ scanning, looking, learning, reading })}
      <ul>
        <Row
          icon={ShieldCheck}
          name={m.task_scanning()}
          text={scanning ? about(scanning, m.task_scanning_done()) : m.task_scanning_off()}
          trouble={scanning?.trouble}
        />
        {#if scanning}{@render bar(scanning, m.task_scanning())}{/if}
        <Row
          icon={FileSearch}
          name={m.task_looking()}
          text={looking ? about(looking, m.task_looking_done()) : m.task_looking_off()}
          trouble={looking?.trouble}
        />
        {#if looking}{@render bar(looking, m.task_looking())}{/if}
        {#if learning}{@render choice(learning, "learning")}{/if}
        {#if reading}{@render choice(reading, "reading")}{/if}
        {#if looking?.failed}
          <Row
            icon={FileQuestion}
            name={m.task_failed({ count: looking.failed })}
            text={m.task_failed_text()}
          >
            <Button look="plain" onclick={() => (showsFailed = true)}>{m.show()}</Button>
          </Row>
        {/if}
      </ul>
    {/snippet}
  </Loaded>
</Section>

{#if showsFailed}
  <Dialog kind="drawer" title={m.task_failed_title()} onclose={() => (showsFailed = false)}>
    <Loaded name="failed" query={failed} rows={4}>
      {#snippet children(files)}
        {const all = $derived(tasks.data?.looking?.failed ?? 0)}
        <ul>
          {#each files as { id, name, drive, places, bytes, why } (id)}
            <Row
              icon={FileQuestion}
              {name}
              text={line([
                drive,
                size(bytes),
                places > 1 && m.task_failed_places({ count: count(places) }),
                why,
              ])}
            />
          {:else}
            <li class="text-mute">{m.task_failed_none()}</li>
          {/each}
        </ul>
        {#if files.length > 99 && all > files.length}
          <p class="mt-2 text-mute">
            {m.task_failed_more({ shown: count(files.length), count: count(all) })}
          </p>
        {/if}
      {/snippet}
    </Loaded>
    <Trouble error={again.error} />
    <div class="mt-4 flex flex-wrap gap-3 *:flex-1">
      <Button onclick={() => (showsFailed = false)}>{m.close()}</Button>
      {#if failed.data?.length}
        <Button
          look="main"
          busy={again.isPending}
          onclick={() => again.mutate(undefined, { onSuccess: () => (showsFailed = false) })}
        >
          {m.try_again()}
        </Button>
      {/if}
    </div>
  </Dialog>
{/if}
