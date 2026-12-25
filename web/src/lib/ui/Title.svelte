<script lang="ts">
  let { text }: { text: string } = $props();
</script>

<svelte:head>
  <title>{text} – Raff</title>
</svelte:head>

<!-- The name of the screen. On the phone it is the blue bar at the top, which stays there. -->
<h1
  class="text-title font-semibold max-tablet:sticky max-tablet:top-0 max-tablet:z-5 max-tablet:-mx-4 max-tablet:-mt-6 max-tablet:mb-6 max-tablet:flex max-tablet:h-14 max-tablet:items-center max-tablet:bg-bar max-tablet:px-4 max-tablet:text-bar-ink"
>
  {text}
</h1>
