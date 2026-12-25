// The chat a card is asked for: the one a click on a line of the search
// stands for. The chat's card on the panel has the message box, so the chat is
// handed over as a row (data/console-write.json) and the panel brings its card
// up ([App::write_asked](native/overlay/src/app/compose.rs)). A row, not a key:
// an old chat is in no list of the panel's.

use serde_json::{Value, json};

use super::model::chat_list::Item;

/// The chat asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// the list line's key, which `text picked` says
    pub key: String,
    pub id: String,
    pub provider: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub path: String,
}

impl Target {
    pub fn of(item: &Item) -> Target {
        Target {
            key: item.key.clone(),
            id: item.id.clone(),
            provider: item.provider.clone(),
            title: item.title.clone(),
            project: item.project.clone(),
            cwd: item.cwd.clone().unwrap_or_default(),
            path: item.path.clone().unwrap_or_default(),
        }
    }

    /// The row the panel stands the card on, as the snapshot's Recent rows
    /// are: the panel takes its own row of the chat where it has one.
    pub fn row(&self) -> Value {
        json!({
            "key": format!("recent:{}", self.id), "kind": "recent", "status": "recent",
            "provider": self.provider, "sessionId": self.id, "title": self.title,
            "project": self.project, "cwd": self.cwd, "path": self.path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_asked_for_is_a_recent_row_of_its_session() {
        let t = Target {
            key: "recent:abc".into(),
            id: "abc".into(),
            provider: "codex".into(),
            title: "port it".into(),
            project: "notes".into(),
            cwd: "C:\\work\\notes".into(),
            path: "C:\\r.jsonl".into(),
        };
        let r = t.row();
        assert_eq!(
            r,
            json!({ "key": "recent:abc", "kind": "recent", "status": "recent",
                "provider": "codex", "sessionId": "abc", "title": "port it",
                "project": "notes", "cwd": "C:\\work\\notes", "path": "C:\\r.jsonl" })
        );
    }
}
