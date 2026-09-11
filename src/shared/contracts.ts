export type ConfigFormat = 'json' | 'yaml';
export interface SecretRef { version: 1; id: string; configId: string; fieldPath: string; keysetId: string; generation: number }
export interface Workspace { id: string; name: string; createdAt: string }
export interface CreateWorkspaceRequest { name: string }
export interface RenameWorkspaceRequest { workspaceId: string; name: string }
export interface DeleteWorkspaceRequest { workspaceId: string }
export interface ConfigView { datasetId: string; workspaceId: string; configId: string; name: string; format: ConfigFormat; body: string; revisionId: string; parentRevisionId: string | null; bodyHash: string; createdAt: string | null }
export interface SaveRequest { workspaceId: string; configId: string; name: string; format: ConfigFormat; body: string; expectedRevision: string | null; correlationId: string }
export interface Diagnostic { code: string; message: string; line?: number; column?: number }
export interface SafeError { code: string; message: string; diagnostic?: Diagnostic }
export interface SaveOutcomeView { status:'committed'|'pending'|'rejected'|'unknown'; correlationId:string; revisionId:string|null; parentRevisionId:string|null; bodyHash:string|null }
export interface ReadConfigResult { config:ConfigView|null; outcome:SaveOutcomeView|null }
export interface DesktopSettings { closeToTray:boolean; autostartEnabled:boolean; idleTimeoutSeconds:number; passwordConfigured:boolean; locked:boolean }
export interface DesktopSettingsInput { closeToTray:boolean; autostartEnabled:boolean; idleTimeoutSeconds:number }
export interface RestInterfaceStatus { enabled:boolean; baseUrl:string|null; accessToken?:string }
export interface LocalHttpTestResult { status:number; body:string }
