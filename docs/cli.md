# ConfigCenter CLI and local socket API

`config-center-cli` manages the running ConfigCenter desktop through an authenticated AF_UNIX socket. Windows uses `uds_windows`; Unix uses the native Unix socket implementation. The desktop remains the only database writer. The CLI never opens SQLite or starts another application core.

`config-center-cli --help` and `config-center-cli --version` work with the desktop closed. Other commands require the desktop to have completed its storage/vault startup authentication. This socket is independent of the optional HTTP REST listener.

## Commands

Successful commands print JSON to stdout. Errors print JSON to stderr. Workspaces, configs, revisions, and correlations use lowercase 32-digit hexadecimal IDs; use the IDs returned by earlier commands.

```powershell
config-center-cli health
config-center-cli workspaces list
config-center-cli workspaces create Development
config-center-cli workspaces rename WORKSPACE_ID Personal
config-center-cli configs list WORKSPACE_ID

config-center-cli configs create WORKSPACE_ID settings --format json --file settings.json
config-center-cli configs create WORKSPACE_ID pipeline --format yaml --file pipeline.yaml
config-center-cli configs get WORKSPACE_ID CONFIG_ID
config-center-cli configs get WORKSPACE_ID CONFIG_ID --raw

config-center-cli configs update WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID --file settings.json
config-center-cli configs update WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID --name renamed --format yaml --file settings.yaml
config-center-cli configs delete WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID
config-center-cli workspaces delete WORKSPACE_ID
```

Replace the uppercase placeholders with actual IDs. A workspace must be empty before deletion, and the last workspace cannot be deleted. Config listings and write results include revision metadata without config bodies. `configs get` returns the ordinary config DTO, including `body`; `--raw` writes that body exactly, without an additional newline.

JSON and YAML are the supported content formats. `--file PATH` reads UTF-8 content, with a 1 MiB limit. Omit `--file`, or use `--file -`, to read stdin. Interactive stdin is rejected so a missing file option cannot leave a script waiting for input. For example, in a Unix shell:

```sh
printf '%s\n' '{"enabled":true}' | config-center-cli configs create WORKSPACE_ID settings --format json
cat settings.yaml | config-center-cli configs update WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID --format yaml
```

An update preserves the current name and format unless overridden. Updates and deletes always require `--expected-revision`. A stale revision returns `REVISION_CONFLICT`, with `expectedRevision` and `currentRevision`; the CLI never retries a write automatically.

For saves whose response is lost, errors include the config and correlation IDs. Query the receipt before deciding whether another submission is appropriate:

```sh
config-center-cli configs outcome WORKSPACE_ID CONFIG_ID CORRELATION_ID
```

For a deterministic create workflow, choose a new 32-digit lowercase hex config ID and correlation ID, then pass `--config-id ID --correlation-id ID`. Updates accept `--correlation-id ID`. Correlation IDs cannot be reused. A transport error can follow a committed write; receipt states such as `unknown` or `pending` must not be treated as rollback. Deletes can be reconciled by reading the config again.

| Exit code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Application/domain failure, including an uncertain save outcome |
| 2 | Invalid arguments, unsupported input, or local input/output failure |
| 3 | Desktop unavailable, socket authentication, permissions, or transport/protocol failure |
| 4 | Revision conflict |

## Local authentication and lifecycle

The runtime stores discovery and credentials in `~/.configcenter/cli/` (long home paths use a private, home-hash-named directory under the OS temporary directory):

- `runtime.lock`: held exclusively for the lifetime of the server.
- `endpoint.json`: protocol version and the basenames of the active socket and token files.
- `s-<random hex>`: a fresh socket name for each runtime.
- `t-<random hex>`: a fresh 256-bit bearer token, encoded as 64 hex characters.

On Unix, `.configcenter` and `cli` use mode `0700`; socket, token, lock, and discovery files use `0600`. Files must be owned by the effective user. On Windows, the runtime installs a protected DACL granting full access only to the current user, then verifies ownership and that DACL. Clients verify the private directories and credential permissions before reading them. Paths containing symlinks or Windows reparse points are rejected, except for the Windows AF_UNIX socket entry itself. Regular files with multiple hard links are rejected.

Startup acquires the lock, binds a new random socket, writes a new private token, and publishes discovery last using an atomic replacement. It never unlinks an existing socket during startup. Normal shutdown closes admission and client streams, joins bounded workers, and removes only files whose identity still matches files created by that runtime. Crash leftovers with random names are ignored; they can be removed while the desktop is closed. No runtime file contains a database path or config content.

The token grants the listed local CRUD operations. Treat it as a credential. It is separate from the REST token and rotates on each runtime start. The CLI has no token-printing option. The socket adapter calls the existing `ConfigService` and does not expose vault, secret-entry, arbitrary filesystem, arbitrary SQL, or shell operations. Ordinary DTOs carry secret references, never decrypted secret values; the existing domain validation rejects forged references and changes across declared secret boundaries.

## Wire protocol and bounds

Each connection handles one operation:

1. Client sends four bytes `CCL1`, followed by the 32 raw token bytes.
2. Server compares the fixed-size token in constant time and sends one byte: `1` accepted, `0` rejected. Rejected connections close before a request frame is read.
3. Client sends a four-byte unsigned big-endian frame length followed by UTF-8 JSON.
4. Server sends one framed JSON response and closes the connection.

Requests use an `op` field, such as `{"op":"configs_get","workspaceId":"…","configId":"…"}`. Create/update use the fields of `SaveRequest`: `workspaceId`, `configId`, `name`, `format`, `body`, `expectedRevision`, `correlationId`. Create requires a null expected revision; update requires a revision ID. Delete uses `workspaceId`, `configId`, `expectedRevision`. Responses are `{"status":"ok","result":…}` or `{"status":"error","error":…}`; errors preserve the domain `SafeError` structure.

At most eight client workers run concurrently. Authentication, request input, and response output each have absolute five-second I/O deadlines. Service calls have a 30-second deadline; expiration returns `OUTCOME_UNKNOWN`. Frame length is checked before allocation and capped at 8 MiB, allowing JSON escaping of a 1 MiB config body. Response serialization enforces the same cap. Large listings can return `LOCAL_API_LIMIT`. Socket connection has a one-second deadline. Long home paths fall back to a private temporary subdirectory shared by desktop/client discovery; if that path still exceeds 100 encoded bytes, startup fails explicitly. Paths are never truncated.

## Integration and verification

The desktop starts the local API automatically after authenticated storage startup.

`src-tauri/src/lib.rs` exports `local_api`; the desktop and console client share this implementation. `CoreState` retains the runtime after startup storage/vault authentication succeeds, retries startup after successful authentication recovery, and drops it before closing the database. Socket startup failures do not bypass vault authentication. Native fixtures disable home-based discovery. No additional WebView capabilities are needed.

In the current `lib.rs`, these hooks are the setup closure immediately after `secrets.authenticate_stored()`, the successful authentication retry in `list_workspaces`, and the shutdown paths `confirm_exit` and `native_test_report` before `service.close()`. Keep local API startup errors separate from vault authentication errors. Disable the default home-based runtime under `native-test`; GUI verification must not publish a synthetic dataset through the real home discovery/token files. The socket unit tests call the private `start_in` helper with their own temporary directory.

The manifest declares the console target and pins the transport dependencies:

```toml
[[bin]]
name = "config-center-cli"
path = "src/bin/config-center-cli.rs"

[dependencies]
dirs = "=6.0.0"
fs2 = "=0.4.3"
socket2 = "=0.6.5"

[target.'cfg(unix)'.dependencies]
libc = "=0.2.189"

[target.'cfg(windows)'.dependencies]
uds_windows = "=1.2.1"
windows-sys = { version = "=0.59.0", features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Authorization", "Win32_System_Threading", "Win32_Storage_FileSystem"] }
```

Existing direct dependencies provide Serde, JSON, `subtle`, `getrandom`, `zeroize`, Tokio, and Tauri. The CLI binary intentionally retains its Windows console.

For focused verification:

```powershell
cargo test --manifest-path=./src-tauri/Cargo.toml --locked --lib local_api::tests -- --test-threads=1
cargo build --manifest-path=./src-tauri/Cargo.toml --locked --bin config-center-cli
.\src-tauri\target\debug\config-center-cli.exe --help
.\src-tauri\target\debug\config-center-cli.exe --version
```

The module's tests use synthetic databases and private temporary socket directories, with no real home, token, or OS-vault writes. They cover authenticated JSON/YAML CRUD, stale update/delete conflicts, receipts, secret-reference forgery rejection, incorrect authentication, malformed/truncated/oversized frames, runtime exclusion, and cleanup. Unix additionally tests rejection of public token permissions and symlinked credentials. Run Windows socket tests on Windows 10 1803 or later (or Windows 11); Unix builds also require the platform dependencies for the enclosing Tauri application. Build the desktop and CLI release targets together when packaging a usable distribution.
