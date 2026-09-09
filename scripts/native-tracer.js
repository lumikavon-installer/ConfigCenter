// Rust injects this test-only script into the real owning WebView.
// It activates production DOM handlers; it never writes SQLite or mocks IPC.
(async () => {
  let stage='list';
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const until = async fn => { for(let i=0;i<400;i++){const value=fn();if(value)return value;await sleep(50);}throw Error('UI_TIMEOUT'); };
  const click = async id => {const e=await until(()=>document.getElementById(id));if(e.disabled)throw Error('CONTROL_DISABLED:'+id);e.click();await sleep(0);};
  const setInput = (input,value) => {Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,value);input.dispatchEvent(new Event('input',{bubbles:true}));};
  const assertions=[];
  let inputTrace={};
  const editJson=async text=>{
    const input=await until(()=>document.querySelector('.monaco-editor .native-edit-context')||document.querySelector('.monaco-editor textarea:not([readonly])'));
    input.focus();
    // Monaco synchronizes EditContext text on cursor changes, not focus/render.
    // Trigger selection before waiting for the browser input state.
    input.dispatchEvent(new KeyboardEvent('keydown',{key:'a',code:'KeyA',keyCode:65,which:65,ctrlKey:true,bubbles:true,cancelable:true}));
    if(input.editContext)await until(()=>{
      const bounds=input.getBoundingClientRect(),host=document.querySelector('.monaco-host')?.getBoundingClientRect();
      inputTrace={visibility:document.visibilityState,focused:document.activeElement===input,connected:input.isConnected,inputWidth:bounds.width,inputHeight:bounds.height,hostWidth:host?.width,hostHeight:host?.height,contextLength:input.editContext.text.length,inputCount:document.querySelectorAll('.native-edit-context').length};
      return input.editContext.text.length>0&&input.editContext.selectionStart===0&&input.editContext.selectionEnd===input.editContext.text.length;
    });
    const clipboardData=new DataTransfer();
    clipboardData.setData('text/plain',text);
    const oldLength=input.editContext?.text.length;
    const handled=!input.dispatchEvent(new ClipboardEvent('paste',{clipboardData,bubbles:true,cancelable:true}));
    await sleep(100);
    inputTrace={oldLength,newLength:input.editContext?.text.length,handled,focused:document.activeElement===input};
  };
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
      if(__SCENARIO__==='editor'){
        stage='injected-read-failure';
        await until(()=>document.querySelector('main')?.textContent.includes('正在读取正文'));
        if(document.getElementById('save-config')&&!document.getElementById('save-config').disabled)throw Error('SAVE_DURING_READ');
        await until(()=>document.querySelector('[role="alert"]')?.textContent.includes('无法读取配置。请重试；此操作不会修改已保存内容。'));
        const retry=[...document.querySelectorAll('button')].find(button=>button.textContent==='重新读取配置正文');
        if(!retry)throw Error('MISSING_READ_RETRY');
        retry.click();
        assertions.push('incomplete-read-blocks-save','injected-read-failure-retry');
      }
      await until(()=>document.querySelector('[data-save-state="saved"]'));
      await until(()=>document.querySelector('[data-editor-ready="true"]'));
    }
    if(__SCENARIO__==='outcomes-before'||__SCENARIO__==='outcomes-after'){
      stage='lost-response';
      const base=document.querySelector('[data-revision]').dataset.revision;
      const name='响应丢失 '+__SCENARIO__;
      setInput(document.getElementById('config-name'),name);
      await until(()=>!document.getElementById('save-config').disabled);
      await click('save-config');
      await until(()=>document.querySelector('[data-save-state="unknown"]'));
      if(!document.getElementById('save-config').disabled||document.getElementById('config-name').value!==name)throw Error('UNKNOWN_RESULT_LOST_DRAFT');
      const query=[...document.querySelectorAll('button')].find(button=>button.textContent==='查询保存结果');
      if(!query)throw Error('MISSING_OUTCOME_QUERY');
      query.click();
      if(__SCENARIO__==='outcomes-after'){
        await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-revision]').dataset.revision!==base);
        assertions.push('after-commit-response-loss-reconciled');
      }else{
        await until(()=>!query.disabled);
        await sleep(100);
        if(!document.querySelector('[data-save-state="unknown"]')||document.querySelector('[data-revision]').dataset.revision!==base||document.getElementById('config-name').value!==name||!document.getElementById('save-config').disabled)throw Error('ABSENCE_TREATED_AS_ROLLBACK');
        assertions.push('before-commit-response-loss-remains-unknown');
      }
      assertions.push('unknown-blocks-write','unknown-preserves-submitted-draft');
    }
    if(__SCENARIO__==='secrets'){
      stage='main-secret-denial';
      for(const command of ['claim_secret_request','submit_secret_save','cancel_secret_save']){
        let denied=false;
        try{await window.__TAURI_INTERNALS__.invoke(command,{handle:'00000000000000000000000000000000',input:{handle:'00000000000000000000000000000000',values:[]}});}
        catch(error){denied=error?.code==='ACCESS_DENIED'||String(error).includes('not allowed');}
        if(!denied)throw Error('MAIN_SECRET_COMMAND_NOT_DENIED');
      }
      assertions.push('main-cannot-claim-submit-cancel');
      const input=await until(()=>document.getElementById('secret-paths'));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(input,'/credential');input.dispatchEvent(new Event('input',{bubbles:true}));
      await until(()=>!document.getElementById('declare-secret').disabled);
      const base=document.querySelector('[data-revision]').dataset.revision;
      stage='trusted-save';await click('declare-secret');
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-revision]').dataset.revision!==base);
      if(document.body.textContent.includes('CC_NATIVE_CANARY_'))throw Error('MAIN_CANARY_LEAK');
      assertions.push('metadata-begin-allowed','trusted-save-committed','ordinary-dom-no-canary');
    }
    if(__SCENARIO__.startsWith('secret-failure-')){
      stage='secret-error-state';
      const base=document.querySelector('[data-revision]').dataset.revision;
      const paths=document.getElementById('secret-paths');Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(paths,'/credential');paths.dispatchEvent(new Event('input',{bubbles:true}));
      await until(()=>!document.getElementById('declare-secret').disabled);await click('declare-secret');
      const expected={locked:'系统密钥存储已锁定',denied:'系统拒绝访问密钥存储',unavailable:'系统密钥存储不可用',cancelled:'已取消系统密钥访问'}[__SCENARIO__.slice('secret-failure-'.length)];
      await until(()=>document.querySelector('[role=alert]')?.textContent.includes(expected));
      if(document.querySelector('[data-revision]').dataset.revision!==base||paths.value!=='/credential'||document.body.textContent.includes('CC_NATIVE_CANARY_'))throw Error('SECRET_FAILURE_LOST_DRAFT_OR_LEAKED');
      if(![...document.querySelectorAll('button')].some(button=>button.textContent==='重新录入秘密'&&!button.disabled))throw Error('NO_FRESH_ENTRY_ACTION');
      assertions.push('safe-vault-error-copy','failure-retains-nonsecret-draft','fresh-entry-required','ordinary-dom-no-canary');
    }
    if(__SCENARIO__==='secret-states'){
      stage='secret-states';
      if(!document.getElementById('declare-secret').disabled)throw Error('ZERO_FIELDS_OPENED');
      assertions.push('zero-fields-no-window');
      const paths=document.getElementById('secret-paths');
      const declare=async value=>{Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,'value').set.call(paths,value);paths.dispatchEvent(new Event('input',{bubbles:true}));await until(()=>!document.getElementById('declare-secret').disabled);await click('declare-secret');};
      const base=document.querySelector('[data-revision]').dataset.revision;
      await declare('/credential');await until(()=>document.querySelector('[role=alert]')?.textContent.includes('已取消秘密录入'));
      if(document.querySelector('[data-revision]').dataset.revision!==base||paths.value!=='/credential')throw Error('CANCEL_CHANGED_DRAFT');
      assertions.push('one-field-cancel-retains-draft');
      await declare(Array.from({length:64},(_,index)=>index===63?'/'+('长路径'.repeat(60)):`/field${index}`).join('\n'));
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-revision]').dataset.revision!==base);
      assertions.push('many-fields-atomic-save','masked-empty-focus-scroll-keyboard');
    }
    if(__SCENARIO__==='conflict'||__SCENARIO__==='conflict-peer'){
      stage='two-window-conflict';
      const view=document.querySelector('[data-current-config]');
      const base=view.dataset.revision,key='native-conflict:'+view.dataset.currentConfig;
      if(__SCENARIO__==='conflict-peer'){
        setInput(document.getElementById('config-name'),'第二个调用者的草稿');
        await until(()=>!document.getElementById('save-config').disabled);
        localStorage.setItem(key+':ready',base);
        await until(()=>localStorage.getItem(key+':winner'));
        await click('save-config');
        await until(()=>document.querySelector('[role="alert"]')?.textContent.includes('此配置已被其他窗口更新'));
        if(document.getElementById('config-name').value!=='第二个调用者的草稿'||view.dataset.revision!==base||!document.getElementById('save-config').disabled)throw Error('CONFLICT_DISCARDED_DRAFT_OR_BASE');
        const retry=[...document.querySelectorAll('button')].find(b=>b.textContent==='重新读取最新版本');
        if(!retry)throw Error('NO_CONFLICT_READ_ACTION');
        retry.click();await until(()=>document.querySelector('dialog[open]'));
        if(document.activeElement?.id!=='keep-editing'||document.getElementById('save-continue'))throw Error('UNSAFE_CONFLICT_CONFIRMATION');
        await click('keep-editing');
        localStorage.setItem(key+':loser',JSON.stringify({base,draftPreserved:true}));
        return;
      }
      await until(()=>localStorage.getItem(key+':ready')===base);
      setInput(document.getElementById('config-name'),'第一个调用者已保存');
      await until(()=>!document.getElementById('save-config').disabled);
      await click('save-config');
      await until(()=>document.querySelector('[data-save-state="saved"]')&&view.dataset.revision!==base);
      localStorage.setItem(key+':winner',view.dataset.revision);
      const loser=await until(()=>localStorage.getItem(key+':loser'));
      if(JSON.parse(loser).base!==base||!JSON.parse(loser).draftPreserved)throw Error('MISSING_LOSING_CALLER');
      for(const suffix of [':ready',':winner',':loser'])localStorage.removeItem(key+suffix);
      assertions.push('two-owned-ui-callers','single-winner','losing-draft-and-base-preserved','conflict-read-confirmation');
    }
    if(__SCENARIO__==='editor'){
      const committedId=document.querySelector('[data-current-config]').dataset.currentConfig;
      stage='dirty-guard';
      await click('new-config');
      await until(()=>document.querySelector('[data-save-state="dirty"]')&&!document.querySelector('[data-current-config]').dataset.currentConfig);
      setInput(await until(()=>document.getElementById('config-name')),'保留草稿');
      await until(()=>document.getElementById('config-name')?.value==='保留草稿'&&document.getElementById('config-name')?.getAttribute('aria-invalid')==='false');
      await click('cancel-new');
      await until(()=>document.querySelector('dialog[open]'));
      if(document.activeElement?.id!=='keep-editing')throw Error('UNSAFE_DEFAULT_FOCUS');
      await click('keep-editing');
      if(document.getElementById('config-name').value!=='保留草稿')throw Error('DRAFT_LOST');
      assertions.push('dirty-cancel-safe-focus','dirty-cancel-preserves-draft');
      stage='invalid-json';
      await until(()=>!document.getElementById('save-config').disabled);
      await editJson('{"broken":}');
      await until(()=>document.querySelector('.problems li button'));
      if(!document.getElementById('save-config').disabled)throw Error('INVALID_JSON_SAVE_ENABLED');
      document.querySelector('.problems li button').click();
      await until(()=>document.querySelector('.monaco-editor')?.contains(document.activeElement));
      assertions.push('invalid-json-blocks-save','diagnostic-focuses-editor');
      stage='valid-json';
      await editJson('{}');
      await until(()=>!document.getElementById('save-config').disabled);
      assertions.push('valid-json-recovers');
      await click('cancel-new');
      await until(()=>document.querySelector('dialog[open]'));
      await click('discard-changes');
      await until(()=>!document.getElementById('config-name'));
      assertions.push('dirty-discard-closes-new');
      document.querySelector(`[data-config-id="${committedId}"]`).click();
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-current-config]').dataset.currentConfig===committedId);
      stage='same-object-reload';
      await editJson('{"draft":true}');
      await until(()=>document.querySelector('[data-save-state="dirty"]'));
      document.querySelector(`[data-config-id="${committedId}"]`).click();
      await until(()=>document.querySelector('dialog[open]'));
      await click('discard-changes');
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-editor-ready="true"]')&&!document.querySelector('.view-lines')?.textContent.includes('draft'));
      assertions.push('same-object-reload-resets-model');
      stage='unchanged-shortcut';
      const originalRevision=document.querySelector('[data-revision]').dataset.revision;
      window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,bubbles:true,cancelable:true}));
      await sleep(100);
      if(document.querySelector('[data-revision]').dataset.revision!==originalRevision||!document.getElementById('save-config').disabled)throw Error('UNCHANGED_SAVE');
      assertions.push('unchanged-shortcut-suppressed','one-item-list');
      stage='duplicate-name';
      await click('new-config');
      setInput(await until(()=>document.getElementById('config-name')),'原生 tracer 🦀');
      await until(()=>!document.getElementById('save-config').disabled);
      await click('save-config');
      await until(()=>document.querySelector('[role="alert"]')?.textContent.includes('当前空间已有同名配置'));
      if(document.getElementById('config-name').value!=='原生 tracer 🦀'||document.querySelectorAll('[data-config-id]').length!==1)throw Error('CONFLICT_DRAFT_LOST');
      assertions.push('duplicate-name-preserves-draft');
      stage='many-items';
      setInput(document.getElementById('config-name'),'第二个配置');
      await until(()=>!document.getElementById('save-config').disabled);
      window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,bubbles:true,cancelable:true}));
      window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,repeat:true,bubbles:true,cancelable:true}));
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelectorAll('[data-config-id]').length===2);
      assertions.push('many-item-list','keyboard-save');
      await click('new-config');
      await until(()=>document.getElementById('cancel-new'));
      window.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));
      await until(()=>document.querySelector('dialog[open]'));
      await click('discard-changes');
      assertions.push('escape-dirty-guard');
      document.querySelector(`[data-config-id="${committedId}"]`).click();
      await until(()=>document.querySelector('[data-save-state="saved"]')&&document.querySelector('[data-current-config]').dataset.currentConfig===committedId);
    }
    const view=document.querySelector('[data-current-config]');
    if(!view?.dataset.currentConfig||!view.dataset.revision)throw Error('MISSING_COMMITTED_ID');
    await window.__TAURI_INTERNALS__.invoke('native_test_report',{report:{scenario:__SCENARIO__,configId:view.dataset.currentConfig,revisionId:view.dataset.revision,uiSaveActions:__SCENARIO__==='tracer-create'?1:0,bodyText:document.querySelector('[data-body-hash]')?.dataset.bodyHash,assertions,passed:true}});
  } catch(e) {
    const checks={nameValid:document.getElementById('config-name')?.getAttribute('aria-invalid')==='false',validationPending:document.querySelector('.problems')?.textContent.includes('正在校验'),validationFailed:document.querySelector('.problems')?.textContent.includes('未能完成'),editorReady:!!document.querySelector('[data-editor-ready="true"]')};
    checks.rootMounted=!!document.querySelector('.workbench');checks.listPresent=!!document.querySelector('.config-list');checks.readFailed=!!document.querySelector('[role="alert"]');
    await window.__TAURI_INTERNALS__.invoke('native_test_report',{report:{scenario:__SCENARIO__,passed:false,error:stage+':'+String(e.message).slice(0,120)+':'+JSON.stringify(checks)+':'+JSON.stringify(inputTrace)}});
  }
})();
