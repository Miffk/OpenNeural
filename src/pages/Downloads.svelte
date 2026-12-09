<script lang="ts">
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { bytes, duration, speed } from "../lib/format";
  import Progress from "../lib/components/Progress.svelte";
  import { Pause, Play, X, Trash2, Box, Cpu } from "@lucide/svelte";
  import type { JobState } from "../lib/types";

  const tone: Record<JobState, string> = {
    queued: "", running: "accent", paused: "yellow", verifying: "accent", installing: "accent", completed: "green", failed: "red", cancelled: "",
  };
  const active = (s: JobState) => ["queued", "running", "verifying", "installing", "paused"].includes(s);

  async function clear() {
    await api.clearDownloads();
    await app.refreshDownloads();
  }
</script>

<div class="page">
  <div class="page-head">
    <h1 class="grow">{t("downloads.title")}</h1>
    <button class="btn" onclick={clear} disabled={!app.downloads.some((d) => !active(d.state))}><Trash2 size={15} />{t("downloads.clear")}</button>
  </div>

  {#if !app.downloads.length}
    <div class="empty card">{t("downloads.empty")}</div>
  {:else}
    <div class="col">
      {#each app.downloads as job (job.id)}
        <div class="card col job">
          <div class="row">
            {#if job.category === "engine"}<Cpu size={16} />{:else}<Box size={16} />{/if}
            <span class="grow ellipsis name">{job.title}</span>
            <span class="chip {tone[job.state]}">{t(`downloads.state.${job.state}` as MessageKey)}</span>
            {#if job.state === "running" || job.state === "queued"}
              <button class="btn sm icon ghost" title={t("downloads.pause")} onclick={() => api.pauseDownload(job.id)}><Pause size={15} /></button>
            {/if}
            {#if job.state === "paused" || job.state === "failed"}
              <button class="btn sm icon ghost" title={t("downloads.resume")} onclick={() => api.resumeDownload(job.id)}><Play size={15} /></button>
            {/if}
            {#if active(job.state) || job.state === "failed"}
              <button class="btn sm icon ghost danger" title={t("common.cancel")} onclick={() => api.cancelDownload(job.id)}><X size={15} /></button>
            {/if}
          </div>
          {#if job.state !== "completed" && job.state !== "cancelled"}
            <Progress value={job.done} max={job.total || 1} tone={job.state === "failed" ? "red" : job.state === "paused" ? "yellow" : "accent"} />
          {/if}
          <div class="row small faint">
            <span class="mono">{bytes(job.done)} / {bytes(job.total)}</span>
            {#if job.state === "running"}
              <span>· {speed(job.speed)}</span>
              {#if job.etaSecs != null}<span>· {t("downloads.eta", { t: duration(job.etaSecs) })}</span>{/if}
            {/if}
            {#if job.files.length > 1}<span>· {job.files.length} files</span>{/if}
          </div>
          {#if job.error}<div class="alert error small">{job.error}</div>{/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .job { gap: 8px; }
  .name { font-weight: 550; }
</style>
