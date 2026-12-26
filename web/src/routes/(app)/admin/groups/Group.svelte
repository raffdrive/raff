<script lang="ts">
  import User from "@lucide/svelte/icons/user";
  import X from "@lucide/svelte/icons/x";
  import {
    createAddMember,
    createListMembers,
    createRemoveGroup,
    createRemoveMember,
    type Group,
  } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import FindSomebody from "#lib/ui/FindSomebody.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Name from "./Name.svelte";

  let { group, onclose }: { group: Group; onclose: () => void } = $props();
  const { id, name } = $derived(group);

  const members = createListMembers(() => id);
  const add = createAddMember();
  const take = createRemoveMember();
  const remove = createRemoveGroup();
  let asking = $state<"rename" | "remove">();

  /** The field finds who is new, and in the list below whoever is there already. */
  let typed = $state("");
  const MOST = 100;
  const isFound = (person: { name: string; email: string }) =>
    `${person.name} ${person.email}`.toLocaleLowerCase().includes(typed.trim().toLocaleLowerCase());
</script>

<Dialog title={name} {onclose}>
  <FindSomebody
    label={m.group_members()}
    known={members.data?.map((person) => person.id) ?? []}
    onlyPeople
    bind:typed
    onpick={({ id: person }) => add.mutate({ id, person })}
  />
  <Trouble error={add.error ?? take.error} />
  <div class="mt-3">
    <Loaded name="members" query={members} rows={2}>
      {#snippet children(members)}
        {const found = $derived(members.filter(isFound))}
        <ul>
          {#each found.slice(0, MOST) as person (person.id)}
            <Row icon={User} name={person.name} text={person.email}>
              <IconButton
                icon={X}
                size={18}
                label={m.take_access({ name: person.name })}
                onclick={() => take.mutate({ id, person: person.id })}
              />
            </Row>
          {/each}
        </ul>
        {#if !members.length}
          <p class="py-4 text-mute">{m.group_empty()}</p>
        {:else if found.length > MOST}
          <p class="py-4 text-mute">{m.group_more()}</p>
        {/if}
      {/snippet}
    </Loaded>
  </div>
  <div class="-mx-3 mt-3 flex flex-wrap">
    <Button look="plain" onclick={() => (asking = "rename")}>{m.group_rename()}</Button>
    <Button look="plainDanger" onclick={() => (asking = "remove")}>{m.group_remove()}</Button>
  </div>
  <div class="mt-3 grid"><Button look="main" onclick={onclose}>{m.done()}</Button></div>
</Dialog>
{#if asking === "rename"}
  <Name {group} onclose={() => (asking = undefined)} />
{:else if asking}
  <Confirm
    title={m.group_remove_title({ name })}
    text={m.group_remove_text()}
    yes={m.group_remove()}
    busy={remove.isPending}
    error={remove.error}
    onyes={() => remove.mutate({ id }, { onSuccess: onclose })}
    onclose={() => (asking = undefined)}
  />
{/if}
