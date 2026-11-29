<script lang="ts">
  import type { Runner } from '../api/contracts';
  import { emulatorChoices } from '../runnerChoices';
  let { runners, defaultId, value, disabled = false, noun = 'Emulator', onchange }: {
    runners: Runner[]; defaultId?: string; value?: string; disabled?: boolean; noun?: string;
    onchange: (value: string | null) => Promise<void>;
  } = $props();
  const choices = $derived(emulatorChoices(runners, defaultId));
  const selected = $derived(value === defaultId ? '' : value ?? '');
</script>

<select class="runner-select" data-nav aria-label={noun} value={selected} {disabled}
  title={`Saved for this game. Each ${noun.toLowerCase()} keeps its own saves and settings.`}
  onchange={event => onchange(event.currentTarget.value || null)}>
  {#each choices as choice (choice.id)}
    <option value={choice.value} disabled={!choice.available}>{choice.label}</option>
  {/each}
  {#if value && !choices.some(r => r.id === value)}<option value={value} disabled>Selected {noun.toLowerCase()} unavailable</option>{/if}
  {#if !choices.length}<option value="" disabled>No compatible {noun.toLowerCase()} installed</option>{/if}
</select>

<style>
  .runner-select { height: var(--button-height,46px); width: 320px; max-width: 100%; min-width: 0; text-overflow: ellipsis; }
  @media(max-width:600px) { .runner-select { flex-basis: 100%; width: 100%; } }
</style>
