<script lang="ts">
  import EllipsisVertical from "@lucide/svelte/icons/ellipsis-vertical";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Trash from "@lucide/svelte/icons/trash-2";
  import { goto } from "$app/navigation";
  import { createMyTags, createRemoveTag, createRenameTag, createTagged } from "#lib/api/index.ts";
  import List from "#lib/files/List.svelte";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Form from "#lib/ui/Form.svelte";
  import IconButton from "#lib/ui/IconButton.svelte";

  let { params } = $props();

  const files = createTagged(() => params.id);
  const tags = createMyTags();
  const tag = $derived(tags.data?.find(({ id }) => id === params.id));

  let asking = $state<"rename" | "remove">();
  let name = $state("");
  const rename = createRenameTag(() => ({ mutation: { onSuccess: close } }));
  const remove = createRemoveTag(() => ({
    mutation: { onSuccess: () => goto("/tags", { replace: true }) },
  }));
  function close() {
    asking = undefined;
    rename.reset();
    remove.reset();
  }

  function showMenu({ currentTarget: at }: { currentTarget: Element }) {
    const change = () => {
      name = tag!.name;
      asking = "rename";
    };
    menu.now = {
      at,
      title: tag!.name,
      entries: [
        [{ icon: Pencil, text: m.rename(), run: change }],
        [
          {
            icon: Trash,
            text: m.tag_remove(),
            isDanger: true,
            run: () => (asking = "remove"),
          },
        ],
      ],
    };
  }
</script>

<List
  title={tag?.name ?? (tags.data ? m.tags() : undefined)}
  way={[{ href: "/tags", name: m.tags() }]}
  query={files}
  noneTitle={m.empty_tag()}
  noneText={m.empty_tags_text()}
>
  {#snippet buttons()}
    {#if tag}
      <IconButton
        icon={EllipsisVertical}
        label={m.more({ name: tag.name })}
        aria-haspopup="menu"
        onclick={showMenu}
      />
    {/if}
  {/snippet}
</List>

{#if asking === "rename" && tag}
  <Dialog title={m.rename_title({ name: tag.name })} onclose={close}>
    <Form
      button={m.rename()}
      busy={rename.isPending}
      error={rename.error}
      onsend={() => rename.mutate({ id: tag.id, data: { name } })}
      oncancel={close}
    >
      <!-- svelte-ignore a11y_autofocus (it is the only thing to do here) -->
      <Field
        label={m.name()}
        autocomplete="off"
        required
        maxlength={50}
        dir="auto"
        autofocus
        bind:value={name}
      />
    </Form>
  </Dialog>
{:else if asking && tag}
  <Confirm
    title={m.tag_remove_title({ name: tag.name })}
    text={m.tag_remove_text()}
    yes={m.tag_remove()}
    busy={remove.isPending}
    error={remove.error}
    onyes={() => remove.mutate({ id: tag.id })}
    onclose={close}
  />
{/if}
