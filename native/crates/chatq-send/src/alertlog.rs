//! The alerts.log line (spec 4.1 step 5) over chatq-core's
//! [add_alert_line](chatq_core::log::add_alert_line), its first production
//! caller.

use chatq_core::log::add_alert_line;
use chatq_core::paths::Paths;
use chatq_core::time::{Instant, Zone};

/// Writes `<local o>\t<event>\t<text, \s+ as one space>` to
/// data/logs/alerts.log and swallows any error: a log that cannot be written
/// never stops an alert.
pub fn write(paths: &Paths, event: &str, text: &str, now: Instant, zone: Zone) {
    let _ = add_alert_line(&paths.log_dir(), event, text, now, zone);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};
    use std::fs;

    /// A folder of one test, removed with it.
    struct Root(std::path::PathBuf);

    impl std::ops::Deref for Root {
        type Target = std::path::PathBuf;
        fn deref(&self) -> &std::path::PathBuf {
            &self.0
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn root(name: &str) -> Root {
        let r =
            std::env::temp_dir().join(format!("chatq-send-alertlog-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        Root(r)
    }

    fn now() -> Instant {
        DateTime::parse_from_rfc3339("2026-10-15T14:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn the_line_is_local_time_event_and_the_text_on_one_line() {
        let r = root("line");
        let p = Paths::new(r.to_str().unwrap());
        let kst = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
        write(&p, "done", "a  b\n c\t d", now(), kst);
        let log = fs::read_to_string(p.log_dir().join("alerts.log")).unwrap();
        assert_eq!(log, "2026-10-15T23:00:00.0000000+09:00\tdone\ta b c d\n");
    }

    #[test]
    fn a_log_that_cannot_be_written_is_let_go() {
        let r = root("blocked");
        let p = Paths::new(r.to_str().unwrap());
        // a file where the logs folder should be
        fs::create_dir_all(&p.data).unwrap();
        fs::write(&p.logs, "x").unwrap();
        write(&p, "done", "t", now(), Zone::Local);
        assert_eq!(fs::read_to_string(&p.logs).unwrap(), "x");
    }
}
