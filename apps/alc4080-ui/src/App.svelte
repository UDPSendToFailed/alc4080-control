<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    Activity,
    AudioLines,
    Cable,
    Check,
    Copy,
    Cpu,
    Headphones,
    Mic,
    Minus,
    RefreshCw,
    SlidersHorizontal,
    Speaker,
    Square,
    Volume2,
    VolumeX,
    X
  } from '@lucide/svelte';
  import EqTab from './lib/EqTab.svelte';
  import Select from './lib/Select.svelte';
  import type { AudioFormat, DeviceSnapshot, EndpointVolume, PinInfo } from './lib/types';

  type Tab = 'overview' | 'endpoints' | 'equalizer' | 'jacks' | 'diagnostics';

  let activeTab = $state<Tab>('overview');
  let snapshot = $state<DeviceSnapshot | null>(null);
  let loading = $state<boolean>(false);
  let invokeError = $state<string | null>(null);
  let selectedPin = $state<PinInfo | null>(null);
  let showRawPins = $state<boolean>(false);
  let copied = $state<boolean>(false);

  const appWindow = getCurrentWindow();

  const colorHexMap: Record<string, string> = {
    Black: '#2f3238',
    Grey: '#7a808a',
    Blue: '#3b82f6',
    Green: '#22c55e',
    Red: '#ef4444',
    Orange: '#f97316',
    Yellow: '#eab308',
    Purple: '#a855f7',
    Pink: '#ec4899',
    White: '#e5e7eb'
  };

  const ampTierLabels = ['Performance', 'Powerful', 'Extreme'] as const;

  function hex(value: number | null | undefined, width = 4): string {
    if (value === null || value === undefined) return '—';
    return '0x' + value.toString(16).toUpperCase().padStart(width, '0');
  }

  function fmtRate(hz: number): string {
    return hz % 1000 === 0 ? `${hz / 1000} kHz` : `${(hz / 1000).toFixed(1)} kHz`;
  }

  function fmtFormat(fmt: AudioFormat | null | undefined): string {
    if (!fmt) return '—';
    const bits = fmt.validBitsPerSample ?? fmt.bitsPerSample;
    return `${fmtRate(fmt.sampleRateHz)} / ${bits}-bit / ${fmt.channels}ch`;
  }

  function fmtFlag(val: number | null | undefined): string {
    if (val === null || val === undefined) return 'Unset';
    return val === 0 ? '0 (Off)' : `${val}`;
  }

  function fmtBalance(balance: number | null | undefined): string {
    if (balance === null || balance === undefined) return '—';
    const pct = Math.round(balance * 100);
    if (Math.abs(pct) < 1) return 'Center';
    return pct < 0 ? `L ${Math.abs(pct)}%` : `R ${pct}%`;
  }

  function impedancePercent(ohms: number): number {
    const clamped = Math.max(22, Math.min(1000, ohms));
    return (Math.log(clamped / 22) / Math.log(1000 / 22)) * 100;
  }

  function isHeadphoneEndpoint(ep: { flow: string; name: string }): boolean {
    const lower = ep.name.toLowerCase();
    return ep.flow === 'Render' && !lower.includes('digital') && !lower.includes('spdif');
  }

  let primaryHeadphone = $derived(
    snapshot?.endpoints.find((ep) => isHeadphoneEndpoint(ep)) ?? null
  );
  let pluggedPins = $derived(snapshot?.pins.filter((p) => p.plugged) ?? []);

  async function refresh() {
    loading = true;
    invokeError = null;
    try {
      const data = await invoke<DeviceSnapshot>('get_device_snapshot');
      snapshot = data;
      if (selectedPin) {
        selectedPin = data.pins.find((p) => p.index === selectedPin?.index) ?? null;
      }
    } catch (err) {
      invokeError = String(err);
    } finally {
      loading = false;
    }
  }

  async function updateVolume(endpointId: string, percent: number) {
    const scalar = Math.min(1, Math.max(0, percent / 100));
    try {
      const updated = await invoke<EndpointVolume>('set_volume', { endpointId, scalar });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.id === endpointId ? { ...ep, volume: updated } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function toggleMute(endpointId: string, currentMuted: boolean) {
    try {
      const updated = await invoke<EndpointVolume>('set_mute', {
        endpointId,
        muted: !currentMuted
      });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.id === endpointId ? { ...ep, volume: updated } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function updateBalance(endpointId: string, percent: number) {
    const balance = Math.min(1, Math.max(-1, percent / 100));
    try {
      const updated = await invoke<EndpointVolume>('set_balance', { endpointId, balance });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.id === endpointId ? { ...ep, volume: updated } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function makeDefault(endpointId: string, flow: string) {
    try {
      await invoke('set_default', { endpointId });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.flow === flow ? { ...ep, isDefault: ep.id === endpointId } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function changeFormat(endpointId: string, sampleRateHz: number, bitsPerSample: number) {
    try {
      await invoke('set_format', { endpointId, sampleRateHz, bitsPerSample });
      await refresh();
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function updateAmpLevel(endpointId: string, tier: number) {
    try {
      await invoke('set_amp_level', { endpointId, tier });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          driver: snapshot.driver
            ? { ...snapshot.driver, hwAmpHpTier: tier }
            : snapshot.driver,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.id === endpointId ? { ...ep, asusAmpLevel: tier } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function toggleLoudness(endpointId: string, currentVal: number | null) {
    const enabled = currentVal !== 1;
    try {
      await invoke('set_loudness', { endpointId, enabled });
      if (snapshot) {
        snapshot = {
          ...snapshot,
          endpoints: snapshot.endpoints.map((ep) =>
            ep.id === endpointId ? { ...ep, loudnessEqEnabled: enabled ? 1 : 0 } : ep
          )
        };
      }
    } catch (err) {
      invokeError = String(err);
    }
  }

  async function copySnapshotJson() {
    if (!snapshot) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(snapshot, null, 2));
      copied = true;
      setTimeout(() => {
        copied = false;
      }, 1500);
    } catch {
      // Clipboard may be restricted in some webview contexts
    }
  }

  $effect(() => {
    refresh();
  });

  $effect(() => {
    let debounceTimer: ReturnType<typeof setTimeout> | null = null;
    let unlisten: (() => void) | null = null;
    listen('audio-state-changed', () => {
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        if (!loading) refresh();
      }, 250);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (debounceTimer) clearTimeout(debounceTimer);
      if (unlisten) unlisten();
    };
  });

  const navItems: { id: Tab; label: string; icon: typeof Cpu }[] = [
    { id: 'overview', label: 'Overview', icon: Cpu },
    { id: 'endpoints', label: 'Endpoints', icon: AudioLines },
    { id: 'equalizer', label: 'Equalizer', icon: SlidersHorizontal },
    { id: 'jacks', label: 'Jacks', icon: Cable },
    { id: 'diagnostics', label: 'Diagnostics', icon: Activity }
  ];
</script>

<div class="flex h-full w-full flex-col overflow-hidden rounded-xl border border-white/[0.1] bg-[#14161a]/72 text-[#e6e8ec] shadow-2xl">
  <!-- Titlebar -->
  <header
    data-tauri-drag-region
    class="flex h-9 shrink-0 items-center justify-between border-b border-white/[0.06] pl-3.5"
  >
    <div data-tauri-drag-region class="flex items-center gap-2">
      <Headphones class="h-3.5 w-3.5 text-zinc-300" />
      <span data-tauri-drag-region class="text-[12px] font-medium tracking-tight text-zinc-200">
        ALC4080 Control
      </span>
    </div>

    <div class="flex h-full items-center">
      <button
        type="button"
        onclick={() => appWindow.minimize()}
        title="Minimize"
        class="flex h-full w-11 items-center justify-center text-zinc-400 transition-colors duration-150 hover:bg-white/[0.08] hover:text-zinc-100"
      >
        <Minus class="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onclick={() => appWindow.toggleMaximize()}
        title="Maximize"
        class="flex h-full w-11 items-center justify-center text-zinc-400 transition-colors duration-150 hover:bg-white/[0.08] hover:text-zinc-100"
      >
        <Square class="h-3 w-3" />
      </button>
      <button
        type="button"
        onclick={() => appWindow.close()}
        title="Close"
        class="flex h-full w-11 items-center justify-center rounded-tr-xl text-zinc-400 transition-colors duration-150 hover:bg-red-500/85 hover:text-white"
      >
        <X class="h-3.5 w-3.5" />
      </button>
    </div>
  </header>

  <div class="flex min-h-0 flex-1">
    <!-- Sidebar -->
    <aside class="flex w-44 shrink-0 flex-col justify-between border-r border-white/[0.06] bg-black/15 p-2">
      <nav class="flex flex-col gap-0.5">
        {#each navItems as item}
          <button
            type="button"
            onclick={() => (activeTab = item.id)}
            class="relative flex items-center gap-2.5 rounded-md px-3 py-2 text-left text-[12.5px] transition-all duration-150 {activeTab === item.id
              ? 'bg-white/[0.08] font-medium text-white'
              : 'text-zinc-400 hover:bg-white/[0.04] hover:text-zinc-200'}"
          >
            {#if activeTab === item.id}
              <span class="absolute left-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-full bg-sky-400 transition-all duration-150"></span>
            {/if}
            <item.icon class="h-4 w-4 shrink-0 transition-colors duration-150 {activeTab === item.id ? 'text-sky-400' : 'text-zinc-500'}" />
            <span>{item.label}</span>
          </button>
        {/each}
      </nav>

      <div class="border-t border-white/[0.06] px-2.5 pt-2.5 pb-1 text-[11px] text-zinc-500">
        <div class="font-medium text-zinc-400">
          {snapshot?.driver ? 'Realtek ALC4080' : 'No device'}
        </div>
        <div class="mono mt-0.5 text-[10.5px]">
          {#if snapshot?.driver?.usbVid && snapshot?.driver?.usbPid}
            {hex(snapshot.driver.usbVid)}:{hex(snapshot.driver.usbPid)}
          {:else}
            —
          {/if}
        </div>
      </div>
    </aside>

    <!-- Content -->
    <main class="min-w-0 flex-1 overflow-y-auto p-5">
      {#if invokeError}
        <div class="rounded-lg border border-red-500/25 bg-red-500/10 p-3.5 text-[12.5px] text-red-200">
          {invokeError}
        </div>
      {:else if !snapshot}
        <div class="flex h-full items-center justify-center text-zinc-400">
          Querying audio device…
        </div>
      {:else if activeTab === 'overview'}
        <div class="animate-tab flex flex-col gap-4">
          <div class="flex items-baseline justify-between gap-4">
            <div>
              <h1 class="text-[16px] font-semibold tracking-tight text-white">Overview</h1>
              <p class="mt-0.5 text-[12px] text-zinc-400">
                Quick status for your onboard Realtek ALC4080 audio hardware and active devices.
              </p>
            </div>
          </div>

          {#if !snapshot.connected && snapshot.error}
            <div class="rounded-lg border border-amber-500/25 bg-amber-500/10 p-3.5 text-[12.5px] text-amber-100">
              {snapshot.error}
            </div>
          {/if}

          {#if snapshot.driver}
            <div class="grid grid-cols-3 gap-3">
              <div class="rounded-lg border border-white/[0.07] bg-white/[0.035] p-3.5">
                <div class="text-[11px] uppercase tracking-wider text-zinc-500">Hardware</div>
                <div class="mt-1.5 text-[15px] font-medium text-white">ALC4080</div>
                <div class="mono mt-1 text-[11px] text-zinc-400">
                  {hex(snapshot.driver.usbVid)}:{hex(snapshot.driver.usbPid)}
                </div>
              </div>

              <div class="rounded-lg border border-white/[0.07] bg-white/[0.035] p-3.5">
                <div class="text-[11px] uppercase tracking-wider text-zinc-500">Driver</div>
                <div class="mono mt-1.5 text-[15px] font-medium text-white">
                  {snapshot.driver.driverVersion ?? snapshot.driver.backend}
                </div>
                <div class="mt-1 text-[11px] text-zinc-400">
                  {snapshot.driver.driverFile ?? snapshot.driver.backend}
                </div>
              </div>

              <div class="rounded-lg border border-white/[0.07] bg-white/[0.035] p-3.5" title="Measured automatically by the Savitech SV3H712 headphone amplifier on plug-in">
                <div class="text-[11px] uppercase tracking-wider text-zinc-500">Headphones</div>
                <div class="mono mt-1.5 text-[15px] font-medium text-white">
                  {#if primaryHeadphone?.impedanceOhms}
                    {primaryHeadphone.impedanceOhms} Ω
                  {:else}
                    —
                  {/if}
                </div>
                <div class="mt-1 text-[11px] text-zinc-400">
                  {#if primaryHeadphone?.eqBypassingRealtek}
                    EQ APO active (preamp mode)
                  {:else if snapshot.driver.hwAmpHpTier !== null && snapshot.driver.hwAmpHpTier <= 2}
                    {ampTierLabels[snapshot.driver.hwAmpHpTier]} amp
                  {:else}
                    Amp tier unavailable
                  {/if}
                </div>
              </div>
            </div>

            <div class="grid grid-cols-2 gap-3">
              <section class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-4">
                <div class="flex items-center justify-between">
                  <h2 class="text-[12.5px] font-medium text-zinc-200">Active Devices</h2>
                  <button
                    type="button"
                    onclick={() => (activeTab = 'endpoints')}
                    class="text-[11px] text-sky-300/90 transition-colors hover:text-sky-200"
                  >
                    Controls →
                  </button>
                </div>
                <div class="mt-3 flex flex-col gap-2">
                  {#if snapshot.endpoints.length === 0}
                    <p class="text-[12px] text-zinc-500">No active endpoints found.</p>
                  {:else}
                    {#each snapshot.endpoints as ep}
                      <button
                        type="button"
                        onclick={() => (activeTab = 'endpoints')}
                        class="flex w-full items-center justify-between gap-3 rounded-md border border-white/[0.05] bg-black/15 px-3 py-2 text-left transition-all duration-150 hover:border-white/[0.12] hover:bg-white/[0.04]"
                      >
                        <div class="flex min-w-0 items-center gap-2.5">
                          <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-white/[0.05] text-zinc-300">
                            {#if ep.flow === 'Capture'}
                              <Mic class="h-3.5 w-3.5" />
                            {:else if isHeadphoneEndpoint(ep)}
                              <Headphones class="h-3.5 w-3.5" />
                            {:else}
                              <Speaker class="h-3.5 w-3.5" />
                            {/if}
                          </div>
                          <div class="min-w-0">
                            <div class="truncate text-[12px] font-medium text-zinc-100">{ep.name}</div>
                            <div class="mono text-[10.5px] text-zinc-400">
                              {ep.flow} · {fmtFormat(ep.deviceFormat)}
                            </div>
                          </div>
                        </div>
                        <div class="mono shrink-0 text-right text-[11px] text-zinc-300">
                          {#if ep.volume}
                            {ep.volume.muted ? 'Muted' : `${Math.round(ep.volume.percent)}%`}
                          {:else}
                            —
                          {/if}
                        </div>
                      </button>
                    {/each}
                  {/if}
                </div>
              </section>

              <section class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-4">
                <div class="flex items-center justify-between">
                  <h2 class="text-[12.5px] font-medium text-zinc-200">
                    Connected Jacks ({pluggedPins.length})
                  </h2>
                  <button
                    type="button"
                    onclick={() => (activeTab = 'jacks')}
                    class="text-[11px] text-sky-300/90 transition-colors hover:text-sky-200"
                  >
                    View all →
                  </button>
                </div>
                <div class="mt-3 flex flex-col gap-2">
                  {#if pluggedPins.length === 0}
                    <p class="text-[12px] text-zinc-500">No physical jacks detected.</p>
                  {:else}
                    {#each pluggedPins as pin}
                      <div class="flex items-center justify-between gap-3 rounded border border-white/[0.05] bg-black/15 px-3 py-2">
                        <div class="flex items-center gap-2.5">
                          <span
                            class="h-2.5 w-2.5 rounded-full border border-white/20"
                            style="background-color: {colorHexMap[pin.color] ?? '#52525b'}"
                          ></span>
                          <div>
                            <div class="text-[12px] font-medium text-zinc-100">{pin.defaultDevice}</div>
                            <div class="text-[10.5px] text-zinc-400">
                              {pin.location} · {pin.connectionType}
                            </div>
                          </div>
                        </div>
                        <span class="text-[11px] text-zinc-400">Connected</span>
                      </div>
                    {/each}
                  {/if}
                </div>
              </section>
            </div>
          {/if}
        </div>

      {:else if activeTab === 'endpoints'}
        <div class="animate-tab flex flex-col gap-4">
          <div>
            <h1 class="text-[16px] font-semibold tracking-tight text-white">Endpoints</h1>
            <p class="mt-0.5 text-[12px] text-zinc-400">
              Volume, stereo balance, amplifier gain, and signal processing controls.
            </p>
          </div>

          <div class="flex flex-col gap-3">
            {#each snapshot.endpoints as ep}
              <section class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-4">
                <div class="flex flex-wrap items-center justify-between gap-3">
                  <div class="flex flex-wrap items-center gap-2.5">
                    <div class="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-white/[0.06] text-zinc-200">
                      {#if ep.flow === 'Capture'}
                        <Mic class="h-3.5 w-3.5" />
                      {:else if isHeadphoneEndpoint(ep)}
                        <Headphones class="h-3.5 w-3.5" />
                      {:else}
                        <Speaker class="h-3.5 w-3.5" />
                      {/if}
                    </div>
                    <h2 class="text-[13.5px] font-medium text-white">{ep.name}</h2>
                    <span class="rounded border border-white/[0.08] bg-white/[0.04] px-1.5 py-0.5 text-[10.5px] text-zinc-300">
                      {ep.flow}
                    </span>
                    {#if ep.isDefault}
                      <span class="whitespace-nowrap rounded border border-emerald-400/30 bg-emerald-400/12 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
                        Default
                      </span>
                    {:else}
                      <button
                        type="button"
                        onclick={() => makeDefault(ep.id, ep.flow)}
                        class="whitespace-nowrap rounded border border-white/[0.08] bg-white/[0.03] px-1.5 py-0.5 text-[10px] text-zinc-400 transition-colors hover:bg-white/[0.09] hover:text-zinc-200"
                      >
                        Set Default
                      </button>
                    {/if}
                  </div>
                    {#if ep.deviceFormat && ep.supportedRatesHz.length > 0}
                    <div class="flex items-center gap-1.5" title="Windows shared-mode output format sent to the ALC4080">
                      <Select
                        value={ep.deviceFormat.sampleRateHz}
                        mono={true}
                        size="sm"
                        className="min-w-[88px]"
                        options={ep.supportedRatesHz.map((rate) => ({ value: rate, label: fmtRate(rate) }))}
                        onchange={(v) =>
                          changeFormat(
                            ep.id,
                            Number(v),
                            ep.deviceFormat!.validBitsPerSample ?? ep.deviceFormat!.bitsPerSample
                          )}
                      />
                      <Select
                        value={ep.deviceFormat.validBitsPerSample ?? ep.deviceFormat.bitsPerSample}
                        mono={true}
                        size="sm"
                        className="min-w-[72px]"
                        options={[
                          { value: 16, label: '16-bit' },
                          { value: 24, label: '24-bit' },
                          { value: 32, label: '32-bit' }
                        ]}
                        onchange={(v) =>
                          changeFormat(
                            ep.id,
                            ep.deviceFormat!.sampleRateHz,
                            Number(v)
                          )}
                      />
                    </div>
                  {:else if ep.deviceFormat}
                    <span class="mono rounded border border-white/[0.08] bg-black/20 px-1.5 py-0.5 text-[10.5px] text-zinc-300">
                      {fmtFormat(ep.deviceFormat)}
                    </span>
                  {/if}
                </div>

                {#if ep.volume}
                  <div class="mt-3 flex flex-col gap-2.5 rounded-md border border-white/[0.06] bg-black/20 px-3 py-2.5">
                    <div class="flex items-center gap-3">
                      <button
                        type="button"
                        onclick={() => toggleMute(ep.id, ep.volume!.muted)}
                        title={ep.volume.muted ? 'Unmute' : 'Mute'}
                        class="flex h-7 w-7 shrink-0 items-center justify-center rounded transition-colors {ep.volume.muted
                          ? 'bg-red-500/20 text-red-300 hover:bg-red-500/30'
                          : 'bg-white/[0.06] text-zinc-200 hover:bg-white/[0.12]'}"
                      >
                        {#if ep.volume.muted}
                          <VolumeX class="h-3.5 w-3.5" />
                        {:else}
                          <Volume2 class="h-3.5 w-3.5" />
                        {/if}
                      </button>
                      <input
                        type="range"
                        min="0"
                        max="100"
                        step="1"
                        value={Math.round(ep.volume.percent)}
                        oninput={(e) =>
                          updateVolume(ep.id, Number((e.currentTarget as HTMLInputElement).value))}
                        class="flex-1 cursor-pointer"
                      />
                      <div class="mono w-32 shrink-0 whitespace-nowrap text-right text-[11px] text-zinc-300">
                        {Math.round(ep.volume.percent)}% · {ep.volume.db.toFixed(1)} dB
                      </div>
                    </div>

                    {#if ep.volume.channelCount >= 2 && ep.volume.balance !== null}
                      <div class="flex items-center gap-3 border-t border-white/[0.05] pt-2">
                        <span class="w-7 shrink-0 text-center text-[10.5px] font-medium text-zinc-400">
                          L/R
                        </span>
                        <div class="relative flex flex-1 items-center">
                          <div class="pointer-events-none absolute left-1/2 h-2.5 w-px -translate-x-1/2 bg-white/25"></div>
                          <input
                            type="range"
                            min="-100"
                            max="100"
                            step="1"
                            value={Math.round((ep.volume.balance ?? 0) * 100)}
                            oninput={(e) =>
                              updateBalance(ep.id, Number((e.currentTarget as HTMLInputElement).value))}
                            class="w-full cursor-pointer"
                          />
                        </div>
                        <button
                          type="button"
                          onclick={() => updateBalance(ep.id, 0)}
                          title="Reset balance to center"
                          class="mono w-32 shrink-0 whitespace-nowrap rounded px-1.5 py-0.5 text-right text-[10.5px] text-zinc-400 transition-colors hover:bg-white/[0.06] hover:text-zinc-200"
                        >
                          {fmtBalance(ep.volume.balance)}
                        </button>
                      </div>
                    {/if}
                  </div>
                {/if}

                {#if isHeadphoneEndpoint(ep)}
                  <div class="mt-3 flex flex-col gap-3 border-t border-white/[0.06] pt-3">
                    {#if ep.impedanceOhms && ep.impedanceOhms > 0}
                      <div title="Measured automatically by the Savitech SV3H712 headphone amplifier when plugged in">
                        <div class="flex items-center justify-between text-[11px]">
                          <span class="text-zinc-400">Detected Impedance</span>
                          <span class="mono text-zinc-200">{ep.impedanceOhms} Ω</span>
                        </div>
                        <div class="relative mt-2 h-1.5 rounded-full bg-white/10">
                          <div
                            class="absolute top-1/2 h-3 w-1 -translate-x-1/2 -translate-y-1/2 rounded-full bg-sky-400 transition-all duration-300 ease-out"
                            style="left: {impedancePercent(ep.impedanceOhms)}%"
                          ></div>
                        </div>
                        <div class="mono mt-1 flex justify-between text-[9.5px] text-zinc-500">
                          <span>22 Ω</span>
                          <span>60 Ω</span>
                          <span>180 Ω</span>
                          <span>420 Ω</span>
                          <span>1000 Ω</span>
                        </div>
                      </div>
                    {/if}

                    <div class="flex flex-wrap items-center justify-between gap-3">
                      <div class="flex flex-col gap-1">
                        <div class="flex items-center gap-2">
                          <span class="text-[11px] text-zinc-400">Amplify Level</span>
                          <div class="inline-flex rounded-md border border-white/[0.08] bg-black/20 p-0.5 {ep.eqBypassingRealtek ? 'opacity-45' : ''}">
                            {#each [0, 1, 2] as tier}
                              <button
                                type="button"
                                disabled={ep.eqBypassingRealtek}
                                onclick={() => updateAmpLevel(ep.id, tier)}
                                title={ep.eqBypassingRealtek
                                  ? 'Bypassed by Equalizer APO (LFX/GFX). Use Equalizer Preamp instead.'
                                  : undefined}
                                class="rounded px-2.5 py-1 text-[11px] transition-colors disabled:cursor-not-allowed {(snapshot.driver?.hwAmpHpTier ?? ep.asusAmpLevel) === tier
                                  ? 'bg-sky-400/20 font-medium text-sky-200'
                                  : 'text-zinc-400 hover:text-zinc-200 disabled:hover:text-zinc-400'}"
                              >
                                {ampTierLabels[tier]}
                              </button>
                            {/each}
                          </div>
                        </div>
                        {#if ep.eqBypassingRealtek}
                          <span class="text-[10.5px] text-amber-200/80">
                            Disabled: Equalizer APO (LFX/GFX) bypassed Realtek's APO chain. Use Equalizer Preamp instead.
                          </span>
                        {/if}
                      </div>

                      <button
                        type="button"
                        onclick={() => toggleLoudness(ep.id, ep.loudnessEqEnabled)}
                        disabled={ep.eqBypassingRealtek}
                        title={ep.eqBypassingRealtek
                          ? 'Bypassed by Equalizer APO (LFX/GFX).'
                          : 'Dynamic-range compression: boosts quiet sounds and softens loud peaks.'}
                        class="rounded-md border px-2.5 py-1 text-[11px] transition-colors disabled:cursor-not-allowed disabled:opacity-45 {ep.loudnessEqEnabled === 1
                          ? 'border-sky-400/35 bg-sky-400/15 text-sky-200'
                          : 'border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-200'}"
                      >
                        Loudness EQ: {ep.loudnessEqEnabled === 1 ? 'On' : 'Off'}
                      </button>
                    </div>
                  </div>
                {/if}
              </section>
            {/each}
          </div>
        </div>

      {:else if activeTab === 'equalizer'}
        <div class="animate-tab">
          <EqTab endpointIds={snapshot.endpoints.map((ep) => ep.id)} />
        </div>

      {:else if activeTab === 'jacks'}
        <div class="animate-tab flex flex-col gap-4">
          <div class="flex items-center justify-between gap-4">
            <div>
              <h1 class="text-[16px] font-semibold tracking-tight text-white">Jacks</h1>
              <p class="mt-0.5 text-[12px] text-zinc-400">
                Shows which physical connectors currently have a cable plugged in.
              </p>
            </div>
            <button
              type="button"
              onclick={() => (showRawPins = !showRawPins)}
              class="rounded-md border px-2.5 py-1 text-[11px] transition-colors {showRawPins
                ? 'border-sky-400/35 bg-sky-400/15 text-sky-200'
                : 'border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-200'}"
            >
              {showRawPins ? 'Hide raw data' : 'Show raw data'}
            </button>
          </div>

          <div class="overflow-hidden rounded-lg border border-white/[0.07] bg-white/[0.025]">
            <table class="w-full border-collapse text-left text-[12px]">
              <thead class="border-b border-white/[0.07] bg-white/[0.03] text-[11px] uppercase tracking-wider text-zinc-400">
                <tr>
                  {#if showRawPins}
                    <th class="px-3 py-2 font-medium">NID</th>
                  {/if}
                  <th class="px-3 py-2 font-medium">Location</th>
                  <th class="px-3 py-2 font-medium">Device</th>
                  <th class="px-3 py-2 font-medium">Connector</th>
                  <th class="px-3 py-2 font-medium">Color</th>
                  <th class="px-3 py-2 font-medium">State</th>
                  {#if showRawPins}
                    <th class="px-3 py-2 font-medium">Assoc</th>
                    <th class="px-3 py-2 font-medium">Effective Cfg</th>
                    <th class="px-3 py-2 font-medium">Status</th>
                  {/if}
                </tr>
              </thead>
              <tbody class="divide-y divide-white/[0.05]">
                {#each snapshot.pins as pin}
                  <tr
                    onclick={() => {
                      if (showRawPins) {
                        selectedPin = selectedPin?.index === pin.index ? null : pin;
                      }
                    }}
                    class="transition-colors {showRawPins ? 'cursor-pointer' : ''} {selectedPin?.index === pin.index && showRawPins
                      ? 'bg-sky-500/12'
                      : 'hover:bg-white/[0.04]'}"
                  >
                    {#if showRawPins}
                      <td class="mono px-3 py-2 text-zinc-200">{hex(pin.nid, 2)}</td>
                    {/if}
                    <td class="px-3 py-2 text-zinc-200">{pin.location}</td>
                    <td class="px-3 py-2 font-medium text-white">{pin.defaultDevice}</td>
                    <td class="px-3 py-2 text-zinc-300">{pin.connectionType}</td>
                    <td class="px-3 py-2">
                      <span class="inline-flex items-center gap-1.5 text-zinc-300">
                        <span
                          class="h-2.5 w-2.5 rounded-full border border-white/20"
                          style="background-color: {colorHexMap[pin.color] ?? '#52525b'}"
                        ></span>
                        {pin.color}
                      </span>
                    </td>
                    <td class="px-3 py-2">
                      <span
                        class="text-[11.5px] {pin.plugged ? 'text-zinc-200' : 'text-zinc-500'}"
                      >
                        {pin.plugged ? 'Plugged' : 'Open'}
                      </span>
                    </td>
                    {#if showRawPins}
                      <td class="mono px-3 py-2 text-zinc-400">{pin.association}:{pin.sequence}</td>
                      <td class="mono px-3 py-2">
                        <span class={pin.cfgModified ? 'text-sky-300' : 'text-zinc-300'}>
                          {hex(pin.effectiveCfg, 8)}
                        </span>
                      </td>
                      <td class="mono px-3 py-2 text-zinc-400">{hex(pin.statusFlags, 8)}</td>
                    {/if}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>

          {#if showRawPins && selectedPin}
            <section class="rounded-lg border border-white/[0.07] bg-black/25 p-3.5">
              <div class="flex items-center justify-between text-[12px]">
                <span class="font-medium text-zinc-100">
                  Pin {selectedPin.index} ({hex(selectedPin.nid, 2)}) — {selectedPin.location} {selectedPin.defaultDevice}
                </span>
                <span class="mono text-[11px] text-zinc-400">
                  Default: {hex(selectedPin.cfg, 8)} · Caps: {hex(selectedPin.caps, 8)}
                </span>
              </div>
              <pre class="mono mt-2 overflow-x-auto whitespace-pre-wrap break-all text-[11px] leading-relaxed text-zinc-300">{selectedPin.rawStatusHex || '(empty)'}</pre>
            </section>
          {/if}
        </div>

      {:else if activeTab === 'diagnostics'}
        <div class="animate-tab flex flex-col gap-4">
          <div class="flex items-center justify-between">
            <div>
              <h1 class="text-[16px] font-semibold tracking-tight text-white">Diagnostics</h1>
              <p class="mt-0.5 text-[12px] text-zinc-400">
                Low-level driver state, KSPROPERTY readbacks, and hardware stream limits.
              </p>
            </div>
            <div class="flex items-center gap-1.5">
              <button
                type="button"
                onclick={refresh}
                disabled={loading}
                title="Re-read device and driver state"
                class="inline-flex items-center gap-1.5 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-zinc-200 transition-colors hover:bg-white/[0.1] disabled:opacity-45"
              >
                <RefreshCw class="h-3.5 w-3.5 {loading ? 'animate-spin' : ''}" />
                Refresh
              </button>
              <button
                type="button"
                onclick={copySnapshotJson}
                class="inline-flex items-center gap-1.5 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-zinc-200 transition-colors hover:bg-white/[0.1]"
              >
                {#if copied}
                  <Check class="h-3.5 w-3.5 text-emerald-400" />
                  Copied JSON
                {:else}
                  <Copy class="h-3.5 w-3.5" />
                  Copy JSON
                {/if}
              </button>
            </div>
          </div>

          {#if snapshot.driver}
            <section class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-4">
              <h2 class="text-[12.5px] font-medium text-zinc-200">Interface &amp; Driver Properties</h2>
              <dl class="mt-3 flex flex-col gap-2 text-[12px]">
                <div class="flex flex-col gap-0.5">
                  <dt class="text-[11px] text-zinc-500">Device Path</dt>
                  <dd class="mono break-all text-[11px] text-zinc-300">{snapshot.driver.devicePath}</dd>
                </div>
                <div class="flex justify-between gap-4 border-t border-white/[0.05] pt-2">
                  <dt class="text-zinc-400">Interface / Firmware Rev</dt>
                  <dd class="mono text-zinc-200">
                    {snapshot.driver.interfaceName} · {hex(snapshot.driver.bcdDevice)} · HDA bridge {snapshot.driver.hdaBridgeAvailable ? 'on' : 'off'}
                  </dd>
                </div>
                <div class="flex justify-between gap-4">
                  <dt class="text-zinc-400">Driver INF / Date</dt>
                  <dd class="mono text-zinc-200">
                    {snapshot.driver.infPath ?? '—'} · {snapshot.driver.driverDate ?? '—'}
                  </dd>
                </div>
                <div class="flex justify-between gap-4" title="SmartAmp flag (0x16), hardware amp gain tier (0x49), and ESS Sabre filter register (0x4E, unused on SV3H712 boards)">
                  <dt class="text-zinc-400">Driver Hardware Knobs (eca1)</dt>
                  <dd class="mono text-zinc-200">
                    0x16={hex(snapshot.driver.eca1Prop16, 8)} · amp_hp={snapshot.driver.hwAmpHpTier ?? '—'} low={snapshot.driver.hwAmpLineTier ?? '—'} · ess={snapshot.driver.essFilterMode ?? '—'} (N/A on SV3H712)
                  </dd>
                </div>
                <div class="flex justify-between gap-4" title="Driver capability flags and headset-detection completion status">
                  <dt class="text-zinc-400">6128[0x13] / Headset Detect Done</dt>
                  <dd class="mono text-zinc-200">
                    {hex(snapshot.driver.prop13, 8)} · {snapshot.driver.headsetDetectComplete ?? '—'}
                  </dd>
                </div>
                <div class="flex justify-between gap-4">
                  <dt class="text-zinc-400">6128[0x51] Speaker Balance</dt>
                  <dd class="mono text-zinc-200">
                    {#if snapshot.driver.speakerBalanceDb}
                      L {snapshot.driver.speakerBalanceDb[0].toFixed(2)} dB · R {snapshot.driver.speakerBalanceDb[1].toFixed(2)} dB
                    {:else}
                      —
                    {/if}
                  </dd>
                </div>
                <div class="flex justify-between gap-4">
                  <dt class="text-zinc-400">6128[0x55] UAJ Widgets</dt>
                  <dd class="mono text-zinc-200">
                    {#if snapshot.driver.uajWidgets}
                      [{snapshot.driver.uajWidgets.map((w) => hex(w, 2)).join(', ')}]
                    {:else}
                      —
                    {/if}
                  </dd>
                </div>
                <div class="flex justify-between gap-4">
                  <dt class="text-zinc-400">Registry Flags (AMP / DisFPJD / NoSmartAmp)</dt>
                  <dd class="mono text-zinc-200">
                    {fmtFlag(snapshot.driver.ampLevelReg)} · {fmtFlag(snapshot.driver.disFpjdReg)} · {fmtFlag(snapshot.driver.disableSmartAmpReg)}
                  </dd>
                </div>
                <div class="flex justify-between gap-4">
                  <dt class="text-zinc-400">IOCTL 0x00220C1C</dt>
                  <dd class="mono text-zinc-200">{hex(snapshot.driver.ioctl220c1c, 8)}</dd>
                </div>
                <div class="flex flex-col gap-0.5">
                  <dt class="text-zinc-400">IOCTL 0x00220C04 (28 B)</dt>
                  <dd class="mono break-all text-[11px] text-zinc-300">{snapshot.driver.ioctl220c04Hex ?? '—'}</dd>
                </div>
                <div class="flex flex-col gap-0.5">
                  <dt class="text-zinc-400">6128[0x4C] ({snapshot.driver.prop4cLen ?? 0} B)</dt>
                  <dd class="mono break-all text-[11px] text-zinc-300">
                    {snapshot.driver.prop4cPreview ?? '—'}{#if (snapshot.driver.prop4cLen ?? 0) > 24} …{/if}
                  </dd>
                </div>
              </dl>
            </section>

            <section class="rounded-lg border border-white/[0.07] bg-white/[0.03] p-4">
              <h2 class="text-[12.5px] font-medium text-zinc-200">
                6128[0x19] Non-zero DWORDs ({snapshot.driver.prop19Nonzero.length})
              </h2>
              <div class="mt-3 grid grid-cols-3 gap-2">
                {#each snapshot.driver.prop19Nonzero as [offset, value]}
                  <div class="mono flex items-center justify-between rounded border border-white/[0.05] bg-black/20 px-2.5 py-1.5 text-[11px]">
                    <span class="text-zinc-500">{offset}</span>
                    <span class="text-zinc-200">{value}</span>
                  </div>
                {/each}
              </div>
            </section>
          {/if}

          <section>
            <div class="mb-2">
              <h2 class="text-[12.5px] font-medium text-zinc-200">
                Hardware UAC2 Stream Limits (0B05:1A52)
              </h2>
              <p class="mt-0.5 text-[11px] text-zinc-500">
                Native sample rates and dB volume steps reported directly by the ALC4080 USB descriptors.
              </p>
            </div>
            <div class="overflow-hidden rounded-lg border border-white/[0.07] bg-white/[0.025]">
              <table class="w-full border-collapse text-left text-[11.5px]">
                <thead class="border-b border-white/[0.07] bg-white/[0.03] text-[10.5px] uppercase tracking-wider text-zinc-400">
                  <tr>
                    <th class="px-3 py-2 font-medium">Stream</th>
                    <th class="px-3 py-2 font-medium">Dir</th>
                    <th class="px-3 py-2 font-medium">Ch</th>
                    <th class="px-3 py-2 font-medium">CLK / FU</th>
                    <th class="px-3 py-2 font-medium">dB Range</th>
                    <th class="px-3 py-2 font-medium">Sample Rates</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-white/[0.05]">
                  {#each snapshot.uac2Specs as spec}
                    <tr class="hover:bg-white/[0.03]">
                      <td class="px-3 py-2 font-medium text-white">{spec.name}</td>
                      <td class="px-3 py-2 text-zinc-400">{spec.direction}</td>
                      <td class="mono px-3 py-2 text-zinc-300">{spec.channels}</td>
                      <td class="mono px-3 py-2 text-zinc-400">
                        {hex(spec.clockId, 2)} / {hex(spec.featureUnitId, 2)}
                      </td>
                      <td class="mono px-3 py-2 text-zinc-300">
                        {#if spec.dbMin !== null && spec.dbMax !== null}
                          {spec.dbMin.toFixed(2)}..{spec.dbMax.toFixed(2)} ({spec.dbStep} dB)
                        {:else}
                          Mute only
                        {/if}
                      </td>
                      <td class="mono px-3 py-2 text-zinc-400">
                        {spec.sampleRatesHz.map(fmtRate).join(', ')}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </section>

          <section class="rounded-lg border border-white/[0.06] bg-white/[0.02] p-3.5 text-[11.5px] text-zinc-400">
            <ul class="flex flex-col gap-1">
              {#each snapshot.notes as note}
                <li>• {note}</li>
              {/each}
            </ul>
          </section>
        </div>
      {/if}
    </main>
  </div>
</div>
