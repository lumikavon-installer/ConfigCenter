export interface SecretRef { version: 1; id: string; configId: string; fieldPath: string; keysetId: string; generation: number }
export interface Workspace { id: string; name: string }
export interface ConfigView { datasetId: string; workspaceId: string; configId: string; name: string; format: 'json'; body: string; revisionId: string; parentRevisionId: string | null; bodyHash: string; createdAt: string | null }
export interface SaveRequest { workspaceId: string; configId: string; name: string; format: 'json'; body: string; expectedRevision: string | null; correlationId: string }
export interface Diagnostic { code: string; message: string; line?: number; column?: number }
export interface SafeError { code: string; message: string; diagnostic?: Diagnostic }
export interface SaveOutcomeView { status:'committed'|'pending'|'rejected'|'unknown'; correlationId:string; revisionId:string|null; parentRevisionId:string|null; bodyHash:string|null }
export interface ReadConfigResult { config:ConfigView|null; outcome:SaveOutcomeView|null }
