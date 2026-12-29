<script lang="ts">
  import {
    createGetLink,
    createRemoveLink,
    createSetLink,
    type PublicLink,
  } from "#lib/api/index.ts";
  import { part } from "#lib/part.ts";
  import { m } from "#lib/texts.ts";
  import Button from "#lib/ui/Button.svelte";
  import Confirm from "#lib/ui/Confirm.svelte";
  import Copy from "#lib/ui/Copy.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Loaded from "#lib/ui/Loaded.svelte";
  import Trouble from "#lib/ui/Trouble.svelte";
  import { ago, day } from "#lib/when.ts";

  let { id }: { id: string } = $props();

  const link = createGetLink(() => id);
  const set = createSetLink();
  const remove = createRemoveLink();

  let isRemoving = $state(false);
  let asking = $state<"password" | "end">();
  let password = $state("");
  let end = $state("");

  /** What is not said stays as it is. */
  const save = (data: { password?: string; expiresAt?: string | null }, onSuccess?: () => void) =>
    set.mutate({ id, data }, { onSuccess });
  const close = () => (asking = undefined);
  function closeRemove() {
    isRemoving = false;
    remove.reset();
  }

  /** The whole day still counts, where this person is. */
  const endOf = (date: string) => (date ? new Date(`${date}T23:59:59`).toISOString() : null);
  const isOver = (it: PublicLink) => !!it.expiresAt && Date.parse(it.expiresAt) < Date.now();

  function ask(what: "password" | "end", it: PublicLink) {
    password = "";
    end = it.expiresAt ? new Date(it.expiresAt).toLocaleDateString("sv") : "";
    asking = what;
  }
</script>

{#snippet rule(name: string, value: string, button?: string, change?: () => void, off?: () => void)}
  <div class="flex min-h-11.5 flex-wrap items-center gap-x-3">
    <span class="min-w-22 text-mute">{name}</span>
    <span class="flex-1">{value}</span>
    <span class="-me-3 flex flex-wrap">
      {#if off}
        <Button look="plain" aria-label="{m.remove()}: {name}" onclick={off}>{m.remove()}</Button>
      {/if}
      {#if button}
        <Button look="plain" aria-label="{button}: {name}" onclick={change}>{button}</Button>
      {/if}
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
        <Button busy={set.isPending} onclick={() => save({})}>
          {m.public_link_make()}
        </Button>
      {:else}
        <Copy label={m.public_link()} text={link.address} />
        {#if isOver(link)}<Trouble text={m.link_over()} />{/if}
        <div class="mt-2">
          {#if asking}
            <form
              class="grid gap-3 rounded-control bg-panel p-3"
              onsubmit={(event) => {
                event.preventDefault();
                if (asking === "password") save({ password }, close);
                else save({ expiresAt: endOf(end) }, close);
              }}
            >
              <div>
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
                  {#await part(() => import("#lib/ui/Calendar.svelte"))}
                    <div class="bone mx-auto h-87 max-w-80 rounded-control"></div>
                  {:then { default: Calendar }}
                    <!-- So the button below it can be seen too. -->
                    <div
                      {@attach (days) => days.closest("form")!.scrollIntoView({ block: "nearest" })}
                    >
                      <Calendar label={m.link_end()} bind:value={end} />
                    </div>
                  {/await}
                {/if}
              </div>
              <div class="flex flex-wrap gap-2">
                <Button busy={set.isPending} disabled={asking === "end" && !end}>
                  {m.save()}
                </Button>
                <Button type="button" look="plain" onclick={close}>
                  {m.cancel()}
                </Button>
              </div>
            </form>
          {:else}
            {@render rule(
              m.password(),
              link.hasPassword ? m.is_set() : m.is_not_set(),
              link.hasPassword ? m.change() : m.set_up(),
              () => ask("password", link),
              link.hasPassword ? () => save({ password: "" }) : undefined,
            )}
            {@render rule(
              m.link_end(),
              link.expiresAt ? day(link.expiresAt) : m.never(),
              link.expiresAt ? m.change() : m.choose(),
              () => ask("end", link),
              link.expiresAt ? () => save({ expiresAt: null }) : undefined,
            )}
            {@render rule(
              m.opened_at(),
              link.lastOpenedAt
                ? m.link_opened_times({
                    times: m.times({ count: link.opened }),
                    when: ago(link.lastOpenedAt),
                  })
                : m.link_opened_never(),
            )}
            <div class="-ms-3">
              <Button look="plainDanger" onclick={() => (isRemoving = true)}>
                {m.public_link_remove()}
              </Button>
            </div>
          {/if}
        </div>
      {/if}
      <Trouble error={set.error} />
    {/snippet}
  </Loaded>
</section>

{#if isRemoving}
  <Confirm
    title={m.public_link_remove_title()}
    text={m.public_link_remove_text()}
    yes={m.public_link_remove()}
    busy={remove.isPending}
    error={remove.error}
    onyes={() => remove.mutate({ id }, { onSuccess: closeRemove })}
    onclose={closeRemove}
  />
{/if}
