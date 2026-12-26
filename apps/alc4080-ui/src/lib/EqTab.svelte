<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import {
    AlertTriangle,
    ExternalLink,
    FileDown,
    FileUp,
    Plus,
    RotateCcw,
    Trash2,
    X
  } from '@lucide/svelte';
  import Modal from './Modal.svelte';
  import Select from './Select.svelte';
  import type { EqApoStatus, EqFilter } from './types';

  let { endpointIds = [] }: { endpointIds: string[] } = $props();

  let status = $state<EqApoStatus | null>(null);
  let preampDb = $state<number>(0);
  let filters = $state<EqFilter[]>([]);
  let selectedPreset = $state<string>('');
  let busy = $state<boolean>(false);
  let syncState = $state<'idle' | 'pending' | 'saving' | 'saved' | 'error'>('idle');
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);

  // Serialized debounced live-apply queue (never overlaps writes to peace.txt)
  let applyTimer: ReturnType<typeof setTimeout> | null = null;
  let applyInFlight = false;
  let applyQueued = false;

  // In-app frosted modals
  let bypassModalOpen = $state<boolean>(false);
  let importModalOpen = $state<boolean>(false);
  let savePresetModalOpen = $state<boolean>(false);
  let importText = $state<string>('');
  let newPresetName = $state<string>('');

  const filterTypes = [
    { value: 'PK', label: 'PK', title: 'Peaking bell filter (boost or cut around frequency)' },
    { value: 'LS', label: 'LS', title: 'Low shelf (boost or cut everything below frequency)' },
    { value: 'HS', label: 'HS', title: 'High shelf (boost or cut everything above frequency)' },
    { value: 'LP', label: 'LP', title: 'Low pass (attenuates frequencies above cutoff)' },
    { value: 'HP', label: 'HP', title: 'High pass (attenuates frequencies below cutoff)' }
  ] as const;

  const freqTicks = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
  const dbTicks = [-24, -18, -12, -6, 0, 6, 12, 18];

  const SVG_W = 680;
  const SVG_H = 180;
  const PAD_L = 34;
  const PAD_R = 12;
  const PAD_T = 12;
  const PAD_B = 22;
  const PLOT_W = SVG_W - PAD_L - PAD_R;
  const PLOT_H = SVG_H - PAD_T - PAD_B;
  const MIN_F = 20;
  const MAX_F = 20000;
  const MIN_DB = -30;
  const MAX_DB = 20;

  function xForFreq(f: number): number {
    return PAD_L + (Math.log(Math.max(MIN_F, Math.min(MAX_F, f)) / MIN_F) / Math.log(MAX_F / MIN_F)) * PLOT_W;
  }

  function yForDb(db: number): number {
    const clamped = Math.max(MIN_DB, Math.min(MAX_DB, db));
    return PAD_T + ((MAX_DB - clamped) / (MAX_DB - MIN_DB)) * PLOT_H;
  }

  // RBJ Audio EQ Cookbook biquad magnitude response in dB at frequency f (48 kHz ref).
  function biquadDb(filter: EqFilter, f: number, fs = 48000): number {
    if (!filter.enabled) return 0;
    const rawFreq = Number(filter.freqHz);
    const rawQ = Number(filter.q);
    const rawGain = Number(filter.gainDb);
    if (!Number.isFinite(rawFreq) || !Number.isFinite(rawQ) || !Number.isFinite(rawGain)) {
      return 0;
    }
    const fc = Math.max(10, Math.min(fs * 0.49, rawFreq));
    const q = Math.max(0.1, rawQ);
    const w0 = (2 * Math.PI * fc) / fs;
    const cosw0 = Math.cos(w0);
    const sinw0 = Math.sin(w0);
    const alpha = sinw0 / (2 * q);
    const a = Math.pow(10, rawGain / 40);

    let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
    switch (filter.filterType.toUpperCase()) {
      case 'LS': {
        const s = 2 * Math.sqrt(a) * alpha;
        b0 = a * ((a + 1) - (a - 1) * cosw0 + s);
        b1 = 2 * a * ((a - 1) - (a + 1) * cosw0);
        b2 = a * ((a + 1) - (a - 1) * cosw0 - s);
        a0 = (a + 1) + (a - 1) * cosw0 + s;
        a1 = -2 * ((a - 1) + (a + 1) * cosw0);
        a2 = (a + 1) + (a - 1) * cosw0 - s;
        break;
      }
      case 'HS': {
        const s = 2 * Math.sqrt(a) * alpha;
        b0 = a * ((a + 1) + (a - 1) * cosw0 + s);
        b1 = -2 * a * ((a - 1) + (a + 1) * cosw0);
        b2 = a * ((a + 1) + (a - 1) * cosw0 - s);
        a0 = (a + 1) - (a - 1) * cosw0 + s;
        a1 = 2 * ((a - 1) - (a + 1) * cosw0);
        a2 = (a + 1) - (a - 1) * cosw0 - s;
        break;
      }
      case 'LP':
      case 'LPQ': {
        b0 = (1 - cosw0) / 2;
        b1 = 1 - cosw0;
        b2 = (1 - cosw0) / 2;
        a0 = 1 + alpha;
        a1 = -2 * cosw0;
        a2 = 1 - alpha;
        break;
      }
      case 'HP':
      case 'HPQ': {
        b0 = (1 + cosw0) / 2;
        b1 = -(1 + cosw0);
        b2 = (1 + cosw0) / 2;
        a0 = 1 + alpha;
        a1 = -2 * cosw0;
        a2 = 1 - alpha;
        break;
      }
      default: {
        b0 = 1 + alpha * a;
        b1 = -2 * cosw0;
        b2 = 1 - alpha * a;
        a0 = 1 + alpha / a;
        a1 = -2 * cosw0;
        a2 = 1 - alpha / a;
      }
    }

    const w = (2 * Math.PI * f) / fs;
    const cw = Math.cos(w);
    const sw = Math.sin(w);
    const c2w = Math.cos(2 * w);
    const s2w = Math.sin(2 * w);

    const numRe = b0 + b1 * cw + b2 * c2w;
    const numIm = -(b1 * sw + b2 * s2w);
    const denRe = a0 + a1 * cw + a2 * c2w;
    const denIm = -(a1 * sw + a2 * s2w);

    const magSq = (numRe * numRe + numIm * numIm) / Math.max(1e-18, denRe * denRe + denIm * denIm);
    return 10 * Math.log10(Math.max(1e-12, magSq));
  }

  let responseAnalysis = $derived.by(() => {
    const steps = 220;
    const pts: string[] = [];
    let peakDb = -Infinity;
    let peakFreqHz = 20;
    let rawFilterPeakDb = -Infinity;

    for (let i = 0; i <= steps; i++) {
      const f = MIN_F * Math.pow(MAX_F / MIN_F, i / steps);
      let filterDb = 0;
      for (const flt of filters) {
        filterDb += biquadDb(flt, f);
      }
      if (filterDb > rawFilterPeakDb) {
        rawFilterPeakDb = filterDb;
      }
      const db = preampDb + filterDb;
      if (db > peakDb) {
        peakDb = db;
        peakFreqHz = f;
      }
      pts.push(`${i === 0 ? 'M' : 'L'}${xForFreq(f).toFixed(1)},${yForDb(db).toFixed(1)}`);
    }

    return {
      path: pts.join(' '),
      peakDb: Number.isFinite(peakDb) ? peakDb : 0,
      peakFreqHz,
      rawFilterPeakDb: Number.isFinite(rawFilterPeakDb) ? rawFilterPeakDb : 0
    };
  });

  let activeOnRealtek = $derived(
    status?.activeOnEndpoints.some((id) =>
      endpointIds.some((e) => e.toLowerCase() === id.toLowerCase())
    ) ?? false
  );

  function fmtFreqTick(f: number): string {
    return f >= 1000 ? `${f / 1000}k` : `${f}`;
  }

  function fmtPeakFreq(f: number): string {
    return f >= 1000 ? `${(f / 1000).toFixed(1)} kHz` : `${Math.round(f)} Hz`;
  }

  function showNotice(text: string) {
    message = text;
    error = null;
    setTimeout(() => {
      if (message === text) message = null;
    }, 2600);
  }

  function closeAllModals() {
    bypassModalOpen = false;
    importModalOpen = false;
    savePresetModalOpen = false;
  }

  async function flushLiveApply() {
    if (!status?.installed) return;
    if (applyInFlight) {
      applyQueued = true;
      return;
    }
    applyInFlight = true;
    applyQueued = false;
    syncState = 'saving';
    const snapshotPreamp = Number.isFinite(Number(preampDb)) ? Number(preampDb) : 0;
    const snapshotFilters = filters.map((f) => ({
      ...f,
      freqHz: Number.isFinite(Number(f.freqHz)) ? Number(f.freqHz) : 1000,
      gainDb: Number.isFinite(Number(f.gainDb)) ? Number(f.gainDb) : 0,
      q: Number.isFinite(Number(f.q)) ? Number(f.q) : 1.0
    }));
    try {
      await invoke('save_eq_profile', {
        preampDb: snapshotPreamp,
        filters: snapshotFilters
      });
      if (status) {
        status = { ...status, preampDb: snapshotPreamp, filters: snapshotFilters };
      }
      error = null;
      syncState = 'saved';
    } catch (err) {
      error = String(err);
      syncState = 'error';
    } finally {
      applyInFlight = false;
      if (applyQueued) {
        flushLiveApply();
      }
    }
  }

  function scheduleLiveApply(delayMs = 80) {
    if (!status?.installed) return;
    syncState = 'pending';
    if (applyTimer) clearTimeout(applyTimer);
    applyTimer = setTimeout(() => {
      applyTimer = null;
      flushLiveApply();
    }, delayMs);
  }

  async function loadStatus(keepEditor = false) {
    error = null;
    try {
      const data = await invoke<EqApoStatus>('get_eq_status');
      status = data;
      if (!keepEditor) {
        preampDb = data.preampDb;
        filters = data.filters.map((f) => ({ ...f }));
        syncState = 'saved';
      }
    } catch (err) {
      error = String(err);
    }
  }

  async function applyToggleEnabled(next: boolean) {
    if (!status) return;
    if (applyTimer) {
      clearTimeout(applyTimer);
      applyTimer = null;
      await flushLiveApply();
    }
    busy = true;
    error = null;
    try {
      await invoke('set_eq_enabled', { enabled: next });
      status = { ...status, eqEnabled: next };
      bypassModalOpen = false;
      showNotice(next ? 'Equalizer enabled' : 'Equalizer bypassed');
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  function onToggleEnabledClick() {
    if (!status) return;
    const next = !status.eqEnabled;
    if (!next && preampDb <= -6) {
      bypassModalOpen = true;
      return;
    }
    applyToggleEnabled(next);
  }

  async function onPresetSelect(fileName: string) {
    selectedPreset = fileName;
    if (!fileName) return;
    busy = true;
    error = null;
    try {
      const [p, flts] = await invoke<[number, EqFilter[]]>('load_eq_preset', { fileName });
      preampDb = Math.max(-30, Math.min(12, p));
      filters = flts;
      await flushLiveApply();
      showNotice(`Applied ${fileName.replace(/\.peace$/i, '')}`);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function confirmSavePreset() {
    const trimmed = newPresetName.trim();
    if (!trimmed) {
      error = 'Enter a preset name.';
      return;
    }
    busy = true;
    error = null;
    try {
      const fileName = await invoke<string>('save_eq_preset', {
        name: trimmed,
        preampDb,
        filters
      });
      savePresetModalOpen = false;
      newPresetName = '';
      selectedPreset = fileName;
      await loadStatus(true);
      showNotice(`Saved preset ${fileName.replace(/\.peace$/i, '')}`);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function confirmImportAutoEq() {
    if (!importText.trim()) {
      error = 'Paste AutoEQ or Equalizer APO filter lines first.';
      return;
    }
    busy = true;
    error = null;
    try {
      const [p, flts] = await invoke<[number, EqFilter[]]>('import_eq_text', {
        text: importText
      });
      if (flts.length === 0) {
        error = 'No valid Filter lines found.';
        return;
      }
      preampDb = Math.max(-30, Math.min(12, p));
      filters = flts;
      importModalOpen = false;
      importText = '';
      await flushLiveApply();
      showNotice(`Imported and applied ${flts.length} bands`);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function openSelector() {
    error = null;
    try {
      await invoke('open_eq_device_selector');
    } catch (err) {
      error = String(err);
    }
  }

  function applyAutoPreamp() {
    const target = -0.5 - responseAnalysis.rawFilterPeakDb;
    const stepped = Math.floor(target * 2) / 2;
    preampDb = Math.max(-30, Math.min(12, stepped));
    scheduleLiveApply(0);
    showNotice(`Preamp set to ${preampDb > 0 ? '+' : ''}${preampDb.toFixed(1)} dB (-0.5 dB headroom)`);
  }

  function flattenBands() {
    preampDb = 0;
    selectedPreset = '';
    filters = filters.map((f) => ({ ...f, gainDb: 0 }));
    scheduleLiveApply(0);
  }

  function addBand() {
    const nextIdx = filters.length + 1;
    filters = [
      ...filters,
      { index: nextIdx, enabled: true, filterType: 'PK', freqHz: 1000, gainDb: 0, q: 1.0 }
    ];
    scheduleLiveApply(0);
  }

  function removeBand(idx: number) {
    filters = filters
      .filter((_, i) => i !== idx)
      .map((f, i) => ({ ...f, index: i + 1 }));
    scheduleLiveApply(0);
  }

  $effect(() => {
    loadStatus();
    return () => {
      if (applyTimer) {
        clearTimeout(applyTimer);
        applyTimer = null;
        flushLiveApply();
      }
    };
  });
</script>

<div class="flex flex-col gap-4">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-[16px] font-semibold tracking-tight text-white">Equalizer</h1>
      <p class="mt-0.5 text-[12px] text-zinc-400">
        Changes apply live through Equalizer APO as you adjust sliders or pick a preset.
      </p>
    </div>

    {#if status?.installed}
      <div class="flex items-center gap-2">
        <span
          title="Equalizer APO audio processing status on your Realtek endpoint"
          class="rounded-md border px-2 py-1 text-[11px] {activeOnRealtek
            ? 'border-white/[0.08] bg-white/[0.03] text-zinc-300'
            : 'border-amber-400/25 bg-amber-400/10 text-amber-200'}"
        >
          {activeOnRealtek
            ? `APO: ${status.apoMode ?? 'Active'}`
            : 'APO: Not attached'}
        </span>

        {#if status.deviceSelectorPath}
          <button
            type="button"
            onclick={openSelector}
            title="Opens Equalizer APO Device Selector as administrator to attach or remove devices"
            class="inline-flex items-center gap-1.5 rounded-md border border-white/[0.1] bg-white/[0.04] px-2.5 py-1 text-[11px] text-zinc-200 transition-colors hover:bg-white/[0.09]"
          >
            <ExternalLink class="h-3 w-3" />
            Setup Devices
          </button>
        {/if}

        <button
          type="button"
          onclick={onToggleEnabledClick}
          disabled={busy}
          title="Turns Equalizer APO processing on or off without losing your bands"
          class="rounded-md border px-2.5 py-1 text-[11px] font-medium transition-colors {status.eqEnabled
            ? 'border-sky-400/40 bg-sky-400/15 text-sky-200'
            : 'border-white/[0.1] bg-white/[0.03] text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-200'}"
        >
          {status.eqEnabled ? 'Enabled' : 'Bypassed'}
        </button>
      </div>
    {/if}
  </div>

  {#if error}
    <div class="animate-fade rounded-lg border border-red-500/25 bg-red-500/10 px-3.5 py-2.5 text-[12px] text-red-200">
      {error}
    </div>
  {:else if message}
    <div class="animate-fade rounded-lg border border-sky-400/25 bg-sky-400/10 px-3.5 py-2 text-[12px] text-sky-200">
      {message}
    </div>
  {/if}

  {#if !status}
    <div class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-6 text-center text-[12.5px] text-zinc-400">
      Checking Equalizer APO installation…
    </div>
  {:else if !status.installed}
    <div class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-6 text-[12.5px] text-zinc-300">
      Equalizer APO was not detected on this system. Install Equalizer APO (Windows) to enable live parametric EQ and Peace preset editing.
    </div>
  {:else}
    {#if !activeOnRealtek}
      <div class="rounded-lg border border-amber-500/25 bg-amber-500/10 px-3.5 py-2.5 text-[12px] text-amber-100">
        Equalizer APO is installed, but not attached to your Realtek USB Audio endpoint. Click <strong>Setup Devices</strong> above to enable it on Headphones, then restart audio or reboot.
      </div>
    {/if}
    {#if !status.eqEnabled}
      <div class="rounded-lg border border-white/[0.1] bg-white/[0.04] px-3.5 py-2 text-[12px] text-zinc-300">
        EQ is currently bypassed. Click <strong>Bypassed</strong> above to re-enable processing.
      </div>
    {/if}

    <!-- Frequency Response Graph -->
    <section class="rounded-lg border border-white/[0.07] bg-black/25 p-3">
      <div class="mb-1.5 flex items-center justify-between px-1 text-[11px]">
        <span class="mono text-zinc-400">
          Peak {responseAnalysis.peakDb > 0 ? '+' : ''}{responseAnalysis.peakDb.toFixed(1)} dB @ {fmtPeakFreq(responseAnalysis.peakFreqHz)}
        </span>
        <button
          type="button"
          onclick={applyAutoPreamp}
          title="Set preamp so the peak EQ response sits at -0.5 dB"
          class="rounded border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 text-[10.5px] text-zinc-200 transition-colors hover:border-sky-400/35 hover:bg-sky-400/12 hover:text-sky-200"
        >
          Auto Preamp
        </button>
      </div>

      <svg viewBox="0 0 {SVG_W} {SVG_H}" class="h-44 w-full">
        {#each dbTicks as db}
          <line
            x1={PAD_L}
            y1={yForDb(db)}
            x2={SVG_W - PAD_R}
            y2={yForDb(db)}
            stroke={db === 0 ? 'rgba(255,255,255,0.28)' : 'rgba(255,255,255,0.06)'}
            stroke-width={db === 0 ? '1' : '0.75'}
          />
          <text
            x={PAD_L - 6}
            y={yForDb(db) + 3.5}
            text-anchor="end"
            fill="rgba(161,161,170,0.75)"
            font-size="9.5"
            font-family="ui-monospace, SFMono-Regular, Menlo, monospace"
          >
            {db > 0 ? `+${db}` : db}
          </text>
        {/each}

        {#each freqTicks as f}
          <line
            x1={xForFreq(f)}
            y1={PAD_T}
            x2={xForFreq(f)}
            y2={SVG_H - PAD_B}
            stroke="rgba(255,255,255,0.05)"
            stroke-width="0.75"
          />
          <text
            x={xForFreq(f)}
            y={SVG_H - 6}
            text-anchor="middle"
            fill="rgba(161,161,170,0.75)"
            font-size="9.5"
            font-family="ui-monospace, SFMono-Regular, Menlo, monospace"
          >
            {fmtFreqTick(f)}
          </text>
        {/each}

        <path
          d={responseAnalysis.path}
          fill="none"
          stroke={status.eqEnabled ? '#38bdf8' : 'rgba(161,161,170,0.45)'}
          stroke-width="2"
          stroke-linejoin="round"
        />
      </svg>
    </section>

    <!-- Controls Toolbar -->
    <section class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-white/[0.07] bg-white/[0.03] px-4 py-3">
      <div class="flex items-center gap-3" title="Global gain offset applied before filters. Lower this when boosting bass to prevent clipping.">
        <span class="shrink-0 text-[11.5px] text-zinc-400">Preamp</span>
        <input
          type="range"
          min="-30"
          max="12"
          step="0.5"
          bind:value={preampDb}
          oninput={() => scheduleLiveApply()}
          class="w-36 cursor-pointer"
        />
        <span class="mono w-[4.25rem] shrink-0 whitespace-nowrap text-right text-[11.5px] text-zinc-200">
          {preampDb > 0 ? '+' : ''}{preampDb.toFixed(1)} dB
        </span>
      </div>

      <div class="flex flex-wrap items-center gap-1.5">
        {#if status.presets.length > 0}
          <Select
            value={selectedPreset}
            placeholder="Presets…"
            disabled={busy}
            title="Selecting a preset applies it immediately"
            className="w-44"
            options={status.presets.map((p) => ({ value: p.fileName, label: p.name }))}
            onchange={(v) => onPresetSelect(v)}
          />
        {/if}

        <button
          type="button"
          onclick={() => (savePresetModalOpen = true)}
          title="Save the current curve as a reusable Peace .peace preset"
          class="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.04] px-2.5 py-1 text-[11.5px] text-zinc-300 transition-colors hover:bg-white/[0.09]"
        >
          <FileDown class="h-3 w-3" />
          Save As
        </button>

        <button
          type="button"
          onclick={() => (importModalOpen = true)}
          title="Paste AutoEQ, Oratory1990, or squig.link filter text and apply immediately"
          class="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.04] px-2.5 py-1 text-[11.5px] text-zinc-300 transition-colors hover:bg-white/[0.09]"
        >
          <FileUp class="h-3 w-3" />
          Import
        </button>

        <button
          type="button"
          onclick={flattenBands}
          title="Reset preamp and all band gains to 0 dB immediately"
          class="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.04] px-2.5 py-1 text-[11.5px] text-zinc-300 transition-colors hover:bg-white/[0.09]"
        >
          <RotateCcw class="h-3 w-3" />
          Flat
        </button>
      </div>
    </section>

    <!-- Band Table -->
    <section class="overflow-hidden rounded-lg border border-white/[0.07] bg-white/[0.025]">
      <div class="flex items-center justify-between border-b border-white/[0.07] bg-white/[0.03] px-3 py-2">
        <div class="flex items-center gap-2.5">
          <span class="text-[11px] uppercase tracking-wider text-zinc-400">
            Bands ({filters.length})
          </span>
          {#if syncState === 'saving' || syncState === 'pending'}
            <span class="text-[10.5px] text-zinc-400">Saving…</span>
          {:else if syncState === 'error'}
            <span class="text-[10.5px] text-red-300">Save failed</span>
          {/if}
        </div>
        <button
          type="button"
          onclick={addBand}
          title="Add a new peaking filter band at 1000 Hz"
          class="inline-flex items-center gap-1 rounded border border-white/[0.08] bg-white/[0.03] px-2 py-0.5 text-[11px] text-zinc-300 transition-colors hover:bg-white/[0.08]"
        >
          <Plus class="h-3 w-3" />
          Add Band
        </button>
      </div>

      <div class="divide-y divide-white/[0.05]">
        {#each filters as filter, i}
          <div class="grid grid-cols-[44px_62px_96px_1fr_68px_68px_28px] items-center gap-2 px-3 py-1.5 text-[11.5px]">
            <button
              type="button"
              onclick={() => {
                filter.enabled = !filter.enabled;
                scheduleLiveApply(0);
              }}
              title="Enable or disable this band"
              class="rounded border px-1.5 py-0.5 text-[10px] font-medium transition-colors {filter.enabled
                ? 'border-sky-400/35 bg-sky-400/15 text-sky-200'
                : 'border-white/[0.07] bg-transparent text-zinc-500'}"
            >
              {filter.enabled ? 'ON' : 'OFF'}
            </button>

            <Select
              value={filter.filterType}
              mono={true}
              size="sm"
              title="PK = Peaking, LS = Low Shelf, HS = High Shelf, LP/HP = Low/High Pass"
              className="w-full"
              options={filterTypes.map((ft) => ({ value: ft.value, label: ft.label, title: ft.title }))}
              onchange={(v) => {
                filter.filterType = v;
                scheduleLiveApply(0);
              }}
            />

            <div class="flex items-center gap-1" title="Center or cutoff frequency in Hz">
              <input
                type="number"
                min="10"
                max="24000"
                step="1"
                bind:value={filter.freqHz}
                oninput={() => scheduleLiveApply()}
                class="mono w-16 rounded border border-white/[0.08] bg-[#1a1d23] px-1.5 py-0.5 text-right text-[11px] text-zinc-200 focus:border-sky-400/50 focus:outline-none"
              />
              <span class="text-[10px] text-zinc-500">Hz</span>
            </div>

            <input
              type="range"
              min="-20"
              max="20"
              step="0.5"
              bind:value={filter.gainDb}
              oninput={() => scheduleLiveApply()}
              disabled={filter.filterType === 'LP' || filter.filterType === 'HP'}
              class="cursor-pointer disabled:opacity-30"
            />

            <span class="mono whitespace-nowrap text-right text-[11px] text-zinc-200">
              {filter.gainDb > 0 ? '+' : ''}{filter.gainDb.toFixed(1)} dB
            </span>

            <div class="flex items-center gap-1" title="Q factor (bandwidth: higher values make a narrower curve)">
              <span class="text-[10px] text-zinc-500">Q</span>
              <input
                type="number"
                min="0.1"
                max="20"
                step="0.1"
                bind:value={filter.q}
                oninput={() => scheduleLiveApply()}
                class="mono w-12 rounded border border-white/[0.08] bg-[#1a1d23] px-1.5 py-0.5 text-right text-[11px] text-zinc-200 focus:border-sky-400/50 focus:outline-none"
              />
            </div>

            <button
              type="button"
              onclick={() => removeBand(i)}
              title="Remove band"
              class="flex h-6 w-6 items-center justify-center rounded text-zinc-500 transition-colors hover:bg-red-500/15 hover:text-red-300"
            >
              <Trash2 class="h-3 w-3" />
            </button>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

<Modal open={bypassModalOpen} onClose={closeAllModals} labelledBy="bypass-title" maxWidth="max-w-md">
  <div class="flex items-start justify-between gap-3">
    <div class="flex items-center gap-2.5">
      <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-amber-400/30 bg-amber-400/15 text-amber-300">
        <AlertTriangle class="h-4 w-4" />
      </div>
      <h2 id="bypass-title" class="text-[14.5px] font-semibold tracking-tight text-white">
        Sudden volume jump
      </h2>
    </div>
    <button
      type="button"
      onclick={closeAllModals}
      aria-label="Close"
      class="flex h-7 w-7 items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100"
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  <p class="mt-3 text-[12.5px] leading-relaxed text-zinc-300">
    Bypassing EQ removes your active
    <span class="mono whitespace-nowrap rounded bg-white/[0.07] px-1.5 py-0.5 text-zinc-100">
      {preampDb.toFixed(1)} dB
    </span>
    preamp immediately. Output loudness will jump up by
    <span class="mono whitespace-nowrap font-semibold text-amber-200">
      +{Math.abs(preampDb).toFixed(1)} dB
    </span>.
  </p>

  <div class="mt-5 flex items-center justify-end gap-2">
    <button
      type="button"
      onclick={closeAllModals}
      class="rounded-md border border-white/[0.1] bg-white/[0.05] px-3.5 py-1.5 text-[12px] text-zinc-200 transition-colors hover:bg-white/[0.1]"
    >
      Cancel
    </button>
    <button
      type="button"
      disabled={busy}
      onclick={() => applyToggleEnabled(false)}
      class="rounded-md border border-amber-400/40 bg-amber-400/20 px-3.5 py-1.5 text-[12px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30 disabled:opacity-50"
    >
      Bypass EQ
    </button>
  </div>
</Modal>

<Modal open={importModalOpen} onClose={closeAllModals} labelledBy="import-title" maxWidth="max-w-lg">
  <div class="flex items-start justify-between gap-3">
    <div>
      <h2 id="import-title" class="text-[14.5px] font-semibold tracking-tight text-white">
        Import Parametric EQ
      </h2>
      <p class="mt-0.5 text-[11.5px] text-zinc-400">
        Paste AutoEQ, Oratory1990, squig.link, or Equalizer APO filter lines. Applies immediately.
      </p>
    </div>
    <button
      type="button"
      onclick={closeAllModals}
      aria-label="Close"
      class="flex h-7 w-7 items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100"
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  <textarea
    bind:value={importText}
    rows="9"
    placeholder={"Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\nFilter 2: ON PK Fc 2400 Hz Gain -2.5 dB Q 1.41"}
    class="mono mt-3 w-full resize-none rounded-lg border border-white/[0.1] bg-black/35 p-3 text-[11.5px] leading-relaxed text-zinc-200 placeholder-zinc-500 focus:border-sky-400/50 focus:outline-none"
  ></textarea>

  <div class="mt-4 flex items-center justify-end gap-2">
    <button
      type="button"
      onclick={closeAllModals}
      class="rounded-md border border-white/[0.1] bg-white/[0.05] px-3.5 py-1.5 text-[12px] text-zinc-200 transition-colors hover:bg-white/[0.1]"
    >
      Cancel
    </button>
    <button
      type="button"
      disabled={busy}
      onclick={confirmImportAutoEq}
      class="rounded-md border border-sky-400/40 bg-sky-400/20 px-3.5 py-1.5 text-[12px] font-medium text-sky-100 transition-colors hover:bg-sky-400/30 disabled:opacity-50"
    >
      Import &amp; Apply
    </button>
  </div>
</Modal>

<Modal open={savePresetModalOpen} onClose={closeAllModals} labelledBy="save-preset-title" maxWidth="max-w-md">
  <div class="flex items-start justify-between gap-3">
    <div>
      <h2 id="save-preset-title" class="text-[14.5px] font-semibold tracking-tight text-white">
        Save Preset
      </h2>
      <p class="mt-0.5 text-[11.5px] text-zinc-400">
        Saves a reusable .peace preset into Equalizer APO's config folder.
      </p>
    </div>
    <button
      type="button"
      onclick={closeAllModals}
      aria-label="Close"
      class="flex h-7 w-7 items-center justify-center rounded-md text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100"
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  <input
    type="text"
    bind:value={newPresetName}
    placeholder="e.g. Headphones Deep Bass"
    onkeydown={(e) => e.key === 'Enter' && confirmSavePreset()}
    class="mt-3 w-full rounded-lg border border-white/[0.1] bg-black/35 px-3 py-2 text-[12.5px] text-zinc-100 placeholder-zinc-500 focus:border-sky-400/50 focus:outline-none"
  />

  <div class="mt-4 flex items-center justify-end gap-2">
    <button
      type="button"
      onclick={closeAllModals}
      class="rounded-md border border-white/[0.1] bg-white/[0.05] px-3.5 py-1.5 text-[12px] text-zinc-200 transition-colors hover:bg-white/[0.1]"
    >
      Cancel
    </button>
    <button
      type="button"
      disabled={busy}
      onclick={confirmSavePreset}
      class="rounded-md border border-sky-400/40 bg-sky-400/20 px-3.5 py-1.5 text-[12px] font-medium text-sky-100 transition-colors hover:bg-sky-400/30 disabled:opacity-50"
    >
      Save Preset
    </button>
  </div>
</Modal>
