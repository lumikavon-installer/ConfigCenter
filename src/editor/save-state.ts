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
export function reduceSaveState(state:SaveState,_event:SaveEvent):SaveState {return state;}
