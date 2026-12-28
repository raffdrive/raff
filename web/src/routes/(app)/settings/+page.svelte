<script lang="ts">
  import Keyboard from "@lucide/svelte/icons/keyboard";
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import { page } from "$app/state";
  import { createStart, createLogout } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { help } from "#lib/help.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { explainSso } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Section from "#lib/ui/Section.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Devices from "./Devices.svelte";
  import Ways from "./Ways.svelte";

  let { data } = $props();

  const start = createStart();
  const now = $derived(start.data ?? data);
  const me = $derived(now.me ?? data.me);

  // Loads the page anew, so nothing of this person stays in the browser.
  const logout = createLogout(() => ({
    mutation: { onSuccess: () => location.assign("/login") },
  }));
  const colours = [
    { value: "auto", name: m.colours_auto() },
    { value: "light", name: m.colours_light() },
    { value: "dark", name: m.colours_dark() },
  ] as const;
</script>

<Title text={m.settings()} />

<Section title={m.account()}>
  <ul>
    <Row icon={CircleUser} name={me.name} text={me.email} error={logout.error}>
      <Button look="plain" busy={logout.isPending} onclick={() => logout.mutate()}>
        {m.log_out()}
      </Button>
    </Row>
  </ul>
</Section>

<Section title={m.logging_in()}>
  <Trouble text={explainSso(page.url.searchParams.get("problem"))} />
  <Ways {me} sso={now.sso} onlySso={now.onlySso} />
</Section>

<Section title={m.devices()} text={m.devices_text()}>
  <Devices />
</Section>

<Section title={m.appearance()}>
  <fieldset class="pb-3">
    <legend class="pt-3 pb-2 text-mute">{m.colours()}</legend>
    <div class="flex rounded-control bg-soft p-1 text-soft-ink">
      {#each colours as { value, name } (value)}
        <label
          class="flex min-h-11 min-w-0 flex-1 cursor-pointer items-center justify-center rounded-[7px] px-2 text-center wrap-anywhere has-checked:bg-button has-checked:font-semibold has-checked:text-button-ink has-focus-visible:outline-3 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent"
        >
          <input type="radio" class="sr-only" {value} bind:group={choices.colours} />
          {name}
        </label>
      {/each}
    </div>
  </fieldset>
</Section>

<!-- Only for those who have keys. -->
<div class="pointer-coarse:hidden">
  <Section title={m.keyboard()}>
    <ul>
      <Row icon={Keyboard} name={m.shortcuts()} text={m.shortcuts_text()}>
        <Button look="plain" onclick={() => (help.isOpen = true)}>{m.show()}</Button>
      </Row>
    </ul>
  </Section>
</div>
