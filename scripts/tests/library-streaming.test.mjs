import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';

test('library host retires fixed slots, preserves pairing and refuses unrelated apps',()=>{
  const r=spawnSync('python3',['-c',`
import runpy,tempfile,tomllib
from pathlib import Path
entry=runpy.run_path('catalog/streaming/library/library-entrypoint.py')
with tempfile.TemporaryDirectory() as d:
 p=Path(d)/'config.toml'
 p.write_text('hostname="retained"\\npaired_clients=[{client_cert="test"}]\\n[gstreamer]\\nvalue=1\\n[[profiles]]\\nid="moonlight-profile-id"\\n[[profiles.apps]]\\ntitle="Marquee Vanquish pilot"\\n[profiles.apps.runner]\\ntype="process"\\nrun_cmd="/usr/bin/python3 /opt/marquee-wolf/xenia-game.py"\\n')
 entry['configure'](p)
 result=tomllib.loads(p.read_text())
 assert result['paired_clients']==[{'client_cert':'test'}]
 assert result['profiles'][0]['apps']==[entry['APP']]
 assert p.with_suffix('.before-library.toml').exists()
 entry['configure'](p,'QUJD')
 shared=tomllib.loads(p.read_text())['paired_clients']
 assert shared[0]=={'client_cert':'test'} and shared[1]['app_state_folder']=='marquee-devices'
 assert '\\nQUJD\\n' in shared[1]['client_cert']
 with_test=p.read_text()
 test={'title':'Marquee streaming test','runner':{'type':'process','run_cmd':'/bin/sleep 2147483647'}}
 data=tomllib.loads(with_test); data['profiles'][0]['apps'].insert(0,test)
 p.write_text('\\n'.join(__import__('json').dumps(k)+' = '+entry['inline'](v) for k,v in data.items()))
 entry['configure'](p,'REVG')
 assert tomllib.loads(p.read_text())['profiles'][0]['apps']==[entry['APP']]
 renewed=tomllib.loads(p.read_text())['paired_clients']
 assert len(renewed)==2 and 'REVG' in renewed[1]['client_cert']
 entry['configure'](p)
 assert tomllib.loads(p.read_text())['paired_clients']==[{'client_cert':'test'}]
 assert [a['title'] for a in tomllib.loads(p.read_text())['profiles'][0]['apps']]==[test['title'],entry['APP']['title']]
 p.write_text(p.read_text().replace('/opt/marquee-wolf/library-game.py','/unrelated.py'))
 before=p.read_bytes()
 try:entry['configure'](p)
 except RuntimeError:pass
 else:raise AssertionError('Unrelated command replaced')
 assert p.read_bytes()==before
`],{encoding:'utf8'});
  assert.equal(r.status,0,r.stderr);
});

test('the container keeps its screen for as long as the game holds its lock',()=>{
 const r=spawnSync('python3',['-c',`
import fcntl,runpy,tempfile,threading,time
from pathlib import Path
game=runpy.run_path('catalog/streaming/library/library-game.py')
told=game['describe']({'WAYLAND_DISPLAY':'wayland-1','PULSE_SINK':'sink','GAMESCOPE_WIDTH':'1280','GAMESCOPE_HEIGHT':'0'})
assert told=={'display':'wayland-1','sink':'sink','width':1280,'height':1080,'refresh':60}
with tempfile.TemporaryDirectory() as d:
 screen,lease=Path(d)/'screen.json',Path(d)/'game.lock'
 screen.write_text('{}')
 def waiting(patience=5):
  t=threading.Thread(target=game['wait'],args=(screen,lease,patience,0.01)); t.start(); return t
 t=waiting(0.05); t.join(2); assert not t.is_alive(),'no game came'
 with lease.open('a') as held:
  fcntl.flock(held,fcntl.LOCK_EX)
  t=waiting(0.05); time.sleep(0.2); assert t.is_alive()
  screen.unlink(); time.sleep(0.1); assert t.is_alive(),'a running game keeps it'
 t.join(2); assert not t.is_alive(),'the game ended'
 t=waiting(); t.join(2); assert not t.is_alive(),'the invitation was taken back'
`],{encoding:'utf8'});
 assert.equal(r.status,0,r.stderr);
});

test('a streamed game finds the streamed controllers and no others',()=>{
 const r=spawnSync('python3',['-c',`
import runpy,tempfile
from pathlib import Path
stage=runpy.run_path('catalog/streaming/library/stage.py')
def device(name,handlers): return 'I: Bus=0003\\nN: Name="%s"\\nH: Handlers=%s \\n'%(name,handlers)
text='\\n'.join([device('Keychron  Keychron Link ','event4 js0'),device('Wolf X-Box One (virtual) pad','event22 js1'),
 device('Wolf mouse (virtual)','mouse2 event23'),device('Video Bus','kbd event8')])
wanted=stage['streamed'](text)
assert wanted=={'event22'},wanted
with tempfile.TemporaryDirectory() as d:
 pads=Path(d); (pads/'all').mkdir(); (pads/'all/event22').write_text('pad'); (pads/'event9').symlink_to('all/event9')
 assert stage['link'](pads,wanted)
 assert [p.name for p in pads.glob('event*')]==['event22'] and (pads/'event22').read_text()=='pad'
 assert not stage['link'](pads,set()) and not list(pads.glob('event*'))
`],{encoding:'utf8'});
 assert.equal(r.status,0,r.stderr);
});
