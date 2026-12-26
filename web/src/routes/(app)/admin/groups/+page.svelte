<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Users from "@lucide/svelte/icons/users";
  import { createListGroups } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Group from "./Group.svelte";
  import Name from "./Name.svelte";

  const groups = createListGroups();
  let naming = $state(false);
  let open = $state<string>();
  const group = $derived(groups.data?.find(({ id }) => id === open));
</script>

<div class="mt-6 flex max-w-160 flex-wrap items-center gap-3">
  <p class="flex-1 text-mute">{m.groups_text()}</p>
  <Button look="main" onclick={() => (naming = true)}>
    <Plus size={19} strokeWidth={1.75} aria-hidden="true" />
    {m.group_add()}
  </Button>
</div>

<div class="mt-3 max-w-160">
  <Loaded name="groups" query={groups} rows={3}>
    {#snippet children(groups)}
      <ul>
        {#each groups as { id, name, people } (id)}
          <Row icon={Users} {name} text={m.group_people({ count: people })}>
            <Button look="plain" aria-label="{m.change()}: {name}" onclick={() => (open = id)}>
              {m.change()}
            </Button>
          </Row>
        {:else}
          <li class="py-6 text-mute">{m.group_none()}</li>
        {/each}
      </ul>
    {/snippet}
  </Loaded>
</div>

{#if naming}<Name onclose={() => (naming = false)} onmade={(id) => (open = id)} />{/if}
{#if group}<Group {group} onclose={() => (open = undefined)} />{/if}
