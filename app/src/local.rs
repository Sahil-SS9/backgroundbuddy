//! Requests this computer answers by itself: "open Chrome", "go to youtube.com".
//!
//! Hermes runs somewhere else and cannot reach the apps here. And opening something needs no
//! model, so it happens at once. Everything that is not clearly one of these goes to Hermes.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// An app, by the name that was said. It only counts if there is one with that name.
    App(String),
    /// A web address.
    Site(String),
}

/// Words around the request that mean nothing to it.
const BEFORE: [&str; 22] = [
    "hi", "hey", "hello", "ok", "okay", "hermes", "buddy", "please", "can", "could", "would",
    "will", "you", "just", "now", "i", "want", "to", "need", "me", "lets", "quickly",
];
const AFTER: [&str; 14] = [
    "please",
    "for",
    "me",
    "now",
    "again",
    "app",
    "application",
    "program",
    "window",
    "up",
    "thanks",
    "quickly",
    "thank",
    "you",
];

/// "Open Brave. Open Brave." is said by somebody who thinks that he was not heard.
fn once(text: &str) -> String {
    let parts: Vec<&str> = text
        .split_inclusive(['.', '!', '?'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let plain = |s: &str| s.trim_end_matches(['.', '!', '?']).to_string();
    // the dot in "youtube.com" is no end of a sentence, but then the parts differ
    match parts.split_first() {
        Some((first, more)) if more.iter().all(|p| plain(p) == plain(first)) => plain(first),
        _ => text.to_string(),
    }
}

/// "Hi, can you open up the Chrome browser?" is App("chrome").
pub fn match_open(text: &str) -> Option<Open> {
    let said = once(&text.to_lowercase().replace('\'', ""));
    let mut words: Vec<&str> = said
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '#'))
        .filter(|w| !w.is_empty())
        .collect();
    while words.first().is_some_and(|w| BEFORE.contains(w)) {
        words.remove(0);
    }
    let verb = words.first().copied()?;
    let going = matches!(words.get(..2), Some(["go", "to"])) || verb == "visit";
    match verb {
        "open" | "launch" | "start" | "visit" => words.remove(0),
        "go" if going => {
            words.remove(0);
            words.remove(0)
        }
        _ => return None,
    };
    while words
        .first()
        .is_some_and(|w| ["up", "the", "my", "a", "an", "new", "another"].contains(w))
    {
        words.remove(0);
    }
    while words.len() > 1 && words.last().is_some_and(|w| AFTER.contains(w)) {
        words.pop();
    }
    // "the chrome browser" is Chrome, but "the browser" is the browser
    if words.len() > 1 && words.last() == Some(&"browser") {
        words.pop();
    }
    if words.is_empty() || words.len() > 5 {
        return None;
    }
    if let Some(site) = address(&words) {
        return Some(Open::Site(site));
    }
    // two wishes in one sentence are more than opening something
    let more = ["and", "then", "with", "in", "on", "about", "from", "called"];
    if going || words.iter().any(|w| more.contains(w)) {
        return None;
    }
    Some(Open::App(words.join(" ")))
}

/// "youtube.com", or "youtube dot com" as somebody may say it.
fn address(words: &[&str]) -> Option<String> {
    let host = words.join(" ").replace(" dot ", ".");
    let good = |label: &str| {
        !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let labels: Vec<&str> = host.split('.').collect();
    let end = labels.last()?;
    let site = labels.len() >= 2
        && labels.iter().all(|l| good(l))
        && end.len() >= 2
        && end.chars().all(|c| c.is_ascii_alphabetic())
        // a file, not a place
        && !["exe", "txt", "pdf", "doc", "docx", "xls", "xlsx", "png", "jpg", "zip"].contains(end);
    site.then(|| format!("https://{host}"))
}

/// Websites that need nobody to look them up.
const SITES: [(&str, &str); 22] = [
    ("youtube", "www.youtube.com"),
    ("gmail", "mail.google.com"),
    ("google", "www.google.com"),
    ("google maps", "www.google.com/maps"),
    ("google calendar", "calendar.google.com"),
    ("google drive", "drive.google.com"),
    ("bbc", "www.bbc.co.uk"),
    ("bbc news", "www.bbc.co.uk/news"),
    ("bbc sport", "www.bbc.co.uk/sport"),
    ("sky news", "news.sky.com"),
    ("the guardian", "www.theguardian.com"),
    ("guardian", "www.theguardian.com"),
    ("netflix", "www.netflix.com"),
    ("amazon", "www.amazon.co.uk"),
    ("ebay", "www.ebay.co.uk"),
    ("linkedin", "www.linkedin.com"),
    ("github", "github.com"),
    ("reddit", "www.reddit.com"),
    ("twitter", "x.com"),
    ("x", "x.com"),
    ("wikipedia", "en.wikipedia.org"),
    ("hacker news", "news.ycombinator.com"),
];

pub fn known_site(name: &str) -> Option<String> {
    let name = name.to_lowercase();
    let known = SITES.iter().find(|(n, _)| *n == name.trim());
    known.map(|(_, address)| format!("https://{address}"))
}

pub const SITE_SYSTEM: &str = "Somebody asked their computer to open something, and no app on it has \
that name. If the name is a website, a company or an online service, answer with nothing but its \
official web address, for example www.bbc.co.uk/news. If it is anything else, such as a file, a \
folder, a device, a door, a person or something you do not know, answer NO.";

pub fn search_for(name: &str) -> String {
    let words = name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("+");
    format!("https://search.brave.com/search?q={words}")
}

/// What to open for the model's answer. An address is only taken as it is if the name is in it;
/// otherwise the person gets a search for the name and can see for himself.
pub fn site_from(answer: &str, name: &str) -> Option<String> {
    let answer = answer.trim().trim_end_matches(['/', '.']).to_lowercase();
    let answer = answer
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if answer.contains(char::is_whitespace) || !answer.contains('.') {
        return None;
    }
    let (host, path) = answer.split_once('/').unwrap_or((answer, ""));
    let labels: Vec<&str> = host.split('.').collect();
    let good = |l: &&str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let safe = |c: char| c.is_ascii_alphanumeric() || "/-_".contains(c);
    let words: Vec<String> = name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let solid = words.concat();
    // the name has to be in the part that somebody had to register: not in "bank.evil.com"
    let own = labels[..labels.len().saturating_sub(1)]
        .concat()
        .replace('-', "");
    let named = own.contains(&solid)
        || words
            .iter()
            .any(|w| w.len() >= 4 && own.contains(w.as_str()))
        || (solid.len() <= 4 && labels.contains(&solid.as_str()));
    if labels.iter().all(good) && path.chars().all(safe) && named {
        return Some(format!("https://{answer}"));
    }
    Some(search_for(name))
}

/// What people say, and what it is called.
const ALSO: [(&str, &str); 14] = [
    ("chrome", "google chrome"),
    ("edge", "microsoft edge"),
    ("vs code", "visual studio code"),
    ("vscode", "visual studio code"),
    ("code", "visual studio code"),
    ("teams", "microsoft teams"),
    ("explorer", "file explorer"),
    ("files", "file explorer"),
    ("my files", "file explorer"),
    ("command prompt", "command prompt"),
    ("mail", "outlook"),
    ("email", "outlook"),
    ("store", "microsoft store"),
    ("snip", "snipping tool"),
];

/// Which of the installed apps is meant? None if no name fits, or if it could be anything.
pub fn pick<'a>(said: &str, names: impl Iterator<Item = &'a str>) -> Option<usize> {
    let plain = |s: &str| {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let said = plain(said);
    let wanted = ALSO.iter().find(|(short, _)| *short == said);
    let solid = said.replace(' ', "");
    if solid.len() < 2 {
        return None;
    }
    let mut best: Option<(usize, usize, usize)> = None; // how good, how long, which
    for (i, name) in names.enumerate() {
        let name = plain(name);
        let words: Vec<&str> = name.split(' ').collect();
        if words.iter().any(|w| {
            [
                "uninstall",
                "help",
                "readme",
                "documentation",
                "manual",
                "website",
            ]
            .contains(w)
        }) {
            continue;
        }
        let rank = if name == said {
            0
        } else if wanted.is_some_and(|(_, full)| name == *full) {
            1
        } else if name.replace(' ', "") == solid {
            2
        } else if said.split(' ').all(|w| words.contains(&w)) {
            3
        } else {
            continue;
        };
        if best.is_none_or(|(r, n, _)| (rank, name.len()) < (r, n)) {
            best = Some((rank, name.len(), i));
        }
    }
    best.map(|(_, _, i)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Option<Open> {
        Some(Open::App(name.into()))
    }

    #[test]
    fn what_the_owner_said_is_understood() {
        assert_eq!(
            match_open("Hi, can you open up the Chrome browser?"),
            app("chrome")
        );
    }

    #[test]
    fn apps_and_sites_are_understood_the_way_people_say_them() {
        for (said, name) in [
            ("Open Notepad.", "notepad"),
            ("please open the calculator app for me", "calculator"),
            ("Launch Visual Studio Code", "visual studio code"),
            ("Okay Hermes, start Spotify please", "spotify"),
            ("open the browser", "browser"),
            (
                "Open a new Brave browser. Open a new Brave browser.",
                "brave",
            ),
            ("Open another Notepad window!", "notepad"),
        ] {
            assert_eq!(match_open(said), app(name), "{said}");
        }
        for (said, site) in [
            ("Go to youtube.com.", "https://youtube.com"),
            ("open bbc.co.uk", "https://bbc.co.uk"),
            ("go to youtube dot com please", "https://youtube.com"),
        ] {
            assert_eq!(match_open(said), Some(Open::Site(site.into())), "{said}");
        }
    }

    #[test]
    fn a_website_is_opened_by_its_name() {
        assert_eq!(match_open("Open up BBC News."), app("bbc news"));
        let known = known_site("BBC News").unwrap();
        assert_eq!(known, "https://www.bbc.co.uk/news");
        let site = |answer: &str, name: &str| site_from(answer, name).unwrap_or_default();
        assert_eq!(
            site("www.theverge.com", "The Verge"),
            "https://www.theverge.com"
        );
        assert_eq!(site("https://ft.com/", "FT"), "https://ft.com");
        // it is never sent to an address that has nothing to do with the name
        let search = "https://search.brave.com/search?q=barclays+bank";
        assert_eq!(site("www.barclayz-login.net", "Barclays Bank"), search);
        assert_eq!(site("evil.com/barclays?x=<a>", "Barclays Bank"), search);
        for no in ["NO", "", "I do not know that.", "garage"] {
            assert_eq!(site_from(no, "garage door"), None, "{no}");
        }
    }

    #[test]
    fn everything_else_is_left_for_hermes() {
        for said in [
            "add a note saying hello",
            "open Chrome and search for flights to Rome",
            "what is open today?",
            "start a timer called pasta",
            "open the last email from Anna and reply to it",
            "go to the meeting notes",
            "open",
            "",
        ] {
            assert_eq!(match_open(said), None, "{said}");
        }
    }

    #[test]
    fn the_right_app_is_picked_or_none() {
        let names = [
            "Uninstall Google Chrome",
            "Google Chrome",
            "Chrome Remote Desktop",
            "Microsoft Edge",
            "Visual Studio Code",
            "Visual Studio 2026",
            "WhatsApp",
            "Notepad++",
            "Notepad",
            "Word",
        ];
        let pick = |said: &str| super::pick(said, names.into_iter()).map(|i| names[i]);
        assert_eq!(pick("chrome"), Some("Google Chrome"));
        assert_eq!(pick("vs code"), Some("Visual Studio Code"));
        assert_eq!(pick("note pad"), Some("Notepad"));
        assert_eq!(pick("whats app"), Some("WhatsApp"));
        assert_eq!(pick("word"), Some("Word"));
        assert_eq!(pick("visual studio"), Some("Visual Studio Code"));
        // never something else because it sounds a little like it
        assert_eq!(pick("photoshop"), None);
        assert_eq!(pick("a"), None);
    }
}
