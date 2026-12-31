<script lang="ts">
  import { createChooseMails, createMyMails, type Topic } from "#lib/api/index.ts";
  import { m } from "#lib/texts.ts";
  import Check from "#lib/ui/Check.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { isAdmin }: { isAdmin: boolean } = $props();

  const mails = createMyMails();
  const choose = createChooseMails();
  const topics = $derived<{ topic: Topic; label: string }[]>([
    { topic: "shares", label: m.mails_shares() },
    { topic: "logins", label: m.mails_logins() },
    { topic: "viruses", label: m.mails_virus() },
    ...(isAdmin ? [{ topic: "server" as const, label: m.mails_server() }] : []),
  ]);
  // What they just chose shows at once, and goes back if the server does not take it.
  const quiet = $derived(
    (choose.isPending && choose.variables.data.quiet) || (mails.data?.quiet ?? []),
  );
  const flip = (topic: Topic) =>
    choose.mutate({
      data: {
        quiet: quiet.includes(topic) ? quiet.filter((it) => it !== topic) : [...quiet, topic],
      },
    });
</script>

<Loaded name="mails" query={mails} rows={3}>
  {#snippet children({ isPossible })}
    {#if isPossible}
      <fieldset class="grid py-2">
        <legend class="w-full border-t border-line pt-4 pb-1 text-name font-medium">
          {m.mail()}
        </legend>
        {#each topics as { topic, label } (topic)}
          <Check {label} bind:checked={() => !quiet.includes(topic), () => flip(topic)} />
        {/each}
      </fieldset>
      <Trouble error={choose.error} />
    {:else}
      <p class="py-4 text-mute">{isAdmin ? m.mails_not_yet_admin() : m.mails_not_yet()}</p>
    {/if}
  {/snippet}
</Loaded>
