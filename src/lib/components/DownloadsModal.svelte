<script lang="ts">
  import { api } from "../api";
  import { app } from "../stores.svelte";
  import { t, type MessageKey } from "../i18n/index.svelte";
  import { bytes, duration, speed } from "../format";
  import Progress from "./Progress.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import type { JobState } from "../types";

  const tone: Record<JobState, string> = {
    queued: "", running: "accent", paused: "yellow", verifying: "accent", installing: "accent", completed: "green", failed: "red", cancelled: "",
  };
  const active = (s: JobState) => ["queued", "running", "verifying", "installing", "paused"].includes(s);

  async function clear() {
    await api.clearDownloads();
    await app.refreshDownloads();
  }
</script>

<Modal title={t("downloads.title")} onclose={() => (app.downloadsOpen = false)} width={720}>

  {#if !app.downloads.length}
    <div class="empty">{t("downloads.empty")}</div>
  {:else}
    <div class="col">
      {#each app.downloads as job (job.id)}
        <div class="card col job">
          <div class="row">
            {#if job.category === "engine"}<Icon name="cpu" size={16} />{:else}<Icon name="box" size={16} />{/if}
            <span class="grow ellipsis name">{job.title}</span>
            <span class="chip {tone[job.state]}">{t(`downloads.state.${job.state}` as MessageKey)}</span>
            {#if job.state === "running" || job.state === "queued"}
              <button class="btn sm icon ghost" title={t("downloads.pause")} onclick={() => api.pauseDownload(job.id)}><Icon name="pause" size={15} /></button>
            {/if}
            {#if job.state === "paused" || job.state === "failed"}
              <button class="btn sm icon ghost" title={t("downloads.resume")} onclick={() => api.resumeDownload(job.id)}><Icon name="play" size={15} /></button>
            {/if}
            {#if active(job.state) || job.state === "failed"}
              <button class="btn sm icon ghost danger" title={t("common.cancel")} onclick={() => api.cancelDownload(job.id)}><Icon name="close" size={15} /></button>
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
            {#if job.files.length > 1}<span>· {t("downloads.files", { n: job.files.length })}</span>{/if}
          </div>
          {#if job.error}<div class="alert error small">{job.error}</div>{/if}
        </div>
      {/each}
    </div>
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={clear} disabled={!app.downloads.some((d) => !active(d.state))}><Icon name="trash" size={15} />{t("downloads.clear")}</button>
    <span class="spacer"></span>
    <button class="btn primary" onclick={() => (app.downloadsOpen = false)}>{t("common.close")}</button>
  {/snippet}
</Modal>

<style>
  .job { gap: 8px; }
  .name { font-weight: 550; }
</style>
