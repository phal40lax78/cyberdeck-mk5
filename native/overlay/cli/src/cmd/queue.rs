//! What the queue's commands share: its paths and clock, and the board
//! written after a change.

use crate::req::{self, Request};
use chatq_core::board;
use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::jobs::get_jobs;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::{reserve, spare};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::types::Env;
use chatq_overlay_collect::{queue as collect_queue, watch};
use serde_json::Value;

pub struct Ctx {
    pub p: Paths,
    pub fl: Flavour,
    pub zone: Zone,
    pub now: Instant,
    /// the homes and the culture the board and the lists are made with
    pub env: Env,
}

impl Ctx {
    pub fn new(r: &Request) -> Ctx {
        let fl = r.flavour();
        let p = r.paths();
        let mut env = Env::real(fl);
        if !r.claude.is_empty() {
            env.claude_home = r.claude.clone().into();
        }
        if req::test_root().is_none() {
            env.culture = chatq_overlay_collect::sys::current_culture();
        }
        Ctx {
            p,
            fl,
            zone: Zone::Local,
            now: chrono::Utc::now(),
            env,
        }
    }

    pub fn jobs(&self) -> Vec<Value> {
        get_jobs(&self.p.queue_dir(), self.fl, self.zone)
    }

    pub fn culture(&self) -> &Culture {
        &self.env.culture
    }

    /// Whether a watcher holds its lock.
    pub fn alive(&self) -> bool {
        watch::alive(&self.p.lock())
    }

    /// The lanes' usage blocks.
    pub fn blocks(&self) -> Vec<(String, board::Block)> {
        let paths = OverlayPaths::from_data(&self.p.data);
        collect_queue::get_blocks(&paths, &|| self.alive(), self.now, &self.env)
    }

    /// The slots in force.
    pub fn slots(&self) -> u32 {
        board::slots(fsx::read_json(&self.p.state(), self.fl).as_ref())
    }

    /// data/queue.md, where its text can be made.
    pub fn write_board(&self) {
        let jobs = self.jobs();
        let queued: Vec<Value> = jobs
            .iter()
            .filter(|j| chatq_core::jobs::state_in(j, &["queued"]))
            .cloned()
            .collect();
        let text = board::text(
            &self.p.queue,
            &jobs,
            &self.blocks(),
            &reserve::holds(&self.p, &queued, self.now, self.fl),
            &spare::holds(&self.p, &queued, self.now, self.fl),
            self.slots(),
            self.now,
            self.fl,
            self.zone,
            self.culture(),
        );
        if let Some(t) = text {
            let _ = fsx::save_text(&self.p.board(), &t);
        }
    }
}

#[cfg(test)]
pub mod scratch {
    //! A queue of its own for a test, removed on drop.

    use super::Ctx;
    use crate::req::Request;
    use serde_json::{Map, Value, json};
    use std::path::PathBuf;

    pub struct Scratch {
        pub root: PathBuf,
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    pub fn new(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!("chatq-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data").join("queue")).unwrap();
        std::fs::create_dir_all(root.join("data").join("logs")).unwrap();
        Scratch { root }
    }

    impl Scratch {
        pub fn request(&self, cmd: &str, args: Value) -> Request {
            let args = match args {
                Value::Object(o) => o,
                _ => Map::new(),
            };
            Request {
                cmd: cmd.into(),
                args,
                cwd: self.root.display().to_string(),
                loader: "1.0.0".into(),
                root: self.root.display().to_string(),
                claude: self.root.join("claude").display().to_string(),
                core: true,
            }
        }

        pub fn ctx(&self, r: &Request) -> Ctx {
            let mut c = Ctx::new(r);
            c.env.culture = chatq_core::culture::Culture::invariant();
            c
        }

        /// A job file, and its prompt's.
        pub fn job(&self, seq: u32, state: &str, extra: Value) -> String {
            let id = format!("20260101-{seq:06}-abcd");
            let mut j = json!({
                "v": 1, "id": id, "seq": seq, "provider": "claude",
                "sessionId": format!("11111111-0000-0000-0000-{seq:012}"),
                "title": format!("chat {seq}"), "cwd": self.root.display().to_string(),
                "kind": "prompt", "promptFile": format!("{id}.md"), "state": state,
                "createdAt": "2026-01-01T00:00:00.0000000Z", "history": [],
            });
            if let Value::Object(more) = extra {
                for (k, v) in more {
                    j[k] = v;
                }
            }
            let q = self.root.join("data").join("queue");
            std::fs::write(q.join(format!("{id}.json")), j.to_string()).unwrap();
            std::fs::write(q.join(format!("{id}.md")), format!("prompt {seq}")).unwrap();
            id
        }

        pub fn read(&self, id: &str) -> Option<Value> {
            let f = self
                .root
                .join("data")
                .join("queue")
                .join(format!("{id}.json"));
            serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()
        }

        pub fn text(&self, path: &str) -> String {
            std::fs::read_to_string(self.root.join(path)).unwrap_or_default()
        }
    }
}
