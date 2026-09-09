import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import {validateEvidence} from './verify-evidence.mjs';
const source=path.resolve('artifacts/phase-01');
const read=name=>JSON.parse(fs.readFileSync(path.join(source,name),'utf8').replace(/^\uFEFF/,''));
const hash=bytes=>crypto.createHash('sha256').update(bytes).digest('hex').toUpperCase();
function fixture(change){
  const directory=fs.mkdtempSync(path.join(source,'gate-negative-'));
  try{
    for(const entry of fs.readdirSync(source,{withFileTypes:true})){if(entry.isFile()&&/\.(json|stdout|stderr)$/.test(entry.name))fs.copyFileSync(path.join(source,entry.name),path.join(directory,entry.name));}
    const bundle=read('automated-evidence.json');
    for(const report of bundle.reports){const data=read(report.path);for(const run of data.runs??[]){for(const extension of ['json','stdout','stderr']){const relative=run.reportPath.replace(/\.json$/,`.${extension}`),target=path.join(directory,relative);fs.mkdirSync(path.dirname(target),{recursive:true});fs.copyFileSync(path.join(source,relative),target);}}}
    const update=(name,transform)=>{const filename=path.join(directory,name);const value=JSON.parse(fs.readFileSync(filename,'utf8').replace(/^\uFEFF/,''));transform(value);fs.writeFileSync(filename,JSON.stringify(value));return hash(fs.readFileSync(filename));};
    change(directory,update);
  }finally{
    const target=fs.realpathSync(directory);assert.ok(target.startsWith(fs.realpathSync(source)+path.sep)&&path.basename(target).startsWith('gate-negative-'));fs.rmSync(target,{recursive:true});
  }
}
test('complete automated bundle retains explicit manual pending',()=>{const result=validateEvidence(source);assert.equal(result.pendingManual,41);assert.equal(result.phaseComplete,false);});
test('final mode rejects unperformed manual observations',()=>assert.throws(()=>validateEvidence(source,true),/remain not-run/));
test('missing coverage mapping is rejected',()=>fixture((root,update)=>{update('automated-evidence.json',value=>value.coverage.pop());assert.throws(()=>validateEvidence(root),/mapping/);}));
test('zero executed tests cannot pass even with a refreshed report hash',()=>fixture((root,update)=>{const digest=update('rust-default.json',value=>{value.testCount=0;value.tests=[];});update('automated-evidence.json',value=>{value.reports.find(row=>row.name==='rust-default').sha256=digest;});assert.throws(()=>validateEvidence(root),/empty report/);}));
test('changed immutable child report is rejected',()=>fixture((root)=>{const run=read('secrets.json').runs[0];fs.appendFileSync(path.join(root,run.reportPath),' ');assert.throws(()=>validateEvidence(root),/child report changed/);}));
test('native provenance cannot be borrowed for injected vault errors',()=>fixture((root,update)=>{const digest=update('secret-states.json',value=>{value.runs.find(row=>row.scenario.startsWith('secret-failure-')).vaultProvenance='native';});update('automated-evidence.json',value=>{value.reports.find(row=>row.name==='secret-states').sha256=digest;});assert.throws(()=>validateEvidence(root),/mislabeled/);}));
