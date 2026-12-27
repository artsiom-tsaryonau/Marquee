<script lang="ts">
  import type { GamePlace } from '../api/contracts';
  import type { GameEntry } from '../types';
  import { app } from '../state.svelte';
  import { ago, bytes, cleanTitle } from '../format';
  import { byLikeness, computerLabel } from '../computers';
  import { platformOf } from '../api/map';
  let { game }: { game: GameEntry } = $props();

  const computers = $derived(app.shared?.computers ?? []);
  const entry = $derived(app.sharedGame(game));
  const here = $derived(game.source !== 'computer');
  const own = $derived<GamePlace | undefined>(here ? { computer: '', game: game.id } : entry && { computer: entry.copies[0].computer, game: entry.copies[0].game });
  const drive = $derived(here ? app.shared?.drives[game.id] : undefined);
  const linkedHere = $derived(here && !!app.shared?.linked.includes(game.id));
  /** What the owner may say is the same game: always with a copy on another computer. */
  const candidates = $derived.by(() => {
    const there = (app.shared?.games ?? []).filter((g) => !g.local.length && g.id !== entry?.id && platformOf(g.system) === game.platform)
      .map((g) => ({ title: g.title, where: computerLabel(g.copies[0].computer, computers), place: { computer: g.copies[0].computer, game: g.copies[0].game } }));
    const local = here ? [] : app.games.filter((g) => g.source === 'rom' && g.platform === game.platform)
      .map((g) => ({ title: g.title, where: 'This computer', place: { computer: '', game: g.id } }));
    return byLikeness(game.title, [...local, ...there]);
  });
  let chosen = $state(0);
  let busy = $state(false);
  $effect(() => { void game.id; chosen = 0; });

  async function change(action: () => Promise<void>, follow: GamePlace) {
    busy = true;
    await app.changeLinks(action, follow);
    busy = false;
  }
  function link() {
    const other = candidates[chosen]?.place;
    if (own && other) void change(() => app.api.computersLink(own!, other), here ? own : other);
  }
  function unlink(place: GamePlace) { void change(() => app.api.computersUnlink(place), here && own ? own : place); }
  const seen = (seconds: number) => ago(new Date(seconds * 1000).toISOString());
</script>

<section class="where" aria-labelledby="where-it-is">
  <h3 id="where-it-is">Where it is</h3>
  <ul>
    {#if here}
      <li><span class="dot on" aria-hidden="true"></span><div><strong>This computer</strong><span>{game.installer ? 'Not installed, only its installer is here' : game.wanted || game.mediaMissing || game.rootOffline ? 'No files here at the moment' : 'Files are here'}{drive ? ` · ${drive}` : ''}</span></div>
        {#if linkedHere && own}<button class="btn glass small" data-nav disabled={busy} onclick={() => unlink(own!)}>Unlink</button>{/if}</li>
    {/if}
    {#each entry?.copies ?? [] as copy (`${copy.computer}:${copy.game}`)}
      {@const computer = computers.find((c) => c.id === copy.computer)}
      <li><span class="dot" class:on={computer?.online} aria-hidden="true"></span>
        <div><strong>{computerLabel(copy.computer, computers)}</strong>
          <span>{computer?.online ? 'Online' : `Offline · last seen ${seen(computer?.seen_at ?? 0)}`}{copy.drive ? ` · ${copy.drive}${copy.away ? ', not connected' : ''}` : ''}{copy.installer ? ' · Only the installer' : ''}{copy.bytes ? ` · ${bytes(copy.bytes)}` : ''}{cleanTitle(copy.title) !== cleanTitle(game.title) ? ` · “${cleanTitle(copy.title)}”` : ''}</span></div>
        {#if copy.linked && !linkedHere}<button class="btn glass small" data-nav disabled={busy} aria-label={`Unlink the copy on ${computerLabel(copy.computer, computers)}`} onclick={() => unlink({ computer: copy.computer, game: copy.game })}>Unlink</button>{/if}
      </li>
    {/each}
  </ul>
  {#if candidates.length}
    <details><summary data-nav>Same game under another name?</summary>
      <p>Copies are matched by their serial or their content. Link one here when Marquee could not tell.</p>
      <div class="link">
        <select class="ui-select" data-nav aria-label="The same game" bind:value={chosen}>
          {#each candidates as candidate, i}<option value={i}>{cleanTitle(candidate.title)} · {candidate.where}</option>{/each}
        </select>
        <button class="btn glass small" data-nav disabled={busy} onclick={link}>Link</button>
      </div>
    </details>
  {/if}
</section>

<style>
  .where { display: grid; gap: 10px; min-width: 0; margin-bottom: 20px; }
  h3 { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 10px; }
  li { display: flex; align-items: center; gap: 12px; min-width: 0; }
  li > div { display: grid; gap: 2px; min-width: 0; flex: 1; }
  li span, p { color: var(--text-soft); font-size: var(--font-small); line-height: 1.5; overflow-wrap: anywhere; }
  p { margin: 8px 0; }
  .dot { flex: none; width: 9px; height: 9px; border-radius: 50%; border: 2px solid var(--text-dim); box-sizing: border-box; }
  .dot.on { background: #4ac776; border-color: #4ac776; }
  summary { cursor: pointer; font-size: var(--font-small); min-height: 32px; display: flex; align-items: center; }
  .link { display: flex; gap: 8px; flex-wrap: wrap; }
  .link select { min-width: 0; max-width: 100%; flex: 1 1 180px; }
</style>
