<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { PairedDevices } from '../api/contracts';
  import { app } from '../state.svelte';
  import { ago } from '../format';
  let info = $state<PairedDevices | null>(null);
  let busy = $state(false);
  let failure = $state('');
  let known = -1;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let closed = false;

  function show(next: PairedDevices) {
    if (closed) return;
    info = next;
    clearTimeout(timer);
    // While a code is shown, a device can appear at any moment.
    if (next.code) timer = setTimeout(() => void run(() => app.api.devices(), true), 2000);
  }
  async function run(ask: () => Promise<PairedDevices>, quiet = false) {
    if (!quiet) { busy = true; failure = ''; }
    try { show(await ask()); } catch (error) { if (!closed) failure = (error as { message?: string }).message ?? 'Could not change access from other devices.'; }
    if (!quiet) busy = false;
  }
  // The panel for computers has the same switch.
  $effect(() => { void app.computersRevision; void run(() => app.api.devices(), true); });
  onDestroy(() => { closed = true; clearTimeout(timer); if (info?.code) void app.api.devicesCodeCancel(); });
  const seen = (seconds: number) => ago(new Date(seconds * 1000).toISOString());
</script>

<section class="glass-panel" aria-labelledby="other-devices">
  <h2 id="other-devices">TV and phone</h2>
  <div class="item">
    <div><strong>Access from your other devices</strong><span>For the Marquee app on a TV or phone in your home network. Paired devices can browse and play films, music and pictures. They cannot change settings, start games or see your folders.</span></div>
    <label class="pin-choice"><input type="checkbox" data-nav aria-label="Access from your other devices" disabled={busy || !info} checked={info?.on ?? false} onchange={(e) => { const on = e.currentTarget.checked; void run(() => app.api.devicesTurn(on)); }} /> {info?.on ? 'On' : 'Off'}</label>
  </div>
  {#if info?.on}
    {#if info.error}<p class="failure" role="alert">{info.error}</p>{:else}
      <div class="item">
        <div><strong>Add a device</strong><span>Open Marquee on the device and enter this address: <b>{info.address}</b></span></div>
        {#if !info.code}<button class="btn glass small" data-nav disabled={busy} onclick={() => run(() => app.api.devicesCode())}>Show code</button>{/if}
      </div>
      {#if info.code}
        <div class="code" role="status">
          <p>Code <strong>{info.code.slice(0, 3)} {info.code.slice(3)}</strong></p>
          <p class="hint">The device must show <b>{info.check}</b> too. If it shows something else, cancel. The code works once, for three minutes.</p>
          <button class="btn glass small" data-nav disabled={busy} onclick={() => run(() => app.api.devicesCodeCancel())}>Cancel</button>
        </div>
      {/if}
    {/if}
  {/if}
  {#each info?.devices ?? [] as device (device.id)}
    <div class="item"><div><strong>{device.name}</strong><span>Last used {seen(device.seen_at)}</span></div>
      <button class="btn glass small" data-nav aria-label={`Remove ${device.name}`} disabled={busy} onclick={() => run(() => app.api.devicesRemove(device.id))}>Remove</button></div>
  {/each}
  {#if failure}<p class="failure" role="alert">{failure}</p>{/if}
</section>

<style>
  section { border-radius: 18px; padding: 18px 20px; display: grid; gap: 4px; min-width: 0; }
  h2 { margin: 0 0 8px; font-size: var(--font-section-title); color: var(--text); }
  .item { display: flex; justify-content: space-between; align-items: center; gap: 16px; padding: 10px 0; border-bottom: 1px solid var(--line); }
  .item:last-of-type { border-bottom: 0; }
  .item > div { display: grid; gap: 4px; min-width: 0; }
  .item span, .hint { color: var(--text-soft); font-size: var(--font-small); line-height: 1.5; overflow-wrap: anywhere; }
  b { color: var(--text); font-variant-numeric: tabular-nums; }
  .pin-choice { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .code { display: grid; justify-items: start; gap: 8px; padding: 14px 0; }
  .code p { margin: 0; }
  .code strong { font-size: 32px; letter-spacing: .08em; font-variant-numeric: tabular-nums; margin-left: 8px; }
  .failure { color: var(--danger); margin: 8px 0 0; }
  @media (max-width: 620px) { .item { flex-direction: column; align-items: flex-start; } }
</style>
