// Downloads are inspected as data. No lifecycle/build script is executed here.
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { gunzipSync } from 'node:zlib';
const npmSources = { '@tauri-apps/api':'tauri-apps/tauri', '@tauri-apps/cli':'tauri-apps/tauri', 'monaco-editor':'microsoft/monaco-editor', react:'react/react', 'react-dom':'react/react', '@types/react':'DefinitelyTyped/DefinitelyTyped', '@types/react-dom':'DefinitelyTyped/DefinitelyTyped', '@vitejs/plugin-react':'vitejs/vite-plugin-react', typescript:'microsoft/TypeScript', vite:'vitejs/vite' };
const crates = { tauri:['2.11.5','tauri-apps/tauri'], 'tauri-build':['2.6.3','tauri-apps/tauri'], sqlx:['0.9.0','transact-rs/sqlx'], 'libsqlite3-sys':['0.37.0','rusqlite/rusqlite'], tokio:['1.53.1','tokio-rs/tokio'], serde:['1.0.229','serde-rs/serde'], serde_json:['1.0.151','serde-rs/json'], sha2:['0.11.0','RustCrypto/hashes'], getrandom:['0.4.3','rust-random/getrandom'], 'tauri-plugin-single-instance':['2.4.4','tauri-apps/plugins-workspace'] };
async function fetchBytes(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(60000) });
  if (!response.ok) throw new Error(`HTTP ${response.status}: ${url}`);
  return Buffer.from(await response.arrayBuffer());
}
function archiveFiles(gzip) {
  const bytes = gunzipSync(gzip), files = new Map();
  for (let pos=0; pos+512<=bytes.length;) {
    const name=bytes.subarray(pos,pos+100).toString().replace(/\0.*$/s,''), size=parseInt(bytes.subarray(pos+124,pos+136).toString().replace(/\0.*$/s,'').trim(),8)||0;
    if (!name) break;
    files.set(name,bytes.subarray(pos+512,pos+512+size)); pos+=512+Math.ceil(size/512)*512;
  }
  return files;
}
function integrity(bytes, expected, algorithm='sha256') {
  const actual=createHash(algorithm).update(bytes).digest(algorithm==='sha256'?'hex':'base64');
  if(actual!==expected) throw new Error('INTEGRITY_MISMATCH');
}
const report={timestamp:new Date().toISOString(),node:process.version,npmRequired:'11.7.0',npm:[],crates:[],status:'running'};
const secretsOnly=process.argv.includes('--secrets');
Object.assign(crates,{windows:['0.62.2','microsoft/windows-rs'],'aes-gcm':['0.11.1','RustCrypto/AEADs'],zeroize:['1.9.0','RustCrypto/utils']});
await mkdir('artifacts/phase-01',{recursive:true});
try {
  const manifest=JSON.parse(await readFile('package.json','utf8'));
  npmSources.dompurify='cure53/DOMPurify';
  for(const [name,version] of Object.entries({...manifest.dependencies,...manifest.devDependencies,...manifest.overrides})) {
    if(secretsOnly) continue;
    const meta=JSON.parse(await fetchBytes(`https://registry.npmjs.org/${name}/${version}`));
    const repo=typeof meta.repository==='string'?meta.repository:meta.repository?.url;
    if(!repo?.toLowerCase().includes(npmSources[name].toLowerCase())) throw new Error(`SOURCE_MISMATCH: ${name}`);
    const tar=await fetchBytes(meta.dist.tarball), [algorithm,...value]=meta.dist.integrity.split('-');
    integrity(tar,value.join('-'),algorithm);
    const packedFile=[...archiveFiles(tar)].find(([path]) => /^[^/]+\/package\.json$/.test(path));
    if(!packedFile) throw new Error(`MISSING_PACKAGE_MANIFEST: ${name}`);
    const packed=JSON.parse(packedFile[1]);
    if(packed.name!==name||packed.version!==version) throw new Error(`ARCHIVE_IDENTITY_MISMATCH: ${name}`);
    report.npm.push({name,version,repo,integrity:meta.dist.integrity,scripts:packed.scripts??{},peers:packed.peerDependencies??{},engines:packed.engines??{}});
    console.log(`verified npm ${name}@${version}`);
  }
  for(const [name,[version,source]] of Object.entries(crates)) {
    if(secretsOnly&&!['windows','aes-gcm','zeroize'].includes(name)) continue;
    const route=name.length===3?`3/${name[0]}/${name}`:`${name.slice(0,2)}/${name.slice(2,4)}/${name}`;
    const entries=(await fetchBytes(`https://index.crates.io/${route}`)).toString().trim().split('\n').map(JSON.parse);
    const index=entries.find(x=>x.vers===version&&!x.yanked); if(!index)throw new Error(`MISSING_OR_YANKED: ${name}@${version}`);
    const tar=await fetchBytes(`https://static.crates.io/crates/${name}/${name}-${version}.crate`); integrity(tar,index.cksum);
    const files=archiveFiles(tar), cargo=files.get(`${name}-${version}/Cargo.toml`)?.toString();
    // The official launchbadge/sqlx repository redirects to transact-rs/sqlx
    // (GitHub repository 230595891); the published archive retains the old URL.
    const sourceMatches=cargo?.toLowerCase().includes(source.toLowerCase()) || (name==='sqlx' && cargo?.includes('https://github.com/launchbadge/sqlx'));
    if(!sourceMatches)throw new Error(`SOURCE_MISMATCH: ${name}`);
    const scripts=[...files].filter(([path])=>path.endsWith('/build.rs')).map(([path,data])=>({path,sha256:createHash('sha256').update(data).digest('hex'),source:data.toString()}));
    report.crates.push({name,version,source,checksum:index.cksum,rustVersion:index.rust_version,buildScripts:scripts});
    console.log(`verified crate ${name}@${version}`);
  }
  report.status='verified';
} catch(error) { report.status='failed';report.error=error.message;process.exitCode=1;console.error(error.message); }
await writeFile(`artifacts/phase-01/dependency-preflight${secretsOnly?'-secrets':''}.json`,JSON.stringify(report,null,2)+'\n');
