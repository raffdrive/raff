<script lang="ts">
  import {
    createGetLink,
    createRemoveLink,
    createSetLink,
    type PublicLink,
  } from "#lib/api/index.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "#lib/ui/Button.svelte";
  import Copy from "#lib/ui/Copy.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { day } from "#lib/when.ts";

  let { id }: { id: string } = $props();

  const link = createGetLink(() => id);
  const set = createSetLink(() => ({ mutation: { onSuccess: () => (asking = undefined) } }));
  const remove = createRemoveLink();

  let asking = $state<"password" | "end">();
  let password = $state("");
  let end = $state("");

  /** What is not said about the password stays. The end always comes with it. */
  const save = ({ expiresAt }: Pick<PublicLink, "expiresAt">, newPassword?: string) =>
    set.mutate({ id, data: { expiresAt, password: newPassword } });

  /** The whole day still counts, where this person is. */
  const endOf = (date: string) => (date ? new Date(`${date}T23:59:59`).toISOString() : null);
  const today = new Date().toLocaleDateString("sv");
  const isOver = (it: PublicLink) => !!it.expiresAt && Date.parse(it.expiresAt) < Date.now();

  function ask(what: "password" | "end", it: PublicLink) {
    password = "";
    end = it.expiresAt ? new Date(it.expiresAt).toLocaleDateString("sv") : "";
    asking = what;
  }
</script>

{#snippet rule(name: string, value: string, button: string, change: () => void, off?: () => void)}
  <div class="flex min-h-11.5 flex-wrap items-center gap-x-3">
    <span class="min-w-22 text-mute">{name}</span>
    <span class="flex-1">{value}</span>
    <span class="-me-3 flex">
      {#if off}
        <Button look="plain" aria-label="{m.remove()}: {name}" onclick={off}>{m.remove()}</Button>
      {/if}
      <Button look="plain" aria-label="{button}: {name}" onclick={change}>{button}</Button>
    </span>
  </div>
{/snippet}

<section class="mt-5">
  <h3 class="font-semibold">{m.public_link()}</h3>
  <p class="mt-0.5 mb-3 text-mute">{m.public_link_text()}</p>
  <Loaded name="public link" query={link}>
    {#snippet shape()}<span class="bone h-11.5 rounded-control"></span>{/snippet}
    {#snippet children(link)}
      {#if !link}
        <Button busy={set.isPending} onclick={() => save({ expiresAt: null })}>
          {m.public_link_make()}
        </Button>
      {:else}
        <Copy label={m.public_link()} text={link.address} />
        {#if isOver(link)}<Trouble text={m.link_over()} />{/if}
        <div class="mt-2">
          {#if asking}
            <form
              class="flex flex-wrap items-end gap-2 rounded-control bg-panel p-3"
              onsubmit={(event) => {
                event.preventDefault();
                if (asking === "password") save(link, password);
                else save({ expiresAt: endOf(end) });
              }}
            >
              <div class="min-w-[min(12rem,100%)] flex-1">
                {#if asking === "password"}
                  <!-- svelte-ignore a11y_autofocus (they just asked for it) -->
                  <Field
                    label={m.password()}
                    type="password"
                    autocomplete="off"
                    required
                    minlength={6}
                    autofocus
                    hint={m.link_password_hint()}
                    bind:value={password}
                  />
                {:else}
                  <Field label={m.link_end()} type="date" required min={today} bind:value={end} />
                {/if}
              </div>
              <Button busy={set.isPending}>{m.save()}</Button>
              <Button type="button" look="plain" onclick={() => (asking = undefined)}>
                {m.cancel()}
              </Button>
            </form>
          {:else}
            {@render rule(
              m.password(),
              link.hasPassword ? m.is_set() : m.is_not_set(),
              link.hasPassword ? m.change() : m.set_up(),
              () => ask("password", link),
              link.hasPassword ? () => save(link, "") : undefined,
            )}
            {@render rule(
              m.link_end(),
              link.expiresAt ? day(link.expiresAt) : m.never(),
              link.expiresAt ? m.change() : m.choose(),
              () => ask("end", link),
              link.expiresAt ? () => save({ expiresAt: null }) : undefined,
            )}
            <div class="-ms-3">
              <Button
                look="plainDanger"
                busy={remove.isPending}
                onclick={() => remove.mutate({ id })}
              >
                {m.public_link_remove()}
              </Button>
            </div>
          {/if}
        </div>
      {/if}
      <Trouble error={set.error ?? remove.error} />
    {/snippet}
  </Loaded>
</section>
