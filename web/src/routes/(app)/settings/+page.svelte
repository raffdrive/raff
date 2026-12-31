<script lang="ts">
  import Languages from "@lucide/svelte/icons/languages";
  import Keyboard from "@lucide/svelte/icons/keyboard";
  import Check from "@lucide/svelte/icons/check";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import CircleUser from "@lucide/svelte/icons/circle-user";
  import { tick } from "svelte";
  import { page } from "$app/state";
  import { createLogout, createMyDrives, createStart } from "#lib/api/index.ts";
  import { choices } from "#lib/choices.svelte.ts";
  import { help } from "#lib/help.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { explainSso } from "#lib/problem.ts";
  import { usedOf } from "#lib/size.ts";
  import PushSwitch from "#lib/PushSwitch.svelte";
  import Button from "#lib/ui/Button.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";
  import Row from "#lib/ui/Row.svelte";
  import Select from "#lib/ui/Select.svelte";
  import Section from "#lib/ui/Section.svelte";
  import Title from "#lib/ui/Title.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import Devices from "./Devices.svelte";
  import Mails from "./Mails.svelte";
  import Programs from "./Programs.svelte";
  import Version from "./Version.svelte";
  import Ways from "./Ways.svelte";

  let { data } = $props();

  const start = createStart();
  const now = $derived(start.data ?? data);
  const me = $derived(now.me ?? data.me);

  // Loads the page anew, so nothing of this person stays in the browser.
  const logout = createLogout(() => ({
    mutation: { onSuccess: () => location.assign("/login") },
  }));
  const drives = createMyDrives();
  const mine = $derived(drives.data?.find(({ isMine }) => isMine));
  const used = $derived(mine && usedOf(mine));
  const themes = [
    { value: "blue", name: m.theme_blue() },
    { value: "green", name: m.theme_green() },
    { value: "purple", name: m.theme_purple() },
    { value: "brown", name: m.theme_brown() },
    { value: "grey", name: m.theme_grey() },
  ] as const;
  const colours = [
    { value: "auto", name: m.colours_auto() },
    { value: "light", name: m.colours_light() },
    { value: "dark", name: m.colours_dark() },
  ] as const;

  // Each in its own language, so everybody finds theirs even if somebody chose a wrong one.
  function own(value: string) {
    const name = new Intl.DisplayNames(value, { type: "language" }).of(value) ?? value;
    return name.charAt(0).toLocaleUpperCase(value) + name.slice(1);
  }
  const languages = [
    { value: "", text: m.colours_auto() },
    ...(document.documentElement.dataset.languages ?? "en")
      .split(" ")
      .map((value) => ({ value, text: own(value) })),
  ];
  async function speak(language: string) {
    choices.language = language;
    await tick(); // it is saved now
    location.reload();
  }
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

<Section title={m.storage()}>
  <ul>
    <Row icon={HardDrive} name={used || m.my_files()} text={m.storage_text()}>
      <Button look="plain" href="/storage">{m.show()}</Button>
    </Row>
  </ul>
</Section>

<Section title={m.logging_in()}>
  <Trouble text={explainSso(page.url.searchParams.get("problem"))} />
  <Ways {me} sso={now.sso} onlySso={now.onlySso} />
</Section>

<Section id="devices" title={m.devices()} text={m.devices_text()}>
  <Devices />
</Section>

<Section id="programs" title={m.network()} text={m.network_text()}>
  <Programs email={me.email} />
</Section>

<Section id="notifications" title={m.news()}>
  <div class="py-2"><PushSwitch person={me.id} /></div>
  <Mails isAdmin={me.isAdmin} />
</Section>

<Section title={m.appearance()}>
  <ul>
    <Row icon={Languages} name={m.language()}>
      <Select
        label={m.language()}
        value={choices.language}
        options={languages}
        onchange={(language) => void speak(language)}
      />
    </Row>
  </ul>
  <div class="pb-3">
    <OneOf label={m.colours()} options={colours} bind:value={choices.colours} />
    <fieldset>
      <legend class="pt-4 pb-2 text-mute">{m.theme()}</legend>
      <div class="flex flex-wrap gap-x-5 gap-y-1">
        {#each themes as { value, name } (value)}
          <label class="flex min-h-11 cursor-pointer items-center gap-2.5">
            <input type="radio" class="peer sr-only" {value} bind:group={choices.theme} />
            <!-- Each shows itself, whichever is on. -->
            <span
              data-theme={value}
              class="grid size-8 place-items-center rounded-full bg-button text-button-ink outline-offset-2 outline-accent peer-focus-visible:outline-3"
            >
              {#if choices.theme === value}
                <Check size={17} strokeWidth={2.5} aria-hidden="true" />
              {/if}
            </span>
            {name}
          </label>
        {/each}
      </div>
    </fieldset>
  </div>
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

<Section title={m.version()}>
  <Version />
</Section>
