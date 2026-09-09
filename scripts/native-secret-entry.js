// Compiled-in native-test driver. Canary is created in this trusted renderer only.
(async()=>{
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  for(let i=0;i<400;i++){
    const inputs=[...document.querySelectorAll('input[type=password]')];
    if(inputs.length){
      if(inputs.some(input=>input.autocomplete!=='off'||input.spellcheck))throw Error('PRIVATE_INPUT_OPTIONS');
      for(const input of inputs){input.value='CC_NATIVE_CANARY_'+crypto.randomUUID();input.dispatchEvent(new Event('input',{bubbles:true}));}
      document.querySelector('form').requestSubmit();return;
    }
    await pause(50);
  }
  throw Error('TRUSTED_ENTRY_TIMEOUT');
})();
