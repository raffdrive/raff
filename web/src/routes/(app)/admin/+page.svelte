<script lang="ts">
  import { keepPreviousData } from "@tanstack/svelte-query";
  import ShieldUser from "@lucide/svelte/icons/shield-user";
  import User from "@lucide/svelte/icons/user";
  import UserPlus from "@lucide/svelte/icons/user-plus";
  import UserX from "@lucide/svelte/icons/user-x";
  import { createListPeople, type Person } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import { ago, day } from "#lib/when.ts";
  import Edit from "./Edit.svelte";
  import Invite from "./Invite.svelte";

  let { data } = $props();
  let typed = $state("");
  let text = $state("");
  let inviting = $state(false);
  let editing = $state<Person>();

  // Asks once somebody stops typing, not for every letter.
  $effect(() => {
    const next = typed.trim();
    const wait = setTimeout(() => (text = next), 200);
    return () => clearTimeout(wait);
  });
  const people = createListPeople(
    () => ({ text }),
    () => ({ query: { placeholderData: keepPreviousData } }),
  );

  function about({ isOff, invitedUntil, lastSeenAt, email }: Person) {
    if (isOff) return `${email} · ${m.person_off()}`;
    if (invitedUntil) return `${email} · ${m.person_invited({ day: day(invitedUntil) })}`;
    return `${email} · ${lastSeenAt ? m.person_seen({ when: ago(lastSeenAt) }) : m.person_never()}`;
  }
</script>

<div class="mt-6 flex max-w-160 flex-wrap items-end gap-3">
  <div class="min-w-[min(13rem,100%)] flex-1">
    <Field label={m.people_search()} type="search" autocomplete="off" bind:value={typed} />
  </div>
  <Button look="main" onclick={() => (inviting = true)}>
    <UserPlus size={19} strokeWidth={1.75} aria-hidden="true" />
    {m.invite()}
  </Button>
</div>

<div class="mt-3 max-w-160">
  <Loaded name="people" query={people} rows={6}>
    {#snippet children(people)}
      <ul>
        {#each people as person (person.id)}
          <Row
            icon={person.isOff ? UserX : person.isAdmin ? ShieldUser : User}
            name={person.name}
            text={about(person)}
          >
            <Button
              look="plain"
              aria-label="{m.change()}: {person.name}"
              onclick={() => (editing = person)}
            >
              {m.change()}
            </Button>
          </Row>
        {/each}
      </ul>
      {#if people.length === 0}
        <p class="py-6 text-mute">{m.people_none()}</p>
      {:else if people.length === 100}
        <p class="py-4 text-mute">{m.people_more()}</p>
      {/if}
    {/snippet}
  </Loaded>
</div>

{#if inviting}<Invite onclose={() => (inviting = false)} />{/if}
{#if editing}
  <Edit person={editing} isMe={editing.id === data.me.id} onclose={() => (editing = undefined)} />
{/if}
