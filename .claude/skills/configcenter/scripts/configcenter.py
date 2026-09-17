#!/usr/bin/env python3
"""ConfigCenter 本地 REST 接口 CLI（仅使用 Python 标准库）。

令牌默认读取 ~/.configcenter/token.yml（可用 --token-file 覆盖），
接口地址默认 http://127.0.0.1:6329/api/v1（可用 --base-url 覆盖）。
接口需先在配置中心桌面应用的“本地接口”面板中启动，且不发送 Origin 头。
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from datetime import datetime
from pathlib import Path

API_PREFIX = "/api/v1"
DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 6329
DEFAULT_BASE_URL = f"http://{DEFAULT_HOST}:{DEFAULT_PORT}{API_PREFIX}"
TOKEN_MIN_LENGTH = 16
TOKEN_MAX_LENGTH = 256
BODY_LIMIT = 1_048_576
ARCHIVE_LIMIT = 32 * 1024 * 1024
REQUEST_LIMIT_PER_MINUTE = 120

EXIT_OK = 0
EXIT_API = 1
EXIT_USAGE = 2
EXIT_CONFIRM = 3

HINTS = {
    "AUTH_REQUIRED": "令牌无效或与运行中的接口不一致；请核对 ~/.configcenter/token.yml（可在应用“本地接口”面板重新生成）。",
    "RATE_LIMITED": f"超过每分钟 {REQUEST_LIMIT_PER_MINUTE} 次请求限制，请稍后重试。",
    "REVISION_CONFLICT": "配置已被修改；重新执行 get 获取最新 revisionId 后重试。",
    "NAME_CONFLICT": "同名配置已存在；修改请用 patch，或改用其他 name。",
    "NOT_FOUND": "空间或配置不存在；可用 list 查看现有空间与配置。",
    "JSONPATH_NOT_FOUND": "字段路径不存在；路径用冒号分隔，如 app:database:host。",
    "JSONPATH_INVALID": "字段路径无效；路径用冒号分隔，数组下标写数字，如 app:hosts:0。",
    "JSONPATH_UNSUPPORTED_FORMAT": "该配置格式不支持字段路径读写，仅 json/yaml。",
    "SCOPE_DENIED": "令牌缺少所需权限（读取/写入/删除）。",
    "HOST_DENIED": "Host 头未获允许；请使用 127.0.0.1:6329 访问。",
    "ORIGIN_DENIED": "请求携带了不允许的 Origin 头；本脚本不会发送 Origin。",
    "PAYLOAD_TOO_LARGE": "请求正文超过 1 MiB 上限。",
    "ARCHIVE_LIMIT": "导入包超过 32 MiB 上限。",
    "ARCHIVE_CHANGED": "文件与预检版本不一致；请重新执行 import preview。",
    "ARCHIVE_INVALID": "导入包结构无效；仅支持本应用导出的归档格式。",
    "ARCHIVE_INTEGRITY": "导入包校验失败，请重新导出。",
    "ARCHIVE_REFERENCE": "导入包包含无法安全转换的秘密引用。",
    "DB_BUSY": "数据库繁忙，请稍后重试。",
    "VAULT_LOCKED": "系统保险库已锁定，秘密相关操作失败关闭。",
    "VAULT_UNAVAILABLE": "系统保险库不可用，秘密相关操作失败关闭。",
}


class CliError(Exception):
    def __init__(self, message: str, exit_code: int = EXIT_USAGE) -> None:
        super().__init__(message)
        self.exit_code = exit_code


class ApiError(CliError):
    def __init__(self, status: int, code: str, title: str, instance: str) -> None:
        hint = HINTS.get(code)
        message = f"API {status} {code}: {title}"
        if hint:
            message += f"\n  hint: {hint}"
        if instance:
            message += f"\n  instance: {instance}"
        super().__init__(message, EXIT_API)


def fail(message: str, exit_code: int = EXIT_USAGE):
    raise CliError(message, exit_code)


def default_token_file() -> Path:
    home = os.environ.get("USERPROFILE") or os.environ.get("HOME")
    if not home:
        fail("无法确定用户主目录（USERPROFILE/HOME 均未设置）")
    return Path(home) / ".configcenter" / "token.yml"


def unquote_yaml_scalar(raw: str) -> str:
    value = raw.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in ("'", '"'):
        return value[1:-1]
    marker = value.find(" #")
    if marker >= 0:
        value = value[:marker].rstrip()
    return value


def load_token(path: Path) -> str:
    try:
        text = path.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        fail(
            f"令牌文件不存在：{path}\n"
            "  请先启动配置中心桌面应用并开启“本地接口”，应用会自动生成该文件。"
        )
    except OSError as error:
        fail(f"无法读取令牌文件 {path}：{error}")
    token = None
    for line in text.splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if line[:1].isspace():
            continue
        match = re.match(r"token:\s*(.+?)\s*$", line)
        if match:
            token = unquote_yaml_scalar(match.group(1))
            break
    if not token:
        fail(f"令牌文件缺少顶层 token 字段：{path}")
    if not (TOKEN_MIN_LENGTH <= len(token) <= TOKEN_MAX_LENGTH) or any(
        not (0x21 <= byte <= 0x7E) for byte in token.encode("utf-8", "ignore")
    ):
        fail(f"令牌格式无效（长度需 {TOKEN_MIN_LENGTH}-{TOKEN_MAX_LENGTH} 且为可见 ASCII）：{path}")
    return token


def http(
    method: str,
    path: str,
    token: str,
    *,
    base_url: str,
    query: dict | None = None,
    body: bytes | None = None,
    content_type: str | None = None,
    extra_headers: dict | None = None,
    timeout: float = 20.0,
):
    url = base_url.rstrip("/") + path
    if query:
        url += "?" + urllib.parse.urlencode(query)
    request = urllib.request.Request(url, data=body, method=method)
    request.add_header("Authorization", f"Bearer {token}")
    if content_type:
        request.add_header("Content-Type", content_type)
    for name, value in (extra_headers or {}).items():
        request.add_header(name, value)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(request, timeout=timeout) as response:
            return response.status, response.headers, response.read()
    except urllib.error.HTTPError as error:
        payload = error.read()
        problem = {}
        try:
            parsed = json.loads(payload.decode("utf-8"))
            if isinstance(parsed, dict):
                problem = parsed
        except (UnicodeDecodeError, ValueError):
            problem = {}
        code = str(problem.get("code") or f"HTTP_{error.code}")
        title = str(problem.get("title") or error.reason or "请求失败")
        raise ApiError(error.code, code, title, str(problem.get("instance") or path))
    except urllib.error.URLError as error:
        reason = error.reason
        if isinstance(reason, ConnectionRefusedError) or "refused" in str(reason).lower():
            fail(
                f"无法连接本地接口 {base_url}\n"
                "  请先打开配置中心桌面应用，并在“本地接口”面板启动接口（固定端口 6329）。",
                EXIT_API,
            )
        fail(f"网络错误：{reason}", EXIT_API)


def print_json(value) -> None:
    print(json.dumps(value, ensure_ascii=False, indent=2, sort_keys=False))


def decode_json(body: bytes):
    try:
        return json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, ValueError):
        fail("响应不是合法 JSON（应用版本可能不匹配）", EXIT_API)


def read_text(source_file: str, inline: str | None) -> str:
    if inline is not None:
        return inline
    if source_file == "-":
        return sys.stdin.buffer.read().decode("utf-8")
    try:
        return Path(source_file).read_text(encoding="utf-8")
    except OSError as error:
        fail(f"无法读取文件 {source_file}：{error}")


def read_bytes(source_file: str) -> bytes:
    if source_file == "-":
        data = sys.stdin.buffer.read()
    else:
        try:
            data = Path(source_file).read_bytes()
        except OSError as error:
            fail(f"无法读取文件 {source_file}：{error}")
    if not data:
        fail("输入为空")
    if len(data) > ARCHIVE_LIMIT:
        fail(f"文件超过 {ARCHIVE_LIMIT // (1024 * 1024)} MiB 上限：{len(data)} 字节")
    return data


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_manifest(blob: bytes) -> dict:
    try:
        with zipfile.ZipFile(io.BytesIO(blob)) as archive:
            with archive.open("manifest.json") as entry:
                manifest = json.loads(entry.read().decode("utf-8"))
    except (zipfile.BadZipFile, KeyError, ValueError, UnicodeDecodeError):
        fail("归档缺少可解析的 manifest.json（不是本应用导出的包）", EXIT_API)
    if not isinstance(manifest, dict):
        fail("manifest.json 结构无效", EXIT_API)
    return manifest


def require_confirmation(flag: bool, action: str) -> None:
    if not flag:
        fail(
            f"“{action}”会修改本机数据，需在用户明确要求该操作后追加 --yes 确认。",
            EXIT_CONFIRM,
        )


def fetch_revision(args, token: str, base_url: str) -> str:
    _, headers, _ = http(
        "GET",
        "/configs",
        token,
        base_url=base_url,
        query={"space": args.space, "name": args.name},
        timeout=args.timeout,
    )
    revision = headers.get("X-Revision-Id")
    if not revision:
        fail("响应缺少 X-Revision-Id，无法安全更新", EXIT_API)
    return revision


def parse_value(raw: str, force_string: bool):
    if force_string:
        return raw
    try:
        return json.loads(raw)
    except ValueError:
        return raw


def build_patch_payload(args) -> dict:
    if args.patch_file:
        if args.set or args.remove:
            fail("--patch-file 不能与 --set/--remove 同时使用")
        text = read_text(args.patch_file, None)
        try:
            payload = json.loads(text)
        except ValueError as error:
            fail(f"--patch-file 不是合法 JSON：{error}")
        if isinstance(payload, list):
            payload = {"patches": payload}
        if not isinstance(payload, dict):
            fail("--patch-file 顶层必须是对象或数组")
        return payload
    operations = []
    for item in args.set or []:
        path, separator, raw = item.partition("=")
        if not separator or not path.strip():
            fail(f"--set 需要 path=value 形式：{item}")
        operations.append({"jsonPath": path, "value": parse_value(raw, args.string_values)})
    for path in args.remove or []:
        if not path.strip():
            fail("--remove 缺少字段路径")
        operations.append({"jsonPath": path, "op": "remove"})
    if not operations:
        fail("需要至少一个 --set / --remove / --patch-file")
    if len(operations) == 1:
        return operations[0]
    return {"patches": operations}


def envelope_line(action: str, data: dict) -> str:
    return (
        f"{action} {data.get('name', '')} format={data.get('format', '?')} "
        f"revisionId={data.get('revisionId', '?')} bodyHash={data.get('bodyHash', '?')}"
    )


def cmd_health(args, token: str, base_url: str) -> int:
    _, _, body = http("GET", "/health/live", token, base_url=base_url, timeout=args.timeout)
    data = decode_json(body)
    if args.json:
        print_json(data)
    else:
        print(f"live · apiVersion {data.get('apiVersion', '?')}")
    return EXIT_OK


def cmd_list(args, token: str, base_url: str) -> int:
    _, _, blob = http("GET", "/export", token, base_url=base_url, timeout=max(args.timeout, 60.0))
    manifest = read_manifest(blob)
    spaces = manifest.get("spaces", [])
    if not isinstance(spaces, list):
        fail("manifest.json 缺少 spaces 列表", EXIT_API)
    if args.space:
        spaces = [space for space in spaces if space.get("name") == args.space]
        if not spaces:
            fail(f"空间不存在：{args.space}（可用 list 查看现有空间）", EXIT_API)
    if args.json:
        print_json(
            {
                "exportedAt": manifest.get("exportedAt"),
                "archiveBytes": len(blob),
                "spaces": spaces,
            }
        )
        return EXIT_OK
    configs = sum(len(space.get("configs", []) or []) for space in spaces)
    print(
        f"spaces={len(spaces)} configs={configs} archiveBytes={len(blob)} "
        f"exportedAt={manifest.get('exportedAt', '?')}"
    )
    for space in spaces:
        print(f"[{space.get('name', '?')}]")
        for config in space.get("configs", []) or []:
            flags = " redacted" if config.get("redacted") else ""
            print(
                f"  {config.get('name', '?')}  format={config.get('format', '?')}  "
                f"hash={str(config.get('bodyHash', ''))[:12]}{flags}"
            )
    return EXIT_OK


def cmd_get(args, token: str, base_url: str) -> int:
    query = {"space": args.space, "name": args.name}
    if args.json_path:
        query["jsonPath"] = args.json_path
    _, headers, body = http("GET", "/configs", token, base_url=base_url, query=query, timeout=args.timeout)
    content = decode_json(body)
    revision = headers.get("X-Revision-Id")
    etag = headers.get("ETag")
    if args.json:
        print_json(
            {
                "space": args.space,
                "name": args.name,
                "jsonPath": args.json_path,
                "revisionId": revision,
                "etag": etag,
                "content": content,
            }
        )
    else:
        print(f"# revisionId={revision} etag={etag}")
        print_json(content)
    return EXIT_OK


def cmd_create(args, token: str, base_url: str) -> int:
    if (args.file is None) == (args.body is None):
        fail("必须且只能提供 --file（或 - 读标准输入）与 --body 之一")
    payload = read_text(args.file, args.body).encode("utf-8")
    if len(payload) > BODY_LIMIT:
        fail(f"正文超过 {BODY_LIMIT // (1024 * 1024)} MiB 上限")
    content_type = "application/yaml" if args.format == "yaml" else "application/json"
    _, _, body = http(
        "POST",
        "/configs",
        token,
        base_url=base_url,
        query={"space": args.space, "name": args.name, "format": args.format},
        body=payload,
        content_type=content_type,
        timeout=args.timeout,
    )
    data = decode_json(body)
    if args.json:
        print_json(data)
    else:
        print(envelope_line("created", data))
    return EXIT_OK


def cmd_patch(args, token: str, base_url: str) -> int:
    require_confirmation(args.yes, f"patch {args.space}/{args.name}")
    payload = build_patch_payload(args)
    revision = args.if_match or fetch_revision(args, token, base_url)
    _, _, body = http(
        "PATCH",
        "/configs",
        token,
        base_url=base_url,
        query={"space": args.space, "name": args.name},
        body=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
        content_type="application/json",
        extra_headers={"If-Match": f'"{revision}"'},
        timeout=args.timeout,
    )
    data = decode_json(body)
    if args.json:
        print_json(data)
    else:
        print(envelope_line("patched", data))
    return EXIT_OK


def cmd_delete(args, token: str, base_url: str) -> int:
    require_confirmation(args.yes, f"delete {args.space}/{args.name}")
    revision = args.if_match or fetch_revision(args, token, base_url)
    _, _, body = http(
        "DELETE",
        "/configs",
        token,
        base_url=base_url,
        query={"space": args.space, "name": args.name},
        extra_headers={"If-Match": f'"{revision}"'},
        timeout=args.timeout,
    )
    data = decode_json(body)
    if args.json:
        print_json(data)
    else:
        print(f"deleted {data.get('name', '')} format={data.get('format', '?')}（软删除，修订历史保留）")
    return EXIT_OK


def cmd_export(args, token: str, base_url: str) -> int:
    _, _, blob = http("GET", "/export", token, base_url=base_url, timeout=max(args.timeout, 120.0))
    destination = (
        Path(args.out)
        if args.out
        else Path.cwd() / f"configcenter-export-{datetime.now().strftime('%Y%m%d-%H%M%S')}.zip"
    )
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(blob)
    digest = sha256_hex(blob)
    manifest = read_manifest(blob)
    spaces = manifest.get("spaces", []) or []
    configs = sum(len(space.get("configs", []) or []) for space in spaces)
    summary = {
        "path": str(destination),
        "bytes": len(blob),
        "sha256": digest,
        "exportedAt": manifest.get("exportedAt"),
        "spaces": len(spaces),
        "configs": configs,
    }
    if args.json:
        print_json(summary)
    else:
        print(f"exported -> {destination}")
        print(
            f"bytes={len(blob)} spaces={len(spaces)} configs={configs} "
            f"exportedAt={manifest.get('exportedAt', '?')}"
        )
        print(f"sha256={digest}")
        print("提示：import commit --sha256 使用该值，确保提交的正是预检过的包。")
    return EXIT_OK


def print_import_items(plan: dict) -> None:
    for space in plan.get("spaces", []) or []:
        print(f"[{space.get('name', '?')}] action={space.get('action', '?')}")
        for config in space.get("configs", []) or []:
            line = (
                f"  {config.get('name', '?')} format={config.get('format', '?')} "
                f"action={config.get('action', '?')}"
            )
            if config.get("reason"):
                line += f" reason={config.get('reason')}"
            print(line)


def cmd_import_preview(args, token: str, base_url: str) -> int:
    blob = read_bytes(args.file)
    _, _, body = http(
        "POST",
        "/import/preview",
        token,
        base_url=base_url,
        body=blob,
        content_type="application/zip",
        timeout=max(args.timeout, 120.0),
    )
    plan = decode_json(body)
    if args.json:
        print_json(plan)
    else:
        counts = plan.get("counts", {}) or {}
        print(f"previewed sha256={plan.get('sha256', '?')} bytes={plan.get('bytes', '?')}")
        print(
            "counts: "
            f"spaces={counts.get('spaces', '?')} spacesCreated={counts.get('spacesCreated', '?')} "
            f"created={counts.get('created', '?')} replaced={counts.get('replaced', '?')} "
            f"blocked={counts.get('blocked', '?')} redacted={counts.get('redacted', '?')}"
        )
        print_import_items(plan)
        print("确认无误后执行：import commit --file <同一个包> [--sha256 上面的值] --yes")
    return EXIT_OK


def cmd_import_commit(args, token: str, base_url: str) -> int:
    require_confirmation(args.yes, "import commit")
    blob = read_bytes(args.file)
    digest = sha256_hex(blob)
    if args.sha256 and args.sha256.lower() != digest:
        fail("文件 sha256 与预检值不一致，请重新执行 import preview 后再提交。", EXIT_API)
    _, _, body = http(
        "POST",
        "/import/commit",
        token,
        base_url=base_url,
        body=blob,
        content_type="application/zip",
        extra_headers={"If-Match": f'"{digest}"'},
        timeout=max(args.timeout, 120.0),
    )
    result = decode_json(body)
    if args.json:
        print_json(result)
    else:
        print(
            f"committed created={result.get('created', 0)} replaced={result.get('replaced', 0)} "
            f"blocked={result.get('blocked', 0)} spacesCreated={result.get('spacesCreated', 0)} "
            f"redacted={result.get('redacted', 0)}"
        )
        print_import_items(result)
    return EXIT_OK


COMMON_DEFAULTS = {
    "json": False,
    "token_file": None,
    "base_url": os.environ.get("CONFIGCENTER_BASE_URL", DEFAULT_BASE_URL),
    "timeout": 20.0,
}


def add_common_flags(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--json", action="store_true", default=argparse.SUPPRESS, help="输出原始 JSON（便于程序解析）")
    parser.add_argument("--token-file", default=argparse.SUPPRESS, help="令牌文件路径（默认 ~/.configcenter/token.yml）")
    parser.add_argument("--base-url", default=argparse.SUPPRESS, help=f"接口地址（默认 {DEFAULT_BASE_URL}）")
    parser.add_argument("--timeout", type=float, default=argparse.SUPPRESS, help="请求超时秒数（默认 20）")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="configcenter.py",
        description="通过本地 REST 接口操作配置中心（需桌面应用已启动本地接口）。",
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    health_parser = subparsers.add_parser("health", help="检查接口存活与令牌")
    add_common_flags(health_parser)

    list_parser = subparsers.add_parser("list", help="列出空间与配置（经导出归档）")
    add_common_flags(list_parser)
    list_parser.add_argument("--space", help="仅显示指定空间")

    get_parser = subparsers.add_parser("get", help="读取配置（默认脱敏 JSON）")
    add_common_flags(get_parser)
    get_parser.add_argument("--space", required=True, help="空间名称或 ID")
    get_parser.add_argument("--name", required=True, help="配置名称")
    get_parser.add_argument("--json-path", help="字段路径（冒号分隔，如 app:database:host）")

    create_parser = subparsers.add_parser("create", help="新增配置")
    add_common_flags(create_parser)
    create_parser.add_argument("--space", required=True)
    create_parser.add_argument("--name", required=True)
    create_parser.add_argument("--format", required=True, choices=["json", "yaml"])
    create_parser.add_argument("--file", help="正文文件；- 表示标准输入")
    create_parser.add_argument("--body", help="正文内容（与 --file 二选一）")
    create_parser.add_argument("--yes", action="store_true", help="已获用户明确要求（新增为冲突保护操作）")

    patch_parser = subparsers.add_parser("patch", help="按字段路径修改配置（需 --yes）")
    add_common_flags(patch_parser)
    patch_parser.add_argument("--space", required=True)
    patch_parser.add_argument("--name", required=True)
    patch_parser.add_argument("--set", action="append", metavar="PATH=VALUE", help="设置字段；值优先按 JSON 解析，失败按字符串")
    patch_parser.add_argument("--remove", action="append", metavar="PATH", help="删除字段或数组元素")
    patch_parser.add_argument("--patch-file", help="单个操作或 {\"patches\":[...]} / 数组 JSON 文件")
    patch_parser.add_argument("--string-values", action="store_true", help="--set 的值一律按字符串处理")
    patch_parser.add_argument("--if-match", help="指定 revisionId（默认先读取最新）")
    patch_parser.add_argument("--yes", action="store_true", help="确认执行该修改")

    delete_parser = subparsers.add_parser("delete", help="软删除配置（需 --yes）")
    add_common_flags(delete_parser)
    delete_parser.add_argument("--space", required=True)
    delete_parser.add_argument("--name", required=True)
    delete_parser.add_argument("--if-match", help="指定 revisionId（默认先读取最新）")
    delete_parser.add_argument("--yes", action="store_true", help="确认执行该删除")

    export_parser = subparsers.add_parser("export", help="导出归档 zip")
    add_common_flags(export_parser)
    export_parser.add_argument("--out", help="输出路径（默认当前目录 configcenter-export-<时间戳>.zip）")

    import_parser = subparsers.add_parser("import", help="导入归档 zip")
    add_common_flags(import_parser)
    import_sub = import_parser.add_subparsers(dest="import_command", required=True)
    preview_parser = import_sub.add_parser("preview", help="预检导入包（只读）")
    add_common_flags(preview_parser)
    preview_parser.add_argument("--file", required=True, help="归档 zip 路径；- 表示标准输入")
    commit_parser = import_sub.add_parser("commit", help="提交导入（需 --yes）")
    add_common_flags(commit_parser)
    commit_parser.add_argument("--file", required=True, help="归档 zip 路径；- 表示标准输入")
    commit_parser.add_argument("--sha256", help="预检返回的 sha256（不一致则拒绝提交）")
    commit_parser.add_argument("--yes", action="store_true", help="确认执行该导入")

    return parser


def main(argv: list[str] | None = None) -> int:
    try:
        parser = build_parser()
        args = parser.parse_args(argv)
        for key, value in COMMON_DEFAULTS.items():
            if not hasattr(args, key):
                setattr(args, key, value)
        token_path = Path(args.token_file) if args.token_file else default_token_file()
        token = load_token(token_path)
        base_url = args.base_url.rstrip("/")
        handlers = {
            "health": cmd_health,
            "list": cmd_list,
            "get": cmd_get,
            "create": cmd_create,
            "patch": cmd_patch,
            "delete": cmd_delete,
            "export": cmd_export,
        }
        if args.command == "import":
            handlers = {
                "preview": cmd_import_preview,
                "commit": cmd_import_commit,
            }
            return handlers[args.import_command](args, token, base_url)
        return handlers[args.command](args, token, base_url)
    except CliError as error:
        print(f"error: {error}", file=sys.stderr)
        return error.exit_code
    except KeyboardInterrupt:
        print("interrupted", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(main())
