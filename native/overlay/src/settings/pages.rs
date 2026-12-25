// The Settings window's page table, written once (docs/settings-window-spec.md
// 2.2, 5.1): each page's id, its word (the command line's, the ask's, the
// sidebar's and the tabs' id), its name there, the group it is a tab of and its
// tip: General and Skin (settings/prefs.rs), the phone's three tabs and the
// Maintenance pages. [crate::maint::pages::Page] takes its words from this
// table.
//
// [sidebar] makes the list at the window's left and [tabs] the tabs over the
// page from the table, the page shown, the Maintenance state and the phone's:
// pure, so a test reads them without a window.

use crate::maint::pages::{Page, State};
use crate::phone::model::{Dot, State as Phone, Tab};

/// A page of the window, or a group's head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageId {
    General,
    /// not in a panel-only build, which has no character
    Skin,
    /// the round touch display (settings/device.rs)
    Device,
    /// the group's head: opens the tab last shown (the shell's to say; the
    /// table's first is the default, [PageId::target])
    Phone,
    PhoneConnections,
    PhoneReplies,
    PhoneAlerts,
    /// the group's head: opens the page of it last shown, its first at the start
    Maintenance,
    Export,
    Import,
    Check,
    History,
    Setup,
}

pub struct Def {
    pub id: PageId,
    pub word: &'static str,
    pub label: &'static str,
    /// the group it is a tab of; none is an entry of the sidebar
    pub parent: Option<PageId>,
    pub tip: &'static str,
    /// left out of a panel-only build's list
    pub full_only: bool,
}

/// What the one entry and heading of Export and Import say.
const CARRY: &str = "Export / Import";
const CARRY_TIP: &str = "Carry Claude Code's and VS Code's setup to another PC as one .zip. Everything is shown before it is saved or written.";

/// The pages in the order the sidebar and the tabs list them. The one place the list is
/// written: a PageId's index here is its place in the enum.
pub const PAGES: [Def; 13] = [
    Def {
        id: PageId::General,
        word: "general",
        label: "General",
        parent: None,
        tip: "The panel's theme and size, the chats it lists, and what is done with a chat the limit or a crash cut off",
        full_only: false,
    },
    Def {
        id: PageId::Skin,
        word: "skin",
        label: "Skin",
        parent: None,
        tip: "Skin packs, the character's sizes and lines, and Demo mode",
        full_only: true,
    },
    Def {
        id: PageId::Device,
        word: "device",
        label: "Desk device",
        parent: None,
        tip: "The round touch display that shows your chats: pairing, its WiFi, its skin and how the link is",
        full_only: false,
    },
    Def {
        id: PageId::Phone,
        word: "phone",
        label: "Phone alerts",
        parent: None,
        tip: "Alerts to your phone: where they go, what the phone may answer, and which events reach it",
        full_only: false,
    },
    Def {
        id: PageId::PhoneConnections,
        word: "phone:connections",
        label: "Connections",
        parent: Some(PageId::Phone),
        tip: "The API key and devices, and the ntfy and relay addresses the alerts go through",
        full_only: false,
    },
    Def {
        id: PageId::PhoneReplies,
        word: "phone:replies",
        label: "Replies",
        parent: Some(PageId::Phone),
        tip: "Answering from the phone: pairing, the tunnel and what a reply may do",
        full_only: false,
    },
    Def {
        id: PageId::PhoneAlerts,
        word: "phone:alerts",
        label: "Alerts",
        parent: Some(PageId::Phone),
        tip: "Which events alert, the usage limits, quiet hours and what is read aloud",
        full_only: false,
    },
    Def {
        id: PageId::Maintenance,
        word: "maintenance",
        label: "Maintenance",
        parent: None,
        tip: "Carry, check and tune Claude Code's and VS Code's setup, and the chat history's backup",
        full_only: false,
    },
    Def {
        id: PageId::Export,
        word: "export",
        label: CARRY,
        parent: Some(PageId::Maintenance),
        tip: CARRY_TIP,
        full_only: false,
    },
    // one page with Export, so it has no tab of its own: the
    // word stays, which lands on the page's second half
    Def {
        id: PageId::Import,
        word: "import",
        label: CARRY,
        parent: Some(PageId::Maintenance),
        tip: CARRY_TIP,
        full_only: false,
    },
    Def {
        id: PageId::Check,
        word: "check",
        label: "Check",
        parent: Some(PageId::Maintenance),
        tip: "What has drifted from your choices in privacy values, the update policy and the hooks, with Apply",
        full_only: false,
    },
    Def {
        id: PageId::History,
        word: "history",
        label: "Chat history",
        parent: Some(PageId::Maintenance),
        tip: "Where the backup goes, a daily pass, and bringing chats back; Back up now is here",
        full_only: false,
    },
    Def {
        id: PageId::Setup,
        word: "setup",
        label: "Setup view",
        parent: Some(PageId::Maintenance),
        tip: "Claude Code's plugins, skills, hooks, MCP servers and permissions, and where each comes from, and the Token saver",
        full_only: false,
    },
];

/// The pages a build lists, in the table's order.
pub fn pages(panel_only: bool) -> impl Iterator<Item = &'static Def> {
    PAGES.iter().filter(move |d| !(panel_only && d.full_only))
}

impl PageId {
    fn def(self) -> &'static Def {
        &PAGES[self as usize]
    }

    pub fn word(self) -> &'static str {
        self.def().word
    }

    pub fn label(self) -> &'static str {
        self.def().label
    }

    /// The page a word names, in any case.
    pub fn parse(word: &str) -> Option<PageId> {
        PAGES
            .iter()
            .find(|d| d.word.eq_ignore_ascii_case(word))
            .map(|d| d.id)
    }

    /// What the window's heading says for it: its group's name, whose tabs say
    /// which page it is, or its own.
    pub fn heading(self) -> &'static str {
        self.def().parent.unwrap_or(self).label()
    }

    /// Whether other pages are tabs of it.
    pub fn is_group(self) -> bool {
        PAGES.iter().any(|d| d.parent == Some(self))
    }

    /// The page that is shown for it: a group's head shows its first page.
    pub fn target(self) -> PageId {
        if self.is_group() {
            PAGES
                .iter()
                .find(|d| d.parent == Some(self))
                .map_or(self, |d| d.id)
        } else {
            self
        }
    }

    /// The page whose tab it is on: Import is on Export's.
    fn entry(self) -> PageId {
        match self {
            PageId::Import => PageId::Export,
            p => p,
        }
    }

    /// The Maintenance page it is, if it is one.
    pub fn maint(self) -> Option<Page> {
        match self {
            PageId::Export => Some(Page::Export),
            PageId::Import => Some(Page::Import),
            PageId::Check => Some(Page::Check),
            PageId::History => Some(Page::History),
            PageId::Setup => Some(Page::Setup),
            PageId::General
            | PageId::Skin
            | PageId::Device
            | PageId::Maintenance
            | PageId::Phone
            | PageId::PhoneConnections
            | PageId::PhoneReplies
            | PageId::PhoneAlerts => None,
        }
    }

    /// Whether it is General or Skin, whose rows are settings/prefs.rs's, or
    /// Desk device, whose rows are settings/device.rs's: what the three show is
    /// read from the data folder.
    pub fn is_prefs(self) -> bool {
        matches!(self, PageId::General | PageId::Skin | PageId::Device)
    }

    /// The phone tab it is, if it is one.
    pub fn tab(self) -> Option<Tab> {
        match self {
            PageId::PhoneConnections => Some(Tab::Connections),
            PageId::PhoneReplies => Some(Tab::Replies),
            PageId::PhoneAlerts => Some(Tab::Alerts),
            _ => None,
        }
    }

    /// The page of a phone tab.
    pub fn of_tab(tab: Tab) -> PageId {
        match tab {
            Tab::Connections => PageId::PhoneConnections,
            Tab::Replies => PageId::PhoneReplies,
            Tab::Alerts => PageId::PhoneAlerts,
        }
    }

    /// Whether it is the phone's head or one of its tabs.
    pub fn is_phone(self) -> bool {
        self == PageId::Phone || self.tab().is_some()
    }

    pub fn of(page: Page) -> PageId {
        match page {
            Page::Export => PageId::Export,
            Page::Import => PageId::Import,
            Page::Check => PageId::Check,
            Page::History => PageId::History,
            Page::Setup => PageId::Setup,
        }
    }
}

impl From<Page> for PageId {
    fn from(page: Page) -> PageId {
        PageId::of(page)
    }
}

/// An entry of the sidebar, or a tab of a group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub tip: String,
    pub on: bool,
    /// something is going on in it: a write runs, or a phone tab holds an
    /// unsaved change or a field in error
    pub dot: bool,
}

impl Item {
    fn of(d: &Def, on: bool, dot: bool) -> Item {
        Item {
            id: d.word.to_string(),
            label: d.label.to_string(),
            tip: d.tip.to_string(),
            on,
            dot,
        }
    }
}

/// Whether a phone tab holds an unsaved change or a field in error. A phone
/// that has closed, while the window waits for a write, holds nothing: a change
/// it discarded is not marked.
fn dirty(phone: &Phone, t: Tab) -> bool {
    !phone.closing && phone.tab_dot(t) != Dot::None
}

/// The sidebar: the top-level pages and the groups in the table's order, a
/// group on while a page of it is shown. A dot is on Phone alerts while a tab
/// of it holds an unsaved change or a field in error, and on Maintenance while
/// a write runs. A panel-only build lists no Skin.
pub fn sidebar(shown: PageId, maint: &State, phone: &Phone, panel_only: bool) -> Vec<Item> {
    pages(panel_only)
        .filter(|d| d.parent.is_none())
        .map(|d| {
            let dot = match d.id {
                PageId::Phone => Tab::ALL.into_iter().any(|t| dirty(phone, t)),
                PageId::Maintenance => maint.writing,
                _ => false,
            };
            Item::of(d, shown == d.id || shown.def().parent == Some(d.id), dot)
        })
        .collect()
}

/// The tabs of the group the page shown is in, none for a top-level page.
/// Export and Import are one page and one tab, Export's, on for both.
pub fn tabs(shown: PageId, phone: &Phone) -> Vec<Item> {
    let shown = shown.entry();
    PAGES
        .iter()
        .filter(|d| d.parent.is_some() && d.parent == shown.def().parent && d.id == d.id.entry())
        .map(|d| {
            Item::of(
                d,
                d.id == shown,
                d.id.tab().is_some_and(|t| dirty(phone, t)),
            )
        })
        .collect()
}

/// Which way a key moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Next,
    Prev,
    First,
    Last,
}

/// The place a key moves to among `n`, from the one that is on. Next and Prev
/// wrap; with none on, Next is the first and Prev the last.
fn turn(on: Option<usize>, n: usize, by: Move) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match (by, on) {
        (Move::First, _) => 0,
        (Move::Last, _) => n - 1,
        (Move::Next, None) => 0,
        (Move::Prev, None) => n - 1,
        (Move::Next, Some(i)) => (i + 1) % n,
        (Move::Prev, Some(i)) => (i + n - 1) % n,
    })
}

/// The id a key moves to over the sidebar's entries, or over a group's tabs.
pub fn step(items: &[Item], by: Move) -> Option<String> {
    let to = turn(items.iter().position(|i| i.on), items.len(), by)?;
    Some(items[to].id.clone())
}

/// The page Ctrl+Tab and Ctrl+Shift+Tab move to: over every page of the
/// window, those behind another tab or entry too.
pub fn along(shown: PageId, panel_only: bool, by: Move) -> Option<PageId> {
    let all: Vec<PageId> = pages(panel_only)
        .map(|d| d.id)
        .filter(|p| !p.is_group() && *p == p.entry())
        .collect();
    let on = all.iter().position(|p| *p == shown.entry());
    turn(on, all.len(), by).map(|i| all[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Args;

    fn state(name: &str, page: Option<PageId>) -> State {
        let dir = crate::maint::scratch("settings-pages", name);
        State::new(
            &Args {
                page,
                ..Args::default()
            },
            &dir.join("setup"),
            "test",
            None,
            "2026-12-22",
        )
    }

    #[test]
    fn the_pages_are_listed_once_in_order_and_each_parses_from_its_word_in_any_case() {
        for (i, d) in PAGES.iter().enumerate() {
            assert_eq!(
                d.id as usize, i,
                "{}: the enum's place is the table's",
                d.word
            );
            assert_eq!(PageId::parse(d.word), Some(d.id));
            assert_eq!(PageId::parse(&d.word.to_uppercase()), Some(d.id));
            assert!(!d.tip.is_empty(), "{} has its tip", d.word);
        }
        assert_eq!(PageId::parse("nonsense"), None);
        assert_eq!(PageId::parse("phone"), Some(PageId::Phone));
        assert_eq!(PageId::parse("Phone:Alerts"), Some(PageId::PhoneAlerts));
        assert_eq!(PageId::parse("maint"), None);
        let words: Vec<_> = PAGES.iter().map(|d| d.word).collect();
        assert_eq!(
            words,
            [
                "general",
                "skin",
                "device",
                "phone",
                "phone:connections",
                "phone:replies",
                "phone:alerts",
                "maintenance",
                "export",
                "import",
                "check",
                "history",
                "setup"
            ]
        );
        // the words of the old menu and palette
        assert_eq!(PageId::Export.label(), "Export / Import");
        assert_eq!(PageId::Import.label(), "Export / Import");
        assert_eq!(PageId::History.label(), "Chat history");
        assert_eq!(PageId::Setup.label(), "Setup view");
        assert_eq!(PageId::Phone.label(), "Phone alerts");
    }

    #[test]
    fn the_phone_pages_are_tabs_and_no_maintenance_page() {
        assert!(PageId::Phone.is_group() && PageId::Phone.is_phone());
        assert_eq!(PageId::Phone.target(), PageId::PhoneConnections);
        for (page, tab) in [
            (PageId::PhoneConnections, Tab::Connections),
            (PageId::PhoneReplies, Tab::Replies),
            (PageId::PhoneAlerts, Tab::Alerts),
        ] {
            assert_eq!(page.tab(), Some(tab));
            assert_eq!(PageId::of_tab(tab), page);
            assert_eq!(page.heading(), "Phone alerts");
            assert_eq!(page.maint(), None);
            assert!(page.is_phone() && !page.is_group());
            assert_eq!(page.target(), page);
        }
        assert_eq!(PageId::Phone.tab(), None);
        assert!(!PageId::Export.is_phone());
        assert_eq!(Page::parse("phone"), None, "no Maintenance page is one");
        assert_eq!(Page::parse("phone:replies"), None);
    }

    #[test]
    fn a_group_shows_its_first_page_and_a_page_shows_itself() {
        assert!(PageId::Maintenance.is_group() && !PageId::Export.is_group());
        assert_eq!(PageId::Maintenance.target(), PageId::Export);
        assert_eq!(PageId::Import.target(), PageId::Import);
        assert_eq!(PageId::Maintenance.maint(), None);
        for p in [
            Page::Export,
            Page::Import,
            Page::Check,
            Page::History,
            Page::Setup,
        ] {
            assert_eq!(PageId::of(p).maint(), Some(p));
            assert_eq!(Page::parse(PageId::of(p).word()), Some(p));
        }
        assert_eq!(Page::parse("maintenance"), None, "the head is no page");
    }

    /// The sidebar with the Maintenance page shown and a phone that has
    /// nothing unsaved.
    fn bar(st: &State) -> Vec<Item> {
        sidebar(PageId::of(st.page), st, &Phone::new(), false)
    }

    /// The ids of `items`, the one that is on in brackets.
    fn ids(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i.on {
                true => format!("[{}]", i.id),
                false => i.id.clone(),
            })
            .collect()
    }

    #[test]
    fn the_sidebar_lists_five_entries_and_a_groups_pages_are_its_tabs() {
        let st = state("sidebar", Some(PageId::Check));
        let items = bar(&st);
        assert_eq!(
            ids(&items),
            ["general", "skin", "device", "phone", "[maintenance]"]
        );
        assert!(items.iter().all(|i| !i.dot && !i.tip.is_empty()));
        let ph = Phone::new();
        assert_eq!(
            ids(&tabs(PageId::Check, &ph)),
            ["export", "[check]", "history", "setup"]
        );
        assert_eq!(
            ids(&tabs(PageId::PhoneReplies, &ph)),
            ["phone:connections", "[phone:replies]", "phone:alerts"]
        );
        for page in [PageId::General, PageId::Skin, PageId::Device] {
            assert!(tabs(page, &ph).is_empty(), "{page:?} is a page alone");
            assert_eq!(page.heading(), page.label());
        }
        assert_eq!(PageId::Check.heading(), "Maintenance");
        assert!(tabs(PageId::Check, &ph).iter().all(|i| !i.tip.is_empty()));
    }

    /// Export and Import are one page: its one tab is on for either word.
    #[test]
    fn the_one_export_import_tab_is_on_for_both_words() {
        for word in [PageId::Export, PageId::Import] {
            let on: Vec<_> = tabs(word, &Phone::new())
                .into_iter()
                .filter(|i| i.on)
                .collect();
            assert_eq!(on.len(), 1, "{word:?}");
            assert_eq!(
                (on[0].id.as_str(), on[0].label.as_str()),
                ("export", "Export / Import")
            );
        }
    }

    /// A panel-only build lists General and no Skin, and Ctrl+Tab wraps over
    /// each build's own pages.
    #[test]
    fn a_panel_only_build_lists_no_skin_page() {
        let words = |panel_only: bool| -> Vec<&str> { pages(panel_only).map(|d| d.word).collect() };
        assert_eq!(words(false).len(), PAGES.len());
        let only: Vec<&str> = words(false).into_iter().filter(|w| *w != "skin").collect();
        assert_eq!(words(true), only);
        let st = state("panel-only", None);
        for (panel_only, second) in [(false, PageId::Skin), (true, PageId::Device)] {
            let items = sidebar(PageId::General, &st, &Phone::new(), panel_only);
            assert_eq!(step(&items, Move::Next).as_deref(), Some(second.word()));
            assert_eq!(along(PageId::General, panel_only, Move::Next), Some(second));
            assert_eq!(
                along(PageId::General, panel_only, Move::Prev),
                Some(PageId::Setup)
            );
        }
    }

    #[test]
    fn a_write_shows_as_a_dot_on_maintenance() {
        let mut st = state("dot", None);
        st.writing = true;
        let items = bar(&st);
        assert_eq!(
            items
                .iter()
                .filter(|i| i.dot)
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            ["maintenance"]
        );
    }

    #[test]
    fn a_phone_tab_with_a_change_shows_a_dot_on_itself_and_on_the_entry() {
        use crate::phone::model::{Flag, Msg, update};
        let st = state("phone-dot", None);
        // a form that is read, then one box changed on the Alerts tab
        let mut phone = crate::phone::testkit::read_state();
        update(
            &mut phone,
            Msg::Flag(Flag::Present, true),
            chrono::Utc::now(),
        );
        // from a page of another group too: the entry says there is a change
        let dots = |ph: &Phone| -> Vec<String> {
            sidebar(PageId::Check, &st, ph, false)
                .into_iter()
                .chain(tabs(PageId::PhoneReplies, ph))
                .filter(|i| i.dot)
                .map(|i| i.id)
                .collect()
        };
        assert_eq!(dots(&phone), ["phone", "phone:alerts"]);
        assert!(dots(&Phone::new()).is_empty());
        // a phone that has closed marks nothing
        phone.closing = true;
        assert!(dots(&phone).is_empty());
    }

    #[test]
    fn the_keys_walk_the_entries_and_wrap() {
        let mut st = state("keys", Some(PageId::Export));
        let at = |st: &State, by| step(&bar(st), by).unwrap();
        assert_eq!(at(&st, Move::Next), "general", "wraps to the first entry");
        assert_eq!(at(&st, Move::Prev), "phone");
        assert_eq!(at(&st, Move::First), "general");
        assert_eq!(at(&st, Move::Last), "maintenance");
        // the tabs are walked the same way
        st.go(Page::Import);
        let tab = |page, by| step(&tabs(page, &Phone::new()), by).unwrap();
        assert_eq!(tab(PageId::Import, Move::Next), "check");
        assert_eq!(tab(PageId::Export, Move::Prev), "setup");
        assert_eq!(tab(PageId::PhoneAlerts, Move::Next), "phone:connections");
        // no entry on: Next is the first, Prev the last
        let none: Vec<Item> = bar(&st)
            .into_iter()
            .map(|i| Item { on: false, ..i })
            .collect();
        assert_eq!(step(&none, Move::Next).as_deref(), Some("general"));
        assert_eq!(step(&none, Move::Prev).as_deref(), Some("maintenance"));
        assert_eq!(step(&[], Move::Next), None);
    }

    /// Ctrl+Tab stops on every page once, those behind a tab too, and on no
    /// group's head.
    #[test]
    fn ctrl_tab_walks_every_page_and_wraps() {
        let mut at = PageId::General;
        let mut seen = Vec::new();
        for _ in 0..10 {
            at = along(at, false, Move::Next).unwrap();
            seen.push(at.word());
        }
        assert_eq!(
            seen,
            [
                "skin",
                "device",
                "phone:connections",
                "phone:replies",
                "phone:alerts",
                "export",
                "check",
                "history",
                "setup",
                "general"
            ]
        );
        // the Import half is Export's page: the walk goes on from it
        assert_eq!(
            along(PageId::Import, false, Move::Next),
            Some(PageId::Check)
        );
        assert_eq!(
            along(PageId::Export, false, Move::Prev),
            Some(PageId::PhoneAlerts)
        );
    }
}
