<script lang="ts">
  import Link from "@lucide/svelte/icons/link";
  import User from "@lucide/svelte/icons/user";
  import Users from "@lucide/svelte/icons/users";
  import X from "@lucide/svelte/icons/x";
  import { page } from "$app/state";
  import {
    type Access,
    createGive,
    createTake,
    createWho,
    Level,
    type Somebody,
  } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import FindSomebody from "#lib/ui/FindSomebody.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Select from "#lib/ui/Select.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import type { Line } from "./actions.ts";
  import { isLink } from "./entries.ts";
  import PublicLink from "./PublicLink.svelte";

  let {
    items,
    isDrive = false,
    onclose,
  }: {
    items: Pick<Line, "id" | "name">[];
    /** A whole shared drive. It never gets a public link. */
    isDrive?: boolean;
    onclose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally (one dialog is about one file)
  const { id, name } = items[0]!;
  let level = $state<Level>("view");

  const access = createWho(() => id);
  const give = createGive();
  const take = createTake();

  const levels = [
    { value: "view" as Level, text: m.level_view() },
    { value: "edit" as Level, text: m.level_edit() },
    { value: "manage" as Level, text: m.level_manage() },
  ];
  const words = Object.fromEntries(levels.map((one) => [one.value, one.text]));

  const add = ({ id: who, isGroup }: Somebody) =>
    give.mutate({ id, data: { [isGroup ? "group" : "person"]: who, level } });
  const change = ({ person, group }: Access, next: Level) =>
    give.mutate({ id, data: { person, group, level: next } });
</script>

<Dialog title={isDrive ? m.people_of({ name }) : m.share_title({ name })} {onclose}>
  <FindSomebody
    label={m.share_with()}
    known={access.data?.map(({ person, group }) => person ?? group) ?? []}
    onpick={add}
  >
    <Select
      label={m.share_level()}
      value={level}
      options={levels}
      onchange={(next) => (level = next)}
    />
  </FindSomebody>
  <Trouble error={give.error ?? take.error} />

  <h3 class="mt-5 font-semibold">{m.seen_by()}</h3>
  <Loaded name="access" query={access} rows={1}>
    {#snippet children(access)}
      <ul>
        {#each access as line (line.id)}
          {const isMe = $derived(line.person === page.data.me?.id)}
          {const isPublic = $derived(isLink(line))}
          <Row
            icon={isPublic ? Link : line.group ? Users : User}
            name={
              isPublic ? m.anyone_with_link() : isMe ? m.name_you({ name: line.name }) : line.name
            }
            text={line.isHere || line.level === "owner" ? undefined : m.share_above()}
          >
            {#if isPublic}
              <span class="px-3 text-mute">{words[line.level]}</span>
            {:else if line.level === "owner" || !line.isHere}
              <span class="px-3 text-mute">{words[line.level] ?? m.level_owner()}</span>
            {:else}
              <Select
                label={m.level_of({ name: line.name })}
                value={line.level}
                options={levels}
                onchange={(next) => change(line, next)}
              />
              <IconButton
                icon={X}
                label={m.take_access({ name: line.name })}
                onclick={() => take.mutate({ id, access: line.id })}
              />
            {/if}
          </Row>
        {/each}
      </ul>
    {/snippet}
  </Loaded>

  {#if !isDrive}<PublicLink {id} />{/if}
  <div class="mt-5 grid"><Button look="main" onclick={onclose}>{m.done()}</Button></div>
</Dialog>
