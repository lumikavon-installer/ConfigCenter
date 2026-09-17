// Only compiled into native-test. Every call originates in this real WebView.
(async()=>{
  const pause=ms=>new Promise(r=>setTimeout(r,ms));await pause(300);
  const commands=__COMMANDS__,cases=[];
  const id='00000000000000000000000000000000';
  const request={workspaceId:id,configId:id,correlationId:id,name:'unauthorized',format:'json',body:'{}',expectedRevision:null};
  for(const command of commands){
    let denied=false;
    try{await window.__TAURI_INTERNALS__.invoke(command,{workspaceId:id,configId:id,previewId:id,request,declaration:{request,fields:['/credential']},handle:id,input:{handle:id,values:['not-a-secret']}});}
    catch(error){denied=error?.code==='ACCESS_DENIED'||String(error).includes('not allowed');}
    cases.push({command,denied});
  }
  const before=location.href;
  window.open('https://example.invalid/','_blank');
  location.assign('https://example.invalid/');await pause(200);
  await window.__TAURI_INTERNALS__.invoke('native_isolation_report',{cases,navigationStayed:location.href===before});
})();
