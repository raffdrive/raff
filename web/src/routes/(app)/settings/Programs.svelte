<script lang="ts">
  import Network from "@lucide/svelte/icons/network";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Row from "#lib/ui/Row.svelte";

  let { email }: { email: string } = $props();

  let isOpen = $state(false);
</script>

<ul>
  <Row icon={Network} name={m.program_add()} text={m.program_add_text()}>
    <Button look="plain" aria-label={m.program_add()} onclick={() => (isOpen = true)}>
      {m.connect()}
    </Button>
  </Row>
</ul>

<!-- Most people never open it, so it is not part of the first screen. -->
{#if isOpen}
  {#await import("./AddProgram.svelte") then { default: AddProgram }}
    <AddProgram {email} close={() => (isOpen = false)} />
  {/await}
{/if}
