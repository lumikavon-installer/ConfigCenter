// Rust injects this test-only script into the real owning WebView.
// It activates production DOM handlers; it never writes SQLite or mocks IPC.
(async () => {
  let stage='list';
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const until = async fn => { for(let i=0;i<400;i++){const value=fn();if(value)return value;await sleep(50);}throw Error('UI_TIMEOUT'); };
  const click = async id => {const e=await until(()=>document.getElementById(id));if(e.disabled)throw Error('CONTROL_DISABLED:'+id);e.click();};
  const setInput = (input,value) => {Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,value);input.dispatchEvent(new Event('input',{bubbles:true}));};
  try {
    await until(()=>document.querySelector('[data-list-ready="true"]'));
    if (__SCENARIO__==='tracer-create') {
      if(document.querySelectorAll('[data-config-id]').length!==0)throw Error('DATASET_NOT_EMPTY');
      await click('new-config');
      stage='name';
      setInput(await until(()=>document.getElementById('config-name')),'原生 tracer 🦀');
      await until(()=>document.querySelector('[data-editor-ready="true"]'));
      stage='validation';
      await until(()=>!document.getElementById('save-config').disabled);
      await click('save-config');
      stage='save';
      await until(()=>document.querySelector('[data-save-state="saved"]'));
    } else {
      const row=await until(()=>document.querySelector('[data-config-id]'));
      row.click();
      await until(()=>document.querySelector('[data-save-state="saved"]'));
      await until(()=>document.querySelector('[data-editor-ready="true"]'));
    }
    if(__SCENARIO__==='editor'){
      stage='dirty-guard';
      await click('new-config');
      setInput(await until(()=>document.getElementById('config-name')),'保留草稿');
      await click('cancel-new');
      await until(()=>document.querySelector('dialog[open]'));
      if(document.activeElement?.id!=='keep-editing')throw Error('UNSAFE_DEFAULT_FOCUS');
      await click('keep-editing');
      if(document.getElementById('config-name').value!=='保留草稿')throw Error('DRAFT_LOST');
    }
    const view=document.querySelector('[data-current-config]');
    if(!view?.dataset.currentConfig||!view.dataset.revision)throw Error('MISSING_COMMITTED_ID');
    await window.__TAURI_INTERNALS__.invoke('native_test_report',{report:{scenario:__SCENARIO__,configId:view.dataset.currentConfig,revisionId:view.dataset.revision,uiSaveActions:__SCENARIO__==='tracer-create'?1:0,bodyText:document.querySelector('[data-body-hash]')?.dataset.bodyHash,passed:true}});
  } catch(e) {
    const checks={nameValid:document.getElementById('config-name')?.getAttribute('aria-invalid')==='false',validationPending:document.querySelector('.problems')?.textContent.includes('正在校验'),validationFailed:document.querySelector('.problems')?.textContent.includes('未能完成'),editorReady:!!document.querySelector('[data-editor-ready="true"]')};
    checks.rootMounted=!!document.querySelector('.workbench');checks.listPresent=!!document.querySelector('.config-list');checks.readFailed=!!document.querySelector('[role="alert"]');
    await window.__TAURI_INTERNALS__.invoke('native_test_report',{report:{scenario:__SCENARIO__,passed:false,error:stage+':'+String(e.message).slice(0,120)+':'+JSON.stringify(checks)+':'+document.querySelector('[data-validation-failure]')?.dataset.validationFailure}});
  }
})();
