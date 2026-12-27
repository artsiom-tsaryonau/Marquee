<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { ComputerLook, FoundComputer, PairedComputers, SharedComputer } from '../api/contracts';
  import { app } from '../state.svelte';
  import { ago } from '../format';
  import { osLabel } from '../computers';
  let info = $state<PairedComputers | null>(null);
  let busy = $state(false);
  let failure = $state('');
  let adding = $state(false);
  let found = $state<FoundComputer[] | null>(null);
  let address = $state('');
  let look = $state<ComputerLook | null>(null);
  let code = $state('');
  let removing = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let closed = false;

  function show(next: PairedComputers) {
    if (closed) return;
    info = next;
    clearTimeout(timer);
    // The code runs out by itself.
    if (next.code) timer = setTimeout(() => void run(async () => show(await app.api.computers()), true), 2000);
  }
  async function run(action: () => Promise<void>, quiet = false) {
    if (!quiet) { busy = true; failure = ''; }
    try { await action(); } catch (error) { if (!closed) failure = (error as { message?: string }).message ?? 'That did not work.'; }
    if (!quiet) busy = false;
  }
  $effect(() => { void app.computersRevision; void run(async () => show(await app.api.computers()), true); });
  onDestroy(() => { closed = true; clearTimeout(timer); if (info?.code) void app.api.computersCodeCancel(); });

  const seen = (seconds: number) => ago(new Date(seconds * 1000).toISOString());
  function line(computer: SharedComputer): string {
    if (computer.ended) return 'The pairing was ended on that computer. Pair again, or remove it here.';
    return [osLabel(computer.os), computer.online ? 'Online' : `Offline, last seen ${seen(computer.seen_at)}`, `${computer.games} ${computer.games === 1 ? 'game' : 'games'}`].filter(Boolean).join(' · ');
  }
  function start() { adding = true; look = null; code = ''; found = null; void search(); }
  function search() { return run(async () => { found = await app.api.computersFind(); }); }
  function choose(at: string) { void run(async () => { look = await app.api.computersLook(at); code = ''; }); }
  function pair(event: SubmitEvent) {
    event.preventDefault();
    const other = look;
    if (other) void run(async () => { show(await app.api.computersPair(other.address, other.fingerprint, code)); adding = false; look = null; address = ''; });
  }
</script>

<section class="glass-panel" aria-labelledby="other-computers">
  <h2 id="other-computers">Your computers</h2>
  <p class="hint">Pair your computers to see all their games in one library. Each keeps its own files; the others also show its games while it is off.</p>
  {#each info?.computers ?? [] as computer (computer.id)}
    {@const others = (info?.computers ?? []).filter((c) => c.id !== computer.id && !c.same_as)}
    <div class="item">
      <div><strong><i class="dot" class:on={computer.online} aria-hidden="true"></i>{computer.name}</strong><span>{line(computer)}</span>
        {#if others.length && !(info?.computers ?? []).some((c) => c.same_as === computer.id)}
          <label class="same">Same computer as <select class="ui-select" data-nav disabled={busy} value={computer.same_as ?? ''} onchange={(e) => { const other = e.currentTarget.value || null; void run(async () => show(await app.api.computersSame(computer.id, other))); }}>
            <option value="">— a separate computer</option>{#each others as other}<option value={other.id}>{other.name}{osLabel(other.os) ? ` · ${osLabel(other.os)}` : ''}</option>{/each}
          </select></label>
        {/if}
      </div>
      {#if removing === computer.id}
        <div class="confirm" role="group" aria-label={`Remove ${computer.name}?`}><span>Its games leave this list. No files are deleted.</span>
          <button class="btn glass small" data-nav disabled={busy} onclick={() => run(async () => { show(await app.api.computersRemove(computer.id)); removing = ''; })}>Remove</button>
          <button class="btn glass small" data-nav onclick={() => (removing = '')}>Keep</button></div>
      {:else}<button class="btn glass small" data-nav aria-label={`Remove ${computer.name}`} disabled={busy} onclick={() => (removing = computer.id)}>Remove</button>{/if}
    </div>
  {/each}
  {#if info && !info.on}
    <div class="item"><div><strong>Access from your other devices is off</strong><span>Computers need it to reach each other. The switch is the same one as for a TV or phone.</span></div>
      <button class="btn glass small" data-nav disabled={busy} onclick={() => run(async () => { await app.api.devicesTurn(true); show(await app.api.computers()); })}>Turn on</button></div>
  {:else if info?.error}<p class="failure" role="alert">{info.error}</p>
  {:else if info}
    <div class="item">
      <div><strong>Add a computer</strong><span>Show a code on one computer and enter it on the other. This one is <b>{info.name}</b> at <b>{info.address}</b></span></div>
      <div class="buttons">
        {#if !info.code}<button class="btn glass small" data-nav disabled={busy} onclick={() => run(async () => show(await app.api.computersCode()))}>Show computer code</button>{/if}
        {#if !adding}<button class="btn glass small" data-nav disabled={busy} onclick={start}>Enter computer code</button>{/if}
      </div>
    </div>
    {#if info.code}
      <div class="step" role="status">
        <p>Code <strong class="digits">{info.code.slice(0, 3)} {info.code.slice(3)}</strong></p>
        <p class="hint">The other computer must show <b>{info.check}</b> too. If it shows something else, cancel. The code works once, for three minutes.</p>
        <button class="btn glass small" data-nav disabled={busy} onclick={() => run(async () => show(await app.api.computersCodeCancel()))}>Cancel</button>
      </div>
    {/if}
    {#if adding}
      <div class="step">
        {#if look}
          <form onsubmit={pair}>
            <p><strong>{look.name}</strong> must show <b>{look.check}</b> next to its code. If it shows something else, stop.</p>
            <label>Code <input data-nav bind:value={code} inputmode="numeric" autocomplete="off" maxlength="7" required aria-label="Code from the other computer" /></label>
            <div class="buttons"><button class="btn primary small" data-nav disabled={busy || code.replace(/\s/g, '').length !== 6}>Pair</button><button type="button" class="btn glass small" data-nav onclick={() => (look = null)}>Back</button></div>
          </form>
        {:else}
          <p class="hint">On the other computer, open Settings → Local sharing → Your computers and choose Show computer code.</p>
          {#if found?.length}<div class="buttons">{#each found as one}<button class="btn glass small" data-nav disabled={busy} onclick={() => choose(one.address)}>{one.name} · {one.address}</button>{/each}</div>
          {:else}<p class="hint" role="status">{busy && !found ? 'Looking for computers…' : 'No other computer answered. Enter the address it shows.'}</p>{/if}
          <form onsubmit={(event) => { event.preventDefault(); choose(address); }}>
            <label>Address <input data-nav bind:value={address} placeholder="192.168.1.20:47830" autocomplete="off" spellcheck="false" /></label>
            <div class="buttons"><button class="btn glass small" data-nav disabled={busy || !address.trim()}>Continue</button><button type="button" class="btn glass small" data-nav disabled={busy} onclick={search}>Search again</button><button type="button" class="btn glass small" data-nav onclick={() => (adding = false)}>Cancel</button></div>
          </form>
        {/if}
      </div>
    {/if}
  {/if}
  {#if failure}<p class="failure" role="alert">{failure}</p>{/if}
</section>

<style>
  section { border-radius: 18px; padding: 18px 20px; display: grid; gap: 4px; min-width: 0; }
  h2 { margin: 0 0 4px; font-size: var(--font-section-title); color: var(--text); }
  .item { display: flex; justify-content: space-between; align-items: center; gap: 16px; padding: 10px 0; border-top: 1px solid var(--line); }
  .item > div { display: grid; gap: 4px; min-width: 0; }
  .item span, .hint, .same { color: var(--text-soft); font-size: var(--font-small); line-height: 1.5; overflow-wrap: anywhere; }
  .hint, form p { margin: 0; }
  h2 + .hint { margin-bottom: 10px; }
  b { color: var(--text); font-variant-numeric: tabular-nums; }
  .same { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .same select { min-width: 0; max-width: 100%; }
  .dot { display: inline-block; width: 9px; height: 9px; margin-right: 8px; border-radius: 50%; border: 2px solid var(--text-dim); box-sizing: border-box; }
  .dot.on { background: #4ac776; border-color: #4ac776; }
  .item > .buttons, .buttons { display: flex; gap: 8px; flex-wrap: wrap; }
  .item > .buttons { flex: none; }
  .item > .confirm { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  .step { display: grid; justify-items: start; gap: 12px; padding: 14px 0; min-width: 0; }
  .step p { margin: 0; }
  .digits { font-size: 32px; letter-spacing: .08em; font-variant-numeric: tabular-nums; margin-left: 8px; }
  form { display: grid; gap: 12px; justify-items: start; }
  label { display: flex; align-items: center; gap: 10px; }
  input { min-height: 40px; padding: 0 12px; border-radius: 10px; border: 1px solid var(--line); background: transparent; color: var(--text); font: inherit; font-variant-numeric: tabular-nums; min-width: 0; }
  .failure { color: var(--danger); margin: 8px 0 0; }
  @media (max-width: 620px) { .item { flex-direction: column; align-items: flex-start; } .item > .confirm { justify-content: flex-start; } }
</style>
