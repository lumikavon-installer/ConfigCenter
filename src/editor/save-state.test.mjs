import test from 'node:test';
import assert from 'node:assert/strict';
import {reduceSaveState} from './save-state.ts';
const snapshot={workspaceId:'space',configId:'config',name:'name',format:'json',body:'{}',expectedRevision:'base',correlationId:'op',bodyHash:'hash'};
const view={...snapshot,datasetId:'dataset',revisionId:'new',parentRevisionId:'base',createdAt:null};
const initial={status:'dirty',submitted:null,committed:null};
const saving=()=>reduceSaveState(initial,{type:'submit',snapshot});
const unknown=()=>reduceSaveState(saving(),{type:'failure',code:'OUTCOME_UNKNOWN'});
const receipt={status:'committed',correlationId:'op',revisionId:'new',parentRevisionId:'base',bodyHash:'hash'};
test('submitted snapshot is immutable and duplicate actions do not replace it',()=>{
  const state=saving();assert.equal(state.status,'saving');assert.deepEqual(state.submitted,snapshot);assert.ok(Object.isFrozen(state.submitted));
  assert.equal(reduceSaveState(state,{type:'submit',snapshot:{...snapshot,body:'[]'}}),state);
  assert.equal(reduceSaveState(state,{type:'edit',dirty:true}),state);
  assert.equal(reduceSaveState({...initial,status:'clean'},{type:'submit',snapshot}).status,'clean');
});
test('conflict and known rollback preserve the submitted base and draft',()=>{
  for(const [code,status] of [['REVISION_CONFLICT','conflict'],['DB_BUSY','knownFailure']]){
    const state=reduceSaveState(saving(),{type:'failure',code});assert.equal(state.status,status);assert.deepEqual(state.submitted,snapshot);
  }
});
test('missing pending or mismatched receipt never establishes rollback or success',()=>{
  for(const outcome of [null,{...receipt,status:'unknown'},{...receipt,status:'pending'},{...receipt,correlationId:'other'},{...receipt,parentRevisionId:'other'},{...receipt,bodyHash:'other'}]){
    const state=reduceSaveState(unknown(),{type:'outcome',result:{config:view,outcome}});assert.equal(state.status,'unknownOutcome');assert.deepEqual(state.submitted,snapshot);
  }
  const reading=reduceSaveState(unknown(),{type:'query'});
  assert.equal(reduceSaveState(reading,{type:'queryFailed'}).status,'unknownOutcome');
});
test('exact receipt after lost response confirms only that operation',()=>{
  assert.equal(reduceSaveState(unknown(),{type:'outcome',result:{config:view,outcome:receipt}}).status,'clean');
  const later={...view,revisionId:'later',parentRevisionId:'new'};
  const state=reduceSaveState(unknown(),{type:'outcome',result:{config:later,outcome:receipt}});
  assert.equal(state.status,'conflict');assert.equal(state.errorCode,'COMMITTED_DIVERGED');assert.deepEqual(state.submitted,snapshot);
});
test('conclusive rejection permits explicit fresh submission; cancel leaves state untouched',()=>{
  const rejected=reduceSaveState(unknown(),{type:'outcome',result:{config:null,outcome:{...receipt,status:'rejected'}}});
  assert.equal(rejected.status,'knownFailure');
  assert.equal(reduceSaveState(rejected,{type:'cancelDiscard'}),rejected);
  assert.equal(reduceSaveState(rejected,{type:'submit',snapshot:{...snapshot,correlationId:'fresh'}}).submitted.correlationId,'fresh');
});
