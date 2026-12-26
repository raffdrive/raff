<script lang="ts">
  let { name }: { name: string } = $props();

  // The first and the last name, like on a door.
  const letters = $derived.by(() => {
    const words = name.trim().split(/\s+/);
    const first = [words[0], words.length > 1 ? words.at(-1) : ""];
    return first.map((word) => [...(word ?? "")][0] ?? "").join("");
  });
</script>

<span
  aria-hidden="true"
  class="grid size-9.5 shrink-0 place-items-center rounded-control bg-gold font-semibold text-gold-ink uppercase"
>
  {letters}
</span>
