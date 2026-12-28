<script lang="ts">
  import type { Snippet } from "svelte";
  import type { ClassValue } from "svelte/elements";
  import { menu } from "#lib/menu.svelte.ts";
  import { m } from "#lib/paraglide/messages.js";

  let {
    asks,
    onclose,
    class: classes,
    children,
  }: {
    /** Counts how often somebody asked for it by name. 0 if it came by itself. */
    asks: number;
    onclose: () => void;
    class: ClassValue;
    children: Snippet;
  } = $props();

  let box: HTMLElement;
  let answered = 0;
  const since = performance.now();
  $effect(() => {
    // As long as the menu is there, nothing else can have the keyboard.
    if (menu.now || asks === answered) return;
    answered = asks;
    if (!asks) return;
    box.focus({ preventScroll: true });
    // It was there before. Then it lights up, or the press looks as if nothing happened.
    if (performance.now() - since > 400) {
      const edge = "inset 0 0 0 3px";
      const light = [`${edge} var(--color-accent)`, `${edge} transparent`];
      box.animate({ boxShadow: light }, { duration: 700, easing: "ease-in" });
    }
  });

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    // Only this, and not the open file too.
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }
</script>

<!-- Beside what somebody looks at: a list, or an open file. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape closes it) -->
<aside
  bind:this={box}
  aria-label={m.details()}
  tabindex="-1"
  {onkeydown}
  class={[
    "w-95 shrink-0 overflow-y-auto outline-none transition-[opacity,translate] starting:translate-x-6 starting:opacity-0 rtl:starting:-translate-x-6",
    classes,
  ]}
>
  {@render children()}
</aside>
