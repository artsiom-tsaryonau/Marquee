<script lang="ts">
  import { pollWhileActive } from '../activity';
  import { onMount } from 'svelte';
  import { app } from '../state.svelte';
  import { StreamingControls, probeSummary, runtimeSummary } from '../streaming.svelte';
  import type { RuntimeStatus } from '../api/contracts';
  import { streamingOverview } from '../streamingOverview';
  import { asError } from '../api/core';
  import { music } from '../music.svelte';
  const controls = new StreamingControls(app.api);
  const snapshot = $derived(controls.state);
  const occupied = $derived(controls.busy || !!snapshot?.operation || !!snapshot?.viewer.running);
  let folder = $state('');
  let socket = $state('');
  let pin = $state('');
  let client = $state('');
  let runtime = $state<RuntimeStatus | null>(null);
  const overview=$derived(snapshot?streamingOverview(snapshot,runtime):null);
  let runtimeError = $state('');
  let rollback = $state(false);
  let refreshing=$state(false);let stopped=false;
  async function refreshAll(){
    if(refreshing||stopped)return;refreshing=true;
    try{await controls.refresh();try{const next=await app.api.streamingRuntimeStatus();if(!stopped){runtime=next;runtimeError='';}}catch(err){if(!stopped)runtimeError=asError(err).message;}}
    finally{refreshing=false;}
  }
  async function runtimeAction(action:()=>Promise<unknown>){await controls.act(action);await refreshAll();}
  async function nextStep(){
    if(!overview)return;
    if(overview.action==='install-viewer')await controls.act(()=>app.api.streamingInstallViewer());
    else if(overview.action==='build-runtime')await runtimeAction(()=>app.api.streamingRuntimeBuild());
    else if(overview.action==='library')app.go('library');
    else if(overview.action==='refresh')await refreshAll();
    else if(overview.action==='runtime-diagnostics'){const details=document.getElementById('runtime-diagnostics');if(details instanceof HTMLDetailsElement){details.open=true;details.scrollIntoView({block:'start'});details.querySelector<HTMLElement>('summary')?.focus();}}
    else if(overview.action){const target=document.getElementById(`${overview.action}-heading`);target?.scrollIntoView({block:'start',behavior:app.motionReduced?'auto':'smooth'});target?.focus({preventScroll:true});}
  }
  onMount(() => {
    const stopPolling = pollWhileActive(async () => {
      await refreshAll();
      if (!stopped && !folder && controls.state) {
        folder = controls.state.connection.data_dir;
        socket = controls.state.connection.socket;
      }
    }, () => 3000);
    return ()=>{stopped=true;stopPolling();controls.dispose();};
  });
  function submitPin(event: SubmitEvent) {
    event.preventDefault();
    const value = pin; pin = '';
    void controls.act(() => app.api.streamingPair(client, value));
  }
</script>

<div class="streaming">
  {#if app.linuxOnly}<header><div><h1>Streaming</h1><p>Marquee streams games on Linux only for now.</p></div></header>
  {:else}
  <header><div><h1>Streaming</h1><p>Play games from your local host in a separate viewer.</p></div><button class="btn glass" data-nav disabled={controls.busy||refreshing} onclick={refreshAll}>Refresh</button></header>
  {#if controls.refreshError}<p class="error" role="alert">{controls.refreshError}</p>{/if}
  {#if controls.error}<p class="error" role="alert">{controls.error}</p>{/if}
  {#if !snapshot}<p aria-live="polite">{controls.refreshError ? 'Streaming status unavailable. Try Refresh.' : 'Checking streaming…'}</p>
  {:else}
    {#if overview}<section class="glass-panel panel overview" aria-label="Streaming readiness">
      <span class="eyebrow">STREAMING STATUS</span><h2 aria-live="polite">{overview.title}</h2><p>{overview.text}</p>
      {#if runtimeError}<p class="error" role="alert">{runtimeError}</p>{/if}
      {#if runtime?.error}<p class="error" role="alert">{runtime.error.message}</p>{/if}
      <div class="actions">{#if overview.action}<button class="btn primary" data-nav disabled={controls.busy||refreshing} onclick={nextStep}>{overview.label}</button>{/if}
      {#if runtime?.building}<button class="btn glass" data-nav disabled={controls.busy} onclick={()=>runtimeAction(()=>app.api.streamingRuntimeCancel())}>Cancel {runtime.job==='probe'?'check':'preparation'}</button>{/if}</div>
    </section>{/if}
    <section class="glass-panel panel">
      <h2 tabindex="-1" id="library-streams-heading">Headless library games</h2>
      <p>Choose Stream beside Play. The game runs on a private screen with the same settings and saves as Play. Closing the viewer keeps it running.</p>
      {#if snapshot.headless?.busy}<p role="status">Preparing the headless host…</p>{/if}
      {#if snapshot.headless?.reason}<p class="hint">{snapshot.headless.reason}</p>{/if}
      {#if snapshot.headless?.error}<p class="error" role="alert">{snapshot.headless.error.message}</p>{/if}
      {#if snapshot.headless?.host_error}<p class="error" role="alert">{snapshot.headless.host_error}</p>{/if}
      {#if snapshot.headless?.host_running}
        <p>{snapshot.headless.game_running ? 'A library game is running on the private display.' : 'The owned headless host is idle.'}</p>
        <button class="btn glass" data-nav disabled={controls.busy || snapshot.headless.busy} onclick={() => controls.confirm('headless','host')}>{controls.confirmation === 'headless:host' ? 'Confirm stop host and game' : 'Stop headless host'}</button>
        {#if controls.confirmation === 'headless:host'}<button class="btn glass" data-nav onclick={() => controls.confirmation=''}>Cancel</button>{/if}
      {/if}
    </section>
    <section class="glass-panel panel">
      <h2>{snapshot.host ? 'Local host connected' : 'Local host offline'}</h2>
      <p>{snapshot.host ? 'Choose a game offered by this host. A connected host does not confirm playback.' : 'Start your configured Wolf host, then refresh. Supported library games can start the owned headless host from their Stream button. Initial runtime installation and pairing are required.'}</p>
      {#if snapshot.host_error}<p class="hint">{snapshot.host_error.message}</p>{/if}
      <details><summary data-nav>Advanced connection</summary>
        <form onsubmit={(e) => { e.preventDefault(); void controls.act(() => app.api.streamingSaveConnection({ data_dir: folder.trim(), socket: socket.trim() })); }}>
          <label>Streaming data folder<input data-nav bind:value={folder} disabled={occupied} onchange={() => { socket = `${folder.replace(/\/$/, '')}/streaming/wolf/state/runtime/wolf.sock`; }} /></label>
          <label>Wolf local API socket<input data-nav bind:value={socket} disabled={occupied} /></label>
          <p class="hint">Use the folder containing your host identity and isolated viewer preferences. Close the viewer before changing this connection.</p>
          <button class="btn glass" data-nav disabled={occupied || !folder || !socket}>Save connection</button>
        </form>
      </details>
    </section>
    <div class="columns">
      <section class="glass-panel panel">
        <h2 tabindex="-1" id="streaming-viewer-heading">Viewer</h2>
        <p aria-live="polite">{snapshot.operation === 'install' ? 'Installing reference viewer…' : snapshot.viewer.running ? (snapshot.viewer.app_id === 'pairing' ? 'Pairing window open' : 'Viewer open') : snapshot.operation ? 'Opening viewer…' : 'Viewer closed'}</p>
        <p class="hint">The Moonlight reference viewer opens on the computer running Marquee. Closing it leaves the host game running.</p>
        {#if snapshot.viewer_error}<p class="error">{snapshot.viewer_error.message}</p>{/if}
        {#if snapshot.receiver_error}<p class="error">{snapshot.receiver_error.message}</p>{/if}
        {#if snapshot.last_error}<p class="error" role="status">{snapshot.last_error.message}</p>{/if}
        <div class="actions">
          {#if !snapshot.receiver_installed}<button class="btn primary" data-nav disabled={occupied} onclick={() => controls.act(() => app.api.streamingInstallViewer())}>Install reference viewer</button>
          {:else}<button class="btn glass" data-nav disabled={occupied || !snapshot.host} onclick={() => controls.act(() => app.api.streamingPairViewer())}>Pair this viewer</button>{/if}
          <button class="btn glass" data-nav disabled={controls.busy || !snapshot.viewer.running} onclick={() => controls.act(() => app.api.streamingDisconnectViewer())}>Close viewer</button>
        </div>
        <p class="hint">Alt+Tab switches windows. Ctrl+Alt+Shift+Z releases the mouse. Ctrl+Alt+Shift+Q disconnects.</p>
      </section>
      <section class="glass-panel panel">
        <h2 tabindex="-1" id="pair-device-heading">Pair a device</h2>
        <p class="hint">Open pairing in Moonlight, then enter its four-digit PIN here. For this computer, use “Pair this viewer.” Close the pairing window before opening a game.</p>
        {#if snapshot.pending.length}
          <form onsubmit={submitPin}>
            <label>Waiting device<select data-nav bind:value={client}><option value="">Choose device</option>{#each snapshot.pending as pending}<option value={pending.client_ip}>{pending.client_ip}</option>{/each}</select></label>
            <label>Pairing PIN<input data-nav bind:value={pin} inputmode="numeric" pattern="[0-9]{4}" maxlength="4" autocomplete="off" required /></label>
            <button class="btn primary" data-nav disabled={controls.busy || !client || !/^\d{4}$/.test(pin)}>Pair device</button>
          </form>
        {:else}<p>No devices waiting to pair.</p>{/if}
      </section>
    </div>
    <section>
      <h2 tabindex="-1" id="host-games-heading">Games offered by host</h2>
      <div class="games">{#each snapshot.host?.apps ?? [] as game (game.id)}
        <article class="glass-panel panel"><h3>{game.title}</h3><button class="btn primary" data-nav disabled={occupied || !snapshot.receiver_installed} onclick={() => { music.pauseForGame(); void controls.act(() => app.api.streamingOpenViewer(game.id)); }}>Open viewer</button></article>
      {:else}<p class="hint">{snapshot.host ? 'No games are configured on this host.' : 'Connect a local host to see its games.'}</p>{/each}</div>
      <p class="hint">One game runs at a time on Marquee's own host. Apps of other hosts stay available. Not every emulator is set up for a controller yet.</p>
    </section>
    <section class="glass-panel panel"><h2 tabindex="-1" id="host-sessions-heading">Host sessions</h2><p class="hint">End game stops its host session and may lose unsaved progress. Use Close viewer to disconnect instead.</p>
      {#each snapshot.host?.sessions ?? [] as session (session.session_id)}
        <div class="row"><div><strong>{snapshot.host?.apps.find(a => a.id === session.app_id)?.title ?? 'Host session'}</strong><p class="hint">{session.client_ip} · Requested {session.video_width} × {session.video_height} at {session.video_refresh_rate} FPS</p></div><div class="actions"><button class="btn glass" data-nav disabled={controls.busy} onclick={() => controls.confirm('end', session.session_id)}>{controls.confirmation === `end:${session.session_id}` ? 'Unsaved progress is lost. End it?' : 'End game'}</button>{#if controls.confirmation === `end:${session.session_id}`}<button class="btn glass" data-nav onclick={() => controls.confirmation = ''}>Cancel</button>{/if}</div></div>
      {:else}<p>No active host sessions reported.</p>{/each}
    </section>
    <section class="glass-panel panel"><h2>Paired devices</h2><p class="hint">Revoking a device removes permission to connect. It will need to pair again.</p>
      {#each snapshot.host?.clients ?? [] as device (device.client_id)}
        <div class="row"><span class="device">Device {device.client_id}</span><div class="actions"><button class="btn glass" data-nav disabled={controls.busy} onclick={() => controls.confirm('revoke', device.client_id)}>{controls.confirmation === `revoke:${device.client_id}` ? 'Confirm revoke' : 'Revoke'}</button>{#if controls.confirmation === `revoke:${device.client_id}`}<button class="btn glass" data-nav onclick={() => controls.confirmation = ''}>Cancel</button>{/if}</div></div>
      {:else}<p>No paired devices reported.</p>{/each}
    </section>
    <details class="advanced-runtime glass-panel" id="runtime-diagnostics"><summary data-nav>Runtime and advanced diagnostics · {runtimeSummary(runtime)}</summary>
    <section class="glass-panel panel">
      <h2>Host runtime</h2>
      <p aria-live="polite">{runtimeSummary(runtime)}</p>
      {#if probeSummary(runtime?.probe)}<p class="hint">{probeSummary(runtime?.probe)}</p>{/if}
      {#if runtime?.log}<p class="hint">{runtime.log}</p>{/if}
      <div class="actions">
        <button class="btn glass" data-nav disabled={!!runtime?.building || controls.busy} onclick={() => runtimeAction(() => app.api.streamingRuntimeBuild())}>Build runtime</button>
        <button class="btn glass" data-nav disabled={!runtime?.receipt || !!runtime.building || controls.busy} onclick={() => runtimeAction(() => app.api.streamingRuntimeProbe(false))}>Probe</button>
        <button class="btn glass" data-nav disabled={!runtime?.receipt || !!runtime.building || controls.busy} onclick={() => runtimeAction(() => app.api.streamingRuntimeProbe(true))}>Probe NVIDIA</button>
        <button class="btn glass" data-nav disabled={!runtime?.previous || !!runtime.building || controls.busy} onclick={() => { if (!rollback) { rollback = true; return; } rollback = false; void runtimeAction(() => app.api.streamingRuntimeRollback()); }}>{rollback ? 'Confirm rollback' : 'Roll back'}</button>
      </div>
      <p class="hint">This builds the reviewed Wolf image used by library streaming. It does not start a host. Use Stream on a supported game for that.</p>
    </section>
    </details>
  {/if}
  {/if}
</div>

<style>
  .streaming { max-width: 1120px; margin: 0 auto; padding: var(--page-spacing) var(--gutter) 64px; display: grid; gap: 22px; }
  header, .row { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  h1 { margin: 0 0 8px; font-size: var(--font-page-title); } h2 { font-size: 18px; margin: 0 0 12px; } h3 { margin: 0 0 18px; }
  p { line-height: 1.6; margin: 8px 0 14px; } header p, .hint { color: var(--text-dim); font-size: 13px; }
  .overview .eyebrow { font-size:var(--font-caption);color:var(--text-dim);letter-spacing:.06em; }
  .overview h2 { margin:8px 0 12px; font-size:22px; }
  .advanced-runtime { border-radius:16px;padding:8px 22px; }
  .advanced-runtime>summary { font-weight:650; }
  .advanced-runtime .panel { padding:16px 0; border:0; background:transparent; box-shadow:none; }
  h2[id] { scroll-margin-top:80px; }
  h2[id]:focus { outline:none; }
  .panel { padding: 22px; border-radius: 16px; } .columns { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 18px; }
  .games { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 16px; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; } .error { color: var(--bad); overflow-wrap: anywhere; }
  summary { cursor: pointer; padding: 12px 0; } form { display: grid; gap: 14px; } label { display: grid; gap: 8px; font-size: 13px; }
  input, select { width: 100%; padding: 10px; background: var(--field); color: inherit; border: 1px solid var(--line); border-radius: 8px; box-sizing: border-box; }
  .row { padding: 12px 0; border-top: 1px solid var(--line); } .device { overflow-wrap: anywhere; min-width: 0; }
  @media (max-width: 760px) { .streaming { padding: 20px 16px; } .columns { grid-template-columns: 1fr; } .row { flex-wrap: wrap; } }
</style>
