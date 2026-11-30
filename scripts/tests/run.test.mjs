import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, copyFileSync, rmSync, utimesSync, unlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'marquee-launch-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  for (const dir of ['scripts', 'tools', 'apps/desktop/src', 'crates/core', 'crates/manager', 'crates/media', 'catalog']) mkdirSync(join(root, dir), { recursive: true });
  const script = join(root, 'scripts/run.sh');
  copyFileSync(new URL('../run.sh', import.meta.url), script);
  for (const file of ['Cargo.toml', 'Cargo.lock']) writeFileSync(join(root, file), 'fixture');
  const source = join(root, 'apps/desktop/src/component with spaces.svelte');
  writeFileSync(source, 'fixture');
  const log = join(root, 'calls.jsonl');
  const target = join(root, 'target output');
  const common = `import fs from 'node:fs'; import path from 'node:path'; const record = (value) => fs.appendFileSync(process.env.LAUNCH_TEST_LOG, JSON.stringify(value) + '\\n');`;
  const tool = (name, body) => writeFileSync(join(root, 'tools', name), `#!${process.execPath}\n${common}\n${body}`, { mode: 0o755 });
  tool('cargo', `record({kind:'cargo', args:process.argv.slice(2)});
    if(process.argv[2]==='build'){
      const cli = path.join(process.env.LAUNCH_TEST_TARGET, 'release/marquee');
      fs.mkdirSync(path.dirname(cli), {recursive:true});
      fs.writeFileSync(cli, ${JSON.stringify(`#!${process.execPath}
import fs from 'node:fs';
fs.appendFileSync(process.env.LAUNCH_TEST_LOG, JSON.stringify({kind:'web',args:process.argv.slice(2)}) + '\\n');
`)}, {mode:0o755});
    } else process.stdout.write(JSON.stringify({target_directory: process.env.LAUNCH_TEST_TARGET}));`);
  tool('pnpm', `record({kind:'pnpm', args:process.argv.slice(2)});
    if(process.env.LAUNCH_TEST_FAIL) process.exit(1);
    const binary = path.join(process.env.LAUNCH_TEST_TARGET, 'release/marquee-desktop');
    fs.mkdirSync(path.dirname(binary), {recursive:true});
    fs.writeFileSync(path.join(path.dirname(binary), 'marquee-manager'), 'fixture', {mode:0o755});
    fs.writeFileSync(binary, ${JSON.stringify(`#!${process.execPath}
${common}
record({kind:'run',web:process.env.MARQUEE_WEB ?? null,args:process.argv.slice(2),disable:process.env.WEBKIT_DISABLE_DMABUF_RENDERER ?? null});
`)}, {mode:0o755});`);
  const env = { ...process.env, PATH: `${join(root, 'tools')}:${process.env.PATH}`, LAUNCH_TEST_LOG: log, LAUNCH_TEST_TARGET: target };
  delete env.WEBKIT_DISABLE_DMABUF_RENDERER;
  delete env.MARQUEE_REBUILD;
  delete env.MARQUEE_WEB;
  delete env.NODE_TEST_CONTEXT;
  const run = (mode, args = [], extra = {}) => spawnSync('/bin/bash', [script, mode, ...args], { env: { ...env, ...extra }, encoding: 'utf8' });
  const calls = () => readFileSync(log, 'utf8').trim().split('\n').filter(Boolean).map(JSON.parse);
  return { root, source, target, run, calls };
}

test('desktop builds an optimized embedded app, preserves argv and does not disable acceleration', (t) => {
  const f = fixture(t);
  const result = f.run('desktop', ['a path with spaces']);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(f.calls().find((c) => c.kind === 'pnpm').args, ['tauri', 'build', '--no-bundle']);
  assert.deepEqual(f.calls().at(-1), { kind: 'run', web: null, args: ['a path with spaces'], disable: null });
});

test('an unchanged production binary is reused and both explicitly enables web access', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  const before = f.calls().filter((c) => c.kind === 'pnpm').length;
  assert.equal(f.run('both').status, 0);
  assert.equal(f.calls().filter((c) => c.kind === 'pnpm').length, before);
  assert.equal(f.calls().at(-1).web, '1');
  assert.deepEqual(f.calls().at(-1).args, ['--open-browser']);
});

test('changed or deleted source inputs and explicit rebuilds invalidate the cached executable', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  const future = new Date(Date.now() + 1000);
  utimesSync(f.source, future, future);
  assert.equal(f.run('desktop').status, 0);
  assert.equal(f.calls().filter((c) => c.kind === 'pnpm').length, 2);
  unlinkSync(f.source);
  assert.equal(f.run('desktop').status, 0);
  assert.equal(f.calls().filter((c) => c.kind === 'pnpm').length, 3);
  assert.equal(f.run('desktop', [], { MARQUEE_REBUILD: '1' }).status, 0);
  assert.equal(f.calls().filter((c) => c.kind === 'pnpm').length, 4);
});

test('failed builds never launch a missing or stale binary', (t) => {
  const f = fixture(t);
  assert.notEqual(f.run('desktop', [], { LAUNCH_TEST_FAIL: '1' }).status, 0);
  assert.equal(f.calls().some((c) => c.kind === 'run'), false);
});

test('a missing manager companion rebuilds the standalone production pair', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  const before = f.calls().filter(c => c.kind === 'pnpm').length;
  unlinkSync(join(f.target, 'release/marquee-manager'));
  assert.equal(f.run('desktop').status, 0);
  assert.equal(f.calls().filter(c => c.kind === 'pnpm').length, before + 1);
});

test('manager source changes invalidate the production pair', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  const source = join(f.root, 'crates/manager/service.rs');
  writeFileSync(source, 'changed worker');
  const future = new Date(Date.now() + 1000);
  utimesSync(source, future, future);
  assert.equal(f.run('desktop').status, 0);
  assert.equal(f.calls().filter(c => c.kind === 'pnpm').length, 2);
});

test('the web UI runs from the same release build as the app, and rebuilds with it', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  const builds = () => f.calls().filter(c => c.kind === 'cargo' && c.args[0] === 'build');
  assert.deepEqual(builds()[0].args, ['build', '--release', '--locked', '-p', 'marquee-cli', '-p', 'marquee-manager']);
  const result = f.run('web', ['--no-open']);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(builds().length, 1, 'nothing changed, so nothing is built again');
  assert.deepEqual(f.calls().at(-1), { kind: 'web', args: ['run', 'web', '--no-open'] });
  const future = new Date(Date.now() + 2000);
  utimesSync(f.source, future, future);
  assert.equal(f.run('web').status, 0);
  assert.equal(builds().length, 2);
});

test('a missing command-line program is built again', (t) => {
  const f = fixture(t);
  assert.equal(f.run('desktop').status, 0);
  unlinkSync(join(f.target, 'release/marquee'));
  assert.equal(f.run('web').status, 0);
  assert.equal(f.calls().filter(c => c.kind === 'pnpm').length, 2);
});

test('an older browser backend or manager invalidates a freshly built desktop app', (t) => {
  const f=fixture(t);
  assert.equal(f.run('desktop').status,0);
  const old=new Date('2000-01-01T00:00:00Z');
  for(const [index,name] of ['marquee','marquee-manager'].entries()){
    utimesSync(join(f.target,'release',name),old,old);
    const result=f.run('web',['--no-open']);
    assert.equal(result.status,0,result.stderr);
    assert.equal(f.calls().filter(c=>c.kind==='pnpm').length,index+2);
  }
});

test('the shared build receipt permits an unchanged cached manager without rebuilding forever', (t) => {
  const f=fixture(t);assert.equal(f.run('desktop').status,0);
  const binary=join(f.target,'release/marquee-desktop');const manager=join(f.target,'release/marquee-manager');const cli=join(f.target,'release/marquee');
  const old=new Date('2000-01-01T00:00:00Z');utimesSync(manager,old,old);
  // A successful cargo build may leave an unchanged manager at its old mtime.
  const receipt=spawnSync('stat',['-c','%n|%y|%s',binary,manager,cli],{encoding:'utf8'});
  assert.equal(receipt.status,0);writeFileSync(join(f.target,'release/.marquee-release-stamp'),receipt.stdout);
  assert.equal(f.run('web',['--no-open']).status,0);
  assert.equal(f.calls().filter(c=>c.kind==='pnpm').length,1);
});
