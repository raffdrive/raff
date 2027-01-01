<script lang="ts">
  import { createQuery } from "@tanstack/svelte-query";
  import Download from "@lucide/svelte/icons/download";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { createOpenLink, openLink } from "#lib/api/index.ts";
  import { client } from "#lib/client.ts";
  import { download, type Line, sourceAt } from "#lib/files/actions.ts";
  import DetailsDialog from "#lib/files/DetailsDialog.svelte";
  import Empty, { isNo } from "#lib/files/Empty.svelte";
  import type { Place } from "#lib/files/entries.ts";
  import Picture from "#lib/files/Picture.svelte";
  import Files from "#lib/files/Files.svelte";
  import { again, folderOf } from "#lib/files/folder.ts";
  import { isShown, isZip } from "#lib/files/kinds.ts";
  import Shapes from "#lib/files/Shapes.svelte";
  import Viewer from "#lib/files/Viewer.svelte";
  import Zip from "#lib/files/Zip.svelte";
  import ViewSwitch from "#lib/files/ViewSwitch.svelte";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/texts.ts";
  import { size } from "#lib/size.ts";
  import Button from "#lib/ui/Button.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import Logo from "#lib/ui/Logo.svelte";
  import Menu from "#lib/ui/Menu.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import Title from "#lib/ui/Title.svelte";

  // What stands after the "#" stays in this browser. So the key is in no log on the way.
  const key = $derived(page.url.hash.slice(1));
  const visit = createQuery(() => ({
    queryKey: ["visit", key],
    queryFn: ({ signal }) => openLink({ key }, { signal }),
    enabled: !!key,
    staleTime: 3_600_000,
  }));
  let password = $state("");
  const withPassword = createOpenLink(() => ({
    mutation: {
      meta: { isAboutFiles: true },
      onSuccess: (answer) => client.setQueryData(["visit", key], answer),
    },
  }));

  const id = $derived(visit.data?.id ?? undefined);
  const item = $derived(visit.data?.item as Line | undefined);
  const source = $derived({
    ...sourceAt(`/api/links/${id}`),
    scansFiles: !!visit.data?.scansFiles,
  });

  const at = $derived(page.url.searchParams.get("folder") ?? item?.id ?? "");
  const folder = createQuery(() => ({
    ...folderOf(at, id),
    enabled: !!id && !!item?.isFolder,
    refetchInterval: source.scansFiles ? again : false,
  }));
  // The link was removed while they looked. Then what they saw before goes too.
  const known = $derived(isNo(folder.error) ? undefined : folder.data);
  const way = $derived(known?.way ?? []);
  const name = $derived(way.at(-1)?.name ?? (at === item?.id ? item.name : undefined));

  const zip = $derived(page.url.searchParams.get("zip"));
  function hrefOf(param: "folder" | "open" | "zip", value: string) {
    const url = new URL(page.url.href);
    url.search = "";
    url.searchParams.set(param, value);
    return url.pathname + url.search + url.hash;
  }
  const crumbs = $derived(
    way.slice(0, -1).map((one) => ({ href: hrefOf("folder", one.id), name: one.name })),
  );

  const open = (file: Line) => void goto(hrefOf("open", file.id), { reset: false });
  // One file, and the browser can show it: that is what they came for. The address stays the link.
  const openIt = (isOnTop: boolean) =>
    void goto(page.url.href, {
      shallow: true,
      replace: !isOnTop,
      state: { isOpen: true, isOnTop },
    });
  let shown: string | undefined;
  $effect(() => {
    if (!item || item.isFolder || shown === item.id || !isShown(item, source)) return;
    shown = item.id;
    openIt(false);
  });
  let showsDetails = $state(false);
  const place: Place = $derived({
    at: undefined,
    source,
    isVisitor: true,
    hrefOf: (file: Line) => hrefOf("open", file.id),
    opened: page.url.searchParams.get("open") ?? undefined,
    homeOf: () => undefined,
    tagsOf: () => [],
    open,
    // Whoever has only the link can ask nothing else about a file.
    ask: () => (showsDetails = true),
  });
</script>

<!-- Another link in the same tab. -->
<svelte:window onhashchange={() => location.reload()} />

<div class="flex min-h-dvh flex-col [--bar:0rem] tablet:flex-row">
  <div
    class="sticky top-0 hidden h-dvh w-26 shrink-0 justify-center bg-bar py-5 tablet:flex"
    aria-hidden="true"
  >
    <Logo />
  </div>
  <main
    id="content"
    tabindex="-1"
    class="min-w-0 flex-1 px-4 py-6 outline-none tablet:px-8 tablet:pt-3"
  >
    {#if !key || visit.error}
      <Title text={m.visit_title()} />
      <Empty title={m.visit_gone()} error={visit.error} again={visit.refetch}>
        {key ? m.visit_gone_text() : m.visit_missing()}
      </Empty>
    {:else if visit.data?.needsPassword}
      <Title text={m.visit_title()} />
      <div class="mx-auto mt-[12dvh] max-w-100">
        <h2 class="mb-5 text-subtitle font-semibold">{m.visit_password()}</h2>
        <Form
          button={m.visit_open()}
          busy={withPassword.isPending}
          error={withPassword.error}
          onsend={() => withPassword.mutate({ data: { key, password } })}
        >
          <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
          <Field
            label={m.password()}
            type="password"
            autocomplete="off"
            required
            autofocus
            bind:value={password}
          />
        </Form>
      </div>
    {:else if zip && id}
      {#key zip}<Zip id={zip} link={id} />{/key}
    {:else if item && !item.isFolder}
      <Title text={m.visit_title()} />
      <div class="mt-[12dvh] grid justify-items-center gap-1 text-center">
        <Picture
          {item}
          {source}
          icon="mb-4 w-20"
          class="mb-4 h-60 max-w-full rounded-card border border-line object-cover data-waits:w-60"
        />
        <h2 class="max-w-[40ch] text-subtitle font-semibold wrap-anywhere">
          <bdi>{item.name}</bdi>
        </h2>
        <p class="text-mute">
          {m.visit_from_size({ size: size(item.bytes), name: visit.data?.createdBy ?? "" })}
        </p>
        <div class="mt-5 flex flex-wrap justify-center gap-3">
          {#if isShown(item, source)}
            <Button onclick={() => openIt(true)}>{m.open()}</Button>
          {:else if isZip(item)}
            <Button onclick={() => void goto(hrefOf("zip", item.id))}>{m.open()}</Button>
          {/if}
          <Button look="main" onclick={() => download([item], source)}>
            <Download size={18} strokeWidth={1.75} aria-hidden="true" />
            {m.download()}
          </Button>
        </div>
      </div>
      {#if page.state.isOpen}
        <Viewer id={item.id} files={[item]} isWhole {place} />
      {/if}
      {#if showsDetails}
        <DetailsDialog items={[item]} {place} onclose={() => (showsDetails = false)} />
      {/if}
    {:else if item && id}
      <Files
        name={name ?? ""}
        items={known?.items ?? (folder.error ? [] : undefined)}
        {at}
        level="view"
        {source}
        isVisitor
        isWhole={!known?.next}
      >
        {#snippet head()}
          <Title text={name ?? (folder.error ? m.folder_gone() : undefined)} way={crumbs}>
            <span class="max-tablet:hidden"><ViewSwitch /></span>
            {#if known?.items.length}
              <Button
                look="main"
                aria-label={m.visit_all()}
                onclick={() => download([{ id: at, isFolder: true } as Line], source)}
              >
                <Download size={18} strokeWidth={1.75} aria-hidden="true" />
                <span class="max-tablet:hidden">{m.visit_all()}</span>
              </Button>
            {/if}
          </Title>
          <p class="mb-2 text-mute">{m.visit_from({ name: visit.data?.createdBy ?? "" })}</p>
        {/snippet}
        {#snippet empty()}
          <Empty
            title={folder.error ? m.folder_gone() : m.empty_title()}
            text={folder.error?.message}
            error={folder.error}
            again={folder.refetch}
          />
        {/snippet}
      </Files>
    {:else}
      <Title />
      <Shapes />
    {/if}
    {#if menu.now}
      {#key menu.now}<Menu {...menu.now} />{/key}
    {/if}
  </main>
</div>
<div class="fixed inset-x-0 bottom-0 z-5"><Notice /></div>
