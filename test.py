"""Local integration test. Only disposable paths, loopback and ephemeral keys."""
import os, subprocess as sp, socket, secrets, tempfile, time, json, urllib.request, urllib.error, contextlib, pathlib, hashlib, sys
P=pathlib.Path
exe=P('target/debug/dim'+('.exe' if os.name=='nt' else '')).resolve()
env={k:v for k,v in os.environ.items() if k.upper() in {'PATH','SYSTEMROOT','WINDIR','TEMP','TMP','TMPDIR','PATHEXT','LANG'}}
if not __debug__:sys.exit('Run without -O')
for k in 'ADMIN READ OP A B KEY PASS'.split():env[k]=secrets.token_hex(32)
demo='--demo' in sys.argv
if demo:
 import getpass
 env['ADMIN']=getpass.getpass('Temporäres Admin-Token festlegen (mindestens 32 ASCII-Zeichen): ')
 if not env['ADMIN'].isascii() or len(env['ADMIN'])<32:sys.exit('Ungültiges Token')
client=urllib.request.build_opener(urllib.request.ProxyHandler({}))
def addr():
 with socket.socket() as s:
  s.bind(('127.0.0.1',0))
  return '127.0.0.1:'+str(s.getsockname()[1])
h,a,b,r=[addr() for _ in range(4)]
def api(op,role='ADMIN',**args):
 req=urllib.request.Request('http://'+h+'/api',json.dumps(dict(op=op,args=args)).encode(),{'Authorization':'Bearer '+env[role]})
 return json.load(client.open(req,timeout=60))
def run(op,state='ok',**kw):
 num=api(op,id='demo',confirm=True,**kw)['run']
 for i in range(480):
  row=next(x for x in api('activity') if x['run']==num)
  if row['state']!='running':
   print(op,row,flush=True)
   assert row['state']==state
   return
  time.sleep(.25)
 raise TimeoutError(op)
with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as stack:
 root=P(tmp);env.update(HOME=tmp,USERPROFILE=tmp,APPDATA=tmp,LOCALAPPDATA=tmp,GH_CONFIG_DIR=tmp,GIT_CONFIG_NOSYSTEM="1");env["RESTIC_CACHE_DIR"]=str(root/"cache");os.environ["PATH"]=env["PATH"]
 src,store,out=[root/x for x in ('project','store','out')]
 for p in (src,store,out):p.mkdir()
 def spawn(*args,**kw):
  p=sp.Popen(args,cwd=root,env={**env,**kw})
  stack.callback(p.wait);stack.callback(p.terminate)
  return p
 def storage():
  return spawn('rclone','serve','restic',store,'--addr',r,'--user','dim',RCLONE_PASS=env['KEY'])
 server=storage()
 for i,c in enumerate([dict(listen=a,roles=dict(hub='A'),trusted_git=dict(app=True),folders=dict(app=str(src)),restore=str(out),routes=dict(B=dict(app=dict(addr=r,auth='KEY',password='PASS')))),dict(listen=b,roles=dict(hub='B'),stores=dict(app=str(store/'app'))),dict(listen=h,roles=dict(admin='ADMIN',reader='READ',operator='OP'),nodes=dict(A=dict(addr=a,token='A'),B=dict(addr=b,token='B')))]):
  f=root/f'{i}.json';f.write_text(json.dumps(c));spawn(exe,f)
 time.sleep(2)
 try:client.open('http://'+r+'/app/config');assert False
 except urllib.error.HTTPError as e:assert e.code==401,e.code
 assert b'Leitstelle' in client.open('http://'+h).read()
 sp.run(['git','init','-q',src],check=True,env=env)
 assert all(x['online'] for x in api('list_computers').values())
 job=dict(id='demo',source='A',target='B',project='app',hours=0,keep=1,repo='',confirm=True)
 api('save',**job,reserve=1000000000)
 run('start_backup','space')
 api('save',**job)
 for op,role in [('start_backup','READ'),('verify_backup','READ'),('restore','OP'),('init','OP'),('save','OP')]:
  try:api(op,role,id='demo',confirm=True);assert False
  except urllib.error.HTTPError as e:assert e.code==400
 q=[dict(id=i,jsonrpc='2.0',method=m,params=dict(name='list_projects',arguments={})) for i,m in enumerate(['initialize','tools/list','tools/call'])]
 resp=sp.check_output([exe,'mcp'],input=''.join(json.dumps(x)+'\n' for x in q),text=True,env=dict(env,DIM_MCP=env['READ'],DIM_HUB=h))
 assert 'demo' in resp and 'verify_backup' in resp
 run('init')
 (src/'a.txt').write_text('v1')
 assert 'a.txt' in api('get_project_status',id='demo')['status']
 (src/'b.bin').write_bytes(os.urandom(500000))
 (src/'cache.tmp').write_text('excluded')
 run('start_backup')
 snap=api('list_snapshots',id='demo')[0]['id']
 run('verify_backup')
 if demo:
  print('http://'+h+' · temporäre Daten unter '+str(root))
  input('Zum Beenden und Entfernen der Testdaten Enter drücken.')
  sys.exit(0)
 run('restore',snapshot=snap)
 for f in ['a.txt','b.bin']:assert hashlib.sha256(next(out.rglob(f)).read_bytes()).digest()==hashlib.sha256((src/f).read_bytes()).digest()
 assert not list(out.rglob('cache.tmp'))
 (src/'a.txt').write_text('version two')
 run('start_backup')
 assert len(api('list_snapshots',id='demo'))==2
 run('restore',snapshot=snap,file='/a.txt')
 assert len(list(out.rglob('a.txt')))==2 and len(list(out.rglob('b.bin')))==1
 assert all(f.read_text()=='v1' for f in out.rglob('a.txt'))
 run('restore','failed',snapshot=snap,file='/missing.txt')
 print('retention',len(api('retention',id='demo')))
 (src/'large.bin').write_bytes(os.urandom(12000000))
 from concurrent.futures import ThreadPoolExecutor
 def disconnect():
  deadline=time.time()+40
  while not list((store/'app/locks').rglob('?*')) and time.time()<deadline:time.sleep(.01)
  assert list((store/'app/locks').rglob('?*')), 'No active repository lock'
  assert server.poll() is None
  server.terminate();server.wait(timeout=10)
  time.sleep(4)
  restarted=storage()
  time.sleep(1)
  assert restarted.poll() is None
 with ThreadPoolExecutor(max_workers=1) as pool:
  future=pool.submit(disconnect)
  run('start_backup')
  future.result()
 assert len(api('list_snapshots',id='demo'))==3
 pack=next(x for x in (store/'app/data').rglob('*') if x.is_file())
 with pack.open('r+b') as f:f.write(b'DAMAGED')
 run('verify_backup','failed')
 print('PASS')
