import type {ConfigView,SaveRequest,ReadConfigResult} from '../shared/contracts';
export type SubmittedSnapshot=Readonly<SaveRequest & {bodyHash:string}>;
export interface SaveState {
  status:'clean'|'dirty'|'saving'|'conflict'|'knownFailure'|'unknownOutcome'|'reading';
  submitted:SubmittedSnapshot|null;
  committed:ConfigView|null;
  errorCode?:string;
}
export type SaveEvent=
  | {type:'submit';snapshot:SubmittedSnapshot}
  | {type:'edit';dirty:boolean}
  | {type:'success';view:ConfigView}
  | {type:'failure';code:string}
  | {type:'outcome';result:ReadConfigResult}
  | {type:'reset';dirty:boolean}
  | {type:'query'|'queryFailed'|'cancelDiscard'};
const uncertain=(state:SaveState):SaveState=>({...state,status:'unknownOutcome',errorCode:'OUTCOME_UNKNOWN'});
export function reduceSaveState(state:SaveState,event:SaveEvent):SaveState {
  switch(event.type){
    case 'reset':return {status:event.dirty?'dirty':'clean',submitted:null,committed:null};
    case 'cancelDiscard':return state;
    case 'edit':return ['saving','reading','unknownOutcome','conflict'].includes(state.status)?state:{...state,status:event.dirty?'dirty':'clean'};
    case 'submit':return !['dirty','knownFailure'].includes(state.status)?state:{status:'saving',submitted:Object.freeze({...event.snapshot}),committed:null};
    case 'failure':
      if(state.status!=='saving')return state;
      if(event.code==='REVISION_CONFLICT')return {...state,status:'conflict',errorCode:event.code};
      if(['DB_BUSY','DISK_WRITE_FAILED','INVALID_JSON','JSON_LIMIT','INVALID_NAME','NAME_CONFLICT','SECRET_BOUNDARY','VALIDATION_FAILED','CLOSED','ACCESS_DENIED'].includes(event.code))return {...state,status:'knownFailure',errorCode:event.code};
      return uncertain(state);
    case 'query':return state.status==='unknownOutcome'?{...state,status:'reading'}:state;
    case 'queryFailed':return state.status==='reading'?uncertain(state):state;
    case 'success':{
      if(state.status!=='saving'||!state.submitted)return state;
      const s=state.submitted,v=event.view;
      if(v.configId!==s.configId||v.workspaceId!==s.workspaceId||v.parentRevisionId!==s.expectedRevision||v.bodyHash!==s.bodyHash||v.body!==s.body)return uncertain(state);
      return {...state,status:'clean',committed:v,errorCode:undefined};
    }
    case 'outcome':{
      if(!['unknownOutcome','reading'].includes(state.status)||!state.submitted)return state;
      const s=state.submitted,o=event.result.outcome,v=event.result.config;
      if(!o||o.correlationId!==s.correlationId)return uncertain(state);
      if(o.status==='rejected')return {...state,status:'knownFailure',errorCode:'CONFIRMED_REJECTION'};
      if(o.status!=='committed'||!o.revisionId||o.parentRevisionId!==s.expectedRevision||o.bodyHash!==s.bodyHash)return uncertain(state);
      if(!v||v.configId!==s.configId||v.workspaceId!==s.workspaceId||v.revisionId!==o.revisionId||v.bodyHash!==o.bodyHash||v.body!==s.body)return {...state,status:'conflict',errorCode:'COMMITTED_DIVERGED'};
      return {...state,status:'clean',committed:v,errorCode:undefined};
    }
  }
}
