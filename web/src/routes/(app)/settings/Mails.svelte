<script lang="ts">
  import { createChooseMails, createMyMails, type Topic } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Check from "#lib/ui/Check.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

  let { isAdmin }: { isAdmin: boolean } = $props();

  const mails = createMyMails();
  const choose = createChooseMails();
  const topics = $derived<{ topic: Topic; label: string; hint?: string }[]>([
    { topic: "shares", label: m.mails_shares() },
    { topic: "logins", label: m.mails_logins() },
    { topic: "server", label: isAdmin ? m.mails_server() : m.mails_virus() },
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
        <legend class="pt-3 text-mute">{m.mails_about()}</legend>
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
