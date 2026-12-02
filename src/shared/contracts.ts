export type ConfigFormat = 'json' | 'yaml';
export interface SecretRef { version: 1; id: string; configId: string; fieldPath: string; keysetId: string; generation: number }
export interface Workspace { id: string; name: string; createdAt: string }
export interface CreateWorkspaceRequest { name: string }
export interface RenameWorkspaceRequest { workspaceId: string; name: string }
export interface DeleteWorkspaceRequest { workspaceId: string }
export interface DeleteConfigRequest { workspaceId: string; configId: string; expectedRevision: string }
export interface ConfigView { datasetId: string; workspaceId: string; configId: string; name: string; format: ConfigFormat; body: string; revisionId: string; parentRevisionId: string | null; bodyHash: string; createdAt: string | null }
export interface SaveRequest { workspaceId: string; configId: string; name: string; format: ConfigFormat; body: string; expectedRevision: string | null; correlationId: string }
export interface Diagnostic { code: string; message: string; line?: number; column?: number }
export interface SafeError { code: string; message: string; diagnostic?: Diagnostic }
export interface SaveOutcomeView { status:'committed'|'pending'|'rejected'|'unknown'; correlationId:string; revisionId:string|null; parentRevisionId:string|null; bodyHash:string|null }
export interface ReadConfigResult { config:ConfigView|null; outcome:SaveOutcomeView|null }
export type ThemePreference = 'system' | 'light' | 'dark';
export interface DesktopSettings { closeToTray:boolean; autostartEnabled:boolean; theme:ThemePreference }
export interface DesktopSettingsInput { closeToTray:boolean; autostartEnabled:boolean; theme:ThemePreference }
export type PreferenceSyncAction = 'status' | 'sync' | 'set_enabled' | 'set_auto_sync';
export interface PreferenceSyncRequest { action:PreferenceSyncAction; enabled?:boolean }
export interface PreferenceSyncView { registered:boolean; enabled:boolean; autoSync:boolean; managerAutoSync:boolean; lastSyncedAt:string|null; errorCode:string|null; running:boolean }
export interface RestInterfaceStatus { enabled:boolean; baseUrl:string|null; accessToken?:string }
export interface AccessTokenView { token:string; path:string }
export interface LocalHttpTestResult { status:number; body:string }
export interface ExportSummary { path:string; spaces:number; configs:number; redacted:number; bytes:number }
export type ImportAction = 'create'|'replace'|'blocked'
export interface ImportConfigPreview { name:string; format:ConfigFormat; action:ImportAction; reason?:string }
export interface ImportSpacePreview { name:string; action:'create'|'existing'; configs:ImportConfigPreview[] }
export interface ImportCounts { spaces:number; spacesCreated:number; created:number; replaced:number; blocked:number; redacted:number }
export interface ImportPreviewView { previewId:string; path:string; sha256:string; bytes:number; spaces:ImportSpacePreview[]; counts:ImportCounts }
export interface ImportResultView { created:number; replaced:number; blocked:number; spacesCreated:number; redacted:number; items:ImportSpacePreview[] }
