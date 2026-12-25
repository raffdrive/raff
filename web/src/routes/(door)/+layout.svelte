<script lang="ts">
  import Logo from "#lib/ui/Logo.svelte";

  let { children } = $props();
</script>

<!-- The same blue bar as inside, still without places. -->
<div class="flex min-h-dvh flex-col tablet:flex-row">
  <div
    class="flex bg-bar px-4 pt-[calc(0.75rem+var(--safe-top))] pb-3 tablet:w-26 tablet:justify-center tablet:py-5"
  >
    <Logo />
  </div>
  <main
    class="flex flex-1 justify-center px-4 pt-8 pb-[calc(2rem+var(--safe-bottom))] tablet:items-center"
  >
    <div class="w-full max-w-100">
      {@render children()}
    </div>
  </main>
</div>
