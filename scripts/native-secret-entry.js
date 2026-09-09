// Compiled-in native-test driver. Canary is created in this trusted renderer only.
(async()=>{
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  for(let i=0;i<400;i++){
    const inputs=[...document.querySelectorAll('input[type=password]')];
    if(inputs.length){
      if(inputs.some(input=>input.autocomplete!=='off'||input.spellcheck))throw Error('PRIVATE_INPUT_OPTIONS');
      if(__MODE__==='cancel'){document.querySelector('button[type=button]').click();return;}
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
