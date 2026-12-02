import { useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import * as monaco from "monaco-editor/editor/editor.api";
import {
  jsonDefaults,
  getWorker,
  type IJSONWorker,
} from "monaco-editor/languages/features/json/register";
import EditorWorker from "monaco-editor/editor/editor.worker?worker";
import JsonWorker from "monaco-editor/languages/features/json/json.worker?worker";
import { parseDocument } from "yaml";
import type {
  AccessTokenView,
  ConfigFormat,
  ConfigView,
  CreateWorkspaceRequest,
  DeleteConfigRequest,
  DeleteWorkspaceRequest,
  DesktopSettings,
  DesktopSettingsInput,
  Diagnostic,
  ExportSummary,
  ImportPreviewView,
  ImportResultView,
  LocalHttpTestResult,
  PreferenceSyncRequest,
  PreferenceSyncView,
  ReadConfigResult,
  RenameWorkspaceRequest,
  RestInterfaceStatus,
  SafeError,
  SaveRequest,
  Workspace,
} from "../shared/contracts";
import {
  blockNativeContextMenu,
  dragTitlebar,
  resizeDirections,
  resizeWindow,
  withDesktopWindow,
} from "../shared/desktop";
import "./tokens.css";
import { reduceSaveState, type SaveEvent, type SaveState } from "./save-state";
import { runCurrentValidation } from "./validation-state";
import { ContextMenu, type ContextMenuItem } from "./context-menu";
import { ApiExampleTabs, type ApiExampleSection } from "./api-example-tabs";

self.MonacoEnvironment = {
  getWorker: (_id, label) =>
    label === "json" ? new JsonWorker() : new EditorWorker(),
};
jsonDefaults.setDiagnosticsOptions({
  validate: true,
  allowComments: false,
  trailingCommas: "error",
  enableSchemaRequest: false,
  schemas: [],
});
const newId = () => crypto.randomUUID().replaceAll("-", "");
const message: Record<string, string> = {
  NAME_CONFLICT: "当前空间已有同名配置。请修改名称后重试。",
  NOT_FOUND: "未找到该配置。可能已被其他窗口删除，请刷新列表后重试。",
  DB_BUSY: "数据库正忙，本次未保存。请稍后重试，草稿仍保留。",
  DISK_WRITE_FAILED:
    "无法写入本地数据。请检查磁盘空间和访问权限后重试，草稿仍保留。",
  OUTCOME_UNKNOWN:
    "暂时无法确认保存结果。请重新读取已保存状态；当前草稿仍保留。",
  INVALID_JSON: "JSON 格式不完整或无效。请修复后保存。",
  JSON_LIMIT: "JSON 正文不能超过 1 MiB。",
  INVALID_YAML: "YAML 格式不完整或无效。请修复后保存。",
  YAML_LIMIT: "YAML 正文不能超过 1 MiB，且只能包含一个文档。",
  INVALID_NAME: "名称须为 1–128 个字符，不能含控制字符。",
  REVISION_CONFLICT:
    "此配置已被其他窗口更新，本次更改未保存。草稿仍保留；请重新读取最新版本后再编辑。",
  OPERATION_REUSED: "本次提交标识已使用。请查询保存结果，勿重复提交。",
  COMMITTED_DIVERGED:
    "本次提交已保存，但配置随后又有更新。当前草稿仍保留，请重新读取最新版本。",
  VALIDATION_FAILED: "无法准备保存。草稿仍保留，请检查输入后重试。",
  SECRET_BOUNDARY:
    "普通编辑器不能提交秘密值、伪造或移动引用。请检查声明路径，并通过专用窗口录入。",
  SECRET_INPUT: "请录入已声明字段的秘密值，或取消本次保存。",
  SECRET_STALE:
    "配置版本已变化，本次秘密未保存。请返回配置重新读取最新版本后再录入。",
  VAULT_LOCKED: "系统密钥存储已锁定，无法保存秘密。请解锁后重新录入。",
  VAULT_UNAVAILABLE:
    "系统密钥存储不可用，无法保存秘密。请恢复系统密钥存储后重试。",
  VAULT_DENIED:
    "系统拒绝访问密钥存储，无法保存秘密。请检查当前用户权限后重试。",
  VAULT_CANCELLED: "已取消系统密钥访问，本次配置未保存。",
  AUTH_FAILED: "秘密数据验证失败，本次操作已停止。",
  AUTOSTART_ERROR: "无法更新系统自启动状态。设置未完成，请检查系统权限后重试。",
  WORKSPACE_NAME_CONFLICT: "已有同名空间。请修改名称后重试。",
  WORKSPACE_NOT_EMPTY: "空间仍包含配置或秘密材料，不能删除。",
  LAST_WORKSPACE: "至少需要保留一个空间。",
  REST_DISABLED:
    "本机 HTTP 接口尚未启动。可在 API 示例中启动 127.0.0.1:6329 接口。",
  REST_PORT_OCCUPIED: "默认端口 6329 被占用。请释放 127.0.0.1:6329 后重试。",
  TOKEN_INVALID: "访问令牌需为 16–256 个可打印 ASCII 字符，且不能包含空格。",
  TOKEN_MISSING: "尚未生成访问令牌，请随机生成或输入后保存。",
  TOKEN_READ_FAILED: "无法读取令牌文件。请检查用户目录访问权限后重试。",
  TOKEN_WRITE_FAILED: "无法写入令牌文件。请检查用户目录访问权限后重试。",
  TOKEN_UNAVAILABLE: "无法定位用户目录，访问令牌未能保存。",
  API_TEST_FAILED: "接口测试失败。请确认接口已启动且令牌有效后重试。",
  ARCHIVE_INVALID: "所选文件不是有效的配置中心导出压缩包。",
  ARCHIVE_LIMIT: "压缩包超出大小、条目数或压缩比限制，已停止处理。",
  ARCHIVE_INTEGRITY: "压缩包内容与清单校验不一致，已停止导入。",
  ARCHIVE_REFERENCE:
    "压缩包包含秘密引用，无法导入。请导入后在普通编辑器中重新声明并录入秘密。",
  ARCHIVE_READ_FAILED: "无法读取所选文件。请检查文件是否存在以及访问权限。",
  ARCHIVE_CHANGED: "所选文件在预检后发生变化，请重新选择并预检。",
  ARCHIVE_STALE: "本次导入预检已过期或已提交，请重新预检。",
  EXPORT_FAILED: "导出失败，无法写入目标文件。请检查目标路径与磁盘空间后重试。",
  SYNC_CONFIG: "应用偏好同步暂不可用。请检查本机同步目录后重启应用。",
  SYNC_UNAVAILABLE: "应用偏好同步尚未启动。",
  SYNC_BUSY: "同步正在运行或另一个实例已占用偏好同步。",
  SYNC_LOCAL_CHANGED: "本地内容已变化，本次同步未完成。当前内容已保留，请检查并合并后重试。",
  SYNC_SETTINGS: "同步的偏好格式不受支持，本次配置未应用。",
  SYNC_STORAGE: "无法写入本地偏好，本次远端配置未应用。",
  SYNC_ITEM_MISSING: "此应用尚未在管理器中注册。",
  SYNC_DISABLED: "请先在本机启用此应用的同步。",
  SYNC_FILE_TOO_LARGE: "偏好数据超出同步大小限制。",
  SYNC_APPLICATION_OFFLINE: "应用未运行或同步接口无法连接。",
  SYNC_CALLBACK: "同步接口返回了无效响应。",
  SYNC_FAILED: "同步未完成。请检查管理器状态后重试。",
  AGENT_UNAVAILABLE: "AI 配置管理器未运行。",
  AGENT_PROTOCOL: "管理器返回了无法识别的响应。",
  UNAUTHORIZED: "管理器拒绝了同步令牌。",
};
function syncMessage(code: string): string {
  return message[code] ?? message.SYNC_FAILED;
}
function safeError(value: unknown): SafeError {
  if (
    value &&
    typeof value === "object" &&
    "code" in value &&
    typeof value.code === "string" &&
    message[value.code]
  )
    return { code: value.code, message: message[value.code] };
  return { code: "OUTCOME_UNKNOWN", message: message.OUTCOME_UNKNOWN };
}
function IconClose() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 14 14"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M2.5 2.5l9 9M11.5 2.5l-9 9"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  );
}
function IconPlus() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 15 15"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M7.5 2.5v10M2.5 7.5h10"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
      />
    </svg>
  );
}
function IconMoon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 15 15"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M12.6 9.2A5.4 5.4 0 0 1 5.8 2.4a5.6 5.6 0 1 0 6.8 6.8Z"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinejoin="round"
      />
    </svg>
  );
}
function IconSun() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 15 15"
      aria-hidden="true"
      focusable="false"
    >
      <circle
        cx="7.5"
        cy="7.5"
        r="3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
      />
      <path
        d="M7.5 1v1.8M7.5 12.2V14M1 7.5h1.8M12.2 7.5H14M2.9 2.9l1.3 1.3M10.8 10.8l1.3 1.3M12.1 2.9l-1.3 1.3M4.2 10.8l-1.3 1.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.3"
        strokeLinecap="round"
      />
    </svg>
  );
}
function IconView({ grid }: { grid: boolean }) {
  return (
    <svg
      width="18"
      height="18"
      viewBox="0 0 18 18"
      aria-hidden="true"
      focusable="false"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
    >
      {grid ? (
        <path d="M2 2h5v5H2zM11 2h5v5h-5zM2 11h5v5H2zM11 11h5v5h-5z" />
      ) : (
        <path d="M2 3h2v2H2zM7 4h9M2 8h2v2H2zM7 9h9M2 13h2v2H2zM7 14h9" />
      )}
    </svg>
  );
}
function IconMinus() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M1.5 6h9"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}
function IconMaximize() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      aria-hidden="true"
      focusable="false"
    >
      <rect
        x="2"
        y="2"
        width="8"
        height="8"
        rx="1"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
      />
    </svg>
  );
}
function IconRestore() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 12 12"
      aria-hidden="true"
      focusable="false"
    >
      <path
        d="M4.5 1.5h5v5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <rect
        x="1.5"
        y="4"
        width="6"
        height="6"
        rx="1"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
      />
    </svg>
  );
}
function ensureTechThemes() {
  try {
    monaco.editor.defineTheme("tech-light", {
      base: "vs",
      inherit: true,
      rules: [
        { token: "string", foreground: "7c3aed" },
        { token: "number", foreground: "ea580c" },
        { token: "keyword", foreground: "5a2ee0" },
      ],
      colors: {
        "editor.background": "#ffffff",
        "editor.foreground": "#1a1b2e",
        "editor.lineHighlightBackground": "#f3efff",
        "editorLineNumber.foreground": "#b6bacb",
        "editorLineNumber.activeForeground": "#6d3df5",
        "editorCursor.foreground": "#6d3df5",
        "editor.selectionBackground": "#6d3df52e",
        "editor.lineHighlightBorder": "#00000000",
        "editorGutter.background": "#f7f5ff",
        "editorWidget.background": "#ffffff",
        "editorWidget.border": "#dfe3ec",
        "editorHoverWidget.background": "#f7f5ff",
        "editorIndentGuide.background1": "#e5e2f5",
        "editorIndentGuide.activeBackground1": "#a78bfa",
      },
    });
    monaco.editor.defineTheme("tech-dark", {
      base: "vs-dark",
      inherit: true,
      rules: [
        { token: "string", foreground: "c4b5fd" },
        { token: "number", foreground: "ff8a3d" },
        { token: "keyword", foreground: "8b5cf6" },
      ],
      colors: {
        "editor.background": "#131728",
        "editor.foreground": "#eceef7",
        "editor.lineHighlightBackground": "#1a2036",
        "editorLineNumber.foreground": "#4a5170",
        "editorLineNumber.activeForeground": "#a78bfa",
        "editorCursor.foreground": "#a78bfa",
        "editor.selectionBackground": "#8b5cf655",
        "editor.lineHighlightBorder": "#00000000",
        "editorGutter.background": "#10142b",
        "editorWidget.background": "#161b31",
        "editorWidget.border": "#272e49",
        "editorHoverWidget.background": "#161b31",
        "editorIndentGuide.background1": "#26304f",
        "editorIndentGuide.activeBackground1": "#6d5bd0",
      },
    });
  } catch {
    /* 主题已存在时忽略 */
  }
}
const api = {
  spaces: () => invoke<Workspace[]>("list_workspaces"),
  workspace: (workspaceId: string) =>
    invoke<Workspace | null>("get_workspace", { workspaceId }),
  createWorkspace: (request: CreateWorkspaceRequest) =>
    invoke<Workspace>("create_workspace", { request }),
  renameWorkspace: (request: RenameWorkspaceRequest) =>
    invoke<Workspace>("rename_workspace", { request }),
  deleteWorkspace: (request: DeleteWorkspaceRequest) =>
    invoke("delete_workspace", { request }),
  deleteConfig: (request: DeleteConfigRequest) =>
    invoke("delete_config", { request }),
  restStatus: () => invoke<RestInterfaceStatus>("get_local_http_status"),
  startRest: () => invoke<RestInterfaceStatus>("start_local_http_interface"),
  stopRest: () => invoke<RestInterfaceStatus>("stop_local_http_interface"),
  list: (workspaceId: string) =>
    invoke<ConfigView[]>("list_configs", { workspaceId }),
  read: async (workspaceId: string, configId: string) =>
    (await invoke<ReadConfigResult>("read_config", { workspaceId, configId }))
      .config,
  outcome: (
    workspaceId: string,
    configId: string,
    outcomeCorrelationId: string,
  ) =>
    invoke<ReadConfigResult>("read_config", {
      workspaceId,
      configId,
      outcomeCorrelationId,
    }),
  create: (request: SaveRequest) =>
    invoke<ConfigView>("create_config", { request }),
  update: (request: SaveRequest) =>
    invoke<ConfigView>("update_config", { request }),
  desktop: () => invoke<DesktopSettings>("get_desktop_settings"),
  updateDesktop: (input: DesktopSettingsInput) =>
    invoke<DesktopSettings>("update_desktop_settings", { input }),
  preferenceSync: (request: PreferenceSyncRequest) =>
    invoke<PreferenceSyncView>("sync_preferences", { request }),
  accessToken: () => invoke<AccessTokenView>("get_access_token"),
  updateAccessToken: (token: string | null) =>
    invoke<AccessTokenView>("update_access_token", { token }),
  exportArchive: () => invoke<ExportSummary | null>("export_configs"),
  previewImport: () =>
    invoke<ImportPreviewView | null>("preview_import"),
  commitImport: (previewId: string) =>
    invoke<ImportResultView>("commit_import", { previewId }),
};
function normalized(format: ConfigFormat, body: string): string {
  try {
    if (format === "json")
      return `${JSON.stringify(JSON.parse(body), null, 2)}\n`;
    const doc = parseDocument(body, { uniqueKeys: true });
    return doc.errors.length ? body : doc.toString();
  } catch {
    return body;
  }
}
function yamlProblems(body: string): Diagnostic[] {
  if (new TextEncoder().encode(body).length > 1048576)
    return [{ code: "YAML_LIMIT", message: message.YAML_LIMIT }];
  const doc = parseDocument(body, { uniqueKeys: true });
  if (doc.errors.length || doc.contents === undefined) {
    const error = doc.errors[0] as
      | { message?: string; linePos?: Array<{ line: number; col: number }> }
      | undefined;
    const point = error?.linePos?.[0];
    return [
      {
        code: "YAML_SYNTAX",
        message: error?.message || message.INVALID_YAML,
        line: point?.line,
        column: point?.col,
      },
    ];
  }
  return [];
}
async function devtools() {
  try {
    await invoke("open_devtools");
  } catch {
    window.alert("无法打开 DevTools，请在配置中心桌面应用中重试。");
  }
}
function apiFieldExample(
  view: ConfigView | null,
): { path: string; value: unknown } | null {
  if (!view) return null;
  try {
    const root =
      view.format === "json"
        ? (JSON.parse(view.body) as unknown)
        : parseDocument(view.body, { uniqueKeys: true }).toJS();
    const visit = (
      value: unknown,
      segments: string[],
    ): { path: string; value: unknown } | null => {
      if (
        value === null ||
        ["string", "number", "boolean"].includes(typeof value)
      )
        return segments.length ? { path: segments.join(":"), value } : null;
      if (Array.isArray(value))
        return value.length ? visit(value[0], [...segments, "0"]) : null;
      if (value && typeof value === "object") {
        const entry = Object.entries(value as Record<string, unknown>)[0];
        return entry && !entry[0].includes(":")
          ? visit(entry[1], [...segments, entry[0]])
          : null;
      }
      return null;
    };
    return visit(root, []);
  } catch {
    return null;
  }
}

interface EditorProps {
  modelId: string;
  value: string;
  format: ConfigFormat;
  frozen: boolean;
  onChange: (next: string) => void;
  onDiagnostics: (items: Diagnostic[], pending: boolean) => void;
  onReady: (editor: monaco.editor.IStandaloneCodeEditor | null) => void;
  onNormalized: (body: string) => void;
}
function ConfigEditor({
  modelId,
  value,
  format,
  frozen,
  onChange,
  onDiagnostics,
  onReady,
  onNormalized,
}: EditorProps) {
  const host = useRef<HTMLDivElement>(null),
    editor = useRef<monaco.editor.IStandaloneCodeEditor | null>(null),
    callbacks = useRef({ onChange, onDiagnostics, onReady, onNormalized });
  callbacks.current = { onChange, onDiagnostics, onReady, onNormalized };
  const [failed, setFailed] = useState(false),
    [ready, setReady] = useState(false),
    [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    let change: monaco.IDisposable | undefined;
    let blur: monaco.IDisposable | undefined;
    let observer: ResizeObserver | undefined;
    let model: monaco.editor.ITextModel | undefined;
    try {
      ensureTechThemes();
      const dark =
        document.documentElement.dataset.theme === "dark" ||
        (!document.documentElement.dataset.theme &&
          window.matchMedia("(prefers-color-scheme: dark)").matches);
      monaco.editor.setTheme(dark ? "tech-dark" : "tech-light");
      const initial = normalized(format, value);
      model = monaco.editor.createModel(
        initial,
        format === "json" ? "json" : "plaintext",
        monaco.Uri.parse(`configcenter://local/${modelId}.${format}`),
      );
      model.updateOptions({ tabSize: 2, indentSize: 2, insertSpaces: true });
      const instance = monaco.editor.create(host.current!, {
        model,
        tabSize: 2,
        insertSpaces: true,
        detectIndentation: false,
        fontSize: 14,
        fontFamily: "Cascadia Code, Consolas, monospace",
        fontLigatures: true,
        lineHeight: 22,
        padding: { top: 14, bottom: 14 },
        minimap: { enabled: false },
        automaticLayout: false,
        scrollBeyondLastLine: false,
        smoothScrolling: true,
        cursorSmoothCaretAnimation: "on",
        cursorBlinking: "smooth",
        renderLineHighlight: "all",
        roundedSelection: true,
        tabFocusMode: false,
        ariaLabel: `${format.toUpperCase()} 正文编辑器`,
        readOnly: frozen,
        scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10 },
      });
      editor.current = instance;
      const validate = async () => {
        if (!model || !alive) return;
        const body = model.getValue();
        if (format === "yaml") {
          callbacks.current.onDiagnostics(yamlProblems(body), false);
          return;
        }
        if (new TextEncoder().encode(body).length > 1048576) {
          callbacks.current.onDiagnostics(
            [{ code: "JSON_LIMIT", message: message.JSON_LIMIT }],
            false,
          );
          return;
        }
        callbacks.current.onDiagnostics([], true);
        let stage = "WORKER_LOAD";
        await runCurrentValidation(
          model,
          () => alive,
          async () => {
            for (let retry = 0; retry < 60; retry++) {
              try {
                const worker = await getWorker();
                stage = "WORKER_VALIDATE";
                const client = (await worker(model!.uri)) as IJSONWorker & {
                  doValidation: (
                    uri: string,
                  ) => Promise<
                    { range: { start: { line: number; character: number } } }[]
                  >;
                };
                return client.doValidation(model!.uri.toString());
              } catch (error) {
                if (error !== "JSON not registered!" || !alive) throw error;
                await new Promise((resolve) => setTimeout(resolve, 50));
              }
            }
            throw Error("JSON_REGISTRATION_TIMEOUT");
          },
          (items) => {
            const problems: Diagnostic[] = items.map((item) => ({
              code: "JSON_SYNTAX",
              message: message.INVALID_JSON,
              line: item.range.start.line + 1,
              column: item.range.start.character + 1,
            }));
            if (!body.trim() && !problems.length)
              problems.push({
                code: "EMPTY_JSON",
                message: message.INVALID_JSON,
              });
            callbacks.current.onDiagnostics(problems, false);
          },
          () =>
            callbacks.current.onDiagnostics(
              [{ code: stage, message: "JSON 校验未能完成，请重新校验。" }],
              false,
            ),
        );
      };
      const formatBody = () => {
        if (!model) return;
        const result = normalized(format, model.getValue());
        if (result !== model.getValue()) model.setValue(result);
      };
      change = model.onDidChangeContent(() => {
        callbacks.current.onChange(model!.getValue());
        void validate();
      });
      blur = instance.onDidBlurEditorText(formatBody);
      instance.addAction({
        id: "configcenter.validate",
        label: `校验 ${format.toUpperCase()}`,
        run: validate,
      });
      instance.addAction({
        id: "configcenter.format",
        label: `格式化 ${format.toUpperCase()}`,
        run: formatBody,
      });
      instance.addAction({
        id: "configcenter.open-devtools",
        label: "Open DevTool",
        contextMenuGroupId: "9_devtools",
        contextMenuOrder: 1,
        run: devtools,
      });
      observer = new ResizeObserver(() => instance.layout());
      observer.observe(host.current!);
      setFailed(false);
      setReady(true);
      callbacks.current.onReady(instance);
      if (initial !== value) callbacks.current.onNormalized(initial);
      void validate();
    } catch {
      setFailed(true);
      setReady(false);
      callbacks.current.onDiagnostics(
        [
          {
            code: "EDITOR_UNAVAILABLE",
            message: "编辑器未能加载。请重试加载编辑器。",
          },
        ],
        false,
      );
    }
    return () => {
      alive = false;
      change?.dispose();
      blur?.dispose();
      observer?.disconnect();
      editor.current?.dispose();
      model?.dispose();
      editor.current = null;
      callbacks.current.onReady(null);
    };
  }, [modelId, format, attempt]);
  useEffect(
    () => editor.current?.updateOptions({ readOnly: frozen }),
    [frozen],
  );
  return (
    <section
      className="editor-area"
      aria-label={`${format.toUpperCase()} 编辑区`}
      data-editor-ready={ready}
    >
      {!ready && !failed && <p>正在加载编辑器…</p>}
      {failed && (
        <div role="alert">
          <p>编辑器未能加载。</p>
          <button onClick={() => setAttempt((v) => v + 1)}>
            重新加载编辑器
          </button>
        </div>
      )}
      <div className="monaco-host" ref={host} />
    </section>
  );
}
function Problems({
  items,
  editor,
  pending,
  format,
}: {
  items: Diagnostic[];
  editor: monaco.editor.IStandaloneCodeEditor | null;
  pending: boolean;
  format: ConfigFormat;
}) {
  return (
    <section className="problems" aria-label="问题">
      <h2>问题 {items.length}</h2>
      {pending ? (
        <span>正在校验 {format.toUpperCase()}…</span>
      ) : items.length === 0 ? (
        <p className="ok">未发现问题</p>
      ) : null}
      <ul>
        {items.map((item, index) => (
          <li key={`${item.code}-${index}`}>
            {item.line && item.column ? (
              <button
                onClick={() => {
                  editor?.setPosition({
                    lineNumber: item.line!,
                    column: item.column!,
                  });
                  editor?.revealLineInCenter(item.line!);
                  editor?.focus();
                }}
              >
                第 {item.line} 行，第 {item.column} 列：{item.message}
              </button>
            ) : (
              <p>{item.message}</p>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

const settingsTabs = [
  { id: "general", label: "常规" },
  { id: "sync", label: "同步" },
  { id: "api", label: "API" },
  { id: "spaces", label: "空间" },
  { id: "import-export", label: "导入与导出" },
] as const;
type SettingsTab = (typeof settingsTabs)[number]["id"];
type ListContextTarget =
  | { kind: "spaces" }
  | { kind: "space"; workspace: Workspace }
  | { kind: "configs" }
  | { kind: "config"; config: ConfigView };
type ListContextState = ListContextTarget & {
  x: number;
  y: number;
  trigger: HTMLElement;
};

function Workbench() {
  const [spaces, setSpaces] = useState<Workspace[]>([]),
    [space, setSpace] = useState(""),
    [configs, setConfigs] = useState<ConfigView[]>([]),
    [search, setSearch] = useState(""),
    [selected, setSelected] = useState<ConfigView | null>(null),
    [draftId, setDraftId] = useState<string | null>(null),
    [name, setName] = useState(""),
    [body, setBody] = useState("app: {}\n"),
    [format, setFormat] = useState<ConfigFormat>("yaml"),
    [listLoading, setListLoading] = useState(true),
    [readLoading, setReadLoading] = useState(false),
    [saving, setSaving] = useState(false),
    [error, setError] = useState<SafeError | null>(null),
    [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]),
    [validating, setValidating] = useState(false),
    [editor, setEditor] = useState<monaco.editor.IStandaloneCodeEditor | null>(
      null,
    ),
    [secretPaths, setSecretPaths] = useState(""),
    [settingsError, setSettingsError] = useState(""),
    [settingsSaving, setSettingsSaving] = useState(false),
    [closeToTray, setCloseToTray] = useState(true),
    [autostartEnabled, setAutostartEnabled] = useState(true),
    [preferenceSync, setPreferenceSync] = useState<PreferenceSyncView | null>(
      null,
    ),
    [preferenceSyncBusy, setPreferenceSyncBusy] = useState(false),
    [preferenceSyncError, setPreferenceSyncError] = useState(""),
    [editorEpoch, setEditorEpoch] = useState(0),
    [settingsTab, setSettingsTab] = useState<SettingsTab>("general"),
    [listView, setListView] = useState<"list" | "grid">(() =>
      localStorage.getItem("configcenter-list-view") === "grid" ? "grid" : "list",
    ),
    [listOpen, setListOpen] = useState(false),
    [navOpen, setNavOpen] = useState(false),
    [newMenuOpen, setNewMenuOpen] = useState(false),
    [contextMenu, setContextMenu] = useState<ListContextState | null>(null),
    [restStatus, setRestStatus] = useState<RestInterfaceStatus | null>(null),
    [restToken, setRestToken] = useState(""),
    [tokenDraft, setTokenDraft] = useState(""),
    [tokenPath, setTokenPath] = useState(""),
    [tokenSaving, setTokenSaving] = useState(false),
    [tokenNotice, setTokenNotice] = useState(""),
    [tokenError, setTokenError] = useState(""),
    [apiTesting, setApiTesting] = useState(false),
    [apiTestResult, setApiTestResult] = useState(""),
    [archiveBusy, setArchiveBusy] = useState(false),
    [archiveNotice, setArchiveNotice] = useState(""),
    [archiveError, setArchiveError] = useState(""),
    [importPreview, setImportPreview] = useState<ImportPreviewView | null>(
      null,
    ),
    [importError, setImportError] = useState(""),
    [newSpaceName, setNewSpaceName] = useState(""),
    [editingSpaceId, setEditingSpaceId] = useState<string | null>(null),
    [editingSpaceName, setEditingSpaceName] = useState(""),
    [spaceDialogError, setSpaceDialogError] = useState(""),
    [spacesLoading, setSpacesLoading] = useState(true),
    [theme, setTheme] = useState<"light" | "dark" | null>(() => {
      const stored = localStorage.getItem("configcenter-theme");
      return stored === "light" || stored === "dark" ? stored : null;
    }),
    [systemDark, setSystemDark] = useState(
      () => window.matchMedia("(prefers-color-scheme: dark)").matches,
    ),
    [deleting, setDeleting] = useState(false),
    [deleteError, setDeleteError] = useState(""),
    [pendingConfigDelete, setPendingConfigDelete] = useState<ConfigView | null>(
      null,
    ),
    [pendingSpaceDelete, setPendingSpaceDelete] = useState<Workspace | null>(
      null,
    );
  const [flow, setFlow] = useState<SaveState>({
    status: "clean",
    submitted: null,
    committed: null,
  });
  const settingsBaseline = useRef<DesktopSettings>({
    closeToTray: true,
    autostartEnabled: true,
    theme: "system",
  });
  const settingsDraft = useRef({ closeToTray: true, autostartEnabled: true });
  settingsDraft.current = { closeToTray, autostartEnabled };
  const themeMigrated = useRef(false);
  const flowRef = useRef(flow);
  const discardDialog = useRef<HTMLDialogElement>(null),
    apiDialog = useRef<HTMLDialogElement>(null),
    settingsDialog = useRef<HTMLDialogElement>(null),
    importDialog = useRef<HTMLDialogElement>(null),
    deleteDialog = useRef<HTMLDialogElement>(null),
    spaceDeleteDialog = useRef<HTMLDialogElement>(null),
    newMenuRef = useRef<HTMLDivElement>(null),
    pendingAction = useRef<(() => void) | null>(null),
    saveAction = useRef<() => Promise<boolean>>(async () => false),
    closeAction = useRef<() => void>(() => {});
  const uncertain =
    flow.status === "unknownOutcome" || flow.status === "reading";
  const dirty =
    !!draftId &&
    (!selected ||
      name !== selected.name ||
      body !== selected.body ||
      format !== selected.format ||
      secretPaths.split("\n").some(Boolean));
  const validName =
    name.trim().length > 0 &&
    [...name.trim()].length <= 128 &&
    !/[\u0000-\u001f\u007f-\u009f]/u.test(name.trim());
  const canSave =
    dirty &&
    validName &&
    !!space &&
    !!editor &&
    !listLoading &&
    !readLoading &&
    !saving &&
    !validating &&
    !uncertain &&
    flow.status !== "conflict" &&
    diagnostics.length === 0 &&
    !secretPaths.split("\n").some(Boolean);
  const visible = useMemo(() => {
    const query = search.trim().toLocaleLowerCase();
    return query
      ? configs.filter((config) =>
          config.name.toLocaleLowerCase().includes(query),
        )
      : configs;
  }, [configs, search]);
  const transition = (event: SaveEvent) => {
    const next = reduceSaveState(flowRef.current, event);
    flowRef.current = next;
    setFlow(next);
    return next;
  };
  const applySettings = (next: DesktopSettings, preserveDraft = false) => {
    const draft = settingsDraft.current;
    const baseline = settingsBaseline.current;
    const dirty =
      draft.closeToTray !== baseline.closeToTray ||
      draft.autostartEnabled !== baseline.autostartEnabled;
    settingsBaseline.current = next;
    if (!preserveDraft || !dirty) {
      setCloseToTray(next.closeToTray);
      setAutostartEnabled(next.autostartEnabled);
    }
    // The persisted preference is authoritative; localStorage only seeds the
    // first paint before the backend responds and is migrated once below.
    setTheme(next.theme === "system" ? null : next.theme);
  };
  const refreshSettings = async (preserveDraft = false) => {
    try {
      applySettings(await api.desktop(), preserveDraft);
      setSettingsError("");
    } catch (reason) {
      setSettingsError(safeError(reason).message);
    }
  };
  const refreshPreferenceSync = async () => {
    try {
      setPreferenceSync(await api.preferenceSync({ action: "status" }));
      setPreferenceSyncError("");
    } catch (reason) {
      setPreferenceSync(null);
      setPreferenceSyncError(safeError(reason).message);
    }
  };
  const updatePreferenceSync = async (request: PreferenceSyncRequest) => {
    if (preferenceSyncBusy) return;
    setPreferenceSyncBusy(true);
    try {
      setPreferenceSync(await api.preferenceSync(request));
      setPreferenceSyncError("");
    } catch (reason) {
      setPreferenceSyncError(safeError(reason).message);
    } finally {
      setPreferenceSyncBusy(false);
    }
  };
  const confirmAction = (action: () => void) => {
    if (readLoading) return;
    if (!dirty) {
      action();
      return;
    }
    pendingAction.current = action;
    discardDialog.current?.showModal();
  };
  const discard = () => {
    const action = pendingAction.current;
    pendingAction.current = null;
    discardDialog.current?.close();
    action?.();
  };
  const keepEditing = () => {
    pendingAction.current = null;
    discardDialog.current?.close();
    void invoke("cancel_exit_confirmation").catch(() => {});
  };
  closeAction.current = () => {
    if (saving || readLoading) {
      void invoke("cancel_exit_confirmation").catch(() => {});
      return;
    }
    confirmAction(() => void invoke("confirm_exit"));
  };
  const loadList = async (target?: string) => {
    setListLoading(true);
    setSpacesLoading(true);
    try {
      const all = await api.spaces();
      setSpaces(all);
      const current =
        [target, space].find((id) => all.some((item) => item.id === id)) ||
        all[0]?.id;
      if (!current) throw Error();
      setSpace(current);
      setConfigs(await api.list(current));
    } catch (reason) {
      setError(safeError(reason));
    } finally {
      setListLoading(false);
      setSpacesLoading(false);
    }
  };
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen("configcenter:configs-changed", () => {
      void loadList(space);
      if (selected) setError({
        code: "REVISION_CONFLICT",
        message: "配置已通过同步更新，当前编辑内容已保留。请重新读取最新版本后继续编辑。",
      });
    }).then((next) => {
      if (disposed) next();
      else stop = next;
    }).catch(() => {});
    return () => { disposed = true; stop?.(); };
  }, [space, selected?.configId]);
  const accept = (view: ConfigView) => {
    setSelected(view);
    setDraftId(view.configId);
    setName(view.name);
    setFormat(view.format);
    setBody(view.body);
    setConfigs((old) =>
      [...old.filter((item) => item.configId !== view.configId), view].sort(
        (a, b) => a.name.localeCompare(b.name),
      ),
    );
    setError(null);
  };
  const focusConfigName = () =>
    requestAnimationFrame(() => {
      const input = document.getElementById("config-name") as HTMLInputElement | null;
      input?.focus();
      input?.select();
    });
  const read = async (configId: string, rename = false) => {
    setReadLoading(true);
    try {
      const view = await api.read(space, configId);
      if (!view) throw Error();
      accept(view);
      setSecretPaths("");
      setEditorEpoch((value) => value + 1);
      transition({ type: "reset", dirty: false });
      setListOpen(false);
      if (rename) focusConfigName();
    } catch (reason) {
      setError(safeError(reason));
    } finally {
      setReadLoading(false);
    }
  };
  const newConfig = (nextFormat: ConfigFormat) => {
    setSelected(null);
    setDraftId(newId());
    setName("");
    setFormat(nextFormat);
    setBody(
      nextFormat === "json"
        ? '{\n  "app": {\n    "database": {\n      "host": "127.0.0.1",\n      "port": 5432\n    }\n  }\n}\n'
        : "app:\n  database:\n    host: 127.0.0.1\n    port: 5432\n",
    );
    setSecretPaths("");
    setDiagnostics([]);
    setEditorEpoch((value) => value + 1);
    transition({ type: "reset", dirty: true });
    setListOpen(false);
  };
  const queryOutcome = async () => {
    const snapshot = flowRef.current.submitted;
    if (!snapshot || flowRef.current.status !== "unknownOutcome") return;
    transition({ type: "query" });
    setReadLoading(true);
    try {
      const result = await api.outcome(
        snapshot.workspaceId,
        snapshot.configId,
        snapshot.correlationId,
      );
      const next = transition({ type: "outcome", result });
      if (next.status === "clean" && next.committed) accept(next.committed);
      else
        setError({
          code: next.errorCode || "OUTCOME_UNKNOWN",
          message:
            message[next.errorCode || "OUTCOME_UNKNOWN"] ||
            message.OUTCOME_UNKNOWN,
        });
    } catch {
      transition({ type: "queryFailed" });
      setError({ code: "OUTCOME_UNKNOWN", message: message.OUTCOME_UNKNOWN });
    } finally {
      setReadLoading(false);
    }
  };
  const save = async (): Promise<boolean> => {
    if (!canSave || !draftId) return false;
    const pretty = normalized(format, body);
    if (pretty !== body) setBody(pretty);
    const request: SaveRequest = {
      workspaceId: space,
      configId: draftId,
      name,
      format,
      body: pretty,
      expectedRevision: selected?.revisionId ?? null,
      correlationId: newId(),
    };
    setSaving(true);
    setError(null);
    try {
      const digest = await crypto.subtle.digest(
        "SHA-256",
        new TextEncoder().encode(pretty),
      );
      const bodyHash = [...new Uint8Array(digest)]
        .map((byte) => byte.toString(16).padStart(2, "0"))
        .join("");
      transition({ type: "edit", dirty: true });
      transition({ type: "submit", snapshot: { ...request, bodyHash } });
      const saved = await (selected
        ? api.update(request)
        : api.create(request));
      if (transition({ type: "success", view: saved }).status !== "clean")
        throw Error();
      accept(saved);
      return true;
    } catch (reason) {
      const next = safeError(reason);
      transition({ type: "failure", code: next.code });
      setError(next);
      return false;
    } finally {
      setSaving(false);
      editor?.focus();
    }
  };
  const beginSecret = async () => {
    if (format !== "json" || !draftId || !validName || !secretPaths) return;
    const request: SaveRequest = {
      workspaceId: space,
      configId: draftId,
      name,
      format,
      body,
      expectedRevision: selected?.revisionId ?? null,
      correlationId: newId(),
    };
    setSaving(true);
    try {
      accept(
        await invoke<ConfigView>("begin_secret_save", {
          declaration: {
            request,
            fields: secretPaths.split("\n").filter(Boolean),
          },
        }),
      );
      setSecretPaths("");
      setEditorEpoch((value) => value + 1);
      transition({ type: "reset", dirty: false });
    } catch (reason) {
      setError(safeError(reason));
      void refreshSettings();
    } finally {
      setSaving(false);
    }
  };
  useEffect(() => {
    void loadList();
    void (async () => {
      await refreshSettings();
      if (themeMigrated.current) return;
      themeMigrated.current = true;
      const cached = localStorage.getItem("configcenter-theme");
      if (cached !== "light" && cached !== "dark") return;
      localStorage.removeItem("configcenter-theme");
      if (settingsBaseline.current.theme !== "system") return;
      try {
        applySettings(
          await api.updateDesktop({
            ...settingsBaseline.current,
            theme: cached,
          }),
        );
      } catch {
        /* Keep the system theme when the one-time migration cannot persist. */
      }
    })();
  }, []);
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen("configcenter:close-requested", () => closeAction.current())
      .then((next) => {
        if (disposed) next();
        else stop = next;
      })
      .catch(() => {
        if (!disposed) {
          void invoke("cancel_exit_confirmation").catch(() => {});
          setError({
            code: "VALIDATION_FAILED",
            message: "关闭确认监听不可用；应用将保持运行。",
          });
        }
      });
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void listen("configcenter:preferences-changed", () => {
      // Keep an open settings draft; a remote change only refreshes the theme
      // in that case.
      void refreshSettings(true);
      void refreshPreferenceSync();
    })
      .then((next) => {
        if (disposed) next();
        else stop = next;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      stop?.();
    };
  }, []);
  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        if (!event.repeat) void saveAction.current();
      }
    };
    window.addEventListener("keydown", shortcut, true);
    return () => window.removeEventListener("keydown", shortcut, true);
  }, []);
  useEffect(blockNativeContextMenu, []);
  useEffect(() => {
    setContextMenu(null);
  }, [space, saving, readLoading, deleting, listLoading]);
  const showContextMenu = (
    event: MouseEvent<HTMLElement>,
    target: ListContextTarget,
  ) => {
    event.preventDefault();
    event.stopPropagation();
    if (saving || readLoading || deleting || listLoading) return;
    const bounds = event.currentTarget.getBoundingClientRect();
    setNewMenuOpen(false);
    setContextMenu({
      ...target,
      x: event.clientX || bounds.left,
      y: event.clientY || bounds.top + Math.min(bounds.height, 36),
      trigger: event.currentTarget,
    });
  };
  useEffect(() => {
    localStorage.setItem("configcenter-list-view", listView);
  }, [listView]);
  const effectiveTheme = theme ?? (systemDark ? "dark" : "light");
  useEffect(() => {
    if (theme) document.documentElement.dataset.theme = theme;
    else delete document.documentElement.dataset.theme;
    ensureTechThemes();
    monaco.editor.setTheme(
      effectiveTheme === "dark" ? "tech-dark" : "tech-light",
    );
  }, [theme, effectiveTheme]);
  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent) =>
      setSystemDark(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);
  useEffect(() => {
    if (!newMenuOpen) return;
    const onPointer = (event: PointerEvent) => {
      if (!newMenuRef.current?.contains(event.target as Node))
        setNewMenuOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setNewMenuOpen(false);
    };
    document.addEventListener("pointerdown", onPointer, true);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onPointer, true);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [newMenuOpen]);
  const toggleTheme = () => {
    const next = effectiveTheme === "dark" ? "light" : "dark";
    setTheme(next);
    const baseline = settingsBaseline.current;
    void api
      .updateDesktop({ ...baseline, theme: next })
      .then((saved) => {
        settingsBaseline.current = saved;
        setSettingsError("");
        void refreshPreferenceSync();
      })
      .catch((reason) => {
        setTheme(baseline.theme === "system" ? null : baseline.theme);
        setSettingsError(safeError(reason).message);
      });
  };
  const [maximized, setMaximized] = useState(false);
  const syncMaximized = () =>
    withDesktopWindow(async (win) => setMaximized(await win.isMaximized()));
  const minimizeWindow = () => withDesktopWindow((win) => win.minimize());
  const toggleMaximizeWindow = () =>
    withDesktopWindow(async (win) => {
      await win.toggleMaximize();
      setMaximized(await win.isMaximized());
    });
  const closeWindow = () => withDesktopWindow((win) => win.close());
  useEffect(() => {
    void syncMaximized();
    let unlistenResize: (() => void) | undefined;
    let unlistenFocus: (() => void) | undefined;
    try {
      const win = getCurrentWindow();
      void win
        .onResized(() => void syncMaximized())
        .then((fn) => {
          unlistenResize = fn;
        })
        .catch(() => {});
      // 托盘隐藏/重现不产生 resize：聚焦时也同步一次，避免图标滞留。
      void win
        .onFocusChanged(() => void syncMaximized())
        .then((fn) => {
          unlistenFocus = fn;
        })
        .catch(() => {});
    } catch {
      /* 非 Tauri 环境忽略 */
    }
    return () => {
      unlistenResize?.();
      unlistenFocus?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  saveAction.current = save;
  const saveDesktop = async () => {
    setSettingsSaving(true);
    try {
      applySettings(
        await api.updateDesktop({
          closeToTray,
          autostartEnabled,
          theme: theme ?? "system",
        }),
      );
      setSettingsError("");
      void refreshPreferenceSync();
    } catch (reason) {
      setSettingsError(safeError(reason).message);
    } finally {
      setSettingsSaving(false);
    }
  };
  const loadAccessToken = async () => {
    setTokenNotice("");
    setTokenError("");
    try {
      const view = await api.accessToken();
      setTokenDraft(view.token);
      setTokenPath(view.path);
      setRestToken(view.token);
    } catch (reason) {
      const error = safeError(reason);
      setTokenDraft("");
      if (error.code !== "TOKEN_MISSING") setTokenError(error.message);
    }
  };
  const openSettings = (tab: SettingsTab = "general") => {
    setSettingsTab(tab);
    setSettingsError("");
    setArchiveNotice("");
    setArchiveError("");
    void refreshPreferenceSync();
    void loadAccessToken();
    settingsDialog.current?.showModal();
  };
  const exportArchive = async () => {
    if (archiveBusy) return;
    setArchiveBusy(true);
    setArchiveNotice("");
    setArchiveError("");
    try {
      const result = await api.exportArchive();
      if (result)
        setArchiveNotice(
          `已导出 ${result.spaces} 个空间、${result.configs} 个配置${result.redacted ? `（${result.redacted} 个含秘密引用的配置已脱敏）` : ""}。文件：${result.path}`,
        );
    } catch (reason) {
      setArchiveError(safeError(reason).message);
    } finally {
      setArchiveBusy(false);
    }
  };
  const previewImport = async () => {
    if (archiveBusy) return;
    setArchiveBusy(true);
    setArchiveNotice("");
    setArchiveError("");
    setImportError("");
    try {
      const preview = await api.previewImport();
      if (preview) {
        setImportPreview(preview);
        importDialog.current?.showModal();
      }
    } catch (reason) {
      setArchiveError(safeError(reason).message);
    } finally {
      setArchiveBusy(false);
    }
  };
  const commitImport = async () => {
    const preview = importPreview;
    if (!preview || archiveBusy) return;
    setArchiveBusy(true);
    setImportError("");
    try {
      const result = await api.commitImport(preview.previewId);
      setImportPreview(null);
      importDialog.current?.close();
      setArchiveNotice(
        `导入完成：新建 ${result.created}、覆盖 ${result.replaced}、跳过 ${result.blocked} 个配置，新建 ${result.spacesCreated} 个空间。${dirty ? " 当前未保存草稿保持不变，保存前请重新读取。" : ""}`,
      );
      if (!dirty) {
        setSelected(null);
        setDraftId(null);
      }
      await loadList(space);
    } catch (reason) {
      setImportError(safeError(reason).message);
    } finally {
      setArchiveBusy(false);
    }
  };
  const applyAccessToken = async (value: string | null) => {
    setTokenSaving(true);
    setTokenNotice("");
    setTokenError("");
    try {
      const view = await api.updateAccessToken(value);
      setTokenDraft(view.token);
      setTokenPath(view.path);
      setRestToken(view.token);
      setTokenNotice(
        value === null ? "已随机生成新令牌并保存。" : "令牌已保存，接口立即生效。",
      );
    } catch (reason) {
      setTokenError(safeError(reason).message);
    } finally {
      setTokenSaving(false);
    }
  };
  const openApi = async () => {
    apiDialog.current?.showModal();
    setApiTestResult("");
    try {
      const status = await api.restStatus();
      setRestStatus(status);
      if (status.accessToken) setRestToken(status.accessToken);
      else {
        try {
          const view = await api.accessToken();
          setRestToken(view.token);
          setTokenPath(view.path);
        } catch {
          /* keep the previous in-memory token */
        }
      }
      setError(null);
    } catch (reason) {
      setError(safeError(reason));
    }
  };
  const startRest = async () => {
    setApiTestResult("");
    try {
      const status = await api.startRest();
      setRestStatus(status);
      setRestToken(status.accessToken || "");
    } catch (reason) {
      setError(safeError(reason));
    }
  };
  const testRest = async () => {
    const target = pathEndpoint || endpoint;
    if (!target || !restToken || apiTesting || !restStatus?.baseUrl) return;
    setApiTesting(true);
    setApiTestResult("正在测试…");
    try {
      const result = await invoke<LocalHttpTestResult>(
        "test_local_http_request",
        {
          path: target.replace(`http://${hostPort}`, "") || "/api/v1/",
          token: restToken,
        },
      );
      let preview = result.body;
      try {
        preview = JSON.stringify(JSON.parse(result.body), null, 2);
      } catch {
        /* keep raw */
      }
      setApiTestResult(`HTTP ${result.status}\n${preview.slice(0, 2000)}`);
    } catch {
      setApiTestResult(message.API_TEST_FAILED);
    } finally {
      setApiTesting(false);
    }
  };
  const fieldExample = apiFieldExample(selected);
  const spaceRef = spaces.find((item) => item.id === space)?.name || space;
  const endpoint =
    restStatus?.baseUrl && selected
      ? `${restStatus.baseUrl}/configs?space=${encodeURIComponent(spaceRef)}&name=${encodeURIComponent(selected.name)}`
      : "";
  const pathEndpoint =
    endpoint && fieldExample && fieldExample.path
      ? `${endpoint}&jsonPath=${encodeURIComponent(fieldExample.path).replace(/%3A/gi, ":")}`
      : "";
  const hostPort =
    restStatus?.baseUrl?.replace("http://", "").replace("/api/v1", "") ||
    "127.0.0.1:6329";
  const healthEndpoint = `${restStatus?.baseUrl || "http://127.0.0.1:6329/api/v1"}/health/live`;
  const curl =
    endpoint && restToken
      ? `curl --request GET --url "${endpoint}" --header "Authorization: Bearer ${restToken}"`
      : "";
  const curlHealth = restToken
    ? `curl --request GET --url "${healthEndpoint}" --header "Authorization: Bearer ${restToken}"`
    : `curl --request GET --url "${healthEndpoint}"`;
  const powershell =
    endpoint && restToken
      ? `Invoke-RestMethod -Method Get -Uri "${endpoint}" -Headers @{ Authorization = "Bearer ${restToken}" }`
      : "";
  const powershellField =
    pathEndpoint && restToken
      ? `Invoke-RestMethod -Method Get -Uri "${pathEndpoint}" -Headers @{ Authorization = "Bearer ${restToken}" }`
      : "";
  const http =
    pathEndpoint && restToken
      ? `GET ${pathEndpoint.replace(restStatus?.baseUrl || "", "")} HTTP/1.1\nHost: ${hostPort}\nAuthorization: Bearer ${restToken}`
      : "";
  const httpFull =
    endpoint && restToken
      ? `GET ${endpoint.replace(restStatus?.baseUrl || "", "")} HTTP/1.1\nHost: ${hostPort}\nAuthorization: Bearer ${restToken}\nCache-Control: no-store`
      : "";
  const revision = selected?.revisionId ?? "";
  const postEndpoint =
    restStatus?.baseUrl && selected
      ? `${restStatus.baseUrl}/configs?space=${encodeURIComponent(spaceRef)}&name=${encodeURIComponent(selected.name)}&format=${selected.format}`
      : "";
  const createFile =
    selected?.format === "yaml" ? "new-config.yaml" : "new-config.json";
  const curlCreate = postEndpoint
    ? `curl --request POST --url "${postEndpoint}" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --header "Content-Type: application/${selected?.format === "yaml" ? "yaml" : "json"}" \\\n  --data-binary "@${createFile}"`
    : "";
  const curlPatch =
    endpoint && revision
      ? `curl --request PATCH --url "${endpoint}" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --header "Content-Type: application/json" \\\n  --header "If-Match: \\"${revision}\\"" \\\n  --data "{\\"jsonPath\\":\\"app:database:host\\",\\"value\\":\\"10.0.0.1\\"}"`
      : "";
  const curlDelete =
    endpoint && revision
      ? `curl --request DELETE --url "${endpoint}" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --header "If-Match: \\"${revision}\\""`
      : "";
  const archiveBase = restStatus?.baseUrl || "http://127.0.0.1:6329/api/v1";
  const configApiHint = <p>选择并保存一个配置后，即可查看该配置的请求示例。</p>;
  const apiExamples: ApiExampleSection[] = [
    {
      id: "health",
      label: "健康检查",
      content: <><h3>健康检查（GET）</h3><pre>{curlHealth}</pre></>,
    },
    {
      id: "read",
      label: "全量读取",
      content: endpoint ? (
        <>
          <p>
            响应体即配置内容本身（JSON），YAML 会转换为 JSON；响应头
            x-revision-id 为修订号，写入时作为 If-Match 使用。
          </p>
          <h3>curl（全量读取）</h3>
          <pre>{curl}</pre>
          <h3>PowerShell（全量读取）</h3>
          <pre>{powershell}</pre>
          <h3>HTTP（全量读取）</h3>
          <pre>{httpFull}</pre>
        </>
      ) : configApiHint,
    },
    {
      id: "field",
      label: "字段读取",
      content: !endpoint ? configApiHint : pathEndpoint && fieldExample ? (
        <>
          <h3>curl（JSONPath 字段读取）</h3>
          <pre>{`curl --request GET --url "${pathEndpoint}" --header "Authorization: Bearer ${restToken}"`}</pre>
          <h3>PowerShell（JSONPath 字段读取）</h3>
          <pre>{powershellField}</pre>
          <h3>HTTP（JSONPath 字段读取）</h3>
          <pre>{http}</pre>
          <h3>返回示例</h3>
          <pre>{JSON.stringify(fieldExample.value, null, 2)}</pre>
        </>
      ) : <p>当前配置没有可用于示例的字段，请选择包含字段值的配置。</p>,
    },
    {
      id: "create",
      label: "创建配置",
      content: endpoint ? (
        <>
          <h3>创建配置（POST）</h3>
          <p>请求体即配置原文，JSONPath 路径可逐步新增；新建配置不要包含秘密引用。</p>
          <pre>{curlCreate}</pre>
        </>
      ) : configApiHint,
    },
    {
      id: "update",
      label: "修改配置",
      content: endpoint ? (
        <>
          <h3>JSONPath 部分修改（PATCH）</h3>
          <p>
            body 使用 jsonPath + value 设置字段，或 jsonPath + op:remove
            删除字段；patches 数组可一次提交多个修改。必须带 If-Match。
          </p>
          <pre>{curlPatch}</pre>
        </>
      ) : configApiHint,
    },
    {
      id: "delete",
      label: "删除配置",
      content: endpoint ? (
        <>
          <h3>删除配置（DELETE）</h3>
          <p>软删除：本地修订仍保留，之后可重新创建同名配置。</p>
          <pre>{curlDelete}</pre>
        </>
      ) : configApiHint,
    },
    {
      id: "export",
      label: "导出全部配置",
      content: (
        <>
          <h3>导出全部配置（GET，zip）</h3>
          <p>响应正文即 zip 压缩包（application/zip）；含秘密引用的字段脱敏为占位符，不含秘密值。</p>
          <pre>{`curl --request GET --url "${archiveBase}/export" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --output configcenter-export.zip`}</pre>
        </>
      ),
    },
    {
      id: "import-preview",
      label: "导入预检",
      content: (
        <>
          <h3>导入预检（POST，body 为 zip）</h3>
          <p>预检不写数据库，返回空间/配置的新建、覆盖与跳过明细及 sha256。</p>
          <pre>{`curl --request POST --url "${archiveBase}/import/preview" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --header "Content-Type: application/zip" \\\n  --data-binary "@configcenter-export.zip"`}</pre>
        </>
      ),
    },
    {
      id: "import-commit",
      label: "导入提交",
      content: (
        <>
          <h3>导入提交（POST，body 为同一 zip）</h3>
          <p>
            提交时重新解析并校验；可带 If-Match:
            "&lt;sha256&gt;"（预检返回的 sha256）确保文件未被替换。整个导入为单个事务。
          </p>
          <pre>{`curl --request POST --url "${archiveBase}/import/commit" \\\n  --header "Authorization: Bearer ${restToken}" \\\n  --header "Content-Type: application/zip" \\\n  --header "If-Match: \\"<sha256>\\"" \\\n  --data-binary "@configcenter-export.zip"`}</pre>
        </>
      ),
    },
    {
      id: "test",
      label: "测试读取",
      content: endpoint ? (
        <div className="api-test">
          <button
            id="api-test"
            className="primary"
            disabled={apiTesting || !restToken}
            onClick={() => void testRest()}
          >
            {apiTesting ? "正在测试…" : "测试读取"}
          </button>
          <p>测试按钮仅执行当前配置的 GET 读取。</p>
          {apiTestResult && <pre aria-live="polite">{apiTestResult}</pre>}
        </div>
      ) : configApiHint,
    },
  ];
  const createSpaceInDialog = async () => {
    const trimmed = newSpaceName.trim();
    if (!trimmed || saving || readLoading) return;
    setSpaceDialogError("");
    try {
      const created = await api.createWorkspace({ name: trimmed });
      setNewSpaceName("");
      setSelected(null);
      setDraftId(null);
      await loadList(created.id);
    } catch (reason) {
      setSpaceDialogError(safeError(reason).message);
    }
  };
  const startRenameSpace = (item: Workspace) => {
    setSpaceDialogError("");
    setEditingSpaceId(item.id);
    setEditingSpaceName(item.name);
  };
  const confirmRenameSpace = async () => {
    if (!editingSpaceId) return;
    const trimmed = editingSpaceName.trim();
    if (!trimmed) {
      setSpaceDialogError("空间名称不能为空。");
      return;
    }
    setSpaceDialogError("");
    try {
      const updated = await api.renameWorkspace({
        workspaceId: editingSpaceId,
        name: trimmed,
      });
      setSpaces((items) =>
        items.map((item) => (item.id === updated.id ? updated : item)),
      );
      setEditingSpaceId(null);
      setEditingSpaceName("");
    } catch (reason) {
      setSpaceDialogError(safeError(reason).message);
    }
  };
  const removeSpaceInDialog = (item: Workspace) => {
    setSpaceDialogError("");
    setPendingSpaceDelete(item);
    spaceDeleteDialog.current?.showModal();
  };
  const confirmRemoveSpace = async () => {
    const item = pendingSpaceDelete;
    if (!item || deleting) return;
    setDeleting(true);
    setSpaceDialogError("");
    try {
      await api.deleteWorkspace({ workspaceId: item.id });
      setPendingSpaceDelete(null);
      spaceDeleteDialog.current?.close();
      if (item.id === space) {
        setSelected(null);
        setDraftId(null);
        await loadList();
      } else {
        setSpaces((items) => items.filter((entry) => entry.id !== item.id));
      }
    } catch (reason) {
      setSpaceDialogError(safeError(reason).message);
    } finally {
      setDeleting(false);
    }
  };
  const requestDeleteConfig = (config: ConfigView) => {
    setPendingConfigDelete(config);
    setDeleteError("");
    deleteDialog.current?.showModal();
  };
  const removeConfig = async () => {
    const config = pendingConfigDelete;
    if (!config || deleting) return;
    setDeleting(true);
    setDeleteError("");
    try {
      await api.deleteConfig({
        workspaceId: config.workspaceId,
        configId: config.configId,
        expectedRevision: config.revisionId,
      });
      setConfigs((items) =>
        items.filter((item) => item.configId !== config.configId),
      );
      if (selected?.configId === config.configId) {
        setSelected(null);
        setDraftId(null);
        setSecretPaths("");
        transition({ type: "reset", dirty: false });
      }
      deleteDialog.current?.close();
    } catch (reason) {
      setDeleteError(safeError(reason).message);
    } finally {
      setDeleting(false);
    }
  };
  const switchSpace = (workspaceId: string) => {
    setSelected(null);
    setDraftId(null);
    setSecretPaths("");
    transition({ type: "reset", dirty: false });
    void loadList(workspaceId);
  };
  const manageSpaces = (workspace?: Workspace) => {
    openSettings("spaces");
    if (workspace) startRenameSpace(workspace);
    requestAnimationFrame(() => {
      const input = document.getElementById(
        workspace ? `rename-space-${workspace.id}` : "new-space-name",
      ) as HTMLInputElement | null;
      input?.focus();
      input?.select();
    });
  };
  const contextItems: ContextMenuItem[] = [];
  if (contextMenu?.kind === "space") {
    const item = contextMenu.workspace;
    contextItems.push(
      {
        label: "打开空间",
        onSelect: () => confirmAction(() => switchSpace(item.id)),
      },
      { label: "重命名空间", onSelect: () => manageSpaces(item) },
      {
        label: "删除空间",
        danger: true,
        disabled: spaces.length <= 1,
        onSelect: () => {
          if (item.id === space) confirmAction(() => removeSpaceInDialog(item));
          else removeSpaceInDialog(item);
        },
      },
    );
  } else if (contextMenu?.kind === "config") {
    const item = contextMenu.config;
    contextItems.push(
      {
        label: "打开配置",
        onSelect: () => confirmAction(() => void read(item.configId)),
      },
      {
        label: "重命名配置",
        onSelect: () => {
          if (selected?.configId === item.configId) focusConfigName();
          else confirmAction(() => void read(item.configId, true));
        },
      },
      { label: "删除配置", danger: true, onSelect: () => requestDeleteConfig(item) },
    );
  }
  if (contextMenu?.kind === "space" || contextMenu?.kind === "spaces") {
    contextItems.push(
      { label: "新建空间", onSelect: () => manageSpaces() },
      { label: "刷新空间列表", onSelect: () => void loadList(space) },
    );
  } else if (contextMenu) {
    contextItems.push(
      ...(["yaml", "json"] as const).map((nextFormat) => ({
        label: `新建 ${nextFormat.toUpperCase()} 配置`,
        disabled: !space,
        onSelect: () => confirmAction(() => newConfig(nextFormat)),
      })),
      { label: "刷新配置列表", onSelect: () => void loadList(space) },
    );
  }
  return (
    <div className="workbench">
      {contextMenu && (
        <ContextMenu
          {...contextMenu}
          label={
            contextMenu.kind === "space" || contextMenu.kind === "spaces"
              ? "空间右键菜单"
              : "配置右键菜单"
          }
          items={contextItems}
          onClose={() => setContextMenu(null)}
        />
      )}
      {!maximized &&
        resizeDirections.map((direction) => (
          <div
            key={direction}
            className={`window-resize-handle resize-${direction.toLowerCase()}`}
            aria-hidden="true"
            onMouseDown={(event) => resizeWindow(event, direction)}
          />
        ))}
      <button
        id="open-nav"
        className="open-nav"
        aria-expanded={navOpen}
        onClick={() => setNavOpen(true)}
      >
        打开导航菜单
      </button>
      <nav
        className={`navigation ${navOpen ? "open" : ""}`}
        aria-label="主导航"
      >
        <h1 onMouseDown={(event) => dragTitlebar(event, toggleMaximizeWindow)}>
          <img
            className="brand-mark"
            src="/conf.svg"
            alt="CONF"
            draggable={false}
          />
          配置中心
        </h1>
        <p>空间</p>
        <div
          className="space-list"
          role="list"
          tabIndex={-1}
          onContextMenu={(event) => showContextMenu(event, { kind: "spaces" })}
        >
          {spacesLoading ? (
            <p className="nav-status">正在读取空间…</p>
          ) : !spaces.length ? (
            <p className="nav-status">还没有空间，请在桌面设置中创建。</p>
          ) : (
            spaces.map((item) => (
              <button
                key={item.id}
                role="listitem"
                data-workspace-id={item.id}
                aria-haspopup="menu"
                aria-current={item.id === space ? "true" : undefined}
                disabled={saving || readLoading || deleting}
                onClick={() => confirmAction(() => switchSpace(item.id))}
                onContextMenu={(event) =>
                  showContextMenu(event, { kind: "space", workspace: item })
                }
              >
                {item.name}
              </button>
            ))
          )}
        </div>
        <div className="nav-help" aria-label="帮助中心">
          <h3>帮助中心</h3>
          <p>本地优先 · 秘密不进历史。遇到问题先看桌面设置与 API 示例。</p>
          <button type="button" onClick={() => openSettings()}>
            前往桌面设置
          </button>
        </div>
        <button className="close-nav" onClick={() => setNavOpen(false)}>
          关闭导航菜单
        </button>
      </nav>
      <aside
        className={`config-list ${listOpen ? "open" : ""}`}
        aria-label="配置列表"
        tabIndex={-1}
        onContextMenu={(event) => {
          if (!(event.target as Element).closest("button, input"))
            showContextMenu(event, { kind: "configs" });
        }}
      >
        <header
          onMouseDown={(event) => dragTitlebar(event, toggleMaximizeWindow)}
        >
          <h2>配置</h2>
          <span>
            {visible.length}/{configs.length} 项
          </span>
        </header>
        <div className="config-list-tools">
          <label className="visually-hidden" htmlFor="config-search">
            快速检索配置名称
          </label>
          <input
            id="config-search"
            type="search"
            placeholder="快速检索名称"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
          <div className="new-config-menu" ref={newMenuRef}>
            <button
              id="new-config"
              className="icon-button"
              type="button"
              aria-label="新建配置"
              aria-haspopup="menu"
              aria-expanded={newMenuOpen}
              disabled={saving || readLoading}
              onClick={() => setNewMenuOpen((open) => !open)}
            >
              <IconPlus />
            </button>
            {newMenuOpen && (
              <div role="menu" className="new-config-options">
                <button
                  id="new-yaml-config"
                  role="menuitem"
                  type="button"
                  onClick={() => {
                    setNewMenuOpen(false);
                    confirmAction(() => newConfig("yaml"));
                  }}
                >
                  新建YAML配置
                </button>
                <button
                  id="new-json-config"
                  role="menuitem"
                  type="button"
                  onClick={() => {
                    setNewMenuOpen(false);
                    confirmAction(() => newConfig("json"));
                  }}
                >
                  新建JSON配置
                </button>
              </div>
            )}
          </div>
        </div>
        <div
          className="config-view-controls"
          role="group"
          aria-label="配置显示方式"
        >
          <button
            type="button"
            aria-label="列表视图 ListView"
            aria-pressed={listView === "list"}
            onClick={() => setListView("list")}
          >
            <IconView grid={false} /> ListView
          </button>
          <button
            type="button"
            aria-label="网格视图 GridView"
            aria-pressed={listView === "grid"}
            onClick={() => setListView("grid")}
          >
            <IconView grid /> GridView
          </button>
        </div>
        <button className="close-list" onClick={() => setListOpen(false)}>
          关闭配置列表
        </button>
        {listLoading ? (
          <p>正在读取配置…</p>
        ) : visible.length ? (
          <ul className={`config-items ${listView}-view`}>
            {visible.map((item) => (
              <li key={item.configId}>
                <button
                  data-config-id={item.configId}
                  aria-haspopup="menu"
                  disabled={saving || readLoading || deleting}
                  aria-current={
                    selected?.configId === item.configId ? "true" : undefined
                  }
                  onClick={() => confirmAction(() => void read(item.configId))}
                  onContextMenu={(event) =>
                    showContextMenu(event, { kind: "config", config: item })
                  }
                >
                  <span className="config-file-mark" aria-hidden="true">
                    {item.format === "json" ? "{ }" : "≡"}
                  </span>
                  <span className="name">{item.name}</span>
                  <span className="metadata">{item.format.toUpperCase()}</span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <div className="empty">
            <h2>{configs.length ? "没有匹配的配置" : "还没有配置"}</h2>
            <p>
              {configs.length
                ? "尝试更换检索词。"
                : "在当前空间创建一个 YAML 配置。"}
            </p>
          </div>
        )}
      </aside>
      <main
        data-current-config={selected?.configId ?? ""}
        data-revision={selected?.revisionId ?? ""}
        data-save-state={flow.status}
        data-body-hash={selected?.bodyHash ?? ""}
        data-list-ready={!listLoading}
      >
        <header
          className="topbar"
          onMouseDown={(event) => dragTitlebar(event, toggleMaximizeWindow)}
        >
          <div
            className="topbar-title"
            title="拖动移动窗口，双击切换最大化"
          >
            <p>
              {spaces.find((item) => item.id === space)?.name || "正在读取空间"}
              {draftId ? ` · ${format.toUpperCase()}` : ""}
            </p>
            <span className="topbar-subtitle">
              本地优先 · {configs.length} 个配置 ·{" "}
              {dirty ? "有未保存更改" : "已与本地同步"}
            </span>
          </div>
          <div className="topbar-actions">
            <button
              id="theme-toggle"
              className="icon"
              aria-label={
                effectiveTheme === "dark" ? "切换到浅色主题" : "切换到深色主题"
              }
              title={
                effectiveTheme === "dark" ? "切换到浅色主题" : "切换到深色主题"
              }
              onClick={toggleTheme}
            >
              {effectiveTheme === "dark" ? <IconSun /> : <IconMoon />}
            </button>
            <button id="api-example" onClick={() => void openApi()}>
              API 示例
            </button>
            <button
              id="desktop-settings"
              onClick={() => openSettings()}
            >
              桌面设置
            </button>
            <button
              disabled={!editor || !draftId || saving}
              onClick={() =>
                void editor?.getAction("configcenter.validate")?.run()
              }
            >
              校验 {format.toUpperCase()}
            </button>
            {selected && (
              <button
                id="delete-config"
                className="ghost-danger"
                disabled={saving || readLoading || deleting}
                onClick={() => requestDeleteConfig(selected)}
              >
                删除配置
              </button>
            )}
            <button
              id="save-config"
              className="primary"
              disabled={!canSave}
              aria-busy={saving}
              onClick={() => void save()}
            >
              {saving ? "正在保存…" : "保存配置"}
            </button>
            <div className="window-controls" role="group" aria-label="窗口控制">
              <button
                type="button"
                className="win-btn"
                aria-label="最小化"
                title="最小化"
                onClick={minimizeWindow}
              >
                <IconMinus />
              </button>
              <button
                type="button"
                className="win-btn"
                aria-label={maximized ? "还原" : "最大化"}
                title={maximized ? "还原" : "最大化"}
                onClick={toggleMaximizeWindow}
              >
                {maximized ? <IconRestore /> : <IconMaximize />}
              </button>
              <button
                type="button"
                className="win-btn close"
                aria-label="关闭"
                title="关闭"
                onClick={closeWindow}
              >
                <IconClose />
              </button>
            </div>
          </div>
        </header>
        <button
          id="open-list"
          className="open-list"
          onClick={() => setListOpen(true)}
        >
          选择配置
        </button>
        {error && (
          <div className="error" role="alert">
            <p>{error.message}</p>
            {error.code === "REVISION_CONFLICT" && draftId && (
              <button onClick={() => void read(draftId)}>
                重新读取最新版本
              </button>
            )}
            {["OUTCOME_UNKNOWN", "OPERATION_REUSED"].includes(error.code) && (
              <button
                disabled={readLoading}
                onClick={() => void queryOutcome()}
              >
                查询保存结果
              </button>
            )}
          </div>
        )}
        {readLoading && <p>正在读取正文…</p>}
        {!draftId ? (
          <div className="unselected">选择一个配置，或通过加号新建配置。</div>
        ) : (
          <>
            <section className="editor-header">
              <label htmlFor="config-name">配置名称</label>
              <input
                id="config-name"
                value={name}
                disabled={saving || readLoading}
                aria-invalid={!validName}
                onChange={(event) => setName(event.target.value)}
              />
              {format === "json" ? (
                <>
                  <label htmlFor="secret-paths">
                    秘密字段路径（每行一个 JSON Pointer）
                  </label>
                  <textarea
                    id="secret-paths"
                    value={secretPaths}
                    disabled={saving || readLoading}
                    placeholder="/credential"
                    onChange={(event) => setSecretPaths(event.target.value)}
                  />
                  <button
                    id="declare-secret"
                    disabled={
                      !secretPaths || saving || diagnostics.length > 0
                    }
                    onClick={() => void beginSecret()}
                  >
                    声明秘密
                  </button>
                </>
              ) : null}
            </section>
            <ConfigEditor
              key={`${draftId}-${format}-${editorEpoch}`}
              modelId={draftId}
              value={body}
              format={format}
              frozen={saving || readLoading || uncertain}
              onChange={setBody}
              onDiagnostics={(items, pending) => {
                setDiagnostics(items);
                setValidating(pending);
              }}
              onReady={setEditor}
              onNormalized={(next) => {
                setBody(next);
                setSelected((current) =>
                  current && current.configId === draftId
                    ? { ...current, body: next }
                    : current,
                );
              }}
            />
            <p className="keyboard-help">
              Tab 使用两个空格缩进；Shift+Tab 减少缩进；Ctrl+M 切换 Tab 焦点模式。失焦时会自动整理
              JSON/YAML 缩进。
            </p>
            <Problems
              items={diagnostics}
              editor={editor}
              pending={validating}
              format={format}
            />
            <footer>
              <img className="status-brand" src="/conf.svg" width="28" height="28" alt="CONF" />
              <span aria-live="polite">
                {saving ? "正在保存…" : dirty ? "未保存更改" : "已保存"}
              </span>
              <span className="metadata">
                修订 {selected?.revisionId ?? "—"}
              </span>
            </footer>
          </>
        )}
      </main>
      <dialog
        ref={discardDialog}
        className="dialog"
        aria-labelledby="discard-title"
        onClick={(event) => {
          if (event.target === event.currentTarget)
            discardDialog.current?.close();
        }}
        onClose={() => {
          if (pendingAction.current) {
            pendingAction.current = null;
            void invoke("cancel_exit_confirmation").catch(() => {});
          }
        }}
      >
        <div className="dialog-head">
          <div>
            <h2 id="discard-title">放弃未保存更改？</h2>
            <p>当前草稿将丢失，已保存内容保持不变。</p>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            onClick={() => discardDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <div className="dialog-body">
          <p>放弃后无法恢复本次编辑内容；如需保留，请选择“保存并继续”。</p>
        </div>
        <div className="dialog-actions">
          <button id="keep-editing" onClick={keepEditing}>
            继续编辑
          </button>
          <button className="danger" onClick={discard}>
            放弃更改
          </button>
          <button
            className="primary"
            disabled={!canSave}
            onClick={() =>
              void save().then((ok) => {
                if (ok) discard();
              })
            }
          >
            保存并继续
          </button>
        </div>
      </dialog>
      <dialog
        ref={apiDialog}
        className="dialog api-dialog"
        aria-labelledby="api-title"
        onClick={(event) => {
          if (event.target === event.currentTarget) apiDialog.current?.close();
        }}
      >
        <div className="dialog-head">
          <div>
            <h2 id="api-title">本机 HTTP API</h2>
            <p>
              仅绑定 127.0.0.1:6329 · 令牌保存在 ~/.configcenter/token.yml ·
              scope：configs:read / configs:write / configs:delete
            </p>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            onClick={() => apiDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <ApiExampleTabs
          sections={apiExamples}
          ready={!!restStatus?.enabled && !!restToken}
        >
          <p>
            接口默认开启，仅绑定 127.0.0.1:6329。令牌不要放入
            URL、日志或配置正文；可在“桌面设置”中手动修改或随机生成。
          </p>
          <p>
            状态：
            {restStatus
              ? restStatus.enabled
                ? `已启动 ${restStatus.baseUrl}`
                : "已停止"
              : "正在读取…"}
          </p>
          {!restStatus ? (
            <div className="api-state">
              <p>正在读取接口状态…</p>
            </div>
          ) : !restStatus.enabled ? (
            <div className="api-state">
              <p>HTTP 接口尚未启动。</p>
              <button className="primary" onClick={() => void startRest()}>
                启动本机 HTTP 接口
              </button>
            </div>
          ) : !restToken ? (
            <div className="api-state">
              <p>
                接口已启动，但本窗口没有读取到令牌。请在“桌面设置”中生成或输入令牌后重试。
              </p>
              <button className="primary" onClick={() => void startRest()}>
                重新启动接口
              </button>
            </div>
          ) : null}
        </ApiExampleTabs>
      </dialog>
      <dialog
        ref={settingsDialog}
        className="dialog settings-dialog"
        aria-labelledby="settings-title"
        onClick={(event) => {
          if (event.target === event.currentTarget)
            settingsDialog.current?.close();
        }}
        onClose={() => {
          setSettingsError("");
          setSpaceDialogError("");
          setEditingSpaceId(null);
          setEditingSpaceName("");
        }}
      >
        <div className="dialog-head">
          <div>
            <h2 id="settings-title">桌面设置</h2>
            <p>管理桌面偏好、配置同步与本机接口</p>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            onClick={() => settingsDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <div
          className="settings-tabs"
          role="tablist"
          aria-label="设置分类"
          aria-orientation="horizontal"
        >
          {settingsTabs.map((tab, index) => (
            <button
              key={tab.id}
              id={`settings-tab-${tab.id}`}
              type="button"
              role="tab"
              aria-selected={settingsTab === tab.id}
              aria-controls={`settings-panel-${tab.id}`}
              tabIndex={settingsTab === tab.id ? 0 : -1}
              onClick={() => setSettingsTab(tab.id)}
              onKeyDown={(event) => {
                let next = index;
                if (event.key === "ArrowRight")
                  next = (index + 1) % settingsTabs.length;
                else if (event.key === "ArrowLeft")
                  next = (index + settingsTabs.length - 1) % settingsTabs.length;
                else if (event.key === "Home") next = 0;
                else if (event.key === "End") next = settingsTabs.length - 1;
                else return;
                event.preventDefault();
                setSettingsTab(settingsTabs[next].id);
                document
                  .getElementById(`settings-tab-${settingsTabs[next].id}`)
                  ?.focus();
              }}
            >
              {tab.label}
            </button>
          ))}
        </div>
        <div className="dialog-body settings-body">
          {settingsError && (
            <p className="error" role="alert">
              {settingsError}
            </p>
          )}
          <section
            id="settings-panel-general"
            className="settings-panel"
            role="tabpanel"
            aria-labelledby="settings-tab-general"
            tabIndex={0}
            hidden={settingsTab !== "general"}
          >
            <h3>桌面行为</h3>
            <p>设置关闭窗口与开机启动时的行为，修改后点击“保存常规设置”。</p>
            <label className="check">
              <input
                type="checkbox"
                checked={closeToTray}
                onChange={(event) => setCloseToTray(event.target.checked)}
              />{" "}
              关闭窗口时最小化到托盘
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={autostartEnabled}
                onChange={(event) => setAutostartEnabled(event.target.checked)}
              />{" "}
              开机静默启动并常驻托盘
            </label>
          </section>
          <section
            id="settings-panel-sync"
            className="settings-panel"
            role="tabpanel"
            aria-labelledby="settings-tab-sync"
            tabIndex={0}
            hidden={settingsTab !== "sync"}
          >
            <h3>配置与应用偏好同步</h3>
            <p>
              与 AI 配置管理器双向同步配置、空间、主题和关闭到托盘行为；开机启动仅保存在本机。秘密值不会参与同步。
            </p>
            {preferenceSyncError && (
              <p className="error" role="alert">
                {preferenceSyncError}
              </p>
            )}
            {preferenceSync ? (
              <>
                <p aria-live="polite">
                  {preferenceSync.registered
                    ? "已注册到 AI 配置管理器"
                    : "尚未注册"}
                  {preferenceSync.running ? " · 同步进行中" : ""}
                  {preferenceSync.errorCode
                    ? ` · ${syncMessage(preferenceSync.errorCode)}`
                    : ""}
                </p>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={preferenceSync.enabled}
                    disabled={preferenceSyncBusy}
                    onChange={(event) =>
                      void updatePreferenceSync({
                        action: "set_enabled",
                        enabled: event.target.checked,
                      })
                    }
                  />{" "}
                  参与同步
                </label>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={preferenceSync.autoSync}
                    disabled={preferenceSyncBusy || !preferenceSync.enabled}
                    onChange={(event) =>
                      void updatePreferenceSync({
                        action: "set_auto_sync",
                        enabled: event.target.checked,
                      })
                    }
                  />{" "}
                  随管理器自动同步
                </label>
                <button
                  type="button"
                  disabled={
                    preferenceSyncBusy ||
                    preferenceSync.running ||
                    !preferenceSync.enabled
                  }
                  onClick={() => void updatePreferenceSync({ action: "sync" })}
                >
                  立即同步
                </button>
                <p className="token-notice">
                  上次成功：{preferenceSync.lastSyncedAt ?? "尚未同步"}
                </p>
              </>
            ) : (
              <p aria-live="polite">
                {preferenceSyncBusy
                  ? "正在读取同步状态…"
                  : "AI 配置管理器未运行或同步尚未启动。"}
              </p>
            )}
          </section>
          <section
            id="settings-panel-api"
            className="settings-panel"
            role="tabpanel"
            aria-labelledby="settings-tab-api"
            tabIndex={0}
            hidden={settingsTab !== "api"}
          >
            <h3>本机 HTTP API 令牌</h3>
            <p>
              令牌保存在 {tokenPath || "~/.configcenter/token.yml"}
              ，仅用于 127.0.0.1:6329；修改后立即生效，旧令牌随即失效。
            </p>
            {tokenError && (
              <p className="error" role="alert">
                {tokenError}
              </p>
            )}
            <label htmlFor="access-token">
              访问令牌
              <input
                id="access-token"
                type="text"
                value={tokenDraft}
                maxLength={256}
                spellCheck={false}
                autoComplete="off"
                placeholder="16–256 个可打印 ASCII 字符"
                onChange={(event) => setTokenDraft(event.target.value)}
              />
            </label>
            <div className="token-row">
              <button
                id="generate-token"
                type="button"
                disabled={tokenSaving}
                onClick={() => void applyAccessToken(null)}
              >
                随机生成
              </button>
              <button
                id="save-token"
                type="button"
                className="primary"
                disabled={tokenSaving || !tokenDraft.trim()}
                onClick={() => void applyAccessToken(tokenDraft.trim())}
              >
                保存令牌
              </button>
            </div>
            {tokenNotice && (
              <p className="token-notice" aria-live="polite">
                {tokenNotice}
              </p>
            )}
            <button type="button" onClick={() => void openApi()}>
              查看 API 状态与请求示例
            </button>
          </section>
          <section
            id="settings-panel-spaces"
            className="settings-panel"
            role="tabpanel"
            aria-labelledby="settings-tab-spaces"
            tabIndex={0}
            hidden={settingsTab !== "spaces"}
          >
            <h3>空间管理</h3>
            <p>按空间组织配置。仅空空间可以删除，至少保留一个空间。</p>
            {spaceDialogError && (
              <p className="error" role="alert">
                {spaceDialogError}
              </p>
            )}
            <form
              className="space-create-row"
              onSubmit={(event) => {
                event.preventDefault();
                confirmAction(() => void createSpaceInDialog());
              }}
            >
              <label className="visually-hidden" htmlFor="new-space-name">
                空间名称
              </label>
              <input
                id="new-space-name"
                value={newSpaceName}
                maxLength={128}
                onChange={(event) => setNewSpaceName(event.target.value)}
                placeholder="输入空间名称新建空间"
              />
              <button
                id="create-space"
                className="primary"
                type="submit"
                disabled={!newSpaceName.trim() || saving || readLoading}
              >
                新建
              </button>
            </form>
            {spaces.length ? (
              <div className="space-table-scroll">
                <table className="space-table">
                  <caption className="visually-hidden">空间列表</caption>
                  <thead>
                    <tr>
                      <th scope="col">空间名称</th>
                      <th scope="col">状态</th>
                      <th scope="col">操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    {spaces.map((item) => (
                      <tr key={item.id}>
                        <td>
                          {editingSpaceId === item.id ? (
                            <form
                              onSubmit={(event) => {
                                event.preventDefault();
                                void confirmRenameSpace();
                              }}
                            >
                              <label
                                className="visually-hidden"
                                htmlFor={`rename-space-${item.id}`}
                              >
                                重命名空间
                              </label>
                              <input
                                id={`rename-space-${item.id}`}
                                value={editingSpaceName}
                                maxLength={128}
                                onChange={(event) =>
                                  setEditingSpaceName(event.target.value)
                                }
                              />
                            </form>
                          ) : (
                            <span className="name">{item.name}</span>
                          )}
                        </td>
                        <td>{item.id === space ? "当前" : "—"}</td>
                        <td>
                          <div className="space-row-actions">
                            {editingSpaceId === item.id ? (
                              <>
                                <button
                                  type="button"
                                  disabled={!editingSpaceName.trim()}
                                  onClick={() => void confirmRenameSpace()}
                                >
                                  保存
                                </button>
                                <button
                                  type="button"
                                  onClick={() => {
                                    setEditingSpaceId(null);
                                    setEditingSpaceName("");
                                  }}
                                >
                                  取消
                                </button>
                              </>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  disabled={saving || readLoading}
                                  onClick={() => startRenameSpace(item)}
                                >
                                  修改
                                </button>
                                <button
                                  type="button"
                                  disabled={saving || readLoading}
                                  onClick={() => removeSpaceInDialog(item)}
                                >
                                  删除
                                </button>
                              </>
                            )}
                          </div>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <p>还没有空间。</p>
            )}
          </section>
          <section
            id="settings-panel-import-export"
            className="settings-panel"
            role="tabpanel"
            aria-labelledby="settings-tab-import-export"
            tabIndex={0}
            hidden={settingsTab !== "import-export"}
          >
            <h3>导入与导出</h3>
            <p>
              导出包含全部空间的配置正文，不含秘密值；含秘密引用的字段会脱敏为占位符。导入先预检并显示冲突，确认后以单个事务写入。
            </p>
            <div className="token-row">
              <button
                id="export-configs"
                type="button"
                disabled={archiveBusy || settingsSaving}
                onClick={() => void exportArchive()}
              >
                导出全部配置 (zip)
              </button>
              <button
                id="import-configs"
                type="button"
                disabled={archiveBusy || settingsSaving}
                onClick={() => void previewImport()}
              >
                导入配置 (zip)
              </button>
            </div>
            {archiveNotice && (
              <p className="token-notice" aria-live="polite">
                {archiveNotice}
              </p>
            )}
            {archiveError && (
              <p className="error" role="alert">
                {archiveError}
              </p>
            )}
          </section>
        </div>
        <div className="dialog-actions">
          <button onClick={() => settingsDialog.current?.close()}>关闭</button>
          {settingsTab === "general" && (
            <button
              className="primary"
              disabled={settingsSaving}
              onClick={() => void saveDesktop()}
            >
              {settingsSaving ? "正在保存…" : "保存常规设置"}
            </button>
          )}
        </div>
      </dialog>
      <dialog
        ref={importDialog}
        className="dialog"
        aria-labelledby="import-title"
        onClick={(event) => {
          if (event.target === event.currentTarget)
            importDialog.current?.close();
        }}
        onClose={() => setImportPreview(null)}
      >
        <div className="dialog-head">
          <div>
            <h2 id="import-title">导入预览</h2>
            <p>{importPreview?.path}</p>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            onClick={() => importDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <div className="dialog-body">
          {importPreview ? (
            <>
              <p>
                将处理 {importPreview.counts.spaces} 个空间、
                {importPreview.counts.created +
                  importPreview.counts.replaced +
                  importPreview.counts.blocked}{" "}
                个配置：新建 {importPreview.counts.created}、覆盖{" "}
                {importPreview.counts.replaced}、跳过{" "}
                {importPreview.counts.blocked}
                {importPreview.counts.redacted
                  ? `；压缩包内 ${importPreview.counts.redacted} 个配置已脱敏`
                  : ""}
                。
              </p>
              <p>
                覆盖会生成新的修订并保留历史；同名空间直接复用。预检不会写入任何数据。
              </p>
              <ul className="import-spaces">
                {importPreview.spaces.map((space) => (
                  <li key={space.name}>
                    <strong>{space.name}</strong>
                    <span>
                      {space.action === "create" ? "新建空间" : "已有空间"}
                    </span>
                    {space.configs.length > 0 && (
                      <ul>
                        {space.configs.map((config) => (
                          <li key={config.name}>
                            {config.name}（{config.format.toUpperCase()}）·{" "}
                            {config.action === "create"
                              ? "新建"
                              : config.action === "replace"
                                ? "覆盖"
                                : "跳过"}
                            {config.reason ? `：${config.reason}` : ""}
                          </li>
                        ))}
                      </ul>
                    )}
                  </li>
                ))}
              </ul>
              <p>确认后导入为单个事务：任一写入失败会整体回滚。</p>
            </>
          ) : (
            <p>正在读取预检结果…</p>
          )}
          {importError && (
            <p className="error" role="alert">
              {importError}
            </p>
          )}
        </div>
        <div className="dialog-actions">
          <button
            disabled={archiveBusy}
            onClick={() => importDialog.current?.close()}
          >
            取消
          </button>
          <button
            id="commit-import"
            className="primary"
            disabled={archiveBusy || !importPreview}
            onClick={() => void commitImport()}
          >
            {archiveBusy ? "正在导入…" : "确认导入"}
          </button>
        </div>
      </dialog>
      <dialog
        ref={spaceDeleteDialog}
        className="dialog"
        aria-labelledby="space-delete-title"
        onCancel={(event) => {
          if (deleting) event.preventDefault();
        }}
        onClick={(event) => {
          if (!deleting && event.target === event.currentTarget)
            spaceDeleteDialog.current?.close();
        }}
        onClose={() => setPendingSpaceDelete(null)}
      >
        <div className="dialog-head">
          <div>
            <h2 id="space-delete-title">删除空间</h2>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            disabled={deleting}
            onClick={() => spaceDeleteDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <div className="dialog-body">
          <p>
            仅可删除空空间，且无法恢复。确定删除空间“
            {pendingSpaceDelete?.name}”吗？
          </p>
          {spaceDialogError && <p className="error" role="alert">{spaceDialogError}</p>}
        </div>
        <div className="dialog-actions">
          <button
            disabled={deleting}
            onClick={() => spaceDeleteDialog.current?.close()}
          >
            取消
          </button>
          <button
            className="danger"
            disabled={deleting}
            onClick={() => void confirmRemoveSpace()}
          >
            {deleting ? "正在删除…" : "删除"}
          </button>
        </div>
      </dialog>
      <dialog
        ref={deleteDialog}
        className="dialog"
        aria-labelledby="delete-config-title"
        onCancel={(event) => {
          if (deleting) event.preventDefault();
        }}
        onClick={(event) => {
          if (!deleting && event.target === event.currentTarget)
            deleteDialog.current?.close();
        }}
        onClose={() => {
          setDeleteError("");
          setPendingConfigDelete(null);
        }}
      >
        <div className="dialog-head">
          <div>
            <h2 id="delete-config-title">删除配置</h2>
          </div>
          <button
            className="dialog-x"
            aria-label="关闭"
            disabled={deleting}
            onClick={() => deleteDialog.current?.close()}
          >
            <IconClose />
          </button>
        </div>
        <div className="dialog-body">
          <p>
            将从配置列表移除“{pendingConfigDelete?.name}
            ”。本地修订记录仍保留，之后可以重新创建同名配置。
          </p>
          {dirty && selected?.configId === pendingConfigDelete?.configId && (
            <p>当前配置的未保存更改也将丢弃。</p>
          )}
          {deleteError && (
            <p className="error" role="alert">
              {deleteError}
            </p>
          )}
        </div>
        <div className="dialog-actions">
          <button
            disabled={deleting}
            onClick={() => deleteDialog.current?.close()}
          >
            取消
          </button>
          <button
            className="danger"
            disabled={deleting}
            onClick={() => void removeConfig()}
          >
            {deleting ? "正在删除…" : "删除"}
          </button>
        </div>
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<Workbench />);
