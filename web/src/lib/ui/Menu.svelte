<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { menu, type Menu } from "#lib/menu.svelte.ts";

  let { at, title, entries }: Menu = $props();

  let list: HTMLElement;

  // The browser's own popover: always on top, and a press anywhere else or Escape closes it.
  function open(box: HTMLElement) {
    const back = document.activeElement as HTMLElement | null;
    // Nothing outside of an open dialog can be pressed, so it goes inside.
    if (at instanceof Element) at.closest("dialog")?.append(box);
    box.showPopover();
    // On the phone it comes from below, see the classes. On other screens it stays inside.
    const place = at instanceof Element ? at.getBoundingClientRect() : new DOMRect(at.x, at.y);
    const { offsetWidth: width, offsetHeight: height } = box;
    const isRtl = document.dir === "rtl";
    const isPoint = !(at instanceof Element);
    const x = isRtl === isPoint ? place.right - width : place.left;
    const start = !isPoint && place.left > innerWidth / 2 ? place.right - width : x;
    const under = place.bottom + 4;
    const y = under + height > innerHeight - 8 ? place.top - height - 4 : under;
    box.style.setProperty("--x", `${Math.max(8, Math.min(start, innerWidth - width - 8))}px`);
    box.style.setProperty("--y", `${Math.max(8, Math.min(y, innerHeight - height - 8))}px`);
    list.querySelector<HTMLElement>("a, button")?.focus({ focusVisible: false } as FocusOptions);
    return () => back?.isConnected && back.focus({ preventScroll: true });
  }

  function onkeydown(event: KeyboardEvent) {
    const all = [...list.querySelectorAll<HTMLElement>("a, button")];
    const now = all.indexOf(document.activeElement as HTMLElement);
    const next = {
      ArrowDown: (now + 1) % all.length,
      ArrowUp: (now - 1 + all.length) % all.length,
      Home: 0,
      End: all.length - 1,
    }[event.key];
    if (event.key === "Tab") close();
    if (next === undefined) return;
    event.preventDefault();
    all[next]?.focus();
  }

  const close = () => (menu.now = undefined);
</script>

<div
  {@attach open}
  popover="auto"
  ontoggle={({ newState }) => newState === "closed" && close()}
  class="fixed inset-auto top-(--y) left-(--x) m-0 max-h-[80dvh] min-w-52 overflow-y-auto rounded-panel border border-line bg-paper py-2 text-ink shadow-float transition-[translate,opacity] max-tablet:inset-x-0 max-tablet:top-auto max-tablet:bottom-0 max-tablet:w-full max-tablet:max-w-none max-tablet:rounded-b-none max-tablet:border-0 max-tablet:pb-[calc(0.5rem+var(--safe-bottom))] max-tablet:backdrop:bg-shade starting:opacity-0 max-tablet:starting:translate-y-6"
>
  <p class="truncate px-5 pt-2 pb-3 text-name font-semibold tablet:sr-only"><bdi>{title}</bdi></p>
  <div bind:this={list} role="menu" tabindex="-1" aria-label={title} {onkeydown}>
    {#each entries.filter((group) => group.length) as group, index (index)}
      <div role="group" class="border-line not-first:mt-2 not-first:border-t not-first:pt-2">
        {#each group as { icon: Icon, text, href, run, isDanger, isOn } (text)}
          <svelte:element
            this={href ? "a" : "button"}
            role={isOn === undefined ? "menuitem" : "menuitemradio"}
            aria-checked={isOn}
            tabindex="-1"
            {href}
            onclick={() => {
              close();
              run?.();
            }}
            class={[
              "flex min-h-11 w-full items-center gap-3.5 px-4 text-start -outline-offset-3 hover:bg-soft max-tablet:min-h-12 max-tablet:px-5",
              isDanger && "text-danger",
            ]}
          >
            <Icon size={19} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
            <span class="flex-1">{text}</span>
            {#if isOn}
              <Check size={17} strokeWidth={2} class="text-accent" aria-hidden="true" />
            {/if}
          </svelte:element>
        {/each}
      </div>
    {/each}
  </div>
</div>
