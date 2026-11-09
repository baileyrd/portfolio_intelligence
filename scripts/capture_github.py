import subprocess,json,base64,hashlib,datetime,pathlib
import sys
if len(sys.argv)!=2: raise SystemExit('usage: capture_github.py NEW_OUTPUT_DIRECTORY')
out=pathlib.Path(sys.argv[1]);out.mkdir(parents=True,exist_ok=False)
repos={
'Rusty-Mill/rusty_mill':['.github/scripts/generate_workspace_map.py','crates/libs/rusty_git/README.md','crates/libs/protocol/rusty_mcp_server/Cargo.toml','docs/research/CONSOLIDATION-AUDIT.md'],
'Rusty-Mill/rusty-remind-me':['README.md','Cargo.toml'],
'baileyrd/Converge-Continuum':['README.md','docs/converge_continuum_architecture_v3.docx','docs/converge_continuum_implementation_roadmap_draft.docx'],
'baileyrd/ledger':['README.md']}
def api(p):return json.loads(subprocess.check_output(['gh','api',p]))
now=datetime.datetime.now(datetime.timezone.utc).isoformat(); sources=[]; projects=[]; repositories=[]; links=[]
for i,(repo,paths) in enumerate(repos.items()):
 meta=api('repos/'+repo);rev=api('repos/'+repo+'/commits/'+meta['default_branch'])['sha'];pid=['rusty-mill','remindme','converge','ledger'][i]
 projects.append({'id':pid,'name':['Rusty Mill','RemindMe','Converge Continuum','Ledger'][i],'purpose':['Authoritative reusable implementations','Persistent contextual memory and retrieval','Change coordination and safe integration','Durable evidence and memory foundation'][i],'lifecycle':'unknown','classification':'inferred','evidence_ids':[],'next_action':['Compare existing Cargo inventory contracts before adding an analyzer','Use service retrieval and provenance rather than copying its memory store','Consume revision-bound dependency observations when implemented','Integrate through a published evidence contract when available'][i]})
 repositories.append({'id':str(meta['id']),'full_name':repo,'revision':rev,'private':meta['private'],'pushed_at':meta['pushed_at']});links.append({'project_id':pid,'repository_id':str(meta['id']),'classification':'inferred'})
 for j,path in enumerate(paths):
  d=api('repos/'+repo+'/contents/'+path+'?ref='+rev); b=base64.b64decode(d['content']); eid=pid+'-'+str(j); rel='sources/'+eid+('/document.docx' if path.endswith('.docx') else '/source.txt'); dest=out/rel;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(b)
  if path.endswith('.docx'):
   import zipfile,io,xml.etree.ElementTree as E
   tree=E.fromstring(zipfile.ZipFile(io.BytesIO(b)).read('word/document.xml'));content='\n'.join(''.join(t.text or '' for t in p.findall('.//{*}t')) for p in tree.findall('.//{*}p'))
  else:content=b.decode()
  sources.append({'id':eid,'repository_id':str(meta['id']),'revision':rev,'path':path,'url':'https://github.com/'+repo+'/blob/'+rev+'/'+path,'retrieved_at':now,'sha256':hashlib.sha256(b).hexdigest(),'artifact':rel,'content':content})
  projects[-1]['evidence_ids'].append(eid)
claims=[
 ('mill-cargo','rusty-mill','cargo-dependency-inventory','observed','rusty-mill-0','workspace_edges'),
 ('converge-cargo','converge','cargo-dependency-inventory','planned','converge-2','Cargo dependency impact analysis'),
 ('mill-mcp','rusty-mill','mcp-server','observed','rusty-mill-2','Sovereign MCP server core'),
 ('remindme-memory','remindme','memory-retrieval','observed','remindme-0','Hybrid Search Engine'),
 ('ledger-evidence','ledger','evidence-storage','observed','ledger-0','local SQLite/WAL store')]
observations=[{'id':i,'project_id':p,'capability':c,'status':s,'evidence_id':e,'excerpt':ex,'classification':'inferred','analyzer':'curated-discovery/v1'} for i,p,c,s,e,ex in claims]
fixture={'schema_version':1,'captured_at':now,'projects':projects,'repositories':repositories,'project_repositories':links,'evidence':sources,'observations':observations,'relationships':[{'from':'converge','to':'rusty-mill','kind':'potential_reuse','evidence_ids':['converge-2','rusty-mill-0'],'classification':'inferred'}]}
(out/'portfolio-v1.json').write_text(json.dumps(fixture,indent=2)+'\n')
print('Captured',len(repositories),'repositories and',len(sources),'revision-pinned evidence artifacts')
