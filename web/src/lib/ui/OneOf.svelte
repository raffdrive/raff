<script lang="ts" generics="T extends string">
  let {
    label,
    isLabelHidden = false,
    options,
    value = $bindable(),
  }: {
    label: string;
    /** Where the choices say it all, only a screen reader hears it. */
    isLabelHidden?: boolean;
    options: readonly { value: T; name: string }[];
    value: T;
  } = $props();
</script>

<!-- A few choices beside each other, and always exactly one of them. -->
<fieldset>
  <legend class={isLabelHidden ? "sr-only" : "pt-3 pb-2 text-mute"}>{label}</legend>
  <div class="flex flex-wrap rounded-control bg-soft p-1 text-soft-ink">
    {#each options as { value: it, name } (it)}
      <label
        class="flex min-h-11 max-w-full flex-[1_0_auto] cursor-pointer items-center justify-center rounded-[7px] px-2 text-center wrap-anywhere has-checked:bg-button has-checked:font-semibold has-checked:text-button-ink has-focus-visible:outline-3 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent"
      >
        <input type="radio" class="sr-only" value={it} bind:group={value} />
        {name}
      </label>
    {/each}
  </div>
</fieldset>
