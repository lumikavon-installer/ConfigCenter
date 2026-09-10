// Compiled-in native-test driver. Canary is created in this trusted renderer only.
(async()=>{
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  for(let i=0;i<400;i++){
    const inputs=[...document.querySelectorAll('input[type=password]')];
    if(inputs.length){
      if(inputs.some(input=>input.autocomplete!=='off'||input.spellcheck))throw Error('PRIVATE_INPUT_OPTIONS');
      if(__MODE__==='cancel'){document.querySelector('button[type=button]').click();return;}
      if(__MODE__==='isolation'){
        const id='00000000000000000000000000000000',request={workspaceId:id,configId:id,correlationId:id,name:'unauthorized',format:'json',body:'{}',expectedRevision:null},cases=[];
        for(const command of ['list_workspaces','list_configs','read_config','create_config','update_config','exit_app','begin_secret_save','open_devtools','show_context_menu','cross-submit','cross-cancel','repeat-claim']){
          const actual={'cross-submit':'submit_secret_save','cross-cancel':'cancel_secret_save','repeat-claim':'claim_secret_request'}[command]||command;let denied=false;
          try{await window.__TAURI_INTERNALS__.invoke(actual,{workspaceId:id,configId:id,request,declaration:{request,fields:['/credential']},handle:id,input:{handle:id,values:[]}});}
          catch(error){denied=error?.code==='ACCESS_DENIED'||String(error).includes('not allowed')||(command==='repeat-claim'&&error?.code==='SECRET_BOUNDARY');}
          if(!denied)throw Error('TRUSTED_CROSS_TARGET_ALLOWED');cases.push({command,denied});
        }
        await window.__TAURI_INTERNALS__.invoke('native_isolation_report',{cases,navigationStayed:true});
      }
      if(__MODE__==='states'){
        if(inputs.length!==64)throw Error('MISSING_MANY_FIELDS');
        document.querySelector('form').requestSubmit();await pause(100);
        if(!document.querySelector('[role=alert]')?.textContent.includes('请录入已声明字段')||document.activeElement!==inputs[0])throw Error('EMPTY_VALUE_STATE');
        inputs.at(-1).scrollIntoView();
        const footer=document.querySelector('footer').getBoundingClientRect();
        if(footer.bottom>innerHeight||footer.top<0||document.documentElement.scrollWidth>innerWidth)throw Error('SECRET_OVERFLOW');
      }
      for(const input of inputs){input.value='CC_NATIVE_CANARY_'+crypto.randomUUID();input.dispatchEvent(new Event('input',{bubbles:true}));}
      if(__MODE__==='states')window.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,bubbles:true,cancelable:true}));else document.querySelector('form').requestSubmit();return;
    }
    await pause(50);
  }
  throw Error('TRUSTED_ENTRY_TIMEOUT');
})();
