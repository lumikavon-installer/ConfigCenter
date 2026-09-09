interface VersionedModel { getVersionId():number; isDisposed():boolean }
export async function runCurrentValidation<T>(model:VersionedModel,alive:()=>boolean,work:()=>Promise<T>,accept:(value:T)=>void,reject:(error:unknown)=>void):Promise<boolean>{
  const version=model.getVersionId();
  const current=()=>alive()&&!model.isDisposed()&&model.getVersionId()===version;
  try{const value=await work();if(current()){accept(value);return true;}}
  catch(error){if(current()){reject(error);return true;}}
  return false;
}
