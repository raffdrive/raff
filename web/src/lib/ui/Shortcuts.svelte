<script lang="ts">
  import { groups } from "#lib/keys.ts";
  import { m } from "#lib/paraglide/messages.js";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";

  let { onclose }: { onclose: () => void } = $props();
</script>

<Dialog kind="drawer" isWide title={m.shortcuts()} {onclose}>
  <div class="gap-10 desktop:columns-2">
    {#each groups() as { title, lines } (title)}
      <section class="break-inside-avoid not-first:pt-5 desktop:last:pt-0">
        <h3 class="mb-1 font-medium text-mute">{title}</h3>
        <dl>
          {#each lines as { keys, text } (text)}
            <div class="flex min-h-10 items-center gap-4 border-t border-line first:border-0">
              <dt class="flex-1">{text}</dt>
              <dd class="flex shrink-0 gap-1">
                {#each keys as key (key)}
                  <kbd
                    class="grid min-h-7 min-w-7 place-items-center rounded-icon bg-soft px-1.5 font-sans text-small font-medium text-soft-ink"
                  >
                    {key}
                  </kbd>
                {/each}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <div class="mt-5 grid"><Button onclick={onclose}>{m.close()}</Button></div>
</Dialog>
