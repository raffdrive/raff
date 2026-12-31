<script lang="ts">
  let {
    label,
    part,
    text,
    isOnInk = false,
  }: {
    label: string;
    /** How much is done, from 0 to 1. Nothing if nobody knows: then all tiles breathe. */
    part?: number;
    /** The same in words, for a screen reader. */
    text?: string;
    /** On a notice, which has the colour of letters. */
    isOnInk?: boolean;
  } = $props();

  // As many as there is room for.
  let width = $state(0);
  const count = $derived(Math.max(1, Math.floor((width + 3) / 13)));
  const filled = $derived(Math.floor((part ?? 1) * count));
</script>

<!-- One row of small tiles that fills from where reading starts, wherever other apps let a circle turn. -->
<div
  bind:clientWidth={width}
  role="progressbar"
  aria-label={label}
  aria-valuenow={part === undefined ? undefined : Math.floor(part * 100)}
  aria-valuetext={text}
  class={["flex h-2.5 gap-0.75 overflow-hidden", part === undefined && "breathing"]}
>
  {#each { length: count }, index}
    {const isOther = $derived(index % 3 === 2)}
    <span
      class={[
        "size-2.5 shrink-0 rounded-progress transition-colors",
        isOnInk
          ? index >= filled
            ? "bg-paper/25"
            : isOther
              ? "bg-paper/60"
              : "bg-paper"
          : index >= filled
            ? "bg-track"
            : isOther
              ? "bg-second"
              : "bg-accent",
      ]}
    ></span>
  {/each}
</div>
