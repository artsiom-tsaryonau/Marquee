/** The Add games flow: say what each file or folder is, then add the chosen ones.
 * It lives outside the dialog, so closing the dialog never stops an import. */
import type { AddPlan, LibraryApi } from './api/contracts';
import { fileName, fullPath } from './format';
import { setupKey } from './setup.svelte';

export type AddStatus = 'ready' | 'adding' | 'added' | 'failed';
export interface AddItem { plan: AddPlan; selected: boolean; status: AddStatus; message: string; setupKey?: string }
export interface AddProblem { path: string; error: string }

export const addable = (plan: AddPlan) => !['in_library', 'refused', 'unknown'].includes(plan.route);

const messageOf = (err: unknown, fallback: string) => (err as { message?: string })?.message ?? fallback;

export interface AddHost {
  api(): LibraryApi;
  /** Rescan the library and show the result. Throws when that fails. */
  refresh(): Promise<void>;
  notify(message: string): void;
  /** Set up what an added game still needs; it carries on by itself. */
  setUp(system: string, titleId: string): void;
}

export class AddFlow {
  open = $state(false);
  items = $state<AddItem[]>([]);
  problems = $state<AddProblem[]>([]);
  checking = $state(false);
  adding = $state(false);
  progress = $state('');
  scanError = $state<string | null>(null);
  /** Only ever for the next batch. */
  deleteSources = $state(false);
  private queue: Promise<void> = Promise.resolve();
  private pending = 0;

  constructor(private host: AddHost) {}

  /** Items the next batch would add, in the order listed. */
  get chosen() {
    return this.items.filter((item) => item.selected && addable(item.plan) && item.status !== 'added');
  }

  /** Identify paths. Nothing is changed on disk. */
  check(paths: string[]): Promise<void> {
    this.open = true;
    if (this.adding) {
      this.host.notify('Games are being added. Check more files after that finishes.');
      return Promise.resolve();
    }
    const wanted = [...new Set(paths.map((path) => path.trim()).filter(Boolean))];
    if (!wanted.length) return this.queue;
    this.pending++;
    this.checking = true;
    this.queue = this.queue.then(async () => {
      try {
        for (const path of wanted) await this.identify(path);
      } finally {
        if (--this.pending === 0) { this.checking = false; this.progress = ''; }
      }
    });
    return this.queue;
  }

  private async identify(path: string) {
    this.problems = this.problems.filter((problem) => problem.path !== path);
    if (!fullPath(path) || path.includes('\0') || path.length > 4096) {
      this.problems.push({ path, error: 'Use a full path on the Marquee computer, starting with / or a drive like D:\\.' });
      return;
    }
    this.progress = `Checking ${fileName(path)}…`;
    try {
      const plans = await this.host.api().identifyAdd(path);
      if (!plans.length) this.problems.push({ path, error: 'No games found there.' });
      for (const plan of plans) {
        // An installer is only run when the owner ticks it.
        const item: AddItem = { plan, selected: addable(plan) && !plan.needs_confirmation, status: 'ready', message: '' };
        const at = this.items.findIndex((other) => other.plan.path === plan.path);
        if (at < 0) this.items.push(item); else this.items[at] = item;
      }
    } catch (err) {
      this.problems.push({ path, error: messageOf(err, 'Could not read that path.') });
    }
  }

  toggle(path: string, selected: boolean) {
    const item = this.items.find((other) => other.plan.path === path);
    if (item && !this.adding && addable(item.plan) && item.status !== 'added') item.selected = selected;
  }

  remove(path: string) {
    if (this.adding) return;
    this.items = this.items.filter((item) => item.plan.path !== path);
  }

  clear() {
    if (this.adding || this.checking) return;
    this.items = [];
    this.problems = [];
    this.scanError = null;
    this.deleteSources = false;
  }

  async addSelected() {
    const batch = this.chosen.map((item) => item.plan.path);
    if (this.adding || this.checking || !batch.length) return;
    const deleteSource = this.deleteSources;
    this.adding = true;
    this.scanError = null;
    let rescan = false;
    let added = 0;
    let failed = 0;
    const needed: [string, string][] = [];
    try {
      for (const [index, path] of batch.entries()) {
        const item = this.items.find((other) => other.plan.path === path);
        if (!item) continue;
        this.progress = `Adding ${index + 1} of ${batch.length}`;
        item.status = 'adding';
        item.message = '';
        try {
          const report = await this.host.api().addPath(path, { deleteSource, allowInstall: item.plan.needs_confirmation });
          // The backend looks again: the file may have changed since the check.
          item.plan = report.plan;
          item.message = report.source_removed ? `${report.message} The archive was deleted.` : report.message;
          item.status = report.changed ? 'added' : 'failed';
          if (report.changed) {
            item.selected = false; added++; rescan = true;
            // A disc serial carries its region in brackets.
            const titleId = report.plan.id?.split(' ')[0];
            if (report.plan.system && titleId && report.plan.setup.some((need) => need.automatic)) {
              item.setupKey = setupKey(report.plan.system, titleId);
              needed.push([report.plan.system, titleId]);
            }
          } else failed++;
        } catch (err) {
          item.status = 'failed';
          item.message = messageOf(err, 'Could not add this.');
          failed++;
          // An installer can fail part way, so look at the library anyway.
          rescan ||= item.plan.needs_confirmation;
        }
      }
      if (rescan) await this.rescan();
      for (const [system, titleId] of needed) this.host.setUp(system, titleId);
      this.progress = `Added ${added} of ${batch.length}${failed ? ` · ${failed} need attention` : ''}`;
      this.host.notify(this.progress);
    } finally {
      this.adding = false;
      this.deleteSources = false;
    }
  }

  async rescan() {
    this.progress = 'Scanning the library…';
    this.scanError = null;
    try {
      await this.host.refresh();
    } catch (err) {
      this.scanError = messageOf(err, 'Library refresh failed. Rescan folders to retry.');
    }
  }
}
