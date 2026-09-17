---
name: configcenter
description: 通过本机 REST 接口操作 ConfigCenter 配置中心桌面应用，令牌自动读取 ~/.configcenter/token.yml。当用户提到配置中心、ConfigCenter、本地接口、token.yml、配置的增删改查、字段级修改（JSON 路径）、配置读取、导入导出归档 zip、健康检查时使用。覆盖 health/list/get/create/patch/delete/export/import preview/import commit 全部接口能力。
---

# ConfigCenter 本地接口

用 `scripts/configcenter.py` 通过 ConfigCenter 桌面应用的本地 REST 接口操作配置。脚本只依赖 Python 标准库，令牌按应用相同规则从 `~/.configcenter/token.yml` 读取：

```yaml
token: ccr_...
```

## 前置条件

1. 配置中心桌面应用正在运行，且在“本地接口”面板中已启动接口（固定 `http://127.0.0.1:6329/api/v1`，Host 校验只允许 `127.0.0.1:6329`）。
2. `~/.configcenter/token.yml` 存在。应用首次启动接口时会自动生成；若令牌与运行中的接口不一致，需在应用内重新生成。
3. 接口未启动时脚本会提示“无法连接本地接口”，不要尝试绕过——先让用户启动接口。

## 快速开始

```powershell
python .claude/skills/configcenter/scripts/configcenter.py health
python .claude/skills/configcenter/scripts/configcenter.py list
python .claude/skills/configcenter/scripts/configcenter.py list --space "本地空间"
python .claude/skills/configcenter/scripts/configcenter.py get --space "本地空间" --name ai
python .claude/skills/configcenter/scripts/configcenter.py get --space "本地空间" --name ai --json-path app:database:host
```

所有命令都接受 `--json`（原始 JSON，便于程序解析）、`--base-url`、`--token-file`、`--timeout`。

## 新增与修改

```powershell
# 新增（同名冲突会被拒绝；正文也可用 --file body.yaml 或管道 --file -）
python .claude/skills/configcenter/scripts/configcenter.py create --space "本地空间" --name demo --format json --body '{"app":{"port":8080}}'

# 字段级修改：先自动读取最新 revisionId 作为 If-Match，需 --yes
python .claude/skills/configcenter/scripts/configcenter.py patch --space "本地空间" --name demo --set app:port=9090 --remove app:legacy --yes

# 复杂修改可整包提交操作数组
python .claude/skills/configcenter/scripts/configcenter.py patch --space "本地空间" --name demo --patch-file ops.json --yes
```

- `--set` 的值优先按 JSON 解析（`true`、`5433`、`{"a":1}`），失败则按字符串；强制字符串加 `--string-values`。
- 路径用冒号分隔，如 `app:database:host`、数组下标 `app:hosts:0`；点号是键名的一部分（`app:db.name` 是单键）。
- 只支持 json/yaml 格式的字段级修改；`--if-match` 可指定 revisionId 用于并发冲突测试（不匹配返回 412 REVISION_CONFLICT）。

## 删除

```powershell
python .claude/skills/configcenter/scripts/configcenter.py delete --space "本地空间" --name demo --yes
```

删除为软删除（修订历史保留），读取将返回 404。

## 导入导出

```powershell
python .claude/skills/configcenter/scripts/configcenter.py export
python .claude/skills/configcenter/scripts/configcenter.py export --out D:\backup\cc.zip
python .claude/skills/configcenter/scripts/configcenter.py import preview --file D:\backup\cc.zip
python .claude/skills/configcenter/scripts/configcenter.py import commit --file D:\backup\cc.zip --sha256 <preview 返回的 sha256> --yes
```

流程固定为 preview → 用户确认 → commit。`list` 命令即通过导出归档的 `manifest.json` 实现（接口本身没有列表端点）。归档上限 32 MiB，正文上限 1 MiB。

## 运行规则

- 修改类命令（`patch`、`delete`、`import commit`）必须带 `--yes`，且仅在用户明确指名该操作后使用；脚本缺 `--yes` 会以退出码 3 拒绝执行。
- 永不打印令牌。读取响应中的秘密引用会显示为 `{"$configcenter":"redacted"}`，不要尝试还原明文。
- 写操作依赖自动读取的 `If-Match` revisionId；遇到 412 REVISION_CONFLICT 时重新 `get` 后再试，不要强行覆盖。
- 请求限流 120 次/分钟；批量操作时注意节奏。
- 优先用 `--json` 获取机器可读输出，再向用户总结。

## 退出码与常见错误

| 退出码 | 含义 |
| --- | --- |
| 0 | 成功 |
| 1 | 接口错误（含 401/403/404/409/412/429/503，stderr 打印 code、title 与 hint） |
| 2 | 用法或令牌文件错误 |
| 3 | 缺少 `--yes` 确认 |

| 错误码 | 处理 |
| --- | --- |
| AUTH_REQUIRED | 令牌无效或与运行中接口不一致，核对 `~/.configcenter/token.yml` |
| REVISION_CONFLICT | 重新 `get` 获取最新 revisionId 后重试 |
| NAME_CONFLICT | 同名配置已存在，改用 `patch` |
| NOT_FOUND | 空间或配置不存在，`list` 查看现有项 |
| RATE_LIMITED | 超过 120 次/分钟，稍后重试 |
| VAULT_* | 系统保险库不可用，秘密相关操作失败关闭，不要重试绕过 |

## 参考

- `references/rest-api.md`：端点、请求/响应结构、错误码与约束的完整摘要。
- `scripts/configcenter.py`：唯一入口，封装令牌读取、Host 校验、If-Match、确认门禁与错误提示。

## 自检

```powershell
python -m py_compile .claude/skills/configcenter/scripts/configcenter.py
python .claude/skills/configcenter/scripts/configcenter.py health
python .claude/skills/configcenter/scripts/configcenter.py list
```
