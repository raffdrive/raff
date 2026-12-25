<script lang="ts">
  import { page } from "$app/state";
  import { createLogout } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import { explainSso } from "#lib/problem.ts";
  import Button from "#lib/ui/Button.svelte";
  import Section from "#lib/ui/Section.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Devices from "./Devices.svelte";
  import Ways from "./Ways.svelte";

  let { data } = $props();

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

<svelte:head>
  <title>{m.settings()} – Raff</title>
</svelte:head>

<h1 class="text-title font-semibold">{m.settings()}</h1>

<Section title={m.account()}>
  <div class="flex items-center gap-4">
    <p class="min-w-0 flex-1 wrap-anywhere">
      <span class="text-name font-medium" dir="auto">{data.me.name}</span>
      <span class="block text-mute" dir="auto">{data.me.email}</span>
    </p>
    <Button busy={logout.isPending} onclick={() => logout.mutate()}>{m.log_out()}</Button>
  </div>
  <Trouble error={logout.error} />
</Section>

<Section title={m.logging_in()}>
  <Trouble text={explainSso(page.url.searchParams.get("problem"))} />
  <Ways me={data.me} sso={data.sso} />
</Section>

<Section title={m.devices()} text={m.devices_text()}>
  <Devices />
</Section>

<Section title={m.appearance()}>
  <fieldset>
    <legend class="mb-2 text-mute">{m.colours()}</legend>
    <div class="flex rounded-control bg-soft p-1 text-soft-ink">
      {#each colours as { value, name } (value)}
        <label
          class="flex min-h-11 flex-1 cursor-pointer items-center justify-center rounded-[7px] px-2 text-center has-checked:bg-button has-checked:font-semibold has-checked:text-button-ink has-focus-visible:outline-3 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent"
        >
          <input type="radio" class="sr-only" {value} bind:group={choices.colours} />
          {name}
        </label>
      {/each}
    </div>
  </fieldset>
</Section>
