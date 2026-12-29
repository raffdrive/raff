<script lang="ts">
  import { createAddProgram, createDevices, getDevicesQueryKey } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Copy from "#lib/ui/Copy.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import OneOf from "#lib/ui/OneOf.svelte";

  let { email, close }: { email: string; close: () => void } = $props();

  const devices = createDevices();
  const add = createAddProgram(() => ({
    mutation: {
      onSuccess: () => client.invalidateQueries({ queryKey: getDevicesQueryKey() }),
    },
  }));

  const systems = [
    { value: "windows", name: "Windows" },
    { value: "mac", name: "Mac" },
    // The two usual file managers of Linux, each with its own word for http.
    { value: "gnome", name: "GNOME" },
    { value: "kde", name: "KDE" },
    { value: "other", name: m.program_other() },
  ] as const;
  type System = (typeof systems)[number]["value"];
  const isLinux = /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
  const mine: System = /Windows/.test(navigator.userAgent)
    ? "windows"
    : /Macintosh/.test(navigator.userAgent)
      ? "mac"
      : isLinux
        ? "gnome"
        : "other";

  let system = $state<System>(mine);
  // The browser does not say which file manager a Linux has.
  const known = isLinux ? "Linux" : systems.find(({ value }) => value === mine)!.name;
  let name = $state(mine === "other" ? "" : free(m.program_on({ name: known })));

  const isSafe = location.protocol === "https:";
  const address = `${location.origin}/dav`;
  const schemes: Partial<Record<System, string>> = { gnome: "dav", kde: "webdav" };
  const lines: [string, string][] = $derived([
    [m.program_address(), address.replace("http", schemes[system] ?? "http")],
    // Its window for a new network folder asks for each part.
    ...(system === "kde"
      ? ([
          [m.program_server(), location.hostname],
          [m.program_port(), location.port || (isSafe ? "443" : "80")],
          [m.program_folder(), "dav"],
        ] satisfies [string, string][])
      : []),
    [m.email(), email],
    [m.password(), add.data?.password ?? ""],
  ]);
  const how = $derived(
    {
      windows: m.program_windows,
      mac: m.program_mac,
      gnome: m.program_gnome,
      kde: m.program_kde,
      other: m.program_other_text,
    }[system](),
  );

  /** Two computers with the same name look the same in the list of devices. */
  function free(wanted: string) {
    const taken = new Set(devices.data?.map((device) => device.name));
    let next = wanted;
    for (let number = 2; taken.has(next); number++) next = `${wanted} ${number}`;
    return next;
  }
</script>

{#if add.data}
  <Dialog title={m.program_ready()} onclose={close} stays>
    <OneOf label={m.program_where()} options={systems} bind:value={system} />
    <p class="mt-4 text-mute">{how}</p>
    {#if isSafe && system === "kde"}<p class="mt-2 text-mute">{m.program_kde_https()}</p>{/if}
    {#if !isSafe && system === "windows"}<p class="mt-2">{m.program_no_https()}</p>{/if}
    <dl class="mt-4 grid gap-3">
      {#each lines as [what, text] (what)}
        <div>
          <dt class="mb-1.5 font-medium">{what}</dt>
          <dd><Copy {text} label={what} /></dd>
        </div>
      {/each}
    </dl>
    <p class="mt-4 text-mute">{m.program_login()}</p>
    <p class="mt-2 text-mute">{m.program_once()}</p>
    <div class="mt-5 grid">
      <Button look="main" onclick={close}>{m.done()}</Button>
    </div>
  </Dialog>
{:else}
  <Dialog title={m.network()} onclose={close}>
    {#if !isSafe}<p class="mb-3">{m.program_no_https()}</p>{/if}
    <Form
      button={m.go_on()}
      busy={add.isPending}
      error={add.error}
      onsend={() => add.mutate({ data: { name } })}
      oncancel={close}
    >
      <Field
        label={m.name()}
        hint={m.program_name_text()}
        required
        maxlength={100}
        bind:value={name}
      />
    </Form>
  </Dialog>
{/if}
