// The setup operations of Maintenance (docs/maintenance-spec.md 4.1, 5): what
// is carried from one PC to another. Step 2.3 holds Export at parity with
// `VSCode_init.py` (export.rs) and Claude's project keys (keys.rs); step 2.4
// holds Import at parity (plan.rs, import.rs, merge.rs) with the backup
// folder and Undo import (backups.rs). Step 2.5 fine-tunes both: the secrets
// (jsonc.rs, secrets.rs), Claude's plugins and MCP servers (plugins.rs), Chat
// Manager's own config (cmconfig.rs), the privacy catalog and its reads
// (privacy.rs) and the ticks (choose.rs). Step 4.2 brings Apply with its plan
// (apply.rs) and the elevated child it starts for the machine items
// (elevate.rs). Step 4.3 brings Check's other rows (check.rs). Step 5.1 brings
// the read-only setup view (view.rs). Step 7.1 brings the switches (switches.rs):
// a plugin, an MCP server or a hook off and on again. The rest comes with its
// own sub-step.

pub mod apply;
pub mod backups;
pub mod check;
pub mod choose;
pub mod cmconfig;
pub mod elevate;
pub mod export;
pub mod import;
pub mod jsonc;
pub mod keys;
pub mod merge;
pub mod plan;
pub mod plugins;
pub mod privacy;
pub mod secrets;
pub mod switches;
pub mod view;
