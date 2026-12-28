<script lang="ts">
  import Zip from "#lib/files/Zip.svelte";

  let { data } = $props();
</script>

<Zip id={data.zip} />
