import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {execFileSync} from 'node:child_process';
const project=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const sha=file=>crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex').toUpperCase();
const json=file=>JSON.parse(fs.readFileSync(file,'utf8').replace(/^\uFEFF/,''));
const requireTrue=(value,message)=>{if(!value)throw Error(message);};
const uiDefinitions=json(path.join(project,'.planning/phases/01-secure-save-reopen/01-UI-COVERAGE.json')).items;
const edgeDefinitions=json(path.join(project,'.planning/phases/01-secure-save-reopen/01-EDGE-COVERAGE.json')).items;
const uid=index=>`UIC-${String(index+1).padStart(2,'0')}`;
const reportNames=['rust-default','vault','frontend','editor','conflict','outcomes','secrets','secret-states','isolation','crash'];
const manualExtras=[
  ['MANUAL-OFFLINE','Default release with network disconnected and clean app cache: invalid JSON correction, keyboard save, complete exit and identical reopen; record actual Windows/WebView2 versions.'],
  ['MANUAL-CROSS-USER','A separate Windows user cannot read the same owned test credential target; owner subsequently reads it and only the dedicated target is cleaned. Never record the value.'],
  ['MANUAL-SCALING','Widths 320/375/414/768/1366/1440 CSS px, Windows scaling 125/150/200%, no document horizontal overflow, 44px targets, reachable actions, keyboard and reduced motion.'],
  ['MANUAL-CONTRAST','Measure actual rendered adjacent colors: text >=4.5:1 and required control boundaries/focus >=3:1. Record measurements and exact default build.']
];
const edgeRefs={
  'EDGE-01':['rust-default','editor'],'EDGE-02':['rust-default'],'EDGE-03':['rust-default','editor','frontend'],
  'EDGE-04':['rust-default','crash'],'EDGE-05':['rust-default','editor'],'EDGE-06':['rust-default','crash'],
  'EDGE-07':['rust-default','outcomes','frontend'],'EDGE-08':['rust-default','conflict','isolation'],
  'EDGE-09':['rust-default','editor'],'EDGE-10':['rust-default'],'EDGE-11':['frontend','editor','isolation'],
  'EDGE-12':['frontend','editor','isolation'],'EDGE-13':['rust-default','secret-states','secrets'],
  'EDGE-14':['rust-default'],'EDGE-15':['rust-default','secret-states'],'EDGE-16':['rust-default','isolation'],
  'EDGE-17':['vault','secrets'],'EDGE-18':['rust-default'],'EDGE-19':['rust-default','vault','crash'],
  'EDGE-20':['vault','isolation'],'EDGE-21':['rust-default','secret-states'],'EDGE-22':['rust-default','crash','secrets']
};
const t=(report,name)=>({kind:'test',report,name}),a=(report,scenario,name)=>({kind:'assertion',report,scenario,name}),c=name=>({kind:'crash',report:'crash',name});
const rust=name=>t('rust-default',name),editor=name=>a('editor','editor',name),secret=name=>a('secrets','secrets',name);
const edgeCases={
  'EDGE-01':[rust('json_and_unicode_boundaries_preserve_bytes_without_partial_objects'),rust('create_commits_identical_bytes_revision_and_receipt_then_reopens')],
  'EDGE-02':[rust('json_and_unicode_boundaries_preserve_bytes_without_partial_objects')],
  'EDGE-03':[rust('concurrent_duplicate_creates_leave_one_complete_object'),rust('name_uniqueness_is_scoped_to_workspace'),t('frontend','submitted snapshot is immutable and duplicate actions do not replace it'),editor('duplicate-save-creates-one-config')],
  'EDGE-04':[rust('concurrent_duplicate_creates_leave_one_complete_object'),c('boundaries')],
  'EDGE-05':[rust('each_accepted_update_has_a_new_revision_even_for_identical_bytes'),editor('unchanged-clean-save-disabled')],
  'EDGE-06':[c('boundaries'),c('secret-boundaries'),c('cancellation')],
  'EDGE-07':[rust('each_accepted_update_has_a_new_revision_even_for_identical_bytes'),a('outcomes','outcomes-before','before-commit-response-loss-remains-unknown'),a('outcomes','outcomes-after','after-commit-response-loss-reconciled')],
  'EDGE-08':[rust('two_callers_with_one_base_have_exactly_one_winner'),a('conflict','conflict','losing-draft-and-base-preserved'),a('isolation','isolation','ungranted-all-commands-denied')],
  'EDGE-09':[rust('json_and_unicode_boundaries_preserve_bytes_without_partial_objects'),a('editor','tracer-create','default-json-and-missing-name-block-save')],
  'EDGE-10':[rust('json_and_unicode_boundaries_preserve_bytes_without_partial_objects')],
  'EDGE-11':[t('frontend','submitted snapshot is immutable and duplicate actions do not replace it'),editor('unchanged-clean-save-disabled'),secret('old-model-disposed'),t('frontend','disposed or unmounted editor never publishes a late worker result')],
  'EDGE-12':[editor('saving-freezes-controls'),t('frontend','submitted snapshot is immutable and duplicate actions do not replace it'),t('frontend','out-of-order old worker success and failure cannot replace newer diagnostics'),a('isolation','isolation','ungranted-all-commands-denied')],
  'EDGE-13':[rust('all_fields_history_cancellation_and_single_use_are_enforced'),a('secret-states','secret-states','zero-fields-no-window'),a('secret-states','secret-states','many-fields-atomic-save')],
  'EDGE-14':[rust('declarations_bind_absent_object_members_and_array_append_without_plaintext_promotion'),rust('all_fields_history_cancellation_and_single_use_are_enforced')],
  'EDGE-15':[rust('all_fields_history_cancellation_and_single_use_are_enforced'),rust('secret_commit_reopens_authenticated_refs_and_never_persists_canary'),rust('utf8_value_budget_and_live_request_capacity_are_bounded')],
  'EDGE-16':[rust('secrets::lifecycle_tests::cancel_epoch_and_expiry_rechecked_after_crypto_before_business_commit'),rust('secrets::lifecycle_tests::queued_secret_commit_rechecks_cancel_epoch_and_expiry_after_real_sqlite_lock'),a('isolation','isolation','forged-label-denied')],
  'EDGE-17':[t('vault','native_root_reuses_orphan_and_refuses_malformed_or_missing_existing_root'),secret('trusted-save-committed')],
  'EDGE-18':[rust('contextual_encoding_is_unambiguous_and_malformed_envelopes_fail_closed'),rust('each_aad_slot_key_nonce_ciphertext_and_tag_tamper_is_rejected'),rust('utf8_value_budget_and_live_request_capacity_are_bounded')],
  'EDGE-19':[rust('durable_nonce_domain_collision_is_bounded_and_survives_reopen'),rust('committed_root_and_dek_reservations_block_cross_keyset_and_field_reuse'),t('vault','native_paused_first_requests_share_one_root_and_all_committed_keysets_reopen'),c('secret-boundaries')],
  'EDGE-20':[t('vault','native_paused_first_requests_share_one_root_and_all_committed_keysets_reopen')],
  'EDGE-21':[rust('all_vault_port_failures_preserve_business_state_and_require_fresh_input'),rust('corrupted_wrapped_key_and_one_of_many_fields_fail_closed_without_mutation'),...['locked','denied','unavailable','cancelled'].map(state=>a('secret-states',`secret-failure-${state}`,'fresh-entry-required'))],
  'EDGE-22':[rust('secrets::lifecycle_tests::queued_secret_commit_rechecks_cancel_epoch_and_expiry_after_real_sqlite_lock'),c('secret-boundaries'),secret('main-model-undo-no-canary')]
};
const nativeScenarios={editor:['tracer-create','tracer-reopen','editor'],conflict:['tracer-create','tracer-reopen','conflict'],outcomes:['tracer-create','tracer-reopen','outcomes-before','outcomes-after'],secrets:['tracer-create','tracer-reopen','secrets','secrets-reopen'],'secret-states':['tracer-create','tracer-reopen','secret-failure-locked','secret-failure-denied','secret-failure-unavailable','secret-failure-cancelled','secret-states','secrets-reopen'],isolation:['tracer-create','tracer-reopen','isolation','isolation-exit','startup-recovery','secrets-reopen']};
function casePassed(item,reports){
  const data=reports.find(report=>report.name===item.report)?.data;
  if(item.kind==='test')return data?.outcome==='passed'&&data.tests.includes(item.name);
  if(item.kind==='assertion')return data?.runs.some(run=>run.scenario===item.scenario&&run.passed===true&&run.uiAssertions.includes(item.name));
  return data?.evidence.some(row=>row.kind===item.name&&row.cases>0);
}
const expectedTests={
  'rust-default':[
    'secrets::lifecycle_tests::cancel_epoch_and_expiry_rechecked_after_crypto_before_business_commit','secrets::lifecycle_tests::queued_secret_commit_rechecks_cancel_epoch_and_expiry_after_real_sqlite_lock',
    'contextual_encoding_is_unambiguous_and_malformed_envelopes_fail_closed','rng_failure_creates_no_reservation_or_business_record','durable_nonce_domain_collision_is_bounded_and_survives_reopen','each_aad_slot_key_nonce_ciphertext_and_tag_tamper_is_rejected',
    'concurrent_duplicate_creates_leave_one_complete_object','create_commits_identical_bytes_revision_and_receipt_then_reopens','name_uniqueness_is_scoped_to_workspace','json_and_unicode_boundaries_preserve_bytes_without_partial_objects',
    'each_accepted_update_has_a_new_revision_even_for_identical_bytes','two_callers_with_one_base_have_exactly_one_winner','durable_receipt_identifies_the_exact_operation_after_later_writers_and_restart','pending_operation_survives_caller_cancellation_and_has_a_committed_receipt','confirmed_rejection_becomes_unknown_after_registry_loss_or_eviction',
    'declarations_bind_absent_object_members_and_array_append_without_plaintext_promotion','all_vault_port_failures_preserve_business_state_and_require_fresh_input','secret_commit_reopens_authenticated_refs_and_never_persists_canary','corrupted_wrapped_key_and_one_of_many_fields_fail_closed_without_mutation','committed_root_and_dek_reservations_block_cross_keyset_and_field_reuse','utf8_value_budget_and_live_request_capacity_are_bounded','all_fields_history_cancellation_and_single_use_are_enforced',
    'test_drivers_are_compile_gated_and_fixture_is_not_a_default_binary','production_manifest_handler_and_capabilities_have_exact_authority','canary_scanner_detects_each_encoding_and_accepts_clean_output'],
  vault:['native_root_reuses_orphan_and_refuses_malformed_or_missing_existing_root','native_paused_first_requests_share_one_root_and_all_committed_keysets_reopen'],
  frontend:['submitted snapshot is immutable and duplicate actions do not replace it','conflict and known rollback preserve the submitted base and draft','missing pending or mismatched receipt never establishes rollback or success','exact receipt after lost response confirms only that operation','conclusive rejection permits explicit fresh submission; cancel leaves state untouched','out-of-order old worker success and failure cannot replace newer diagnostics','disposed or unmounted editor never publishes a late worker result']
};
const exact=(actual,expected)=>JSON.stringify([...actual].sort())===JSON.stringify([...expected].sort());
function contrast(foreground,background){
  const luminance=color=>{requireTrue(/^#[0-9a-f]{6}$/i.test(color),'Measured colors must be six-digit sRGB hex');const rgb=[1,3,5].map(index=>parseInt(color.slice(index,index+2),16)/255).map(value=>value<=0.04045?value/12.92:((value+0.055)/1.055)**2.4);return rgb[0]*0.2126+rgb[1]*0.7152+rgb[2]*0.0722;};
  const a=luminance(foreground),b=luminance(background);return (Math.max(a,b)+0.05)/(Math.min(a,b)+0.05);
}
function validateCrash(data){
  requireTrue(data.powerLossProof===false&&exact(data.evidence.map(row=>row.kind),['boundaries','secret-boundaries','cancellation','busy']),'Incorrect crash categories or power-loss claim');
  for(const [kind,count] of [['boundaries',28],['secret-boundaries',44],['cancellation',4],['busy',1]])requireTrue(data.evidence.find(row=>row.kind===kind).cases===count,'Missing crash cases');
  for(const [kind,operations,faults] of [
    ['boundaries',['create','update'],['after_claim','before_write','after_config','after_revision','after_audit','before_commit','after_commit']],
    ['secret-boundaries',['secret-create','secret-update'],['after_root','after_nonce_reservation','after_keyset','before_write','after_config','after_ciphertext','after_binding','after_revision','after_audit','before_commit','after_commit']]]){
    const row=data.evidence.find(row=>row.kind===kind),expected=operations.flatMap(operation=>['error','hold'].flatMap(mode=>faults.map(fault=>`${operation}/${mode}/${fault}`)));
    requireTrue(row.outputScan===true&&Array.isArray(row.executed)&&exact(row.executed.map(item=>`${item.operation}/${item.mode}/${item.fault}`),expected)&&row.executed.every(item=>item.outcome==='passed'),'Incomplete executed crash matrix');
    if(kind==='secret-boundaries')requireTrue(row.canaryScan===true&&row.nativeRootReuse===true&&row.executed.every(item=>item.canaryScan===true),'Missing secret crash canary/root proof');
  }
  const build=data.build,test=path.resolve(build.crashTest??'');
  requireTrue(test.startsWith(path.join(project,'src-tauri/target/debug/deps')+path.sep)&&/^crash_atomicity-[a-f0-9]+\.exe$/.test(path.basename(test)),'Invalid crash test executable');
  requireTrue(sha(test)===build.crashTestHash&&sha(path.join(project,'src-tauri/target/debug/crash_fixture.exe'))===build.fixtureHash,'Crash executable changed');
}
function readReports(root){
  const records=reportNames.map(name=>{
    const file=path.join(root,`${name}.json`),data=json(file),native=Array.isArray(data.runs)||name==='crash';
    let count;
    if(nativeScenarios[name]){
      requireTrue(Array.isArray(data.runs)&&data.runs.length===nativeScenarios[name].length&&JSON.stringify(data.runs.map(run=>run.scenario).sort())===JSON.stringify([...nativeScenarios[name]].sort()),`Unpassed/empty native report: ${name}`);
      count=data.runs.length;requireTrue(data.passed===true&&(data.testCount===undefined||data.testCount===count),`Invalid native count: ${name}`);
    }else if(name==='crash'){requireTrue(data.passed===true&&Array.isArray(data.evidence)&&data.evidence.length===4,'Invalid crash evidence');count=data.evidence.reduce((sum,row)=>sum+row.cases,0);}
    else{requireTrue(data.origin===({vault:'native',frontend:'unit','rust-default':'integration'}[name])&&data.outcome==='passed','Incorrect test provenance');count=data.testCount;}
    requireTrue(Number.isInteger(count)&&count>0,`Unpassed/empty report: ${name}`);
    return {name,path:`${name}.json`,sha256:sha(file),source:data.source??data.build?.source,origin:native?'native':data.origin,testCount:count,timestamp:data.timestamp,data};
  });
  const source=records[0].source;
  requireTrue(source&&records.every(record=>record.source===source),'Reports belong to different source fingerprints');
  return records;
}
function collect(root){
  const reports=readReports(root),production=json(path.join(root,'production-build.json'));
  requireTrue(production.source===reports[0].source&&production.outcome==='passed'&&production.testControlScan===true,'Production identity mismatch');
  const manualFile=path.join(root,'native-acceptance.json');
  const freshManual=()=>{
    const observations=[...uiDefinitions.map((row,index)=>({id:uid(index),expected:row.resolution})),...manualExtras.map(([id,expected])=>({id,expected}))].map(row=>({...row,outcome:'not-run',origin:'manual',tester:null,observedAt:null,notes:null}));
    return {schemaVersion:1,productionSha256:production.sha256,observations};
  }
  if(!fs.existsSync(manualFile))fs.writeFileSync(manualFile,JSON.stringify(freshManual(),null,2)+'\n');
  let acceptance=json(manualFile);
  if(acceptance.productionSha256!==production.sha256){
    const archived=path.join(root,`native-acceptance-${acceptance.productionSha256}.json`);
    if(!fs.existsSync(archived))fs.copyFileSync(manualFile,archived);
    fs.writeFileSync(manualFile,JSON.stringify(freshManual(),null,2)+'\n');
    acceptance=json(manualFile);
  }
  const coverage=[...edgeDefinitions.map(row=>({id:row.id,expected:row.resolution,refs:edgeRefs[row.id].map(name=>`${name}.json`),manualIds:row.id==='EDGE-20'?['MANUAL-CROSS-USER']:[],scope:'Executed automated cases; complete UI judgments are separately required below.'})),...uiDefinitions.map((row,index)=>({id:uid(index),expected:row.resolution,refs:[],manualIds:[uid(index)],scope:'Real default-build visual/keyboard observation required; scripted component evidence is supplementary.'}))];
  for(const row of coverage){row.cases=edgeCases[row.id]??[];requireTrue(row.cases.every(item=>casePassed(item,reports)),`Required executed case missing: ${row.id}`);}
  const bundle={schemaVersion:1,phase:'01',createdAt:new Date().toISOString(),source:reports[0].source,production:{path:'production-build.json',sha256:sha(path.join(root,'production-build.json')),executableSha256:production.sha256},reports:reports.map(({data,...record})=>record),coverage,manualFile:'native-acceptance.json',requiredManual:acceptance.observations.map(row=>row.id),limitations:['Owned process kills are not power-loss proof.','Vault error ports are explicitly injected; successful vault operations are native.','This phase does not establish installation, signing, performance or future REST/MCP behavior.']};
  fs.writeFileSync(path.join(root,'automated-evidence.json'),JSON.stringify(bundle,null,2)+'\n');
  const capabilities=['main','secret-entry'].map(name=>json(path.join(project,`src-tauri/capabilities/${name}.json`)));
  fs.writeFileSync(path.join(root,'command-inventory.json'),JSON.stringify({source:bundle.source,productionCapabilities:capabilities,registeredCommands:capabilities.flatMap(cap=>cap.permissions.filter(permission=>permission.startsWith('allow-')).map(permission=>permission.slice(6).replaceAll('-','_'))),nativeEvidence:'isolation.json',nativeOnlyCommands:['native_test_report','native_isolation_report','native_isolation_status'],defaultReleaseExcludesNativeControls:true},null,2)+'\n');
  fs.writeFileSync(path.join(root,'exit-inventory.json'),JSON.stringify({source:bundle.source,observed:['ordinary IPC success/errors','main DOM and controls','current Monaco model and fresh undo state','renderer console during secret scenarios','owned stdout/stderr','ordinary DTO and reports','SQLite DB/WAL/SHM when present','process argv','main URL'],encodings:['UTF-8','UTF-16 LE/BE','JSON string','JSON unicode escape lower/upper'],constantPayloadEvents:[{name:'configcenter:close-requested',payload:null,proof:'security_inventory.rs fixed-event inventory'}],absent:['REST listener','MCP transport','export path','secret reveal/copy command'],scope:'Runtime secret success, injected vault refusal and restart; crypto/crash suites separately validate their owned-file and redacted-result boundaries. No full-memory or future-surface claim.'},null,2)+'\n');
  if(!fs.existsSync(path.join(root,'measurements.json')))fs.writeFileSync(path.join(root,'measurements.json'),JSON.stringify({productionSha256:production.sha256,outcome:'not-run',widthsCssPx:[320,375,414,768,1366,1440],windowsScalingPercent:[125,150,200],observations:[],contrastMeasurements:[]},null,2)+'\n');
  fs.writeFileSync(path.join(root,'native-acceptance.md'),`# ConfigCenter Phase 1 native observations\n\nDefault executable: ${production.executable}\n\nSHA-256: ${production.sha256}\n\nAll observations below are pending until a tester supplies actual results. Do not put secret values in this file.\n\n${acceptance.observations.map(row=>`- [ ] **${row.id}** ${row.expected}`).join('\n')}\n\nRecord tester, date, exact build and observations in native-acceptance.json; then run node scripts/verify-evidence.mjs --final artifacts/phase-01.\n`);
}
export function validateEvidence(root,final=false){
  root=fs.realpathSync(root);const bundle=json(path.join(root,'automated-evidence.json'));
  const expectedIds=[...edgeDefinitions.map(row=>row.id),...uiDefinitions.map((_,index)=>uid(index))].sort();
  requireTrue(expectedIds.length===59&&new Set(bundle.coverage.map(row=>row.id)).size===59&&JSON.stringify(bundle.coverage.map(row=>row.id).sort())===JSON.stringify(expectedIds),'Missing/duplicate EDGE or UIC mapping');
  const reports=readReports(root);const nativeBuild=json(path.join(root,'native-build.json'));
  requireTrue(reports[0].source===bundle.source&&nativeBuild.source===bundle.source,'Stale source identity');
  const currentSource=execFileSync('powershell',['-NoProfile','-File','scripts/verify-native.ps1','-FingerprintOnly'],{cwd:project,encoding:'utf8',windowsHide:true}).trim();
  requireTrue(currentSource===bundle.source,'Source changed since evidence was built');
  // `cargo test` may legitimately replace the shared debug application output after the
  // native evidence process has exited. The native receipt and each child report retain
  // the executable SHA-256 captured at execution time; source identity remains current.
  for(const report of bundle.reports){
    requireTrue(reportNames.includes(report.name)&&report.path===`${report.name}.json`,'Unexpected report path');
    requireTrue(sha(path.join(root,report.path))===report.sha256,'Changed evidence report');
    requireTrue(reports.some(row=>row.name===report.name&&row.testCount===report.testCount&&row.source===report.source),'Borrowed report identity');
  }
  requireTrue(bundle.reports.length===reportNames.length,'Missing scenario report');
  const production=json(path.join(root,'production-build.json'));
  requireTrue(sha(path.join(root,'production-build.json'))===bundle.production.sha256&&production.source===bundle.source&&production.flags==='--locked --release --bin config-center'&&production.testControlScan===true&&production.outcome==='passed'&&path.resolve(production.executable)===path.join(project,'src-tauri/target/release/config-center.exe')&&JSON.stringify(production.features)===JSON.stringify(['default','custom-protocol']),'Invalid default build');
  requireTrue(sha(production.executable)===production.sha256,'Production executable changed');
  for(const report of reports.filter(row=>row.origin==='native'&&row.data.runs)){
    requireTrue(report.data.build.executable===nativeBuild.executable,'Native executable mismatch');
    for(const run of report.data.runs){
      requireTrue(run.passed===true&&run.processTerminated===true&&run.processOutputScan===true&&typeof run.webview2Version==='string'&&/^\d+\.\d+\.\d+\.\d+/.test(run.webview2Version),`Incomplete native process: ${report.name}`);
      requireTrue(/^[a-f0-9]{32}\/[a-z-]+\.json$/.test(run.reportPath),'Invalid immutable native report path');
      requireTrue(sha(path.join(root,run.reportPath))===run.reportHash,'Native child report changed');
      for(const stream of ['stdout','stderr'])requireTrue(sha(path.join(root,run.reportPath.replace(/\.json$/,`.${stream}`)))===run[`${stream}Hash`],'Native output transcript changed');
      if(run.scenario.startsWith('secret-failure-')||run.scenario==='startup-recovery')requireTrue(run.vaultProvenance==='port-injection'&&run.canaryScan===true,'Injected vault outcome mislabeled');
      if(['secrets','secrets-reopen','secret-states','isolation','isolation-exit','startup-recovery'].includes(run.scenario))requireTrue(run.canaryScan===true&&run.authenticated===true,'Missing authenticated secret/output proof');
    }
  }
  const rust=reports.find(row=>row.name==='rust-default').data;
  for(const name of ['rust-default','vault','frontend']){
    const data=reports.find(row=>row.name===name).data;requireTrue(data.tests.length===data.testCount&&exact(data.tests,expectedTests[name]),'Missing, skipped or unexpected executed test');
    for(const stream of ['stdout','stderr'])requireTrue(sha(path.join(root,`${name}.${stream}`))===data[`${stream}Hash`],'Test transcript changed');
    if(name!=='frontend'){
      requireTrue(data.processTerminated===true&&data.exitCode===0&&Number.isInteger(data.pid)&&data.pid>0&&data.executables.length>0,'Missing test process identity');
      for(const executable of data.executables){const file=path.resolve(project,executable.path);requireTrue(file.startsWith(path.join(project,'src-tauri/target/debug/deps')+path.sep)&&sha(file)===executable.sha256,'Test executable changed');}
    }
  }
  validateCrash(reports.find(row=>row.name==='crash').data);
  requireTrue(rust.tests.includes('canary_scanner_detects_each_encoding_and_accepts_clean_output')&&rust.tests.includes('secrets::lifecycle_tests::queued_secret_commit_rechecks_cancel_epoch_and_expiry_after_real_sqlite_lock'),'Missing leak control or queued secret race');
  const isolation=reports.find(row=>row.name==='isolation').data.runs.find(row=>row.scenario==='isolation');
  requireTrue(isolation?.isolation?.length===3&&isolation.isolation.reduce((sum,row)=>sum+row.cases.length,0)===23,'Missing real caller matrix');
  const ordinary=['list_workspaces','list_configs','read_config','create_config','update_config','exit_app','begin_secret_save'],privateCommands=['claim_secret_request','submit_secret_save','cancel_secret_save'];
  const expectedCallers={'isolation-probe':[...ordinary,...privateCommands],'secret-entry':privateCommands,'owned-secret-entry':[...ordinary,'cross-submit','cross-cancel','repeat-claim']};
  requireTrue(exact(isolation.isolation.map(row=>row.caller),Object.keys(expectedCallers)),'Incorrect native caller identities');
  for(const row of isolation.isolation)requireTrue(row.noBusinessMutation===true&&exact(row.cases.map(item=>item.command),expectedCallers[row.caller])&&row.cases.every(item=>item.denied===true),'Missing exact command/caller denial');
  for(const row of isolation.isolation.filter(row=>row.caller!=='owned-secret-entry'))requireTrue(row.remoteNavigationDenied===true&&row.newWindowDenied===true,'Missing navigation/new-window denial');
  requireTrue(isolation.uiAssertions.includes('main-model-undo-no-canary')&&isolation.canaryScan===true&&isolation.trustedSubmit===true,'Missing current model/undo or legitimate trusted evidence');
  const acceptance=json(path.join(root,bundle.manualFile));requireTrue(acceptance.productionSha256===production.sha256,'Manual build mismatch');
  requireTrue(new Set(acceptance.observations.map(row=>row.id)).size===41&&acceptance.observations.length===41,'Missing manual observation rows');
  const requiredManual=[...uiDefinitions.map((_,index)=>uid(index)),...manualExtras.map(([id])=>id)].sort();
  requireTrue(JSON.stringify(acceptance.observations.map(row=>row.id).sort())===JSON.stringify(requiredManual),'Incorrect manual observation IDs');
  let pending=0;
  for(const row of acceptance.observations){
    requireTrue(bundle.requiredManual.includes(row.id)&&row.origin==='manual'&&['passed','failed','not-run'].includes(row.outcome),'Invalid observation');
    requireTrue(row.outcome!=='failed',`Failed manual observation: ${row.id}`);
    const expected=row.id.startsWith('UIC-')?uiDefinitions[Number(row.id.slice(4))-1]?.resolution:manualExtras.find(([id])=>id===row.id)?.[1];
    requireTrue(row.expected===expected,'Manual expected behavior changed');
    if(row.outcome==='not-run')pending++;else{
      requireTrue(typeof row.tester==='string'&&row.tester.trim().length>=2&&Number.isFinite(Date.parse(row.observedAt))&&Date.parse(row.observedAt)>=Date.parse(production.timestamp)&&Date.parse(row.observedAt)<=Date.now()+60000&&typeof row.notes==='string'&&row.notes.trim().length>=10,`No actual observation details: ${row.id}`);
      requireTrue(row.observed?.matchedExpected===true,`Missing structured observation: ${row.id}`);
      if(row.id==='MANUAL-OFFLINE')requireTrue(row.observed.networkDisconnected===true&&row.observed.cleanAppCache===true&&row.observed.sameConfigRevisionHashAfterRestart===true&&row.observed.windowsVersion&&row.observed.webview2Version,'Missing actual offline/runtime observations');
      if(row.id==='MANUAL-CROSS-USER')requireTrue(/^xyz\.131494\.configcenter\/test\/[a-f0-9]{32}$/.test(row.observed.target)&&/^S-1-/.test(row.observed.ownerSid)&&/^S-1-/.test(row.observed.otherSid)&&row.observed.ownerSid!==row.observed.otherSid&&row.observed.otherUserDenied===true&&row.observed.ownerReadback===true&&row.observed.cleaned===true,'Missing genuine different-user scope evidence');
    }
  }
  for(const row of bundle.coverage){
    requireTrue(row.refs.length+row.manualIds.length>0,`Unsubstantiated coverage: ${row.id}`);
    requireTrue(row.refs.every(ref=>bundle.reports.some(report=>report.path===ref))&&row.manualIds.every(id=>acceptance.observations.some(item=>item.id===id)),`Missing coverage evidence: ${row.id}`);
    requireTrue(JSON.stringify(row.cases)===JSON.stringify(edgeCases[row.id]??[])&&row.cases.every(item=>casePassed(item,reports)),`Missing specific executed case for ${row.id}`);
    requireTrue(exact(row.refs,(edgeRefs[row.id]??[]).map(name=>`${name}.json`))&&exact(row.manualIds,row.id.startsWith('UIC-')?[row.id]:row.id==='EDGE-20'?['MANUAL-CROSS-USER']:[]),'Coverage reference identity changed');
  }
  if(final){
    requireTrue(pending===0,`${pending} real default-build/manual observations remain not-run`);
    const measurements=json(path.join(root,'measurements.json'));
    const matrix=[320,375,414,768,1366,1440].flatMap(width=>[125,150,200].map(scale=>`${width}/${scale}`));
    requireTrue(measurements.productionSha256===production.sha256&&measurements.outcome==='passed'&&exact(measurements.observations.map(row=>`${row.widthCssPx}/${row.windowsScalingPercent}`),matrix),'Missing unique width/scaling measurements');
    for(const row of measurements.observations)requireTrue(row.pageHorizontalOverflow===false&&row.smallestTargetPx>=44&&row.actionsReachable===true&&row.keyboardPass===true,'Failing measured layout/keyboard predicate');
    const requiredContrast=['body-text','muted-text','error-text','primary-button-text','input-boundary','keyboard-focus'];
    requireTrue(requiredContrast.every(element=>measurements.contrastMeasurements.some(row=>row.element===element)),'Missing required contrast elements');
    for(const measurement of measurements.contrastMeasurements){requireTrue(['text','boundary','focus'].includes(measurement.kind),'Invalid contrast kind');const ratio=contrast(measurement.foreground,measurement.background);requireTrue(ratio>=(measurement.kind==='text'?4.5:3)&&Number.isFinite(measurement.ratio)&&Math.abs(measurement.ratio-ratio)<0.03,'Missing or failing measured contrast');}
  }
  return {outcome:pending?'automated-passed-manual-pending':'passed',automatedReports:reports.length,edgeMappings:22,uiMappings:37,pendingManual:pending,phaseComplete:final&&pending===0};
}
if(process.argv[1]&&path.resolve(process.argv[1])===fileURLToPath(import.meta.url)){
  try{const mode=process.argv[2],root=path.resolve(process.argv[3]??'artifacts/phase-01');requireTrue(['--collect','--automated-only','--final'].includes(mode),'Use --collect, --automated-only or --final');if(mode==='--collect')collect(root);console.log(JSON.stringify(validateEvidence(root,mode==='--final'),null,2));}catch(error){console.error(error.message);process.exitCode=1;}
}
