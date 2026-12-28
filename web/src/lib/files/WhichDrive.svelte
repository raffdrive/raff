<script lang="ts">
  import type { Drive } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Select from "#lib/ui/Select.svelte";
  import { chooseDrive } from "./drive.svelte.ts";

  let { label, all, drive }: { label: string; all: Drive[]; drive?: Drive } = $props();
</script>

<!-- Only for those who have more than their own. -->
{#if all.length > 1}
  <span class="-mx-3 ms-auto">
    <Select
      {label}
      value={drive?.id ?? ""}
      options={all.map(({ id, name, isMine }) => ({
        value: id,
        text: isMine ? m.my_files() : name,
      }))}
      onchange={(id) => chooseDrive(all.find((it) => it.id === id)!)}
    />
  </span>
{/if}
