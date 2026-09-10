---
status: complete
native_click_verification: incomplete
---
# Open DevTool context menu

Implemented in `85e434d`:
- Main WebView native context menu: Cut, Copy, Paste, Select All, Open DevTool.
- Monaco retains its own context menu and adds Open DevTool.
- Identity-authorized main-only IPC opens the Tauri WebView's DevTools. Tauri devtools feature is enabled for release; secret-entry explicitly disables DevTools and receives neither command permission.
- Exact permission inventory and native isolation probes include the two new commands. Inventory source parsing now tolerates Windows CRLF.

Validation passed: `npm run build`; `cargo test --manifest-path src-tauri/Cargo.toml --test security_inventory` (3 passed); `cargo check --release --manifest-path src-tauri/Cargo.toml --lib`; `cargo check --manifest-path src-tauri/Cargo.toml --features native-test --lib`; default desktop binary build; `git diff --check`.

Native observation: Windows screenshot showed all five native menu entries, including Open DevTool. Orca could not reliably target the transient menu/owning window afterward (`windowNotFound`, focus/stale-element failures). DevTools appearing after selection and Monaco menu activation are therefore NOT claimed as runtime-verified. Release executable/installer runtime acceptance and full native isolation scenarios were not run.

The previously running release app showed saved state and was exited through its UI. A default debug executable was launched for the probe. No config save/delete action was performed. Pre-existing migrations, build rerun directive, and .gitattributes remain outside this commit. GSD planning/execution was performed inline under the project rule reserving edits and final checks to the primary agent; no typed-agent guarantee is claimed.
