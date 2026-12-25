<script lang="ts">
  let {
    label,
    hint,
    checked = $bindable(),
    disabled = false,
  }: { label: string; hint?: string; checked: boolean; disabled?: boolean } = $props();
</script>

<label class={["flex min-h-11 cursor-pointer gap-3 py-1", disabled && "opacity-45"]}>
  <input type="checkbox" class="mt-0.5 size-5 shrink-0" {disabled} bind:checked />
  <span>
    <span class="font-medium">{label}</span>
    {#if hint}<span class="block text-small text-mute">{hint}</span>{/if}
  </span>
</label>
