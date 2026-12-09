<script lang="ts">
  import { app } from "../stores.svelte";
  import { t } from "../i18n/index.svelte";
  import { Compass } from "@lucide/svelte";
</script>

<div class="empty card">
  <p>{t("common.noModels")}</p>
  <button class="btn primary" onclick={() => app.go("discover")}><Compass size={16} />{t("common.goDiscover")}</button>
</div>
