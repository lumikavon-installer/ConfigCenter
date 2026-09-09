import test from 'node:test';
import assert from 'node:assert/strict';
import {runCurrentValidation} from './validation-state.ts';
const deferred=()=>{let resolve,reject;const promise=new Promise((yes,no)=>{resolve=yes;reject=no});return {promise,resolve,reject};};
test('out-of-order old worker success and failure cannot replace newer diagnostics',async()=>{
  for(const oldFails of [false,true]){
    let version=1,published=[];const model={getVersionId:()=>version,isDisposed:()=>false},old=deferred(),fresh=deferred();
    const accept=value=>published.push(value),reject=()=>published.push('error');
    const first=runCurrentValidation(model,()=>true,()=>old.promise,accept,reject);
    version=2;const second=runCurrentValidation(model,()=>true,()=>fresh.promise,accept,reject);
    fresh.resolve('new-invalid-json');assert.equal(await second,true);
    oldFails?old.reject(Error('old-worker-failure')):old.resolve('old-valid-json');
    assert.equal(await first,false);assert.deepEqual(published,['new-invalid-json']);
  }
});
test('disposed or unmounted editor never publishes a late worker result',async()=>{
  for(const disposed of [true,false]){
    let alive=true,dead=false;const task=deferred();let calls=0;
    const pending=runCurrentValidation({getVersionId:()=>1,isDisposed:()=>dead},()=>alive,()=>task.promise,()=>calls++,()=>calls++);
    if(disposed)dead=true;else alive=false;task.resolve([]);assert.equal(await pending,false);assert.equal(calls,0);
  }
});
