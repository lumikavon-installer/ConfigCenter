import { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import * as monaco from 'monaco-editor/editor/editor.api';
import { jsonDefaults, getWorker, type IJSONWorker } from 'monaco-editor/languages/features/json/register';
import EditorWorker from 'monaco-editor/editor/editor.worker?worker';
import JsonWorker from 'monaco-editor/languages/features/json/json.worker?worker';
import type { ConfigView, Workspace, SaveRequest, SafeError, Diagnostic, ReadConfigResult } from '../shared/contracts';
import './tokens.css';
import {reduceSaveState,type SaveState,type SaveEvent} from './save-state';
import {runCurrentValidation} from './validation-state';

async function openDevtools() {
  try { await invoke('open_devtools'); }
  catch { window.alert('无法打开 DevTools，请在 ConfigCenter 桌面应用中重试。'); }
}

self.MonacoEnvironment = { getWorker: (_moduleId, label) => label === 'json' ? new JsonWorker() : new EditorWorker() };
jsonDefaults.setDiagnosticsOptions({ validate: true, allowComments: false, trailingCommas: 'error', enableSchemaRequest: false, schemas: [] });
const id = () => crypto.randomUUID().replaceAll('-', '');
const readFailure = '无法读取配置。请重试；此操作不会修改已保存内容。';
const invalidJson = 'JSON 格式不完整或无效。请修复问题面板中标记的位置后保存。';
const safeMessages: Record<string,string> = {
  NAME_CONFLICT: '当前空间已有同名配置。请修改名称后重试。',
  DB_BUSY: '数据库正忙，本次未保存。请稍后重试，草稿仍保留。',
  DISK_WRITE_FAILED: '无法写入本地数据。请检查磁盘空间和访问权限后重试，草稿仍保留。',
  OUTCOME_UNKNOWN: '暂时无法确认保存结果。请重新读取已保存状态；当前草稿仍保留。',
  INVALID_JSON: invalidJson, JSON_LIMIT: invalidJson,
  INVALID_NAME: '名称须为 1–128 个字符，不能含控制字符。',
  REVISION_CONFLICT: '此配置已被其他窗口更新，本次更改未保存。草稿仍保留；请重新读取最新版本后再编辑。',
  OPERATION_REUSED: '本次提交标识已使用。请查询保存结果，勿重复提交。',
  COMMITTED_DIVERGED: '本次提交已保存，但配置随后又有更新。当前草稿仍保留，请重新读取最新版本。',
  CONFIRMED_REJECTION: '已确认本次提交未保存。草稿仍保留，可重新保存配置。',
  VALIDATION_FAILED: '无法准备保存。草稿仍保留，请检查输入后重试。',
  SECRET_BOUNDARY: '普通编辑器不能提交秘密值、伪造或移动引用。请检查声明路径，并通过专用窗口录入。',
  UNSUPPORTED: '此操作尚未开放。',
  SECRET_INPUT:'请录入已声明字段的秘密值，或取消本次保存。',
  DRAFT_PLAINTEXT:'此字段已在普通编辑器中出现。请放弃该草稿，并从新建配置的专用秘密入口重新录入；这不会清除此前的暴露。',
  HISTORICAL_PLAINTEXT:'此字段曾以明文保存，不能直接提升为秘密。请新建配置并在首次保存前声明秘密；还须显式清理旧配置历史。当前版本不提供历史清理功能，旧历史仍保留明文。',
  VAULT_LOCKED:'系统密钥存储已锁定，无法保存秘密。请解锁后重新录入；本次配置未保存。',
  VAULT_UNAVAILABLE:'系统密钥存储不可用，无法保存秘密。请恢复系统密钥存储后重试；本次配置未保存。',
  VAULT_DENIED:'系统拒绝访问密钥存储，无法保存秘密。请检查当前用户权限后重试；本次配置未保存。',
  VAULT_CANCELLED:'已取消系统密钥访问，本次配置未保存。需要保存时请重新录入秘密。',
  AUTH_FAILED:'秘密数据验证失败，本次操作已停止。请保留现有数据并检查可恢复备份。',
  SECRET_CANCELLED:'已取消秘密录入，配置尚未保存。',
  SECRET_STALE:'配置版本已变化，本次秘密未保存。请返回配置重新读取最新版本后再录入。',
  RNG_ERROR:'无法安全准备秘密，本次配置未保存。请重新录入秘密。',
};
function safeError(value: unknown): SafeError {
  if(value && typeof value==='object' && 'code' in value && typeof value.code==='string' && safeMessages[value.code]) return { code:value.code, message:safeMessages[value.code] };
  // A lost IPC response is never proof of rollback.
  return {code:'OUTCOME_UNKNOWN',message:safeMessages.OUTCOME_UNKNOWN};
}
const ConfigIpc = {
  spaces:()=>invoke<Workspace[]>('list_workspaces'), list:(workspaceId:string)=>invoke<ConfigView[]>('list_configs',{workspaceId}),
  read:async(workspaceId:string,configId:string)=>(await invoke<ReadConfigResult>('read_config',{workspaceId,configId})).config,
  outcome:(workspaceId:string,configId:string,outcomeCorrelationId:string)=>invoke<ReadConfigResult>('read_config',{workspaceId,configId,outcomeCorrelationId}),
  create:(request:SaveRequest)=>invoke<ConfigView>('create_config',{request}), update:(request:SaveRequest)=>invoke<ConfigView>('update_config',{request}),
};

interface EditorProps { value:string; modelId:string; frozen:boolean; onChange:(body:string)=>void; onDiagnostics:(items:Diagnostic[],pending:boolean)=>void; onReady:(editor:monaco.editor.IStandaloneCodeEditor|null)=>void }
function JsonEditor({value,modelId,frozen,onChange,onDiagnostics,onReady}:EditorProps) {
  const host=useRef<HTMLDivElement>(null), editor=useRef<monaco.editor.IStandaloneCodeEditor|null>(null);
  const callbacks=useRef({onChange,onDiagnostics,onReady}); callbacks.current={onChange,onDiagnostics,onReady};
  const [failed,setFailed]=useState(false),[ready,setReady]=useState(false),[attempt,setAttempt]=useState(0);
  useEffect(()=>{
    let alive=true;let change:monaco.IDisposable|undefined;let observer:ResizeObserver|undefined;let model:monaco.editor.ITextModel|undefined;
    try {
      model=monaco.editor.createModel(value,'json',monaco.Uri.parse(`configcenter://local/${modelId}.json`));
      editor.current=monaco.editor.create(host.current!,{model,fontSize:14,fontWeight:'400',fontFamily:'Cascadia Code, monospace',minimap:{enabled:false},automaticLayout:false,scrollBeyondLastLine:false,tabFocusMode:true,ariaLabel:'JSON 正文编辑器',readOnly:frozen});
      const instance=editor.current;
      const validate=async()=>{
        if(!model||!alive)return;const target=model,body=model.getValue();
        if(new TextEncoder().encode(body).length>1048576){callbacks.current.onDiagnostics([{code:'JSON_LIMIT',message:'正文不能超过 1 MiB。'}],false);return;}
        callbacks.current.onDiagnostics([],true);
        let validationStage='WORKER_LOAD';
        await runCurrentValidation(target,()=>alive,async()=>{
          // Monaco registers JSON lazily after the model's onLanguage event.
          // Await that registration rather than treating its scheduling race
          // as a failed offline worker. Other errors still fail closed.
          const awaitRegisteredWorker=async()=>{
            for(let attempt=0;attempt<60;attempt++){
              try{return await getWorker();}
              catch(error){if(error!=='JSON not registered!'||!alive)throw error;await new Promise(resolve=>setTimeout(resolve,50));}
            }
            throw Error('JSON_REGISTRATION_TIMEOUT');
          };
          const worker=await awaitRegisteredWorker();
          validationStage='WORKER_SYNC';
          // 0.56's concrete JSONWorker exports doValidation; its public minimal
          // IJSONWorker declaration lists only AST/schema methods.
          const client=await worker(target.uri) as IJSONWorker & {doValidation:(uri:string)=>Promise<{range:{start:{line:number;character:number}}}[]>};
          validationStage='WORKER_VALIDATE';
          return await client.doValidation(target.uri.toString());
        },results=>{
          const items:Diagnostic[]=results.map(d=>({code:'JSON_SYNTAX',message:'JSON 语法不符合规则。',line:d.range.start.line+1,column:d.range.start.character+1}));
          if(!body.trim()&&!items.length)items.push({code:'EMPTY_JSON',message:'请输入有效的 JSON。'});
          host.current?.removeAttribute('data-validation-failure');
          callbacks.current.onDiagnostics(items,false);
        },()=>{host.current?.setAttribute('data-validation-failure',validationStage);callbacks.current.onDiagnostics([{code:validationStage,message:'JSON 校验未能完成，请重新校验。'}],false);});
      };
      change=model.onDidChangeContent(()=>{callbacks.current.onChange(model!.getValue());void validate();});
      instance.addAction({id:'configcenter.validate',label:'校验 JSON',run:()=>validate()});
      instance.addAction({id:'configcenter.open-devtools',label:'Open DevTool',contextMenuGroupId:'9_devtools',contextMenuOrder:1,run:()=>openDevtools()});
      observer=new ResizeObserver(()=>instance.layout());observer.observe(host.current!);
      setFailed(false);setReady(true);callbacks.current.onReady(instance);void validate();
    }catch{setFailed(true);setReady(false);callbacks.current.onDiagnostics([{code:'EDITOR_UNAVAILABLE',message:'编辑器未能加载。请重试加载编辑器。'}],false);}
    return()=>{alive=false;change?.dispose();observer?.disconnect();editor.current?.dispose();model?.dispose();editor.current=null;callbacks.current.onReady(null);};
  },[modelId,attempt]);
  useEffect(()=>{editor.current?.updateOptions({readOnly:frozen});},[frozen]);
  return <section className="editor-area" aria-label="JSON 编辑区" data-editor-ready={ready}>
    {!ready&&!failed&&<p>正在加载编辑器…</p>}
    {failed&&<div role="alert"><p>编辑器未能加载。请重试加载编辑器。</p><button onClick={()=>setAttempt(x=>x+1)}>重新加载编辑器</button></div>}
    <div ref={host} className="monaco-host"/>
  </section>;
}
function ProblemsPanel({diagnostics,editor,pending}:{diagnostics:Diagnostic[];editor:monaco.editor.IStandaloneCodeEditor|null;pending:boolean}) {
  return <section className="problems" aria-label="问题"><h2>问题 {diagnostics.length}</h2>{pending&&<span>正在校验 JSON…</span>}
    <ul>{diagnostics.map((d,i)=><li key={`${d.code}-${i}`}>{d.line&&d.column?<button onClick={()=>{editor?.setPosition({lineNumber:d.line!,column:d.column!});editor?.revealLineInCenter(d.line!);editor?.focus();}}>第 {d.line} 行，第 {d.column} 列：{d.message}</button>:<p>{d.message}（无可定位坐标）</p>}</li>)}</ul>
  </section>;
}
function Workbench() {
  useEffect(()=>{
    const showMenu=(event:MouseEvent)=>{
      // Monaco owns its rich editing menu and has the same DevTools action.
      if(event.defaultPrevented||(event.target instanceof Element&&event.target.closest('.monaco-editor')))return;
      event.preventDefault();
      void invoke('show_context_menu').catch(()=>window.alert('无法打开右键菜单，请在 ConfigCenter 桌面应用中重试。'));
    };
    document.addEventListener('contextmenu',showMenu);
    return()=>document.removeEventListener('contextmenu',showMenu);
  },[]);
  const [spaces,setSpaces]=useState<Workspace[]>([]),[space,setSpace]=useState(''),[configs,setConfigs]=useState<ConfigView[]>([]);
  const [listLoading,setListLoading]=useState(true),[readLoading,setReadLoading]=useState(false),[readError,setReadError]=useState<'list'|'body'|null>(null);
  const [selected,setSelected]=useState<ConfigView|null>(null),[draftId,setDraftId]=useState<string|null>(null),[name,setName]=useState(''),[body,setBody]=useState('{}');
  const [saving,setSaving]=useState(false),[error,setError]=useState<SafeError|null>(null),[diagnostics,setDiagnostics]=useState<Diagnostic[]>([]),[validating,setValidating]=useState(false);
  const [editor,setEditor]=useState<monaco.editor.IStandaloneCodeEditor|null>(null),[listOpen,setListOpen]=useState(false);
  const [navOpen,setNavOpen]=useState(false),[queryNotice,setQueryNotice]=useState('');
  const [editorEpoch,setEditorEpoch]=useState(0);
  const [startupFailure,setStartupFailure]=useState('');
  const [secretPaths,setSecretPaths]=useState(''),[secretUnknown,setSecretUnknown]=useState<SaveRequest|null>(null);
  const [flow,setFlow]=useState<SaveState>({status:'clean',submitted:null,committed:null});
  const flowRef=useRef(flow);
  function transition(event:SaveEvent){const next=reduceSaveState(flowRef.current,event);flowRef.current=next;setFlow(next);return next;}
  const uncertain=!!secretUnknown||flow.status==='unknownOutcome'||flow.status==='reading';
  const dialog=useRef<HTMLDialogElement>(null),pendingAction=useRef<(()=>void)|null>(null),returnFocus=useRef<HTMLElement|null>(null),exitAction=useRef<()=>void>(()=>{});
  const inFlight=useRef(false),lastRead=useRef<string|null>(null),saveAction=useRef<()=>Promise<boolean>>(async()=>false);
  const dirty=!!draftId&&(!selected||name!==selected.name||body!==selected.body||secretPaths.split('\n').some(Boolean));
  const validName=name.trim().length>0&&[...name.trim()].length<=128&&!/[\u0000-\u001f\u007f-\u009f]/u.test(name.trim());
  const canSave=!secretPaths.split('\n').some(Boolean)&&dirty&&validName&&!!space&&!!editor&&!listLoading&&!readLoading&&!saving&&!validating&&!uncertain&&flow.status!=='conflict'&&diagnostics.length===0&&!['OUTCOME_UNKNOWN','OPERATION_REUSED','REVISION_CONFLICT','COMMITTED_DIVERGED'].includes(error?.code??'');
  function confirmAction(action:()=>void){
    if(inFlight.current||readLoading)return;
    if(!dirty){action();return;}
    returnFocus.current=document.activeElement as HTMLElement;pendingAction.current=action;
    dialog.current?.showModal();document.getElementById('keep-editing')?.focus();
  }
  function keepEditing(){pendingAction.current=null;dialog.current?.close();returnFocus.current?.focus();}
  function discard(){const action=pendingAction.current;pendingAction.current=null;dialog.current?.close();action?.();}
  function cancelNew(){confirmAction(()=>{setDraftId(null);setSelected(null);setError(null);transition({type:'reset',dirty:false});document.getElementById('new-config')?.focus();});}
  function closeList(){setListOpen(false);document.getElementById('open-list')?.focus();}
  function closeNav(){setNavOpen(false);document.getElementById('open-nav')?.focus();}
  exitAction.current=()=>confirmAction(()=>void invoke('exit_app'));
  useEffect(()=>{let disposed=false;let unlisten:(()=>void)|undefined;void listen('configcenter:close-requested',()=>exitAction.current()).then(stop=>{if(disposed)stop();else unlisten=stop;});return()=>{disposed=true;unlisten?.();};},[]);
  async function queryOutcome(){
    if(secretUnknown&&!readLoading){
      setReadLoading(true);
      try{
        const result=await ConfigIpc.outcome(secretUnknown.workspaceId,secretUnknown.configId,secretUnknown.correlationId);
        const receipt=result.outcome,view=result.config;
        if(receipt?.status==='committed'&&receipt.correlationId===secretUnknown.correlationId&&view&&view.configId===secretUnknown.configId&&view.workspaceId===secretUnknown.workspaceId&&receipt.revisionId===view.revisionId&&receipt.bodyHash===view.bodyHash&&receipt.parentRevisionId===secretUnknown.expectedRevision){acceptCommitted(view);setEditorEpoch(x=>x+1);setSecretUnknown(null);setSecretPaths('');transition({type:'reset',dirty:false});}
        else if(receipt?.status==='committed'&&receipt.correlationId===secretUnknown.correlationId&&receipt.parentRevisionId===secretUnknown.expectedRevision){setSecretUnknown(null);transition({type:'reset',dirty:true});setError({code:'COMMITTED_DIVERGED',message:safeMessages.COMMITTED_DIVERGED});}
        else setError({code:'OUTCOME_UNKNOWN',message:safeMessages.OUTCOME_UNKNOWN});
      }catch{setReadError('body');}finally{setReadLoading(false);}return;
    }
    const snapshot=flowRef.current.submitted;
    if(readLoading||!snapshot||flowRef.current.status!=='unknownOutcome')return;
    transition({type:'query'});setReadLoading(true);setReadError(null);setQueryNotice('');
    try{
      const result=await ConfigIpc.outcome(snapshot.workspaceId,snapshot.configId,snapshot.correlationId);
      const next=transition({type:'outcome',result});
      if(next.status==='clean'&&next.committed){acceptCommitted(next.committed);setQueryNotice('已确认本次提交已保存。');}
      else {const code=next.errorCode??'OUTCOME_UNKNOWN';setError({code,message:safeMessages[code]});if(result.outcome?.status==='pending')setQueryNotice('本次提交仍在处理中，请稍后查询保存结果。');}
    }
    catch{transition({type:'queryFailed'});setReadError('body');}
    finally{setReadLoading(false);}
  }
  function acceptCommitted(committed:ConfigView){setSelected(committed);setName(committed.name);setBody(committed.body);setError(null);setConfigs(old=>[...old.filter(c=>c.configId!==committed.configId),committed]);}
  async function loadList(target?:string) {
    setListLoading(true);setReadError(null);
    try {const all=await ConfigIpc.spaces();setSpaces(all);const current=target||space||all[0]?.id;if(!current)throw Error();setSpace(current);setConfigs(await ConfigIpc.list(current));}
    catch(failure){const safe=safeError(failure);if(safe.code.startsWith('VAULT_')||safe.code==='AUTH_FAILED')setStartupFailure(safe.message);setReadError('list');}finally{setListLoading(false);}
  }
  useEffect(()=>{void loadList();},[]);
  async function read(id:string) {
    if(inFlight.current)return;lastRead.current=id;setReadLoading(true);setReadError(null);
    try{const value=await ConfigIpc.read(space,id);if(!value)throw Error();setSelected(value);setName(value.name);setBody(value.body);setEditorEpoch(epoch=>epoch+1);setDraftId(value.configId);setError(null);setListOpen(false);setQueryNotice('');setSecretPaths('');setSecretUnknown(null);transition({type:'reset',dirty:false});}
    catch{setReadError('body');}finally{setReadLoading(false);}
  }
  function newConfig(){if(inFlight.current)return;setSelected(null);setDraftId(id());setName('');setBody('{}');setError(null);setListOpen(false);setQueryNotice('');setSecretPaths('');setSecretUnknown(null);transition({type:'reset',dirty:true});}
  async function save():Promise<boolean> {
    if(!canSave||inFlight.current)return false;
    const request:SaveRequest={workspaceId:space,configId:draftId!,name,format:'json',body,expectedRevision:selected?.revisionId??null,correlationId:id()};
    inFlight.current=true;setSaving(true);setError(null);
    try{
      const digest=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(request.body));
      const bodyHash=[...new Uint8Array(digest)].map(byte=>byte.toString(16).padStart(2,'0')).join('');
      transition({type:'edit',dirty:true});transition({type:'submit',snapshot:{...request,bodyHash}});
      const committed=await (selected?ConfigIpc.update(request):ConfigIpc.create(request));
      const next=transition({type:'success',view:committed});
      if(next.status!=='clean'){setError({code:'OUTCOME_UNKNOWN',message:safeMessages.OUTCOME_UNKNOWN});return false;}
      acceptCommitted(committed);return true;
    }
    catch(failure){const error=flowRef.current.status==='saving'?safeError(failure):{code:'VALIDATION_FAILED',message:safeMessages.VALIDATION_FAILED};transition({type:'failure',code:error.code});setError(error);return false;}
    finally{inFlight.current=false;setSaving(false);editor?.focus();}
  }
  async function beginSecret(){
    if(inFlight.current||!draftId||!validName||uncertain||saving||readLoading||validating||diagnostics.length)return;
    const fields=secretPaths.split('\n').filter(path=>path.length>0);
    if(!fields.length)return;
    const request:SaveRequest={workspaceId:space,configId:draftId,name,format:'json',body,expectedRevision:selected?.revisionId??null,correlationId:id()};
    inFlight.current=true;setSaving(true);setError(null);
    try{const committed=await invoke<ConfigView>('begin_secret_save',{declaration:{request,fields}});acceptCommitted(committed);setEditorEpoch(x=>x+1);setSecretPaths('');transition({type:'reset',dirty:false});}
    catch(failure){const error=safeError(failure);setError(error);if(error.code==='OUTCOME_UNKNOWN')setSecretUnknown(request);}
    finally{inFlight.current=false;setSaving(false);document.getElementById('declare-secret')?.focus();}
  }
  saveAction.current=save;
  useEffect(()=>{const handler=(event:KeyboardEvent)=>{if((event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='s'){event.preventDefault();event.stopPropagation();if(!event.repeat)void saveAction.current();}};window.addEventListener('keydown',handler,true);return()=>window.removeEventListener('keydown',handler,true);},[]);
  useEffect(()=>{const handler=(event:KeyboardEvent)=>{if(event.key!=='Escape'||dialog.current?.open)return;if(listOpen){event.preventDefault();closeList();}else if(navOpen){event.preventDefault();closeNav();}else if(draftId&&!selected){event.preventDefault();cancelNew();}};window.addEventListener('keydown',handler);return()=>window.removeEventListener('keydown',handler);},[listOpen,navOpen,draftId,selected,dirty,readLoading]);
  return <div className="workbench">
    <button id="open-nav" className="open-nav" aria-expanded={navOpen} onClick={()=>setNavOpen(true)}>打开导航菜单</button>
    <nav className={`navigation ${navOpen?'open':''}`} aria-label="主导航"><h1>ConfigCenter</h1><label htmlFor="space">空间</label><select id="space" value={space} disabled={saving||listLoading||readLoading} onChange={e=>{const next=e.target.value;confirmAction(()=>{setDraftId(null);setSelected(null);void loadList(next);});}}>{spaces.map(s=><option key={s.id} value={s.id}>{s.name}</option>)}</select><p>配置</p><button id="exit-app" onClick={()=>exitAction.current()} disabled={saving}>退出应用</button><button className="close-nav" onClick={closeNav}>关闭导航菜单</button></nav>
    <aside className={`config-list ${listOpen?'open':''}`} aria-label="配置列表" data-list-ready={!listLoading&&!readError}>
      <header><h2>配置</h2><span>{configs.length} 项</span></header><button id="new-config" onClick={()=>confirmAction(newConfig)} disabled={saving||listLoading||readLoading}>新建 JSON 配置</button><button className="close-list" onClick={closeList}>关闭配置列表</button>
      {listLoading?<p>正在读取配置…</p>:configs.length===0?<div className="empty"><h2>还没有配置</h2><p>在当前空间创建一个 JSON 配置，保存后可在下次打开时继续使用。</p></div>:<ul>{configs.map(c=><li key={c.configId}><button data-config-id={c.configId} aria-current={selected?.configId===c.configId?'true':undefined} title={c.name} disabled={saving||readLoading} onClick={()=>confirmAction(()=>void read(c.configId))}><span className="name">{c.name}</span><span className="metadata">JSON</span></button></li>)}</ul>}
    </aside>
    <main data-current-config={selected?.configId??''} data-revision={selected?.revisionId??''} data-body-hash={selected?.bodyHash??''} data-save-state={saving?'saving':uncertain?'unknown':dirty?'dirty':selected?'saved':'empty'}>
      <button id="open-list" className="open-list" onClick={()=>setListOpen(true)}>选择配置</button>
      {readError&&<div role="alert" className="error"><p>{startupFailure||readFailure}</p><button onClick={()=>readError==='list'?void loadList():error?.code==='OUTCOME_UNKNOWN'?void queryOutcome():lastRead.current&&confirmAction(()=>void read(lastRead.current!))}>{readError==='list'?'重新读取配置列表':'重新读取配置正文'}</button></div>}
      {readLoading&&<p>正在读取正文…</p>}
      {!draftId?<div className="unselected">选择一个配置，或新建 JSON 配置。</div>:<>
        <header className="editor-header"><h2>{selected?.name||'新建 JSON 配置'}</h2><p>{spaces.find(s=>s.id===space)?.name} · JSON</p>
          <label htmlFor="config-name">配置名称</label><input id="config-name" value={name} disabled={saving||readLoading||uncertain} aria-invalid={!validName||error?.code==='NAME_CONFLICT'} aria-describedby="name-help" onChange={e=>{setName(e.target.value);if(error?.code==='NAME_CONFLICT')setError(null);}}/><span id="name-help">{!validName?(name.trim()?'名称须为 1–128 个字符，不能含控制字符。':'请输入配置名称。'):error?.code==='NAME_CONFLICT'?safeMessages.NAME_CONFLICT:''}</span>
          <p className="guidance">请勿在编辑器中输入秘密值。先声明秘密字段，再在专用窗口中录入。</p>
          <label htmlFor="secret-paths">秘密字段路径（每行一个 JSON Pointer）</label><textarea id="secret-paths" value={secretPaths} disabled={saving||readLoading||uncertain} placeholder="/credential" onChange={event=>setSecretPaths(event.target.value)} aria-describedby="secret-declaration-help"/>
          <p id="secret-declaration-help">声明尚未保存为明文的字段，再到专用窗口录入秘密。普通编辑器只保留秘密引用。</p>
          <button id="declare-secret" disabled={!secretPaths||!validName||saving||readLoading||uncertain||validating||diagnostics.length>0} onClick={()=>void beginSecret()}>声明秘密</button>
          {secretPaths&&<p>秘密字段 · 待录入</p>}{body.includes('$configcenter.secretRef')&&<p>秘密引用 · 已配置</p>}
          <div className="toolbar"><button disabled={saving||!editor} onClick={()=>void editor?.getAction('configcenter.validate')?.run()}>校验 JSON</button><button id="save-config" className="primary" disabled={!canSave} aria-busy={saving} onClick={()=>void save()}>{saving?'正在保存…':selected?'保存更改':'创建配置'}</button></div>
          {!selected&&<button id="cancel-new" disabled={saving} onClick={cancelNew}>取消新建配置</button>}
        </header>
        {error&&<div className="error" role="alert"><p>{error.message}</p>{['REVISION_CONFLICT','COMMITTED_DIVERGED'].includes(error.code)?<button disabled={readLoading} onClick={()=>confirmAction(()=>void read(draftId!))}>重新读取最新版本</button>:['OUTCOME_UNKNOWN','OPERATION_REUSED'].includes(error.code)?<button disabled={readLoading} onClick={()=>void queryOutcome()}>查询保存结果</button>:secretPaths?<button disabled={saving||readLoading||uncertain||!validName} onClick={()=>void beginSecret()}>重新录入秘密</button>:<button disabled={!canSave} onClick={()=>void save()}>重新保存配置</button>}</div>}
        {queryNotice&&<p role="status">{queryNotice}</p>}
        <JsonEditor key={`${draftId}-${editorEpoch}`} modelId={draftId} value={body} frozen={saving||readLoading||uncertain} onChange={setBody} onDiagnostics={(items,pending)=>{setDiagnostics(items);setValidating(pending);}} onReady={setEditor}/>
        <p className="keyboard-help">Tab 移动焦点；Ctrl+M 切换编辑器 Tab 模式。</p>
        <ProblemsPanel diagnostics={diagnostics} editor={editor} pending={validating}/>
        <footer><span aria-live="polite">{saving?'正在保存…':uncertain?'暂时无法确认保存结果':dirty?'未保存更改':'已保存'}</span><span className="metadata">修订 {selected?.revisionId??'—'} · {selected?.createdAt??'—'}</span></footer>
      </>}
    </main>
    <dialog ref={dialog} aria-labelledby="discard-title" onCancel={event=>{event.preventDefault();keepEditing();}}><h2 id="discard-title">放弃未保存更改？</h2><p>当前草稿将丢失，已保存内容保持不变。</p><div className="dialog-actions"><button id="keep-editing" autoFocus onClick={keepEditing}>继续编辑</button><button id="discard-changes" onClick={discard}>放弃更改</button>{!['REVISION_CONFLICT','COMMITTED_DIVERGED'].includes(error?.code??'')&&<button id="save-continue" disabled={!canSave} onClick={()=>void save().then(ok=>{if(ok)discard();})}>保存并继续</button>}</div></dialog>
  </div>;
}
createRoot(document.getElementById('root')!).render(<Workbench/>);
