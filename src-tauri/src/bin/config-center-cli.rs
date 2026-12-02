// Intentionally a console binary on Windows: do not add windows_subsystem="windows".
use configcenter::{domain, local_api};
use domain::{DeleteConfigRequest, SafeError, SaveRequest, new_id, valid_id};
use local_api::{Client, MAX_BODY, Operation};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, IsTerminal, Read, Write},
    process::ExitCode,
};

const HELP: &str = "config-center-cli — 配置中心 (config-center) local API client

Usage:
  config-center-cli health
  config-center-cli workspaces list
  config-center-cli workspaces create NAME
  config-center-cli workspaces rename WORKSPACE_ID NAME
  config-center-cli workspaces delete WORKSPACE_ID
  config-center-cli configs list WORKSPACE_ID
  config-center-cli configs get WORKSPACE_ID CONFIG_ID [--raw]
  config-center-cli configs create WORKSPACE_ID NAME --format json|yaml [--file PATH|-]
      [--config-id ID] [--correlation-id ID]
  config-center-cli configs update WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID
      [--name NAME] [--format json|yaml] [--file PATH|-] [--correlation-id ID]
  config-center-cli configs delete WORKSPACE_ID CONFIG_ID --expected-revision REVISION_ID
  config-center-cli configs outcome WORKSPACE_ID CONFIG_ID CORRELATION_ID

Options:
  --file PATH|-           Read UTF-8 config content from a file or stdin (default: stdin).
  --expected-revision ID  Required for update/delete; stale revisions fail without retry.
  --raw                  Print only config content (configs get).
  -h, --help             Show help without connecting to the desktop.
  -V, --version          Show version without connecting to the desktop.

All identifiers are lowercase 32-digit hexadecimal IDs from JSON output.
Update preserves the current name/format unless overridden. Maximum content: 1 MiB.
JSON results go to stdout; JSON errors go to stderr. The desktop must be running.
Exit codes: 0 success, 2 arguments, 3 desktop/transport, 4 revision conflict, 1 other.
";

struct Failure {
    error: SafeError,
    operation: Option<Value>,
}
impl From<SafeError> for Failure {
    fn from(error: SafeError) -> Self {
        Self {
            error,
            operation: None,
        }
    }
}
fn arguments(message: &str) -> SafeError {
    let mut error = SafeError::new("CLI_ARGUMENTS");
    error.message = message.into();
    error
}
fn input_error() -> SafeError {
    arguments("Cannot read UTF-8 input, or input exceeds 1 MiB.")
}

struct Arguments {
    words: Vec<String>,
    options: BTreeMap<String, String>,
    raw: bool,
}
impl Arguments {
    fn parse(args: Vec<String>) -> Result<Self, SafeError> {
        let mut words = Vec::new();
        let mut options = BTreeMap::new();
        let mut raw = false;
        let mut args = args.into_iter();
        let mut positional_only = false;
        while let Some(arg) = args.next() {
            if !positional_only && arg == "--" {
                positional_only = true;
                continue;
            }
            if !positional_only && arg == "--raw" {
                if raw {
                    return Err(arguments("Duplicate --raw."));
                }
                raw = true;
            } else if !positional_only && arg.starts_with("--") {
                let key = arg.trim_start_matches("--").to_owned();
                let value = args
                    .next()
                    .ok_or_else(|| arguments("An option is missing its value."))?;
                if value.starts_with("--") || options.insert(key, value).is_some() {
                    return Err(arguments("Missing option value or duplicate option."));
                }
            } else if !positional_only && arg.starts_with('-') {
                return Err(arguments("Unknown option. Run config-center-cli --help."));
            } else {
                words.push(arg);
            }
        }
        Ok(Self {
            words,
            options,
            raw,
        })
    }
    fn allow(&self, count: usize, allowed: &[&str], raw: bool) -> Result<(), SafeError> {
        if self.words.len() != count
            || (self.raw && !raw)
            || self
                .options
                .keys()
                .any(|key| !allowed.contains(&key.as_str()))
        {
            return Err(arguments(
                "Unexpected argument or option. Run config-center-cli --help.",
            ));
        }
        Ok(())
    }
    fn required(&self, key: &str) -> Result<String, SafeError> {
        self.options
            .get(key)
            .cloned()
            .ok_or_else(|| arguments(&format!("--{key} is required.")))
    }
    fn id(&self, index: usize) -> Result<String, SafeError> {
        checked_id(
            self.words
                .get(index)
                .ok_or_else(|| arguments("Missing identifier."))?
                .clone(),
        )
    }
    fn correlation(&self) -> Result<String, SafeError> {
        match self.options.get("correlation-id") {
            Some(id) => checked_id(id.clone()),
            None => new_id(),
        }
    }
    fn body(&self) -> Result<String, SafeError> {
        let mut bytes = Vec::new();
        match self.options.get("file").map(String::as_str) {
            Some(path) if path != "-" => {
                File::open(path)
                    .map_err(|_| input_error())?
                    .take(MAX_BODY as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| input_error())?;
            }
            _ => {
                if io::stdin().is_terminal() {
                    return Err(arguments(
                        "Supply --file PATH or pipe config content to stdin.",
                    ));
                }
                io::stdin()
                    .lock()
                    .take(MAX_BODY as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| input_error())?;
            }
        }
        if bytes.len() > MAX_BODY {
            return Err(input_error());
        }
        String::from_utf8(bytes).map_err(|_| input_error())
    }
}
fn checked_id(id: String) -> Result<String, SafeError> {
    if valid_id(&id) {
        Ok(id)
    } else {
        Err(arguments(
            "Identifiers must contain exactly 32 lowercase hexadecimal digits.",
        ))
    }
}
fn format(value: String) -> Result<String, SafeError> {
    if matches!(value.as_str(), "json" | "yaml") {
        Ok(value)
    } else {
        Err(arguments("--format must be json or yaml."))
    }
}

fn run() -> Result<(), Failure> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty()
        || args
            .iter()
            .take_while(|arg| arg.as_str() != "--")
            .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
        || args == ["help"]
    {
        print!("{HELP}");
        return Ok(());
    }
    if args == ["--version"] || args == ["-V"] {
        println!("config-center-cli {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let args = Arguments::parse(args)?;
    let command = args.words.first().map(String::as_str).unwrap_or("");
    let action = args.words.get(1).map(String::as_str).unwrap_or("");
    let operation = match (command, action) {
        ("health", "") => {
            args.allow(1, &[], false)?;
            Operation::Health
        }
        ("workspaces", "list") => {
            args.allow(2, &[], false)?;
            Operation::WorkspacesList
        }
        ("workspaces", "create") => {
            args.allow(3, &[], false)?;
            Operation::WorkspacesCreate {
                name: args.words[2].clone(),
            }
        }
        ("workspaces", "rename") => {
            args.allow(4, &[], false)?;
            Operation::WorkspacesRename {
                workspace_id: args.id(2)?,
                name: args.words[3].clone(),
            }
        }
        ("workspaces", "delete") => {
            args.allow(3, &[], false)?;
            Operation::WorkspacesDelete {
                workspace_id: args.id(2)?,
            }
        }
        ("configs", "list") => {
            args.allow(3, &[], false)?;
            Operation::ConfigsList {
                workspace_id: args.id(2)?,
            }
        }
        ("configs", "get") => {
            args.allow(4, &[], true)?;
            Operation::ConfigsGet {
                workspace_id: args.id(2)?,
                config_id: args.id(3)?,
            }
        }
        ("configs", "create") => {
            args.allow(4, &["file", "format", "config-id", "correlation-id"], false)?;
            Operation::ConfigsCreate(SaveRequest {
                workspace_id: args.id(2)?,
                config_id: match args.options.get("config-id") {
                    Some(id) => checked_id(id.clone())?,
                    None => new_id()?,
                },
                name: args.words[3].clone(),
                format: format(args.required("format")?)?,
                body: args.body()?,
                expected_revision: None,
                correlation_id: args.correlation()?,
            })
        }
        ("configs", "update") => {
            args.allow(
                4,
                &[
                    "file",
                    "format",
                    "name",
                    "expected-revision",
                    "correlation-id",
                ],
                false,
            )?;
            let workspace_id = args.id(2)?;
            let config_id = args.id(3)?;
            let expected_revision = checked_id(args.required("expected-revision")?)?;
            let body = args.body()?;
            let requested_format = args
                .options
                .get("format")
                .cloned()
                .map(format)
                .transpose()?;
            let current = if requested_format.is_none() || !args.options.contains_key("name") {
                Client::discover()?.request(&Operation::ConfigsGet {
                    workspace_id: workspace_id.clone(),
                    config_id: config_id.clone(),
                })?
            } else {
                Value::Null
            };
            Operation::ConfigsUpdate(SaveRequest {
                workspace_id,
                config_id,
                name: args
                    .options
                    .get("name")
                    .cloned()
                    .unwrap_or_else(|| current["name"].as_str().unwrap_or("").into()),
                format: requested_format
                    .unwrap_or_else(|| current["format"].as_str().unwrap_or("").into()),
                body,
                expected_revision: Some(expected_revision),
                correlation_id: args.correlation()?,
            })
        }
        ("configs", "delete") => {
            args.allow(4, &["expected-revision"], false)?;
            Operation::ConfigsDelete(DeleteConfigRequest {
                workspace_id: args.id(2)?,
                config_id: args.id(3)?,
                expected_revision: checked_id(args.required("expected-revision")?)?,
            })
        }
        ("configs", "outcome") => {
            args.allow(5, &[], false)?;
            Operation::ConfigsOutcome {
                workspace_id: args.id(2)?,
                config_id: args.id(3)?,
                correlation_id: args.id(4)?,
            }
        }
        _ => return Err(arguments("Unknown command. Run config-center-cli --help.").into()),
    };
    let context = match &operation {
        Operation::ConfigsCreate(request) | Operation::ConfigsUpdate(request) => Some(
            json!({"workspaceId":request.workspace_id,"configId":request.config_id,"correlationId":request.correlation_id}),
        ),
        _ => None,
    };
    // Transport failures can follow a committed write. Preserve IDs for an explicit outcome query.
    let result = Client::discover()
        .and_then(|client| client.request(&operation))
        .map_err(|error| Failure {
            error,
            operation: context,
        })?;
    if args.raw {
        let body = result["body"]
            .as_str()
            .ok_or_else(|| arguments("Desktop returned no config body."))?;
        io::stdout()
            .lock()
            .write_all(body.as_bytes())
            .map_err(|_| arguments("Cannot write stdout."))?;
    } else {
        let mut stdout = io::stdout().lock();
        serde_json::to_writer_pretty(&mut stdout, &result)
            .map_err(|_| arguments("Cannot write JSON output."))?;
        writeln!(stdout).map_err(|_| arguments("Cannot write stdout."))?;
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            let code = match failure.error.code.as_str() {
                "CLI_ARGUMENTS" => 2,
                "REVISION_CONFLICT" => 4,
                code if code.starts_with("LOCAL_API_") => 3,
                _ => 1,
            };
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                json!({"status":"error","error":failure.error,"operation":failure.operation})
            );
            ExitCode::from(code)
        }
    }
}
