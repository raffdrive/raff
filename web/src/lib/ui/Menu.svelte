<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import { keysOf } from "#lib/keys.ts";
  import { menu, type Menu } from "#lib/menu.svelte.ts";
  import Sheet from "./Sheet.svelte";

  let { at, title, entries }: Menu = $props();

  let list: HTMLElement;

  /** On the phone it comes from below. On other screens it stays near what was pressed. */
  function place(box: HTMLElement) {
    const near = at instanceof Element ? at.getBoundingClientRect() : new DOMRect(at.x, at.y);
    const { offsetWidth: width, offsetHeight: height } = box;
    const isRtl = document.dir === "rtl";
    const isPoint = !(at instanceof Element);
    // It begins where the button begins, or ends where it ends if there is no room.
    const middle = innerWidth / 2;
    const isAtEnd = !isPoint && (isRtl ? near.right < middle : near.left > middle);
    const start = isRtl === isAtEnd ? near.left : near.right - width;
    const under = near.bottom + 4;
    const y = under + height > innerHeight - 8 ? near.top - height - 4 : under;
    box.style.setProperty("--x", `${Math.max(8, Math.min(start, innerWidth - width - 8))}px`);
    box.style.setProperty("--y", `${Math.max(8, Math.min(y, innerHeight - height - 8))}px`);
    const first = list.querySelector<HTMLElement>("[aria-checked=true], a, button");
    first?.focus({ focusVisible: false, preventScroll: true } as FocusOptions);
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
    if (event.key === "Tab") onclose();
    // A letter goes to the next one that begins with it.
    const letter = event.key.length === 1 && event.key !== " " && !event.ctrlKey && event.key;
    const begins = (one: HTMLElement) =>
      letter && one.innerText.trim().toLocaleLowerCase().startsWith(letter.toLocaleLowerCase());
    const goal = next === undefined ? [...all.slice(now + 1), ...all].find(begins) : all[next];
    if (!goal) return;
    event.preventDefault();
    goal.focus();
  }

  // While this one slides away, the next one can be there already.
  const mine = menu.now;
  const onclose = () => menu.now === mine && (menu.now = undefined);
</script>

<Sheet kind="menu" {title} {onclose} onopen={place}>
  {#snippet children(leave)}
    <div
      bind:this={list}
      role="menu"
      tabindex="-1"
      aria-label={title}
      {onkeydown}
      class="overflow-y-auto py-2"
    >
      {#each entries.filter((group) => group.length) as group, index (index)}
        <div role="group" class="border-line not-first:mt-2 not-first:border-t not-first:pt-2">
          {#each group as { icon: Icon, text, href, run, isDanger, isOn, keys, count } (text)}
            <svelte:element
              this={href ? "a" : "button"}
              role={isOn === undefined ? "menuitem" : "menuitemradio"}
              aria-checked={isOn}
              tabindex="-1"
              {href}
              onclick={() => {
                leave();
                run?.();
              }}
              class={[
                "flex min-h-11 w-full items-center gap-3.5 px-4 text-start -outline-offset-3 hover:bg-soft max-tablet:min-h-12 max-tablet:px-6",
                isDanger && "text-danger",
              ]}
            >
              {#if Icon}
                <Icon size={19} strokeWidth={1.75} class="shrink-0" aria-hidden="true" />
              {/if}
              <span class="min-w-0 flex-1 wrap-anywhere"><bdi>{text}</bdi></span>
              {#if count}<span class="ps-4 text-mute">{count}</span>{/if}
              {#if keys}
                <span class="ps-4 text-small text-mute max-tablet:hidden" aria-hidden="true">
                  {keysOf(keys).join("+")}
                </span>
              {/if}
              {#if isOn}
                <Check size={17} strokeWidth={2} class="text-accent" aria-hidden="true" />
              {/if}
            </svelte:element>
          {/each}
        </div>
      {/each}
    </div>
  {/snippet}
</Sheet>
