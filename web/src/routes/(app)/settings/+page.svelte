<script lang="ts">
  import { createLogout } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";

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

<section class="mt-8 max-w-160">
  <h2 class="text-subtitle font-semibold">{m.appearance()}</h2>
  <fieldset class="mt-3">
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
</section>

<section class="mt-10 grid max-w-160 justify-items-start gap-3">
  <h2 class="text-subtitle font-semibold">{m.account()}</h2>
  <p>
    <span class="font-medium" dir="auto">{data.me.name}</span>
    <span class="block text-mute" dir="auto">{data.me.email}</span>
  </p>
  <Button busy={logout.isPending} onclick={() => logout.mutate()}>{m.log_out()}</Button>
  <Trouble error={logout.error} />
</section>
