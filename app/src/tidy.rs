//! Turns what was heard into what should be written, without a language model: fillers,
//! repeats, spoken punctuation, "scratch that" and "Tuesday, no, make that Thursday".
//! It never invents words, and when a correction is unclear it leaves the text alone.
//!
//! Derived from TerpPilot (`src/dictate.py`, `src/words.py`), Copyright 2026 OnlyTerp,
//! Apache License 2.0; see NOTICE and licences/Apache-2.0.txt. Changes: ported from
//! Python to Rust, English only, a plain word list, and no tokenizer lookups.

use fancy_regex::Regex;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

type Captures<'t> = fancy_regex::Captures<'t, str>;

fn rule(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("bad tidy rule {pattern}: {e}"))
}

macro_rules! rules {
    ($($name:ident = $pattern:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| rule(&$pattern));)*
    };
}

const UM: &str = r"(?:um+|uh+|uhm+|erm+)\b";
/// "a new line of products" is not a command; "milk, new line, eggs" is.
const NOT_THIS: &str = concat!(
    r"(?<!\ba )(?<!\ban )(?<!\bthe )(?<!\bthis )(?<!\bthat )(?<!\bour )(?<!\bmy )",
    r"(?<!\byour )(?<!\bhis )(?<!\bher )(?<!\btheir )(?<!\bits )(?<!\bone )(?<!\bwhole )",
    r"(?<!\bword )(?<!\bbrand )(?<!\bin )(?<!\bper )(?<!\beach )(?<!\bevery )"
);
const NUMBER: &str = concat!(
    r"(?:zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|",
    r"(?:thir|four|fif|six|seven|eigh|nine)teen|",
    r"(?:twen|thir|for|fif|six|seven|eigh|nine)ty",
    r"(?:[- ](?:one|two|three|four|five|six|seven|eight|nine))?)"
);
const DAY: &str =
    r"\b(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|today|tomorrow|tonight|yesterday)(?![\w-])";
const MONTH: &str = concat!(
    r"\b(?:january|february|march|april|may|june|july|august|september|october|november|december)",
    r"(?: \d{1,2}(?:st|nd|rd|th)?)?(?![\w-])"
);

fn figure() -> String {
    format!(
        concat!(
            r"(?<![\w.,:$€£])[$€£]?\d[\d,]*(?:[.:]\d+)?",
            r"(?: ?(?:a\.?m\.?|p\.?m\.?|%|percent|o'clock|hundred|thousand|million|billion))*",
            r"|\b{n}(?: (?:hundred|thousand|million|billion|percent|o'clock|[ap]\.?m\.?))*(?![\w-])"
        ),
        n = NUMBER
    )
}

rules! {
    LEADING = r"^[\s.,;:!?\u{2014}-]+(?!\d)";
    LOOSE_MARK = r"\s+([.,!?])(?=[A-Z\s]|$)\s*";
    FIRST_UM = format!(r"(?i)(^|[.!?]\s+|\n)(?:{UM}[,.]?\s*)+(\w?)");
    MORE_UM = format!(r"(?i)(?:[,.]?\s+{UM})+[,.]?(?=\s|$)");
    TWICE = r"(?i)\b(the|a|an|to|of|and|i|we|my|your|for|with)(?:,? (?i:\1)\b)+";
    TAKE_BACK = r"(?i)(?:^|(?<=[.,!?;:\n]))\s*(?:(?:no|wait|oh|actually|okay),? )*(?:scratch|strike) that(?=\s*(?:[.,!?;]|$))[.,!?;]*\s*";
    LINE = format!(r"(?i)([,.]?)\s*{NOT_THIS}\b(new paragraph|new line|next line|(?:next )?bullet point)\b(?! (?:of|for|from|is|was|has)\b)[,.:]?\s*");
    GREETS = r"(?i)(?:^|\n)(?:dear|hi|hello|hey|good (?:morning|afternoon|evening)|(?:kind |best |warm )?regards|best(?: wishes)?|cheers|thanks|thank you|sincerely|love)\b[^\n,.!?]{0,40}$";
    PARENS = r"(?i),? open paren(?:thes[ie]s)?,? (.+?),? close paren(?:thes[ie]s)?\b";
    QUOTE_UNQUOTE = r"(?i),?\s*\b(?:open )?quotes?\b[,:]?\s+(.+?)[,.]?\s*\b(?:un-?quote|end (?:of )?quote|close quotes?)\b,?";
    IN_QUOTES = r"(?i)(?:,|(?<= says)|(?<= said)|(?<= called)|(?<= titled)|(?<= named)|(?<= word)|(?<= words)|(?<= phrase)) in quotes,? (?!and\b|or\b|but\b|on\b|at\b|for\b|with\b|to\b|when\b|because\b|please\b)((?:[^\s,.!?;]+ ?){1,5}),?(?=[\s.!?;]|$)";
    AFTER = r"(?i)\b(says?|said|called|titled|named|words?|phrase) ((?:[^\s,.!?;]+ ){0,3}[^\s,.!?;]+) in quotes(?=[.,!?;]|$)";
    QUOTED = r"(?i)\bquote,? un-?quote,? (\w[\w'\u{2019}-]*)";
    CAPS_ON = r"(?is)(?<!\bin )\ball caps on\b[,.]?\s*(.+?)(?:[,.]?\s*\ball caps off\b|$)";
    CAPS_ONE = r"(?i)(?<!\bin )\ball caps,? (?!(?:and|or|is|are|was|but|with|for|in|on|off|to|text|letters|please|lock)\b)([\w'\u{2019}-]+)";
    LINE_CAPITAL = r"(\n\n|- |^)([a-z])";
    MARK_CAPITAL = r"([?!]) ([a-z])";
    CUE = r"(?i)([,.;!\u{2014}-])\s*(?=(?:oh|uh|wait|no|sorry|actually|well|or|i mean|make|change)\b)((?:(?:oh|uh|wait|no|sorry|actually|well|or rather)[,.]? )*)((?:make|change) (?:that|it)\b(?: to\b)?|i meant?\b|it's|that's|that should be)?[,:]?\s*";
    CUE_TWICE = r"(?i)\b((?:no|wait|oh|sorry|actually)[,.]? )(?:(?:make|change) (?:that|it|this),? )+((?:make|change) (?:that|it|this)\b)";
    NAME = r"[A-Z][\w'\u{2019}-]*(?: [A-Z][\w'\u{2019}-]*)*";
    BREAK = r"[.!?]\s+|\n";
    BREAK_AT_END = r"[.!?]\s+$|\n$";
    NEGATED = r"(?i)\b(?:not|never)\b|n['\u{2019}]t\b";
    JOINT = r"(?i)^(?: (?:to|and|or|by|of|out of|through|until|till) | ?[\u{2013}-] ?)";
    JOINT_ALL = r"(?i)^(?: (?:to|and|or|by|of|out of|through|until|till) | ?[\u{2013}-] ?)$";
    MORE_FIGURE = format!(r"(?i)^([ /.:\u{{2013}}-])(?:\d|{NUMBER}\b)");
    PIECE_DIGITS = r"(\d+)( ?[/\u{2013}-] ?| )$";
    PIECE_WORDS = format!(r"(?i)(\b{NUMBER}|hundred|thousand|million|billion) $");
    MARK_FIGURE = r"^[/.:\u{2013}-]\d";
    DATE_BEFORE = r"(?i)\b(?:on|until|till|before|after|since) \d\d?/$";
    DIGITS = r"\d+";
    KIND_DAY = format!("(?i){DAY}");
    KIND_MONTH = format!("(?i){MONTH}");
    KIND_FIGURE = format!("(?i){}", figure());
    CONTRACTED_NOT = r"n['\u{2019}]t\b";
    CONTRACTED = r"['\u{2019}](?:m|re|ll|ve|d)\b";
}

/// Spoken marks, in the order they are applied.
static MARKS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    let mut out: Vec<(Regex, &'static str)> = [
        ("question mark", "?"),
        ("exclamation (?:mark|point)", "!"),
        ("full stop", "."),
        ("semi ?colon", ";"),
    ]
    .into_iter()
    .map(|(name, mark)| {
        let pattern = format!(r"(?i)[,.]?\s*{NOT_THIS}\b{name}\b[.,?!]*");
        (rule(&pattern), mark)
    })
    .collect();
    let comma = format!(r"(?i),?(?<!oxford)\s*{NOT_THIS}\bcomma\b,?");
    let colon = format!(r"(?i),?\s*{NOT_THIS}\bcolon[,:.]");
    out.push((rule(&comma), ","));
    out.push((rule(&colon), ":"));
    out.push((rule(r"(?i)(?<=[.!?])\s+period(?:\.|$)"), ""));
    out
});

fn set(words: &'static str) -> HashSet<&'static str> {
    words.split_whitespace().collect()
}

/// Words that begin a sentence and are no name.
static STARTS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    set(
        "the a an i we he she they it you this that these those my our your his her their \
         please if when and but so or in on at for to from with can could would should will do \
         does did is are was were what who where why how not no yes there here then as by of ask \
         tell call send give let's i'm it's",
    )
});
static JOINS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    set(
        "at in on for to from with and or of per by until till before after please instead if \
         because so but a each every morning afternoon evening night next this then",
    )
});
static VERBS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    set(
        "is are was were will would can could should must may might do does did has have had \
         came went works worked work seems sounds looks",
    )
});
/// Words that turn a meaning around: tidying may never add, drop or move one.
static NOTS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    set(
        "not no never none nothing nobody nor neither without cannot unless except only if but \
         or all every some any maybe might may must should could can will would before after",
    )
});
static WHO: LazyLock<HashSet<&str>> =
    LazyLock::new(|| set("i me my you your we us our he him his she her they them their it than"));
/// Words that may come and go while the wording is mended.
static LOOSE: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    set(
        "a an the to is are am my me i i'm for like of in on at it its it's that this can could \
         would will what's what do does be or from with up yeah no yes okay ok right here there \
         now then about some s we we're going uh um er please hey oh well man bro thanks thank \
         you just so and was were been being has have had did very really actually basically kind \
         sort know mean also as by",
    )
    .into_iter()
    .filter(|w| !NOTS.contains(w) && !WHO.contains(w))
    .collect()
});

// ------------------------------------------------------------------ small helpers

/// Like `replace_all`, but a rule that gives up leaves the rest of the text as it is.
fn sub(re: &Regex, text: &str, mut with: impl FnMut(&Captures) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for found in re.captures_iter(text) {
        let Ok(caps) = found else { break };
        let whole = caps.get(0).expect("group 0 always exists");
        out.push_str(&text[last..whole.start()]);
        out.push_str(&with(&caps));
        last = whole.end();
    }
    out.push_str(&text[last..]);
    out
}

fn group<'t>(caps: &Captures<'t>, n: usize) -> &'t str {
    caps.get(n).map_or("", |m| m.as_str())
}

fn hits(re: &Regex, text: &str) -> bool {
    re.is_match(text).unwrap_or(false)
}

/// All matches from `at` on; what lies before `at` still counts for look-behinds.
fn spans_from(re: &Regex, text: &str, mut at: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    while let Ok(Some(m)) = re.find_from_pos(text, at) {
        if m.end() == m.start() {
            break;
        }
        at = m.end();
        out.push(m.start()..m.end());
    }
    out
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// Lower-case words without marks.
fn clean(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('\u{2019}', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn last_sentence(text: &str) -> &str {
    let start = spans_from(&BREAK, text, 0).last().map_or(0, |r| r.end);
    &text[start..]
}

fn clause_words(text: &str) -> Vec<&str> {
    let end = text
        .find([',', '.', '!', '?', ';', '\n'])
        .unwrap_or(text.len());
    text[..end].split_whitespace().collect()
}

/// The text without its last sentence.
fn cut_last(text: &str) -> String {
    let text = text.trim_end();
    static AT: LazyLock<Regex> = LazyLock::new(|| rule(r"(?<=[.!?])\s+|\n"));
    spans_from(&AT, text, 0)
        .last()
        .map_or_else(String::new, |r| {
            text[..r.end].trim_end_matches(' ').to_string()
        })
}

// ------------------------------------------------------------------ corrections

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Day,
    Month,
    Figure,
    Name,
}

impl Kind {
    fn re(self) -> &'static Regex {
        match self {
            Kind::Day => &KIND_DAY,
            Kind::Month => &KIND_MONTH,
            Kind::Figure => &KIND_FIGURE,
            Kind::Name => &NAME,
        }
    }

    /// Does something of this kind stand exactly at `at`? Gives where it ends.
    fn starts_at(self, text: &str, at: usize) -> Option<usize> {
        match self.re().find_from_pos(text, at) {
            Ok(Some(m)) if m.start() == at => Some(m.end()),
            _ => None,
        }
    }
}

/// What a correction begins with: its kind and how long it is.
fn unit(text: &str, name: bool) -> Option<(Kind, usize)> {
    for kind in [Kind::Day, Kind::Month, Kind::Figure] {
        if let Some(end) = kind.starts_at(text, 0) {
            return Some((kind, end));
        }
    }
    if !name {
        return None;
    }
    let end = Kind::Name.starts_at(text, 0)?;
    let first = text[..end].split(' ').next().unwrap_or("").to_lowercase();
    (!STARTS.contains(first.as_str())).then_some((Kind::Name, end))
}

/// Where the last thing of that kind stands in the last two sentences.
fn last_of(kind: Kind, head: &str) -> Option<Range<usize>> {
    let ends: Vec<usize> = spans_from(&BREAK, head, 0).iter().map(|r| r.end).collect();
    let since = if ends.len() > 1 {
        ends[ends.len() - 2]
    } else {
        0
    };
    let found = spans_from(kind.re(), head, since);
    if kind != Kind::Name {
        return found.last().cloned();
    }
    found
        .into_iter()
        .filter_map(|r| {
            let mut start = r.start;
            let words = &head[r.clone()];
            let first = words.split(' ').next().unwrap_or("");
            // "Ask Tom": the first word of a sentence is no name for that
            let opens = start == 0 || start == since || ends.contains(&start);
            if STARTS.contains(first.to_lowercase().as_str()) || (opens && words.contains(' ')) {
                start += first.len() + 1;
            }
            (start < r.end && unit(&head[start..r.end], false).is_none()).then_some(start..r.end)
        })
        .next_back()
}

/// After "no" or "actually" often comes a new thought: "I can't on Monday, actually Tuesday
/// works better". It is a correction only when the sentence goes on as before.
fn swapped(head: &str, middle: &str, after: &str, figure: bool) -> bool {
    let clause = last_sentence(head);
    if hits(&NEGATED, clause) {
        return false;
    }
    let then: Vec<String> = clause_words(after)
        .iter()
        .map(|w| w.to_lowercase())
        .collect();
    let blank = middle.trim().is_empty();
    if then.is_empty() || (clause.trim().is_empty() && blank) {
        return true;
    }
    if !blank {
        return false;
    }
    JOINS.contains(then[0].as_str())
        || (figure
            && !VERBS.contains(then[0].as_str())
            && (then.len() == 1 || JOINS.contains(then[1].as_str())))
}

/// Would only one piece of a date, a phone number or a range be changed? Out comes a number
/// that nobody said, so when in doubt the sentence stays as it was spoken.
fn pieced(kind: Kind, left: &str, old: &str, middle: &str, new: &str, after: &str) -> bool {
    if let Some(near) = last_of(kind, left)
        && let Ok(Some(joint)) = JOINT.find(after)
        && hits(&JOINT_ALL, &left[near.end..])
        && kind.starts_at(after, joint.end()).is_some()
    {
        return true; // "9 to 5, no, 9 to 6"
    }
    if kind != Kind::Figure {
        return false;
    }
    let digits = |t: &str| {
        DIGITS
            .find(t)
            .ok()
            .flatten()
            .map(|m| m.as_str().to_string())
    };
    let more = MORE_FIGURE.captures(after).ok().flatten();
    let has_digits = old.chars().any(|c| c.is_ascii_digit());
    let piece = if has_digits {
        PIECE_DIGITS.captures(left)
    } else {
        PIECE_WORDS.captures(left)
    }
    .ok()
    .flatten();
    let month = last_of(Kind::Month, left);
    if hits(&MARK_FIGURE, middle) {
        return true; // "2.1.3, no, 2.1.4"
    }
    let Some(piece) = piece else {
        // "5/12 at 3, no, 5/13 at 3" is not about the 3. "at 9, no, 9:30" is plain
        let sign = more.as_ref().map_or("", |m| group(m, 1).trim());
        if sign.is_empty() {
            return false;
        }
        let tail: Vec<char> = last_sentence(left).chars().collect();
        let mark = sign.chars().next().unwrap_or(' ');
        let inside = tail
            .windows(3)
            .any(|w| w[0].is_ascii_digit() && w[1] == mark && w[2].is_ascii_digit());
        let after_month = month.is_some_and(|m| left[m.end..].trim().is_empty());
        return inside || (sign == "/" && after_month);
    };
    let (Some(a), Some(b)) = (digits(old), digits(new)) else {
        return true; // "nine thirty, no, ten"
    };
    if more.is_some() {
        return true; // "555-1234, no, 555-1235"
    }
    let sign = group(&piece, 2).trim();
    let same = a.len() == b.len();
    let long = a.len().max(b.len());
    if sign == "/" {
        // "5/12/2026, no, 2027" and "on 5/9, no, 10", but not "1/2 cup, no, 1 cup"
        return !((same && long > 1) || (long < 3 && hits(&DATE_BEFORE, left)));
    }
    if !sign.is_empty() {
        return !(same || long < 3); // "9-5, no, 6"
    }
    let number = piece.get(1).expect("both piece rules have group 1");
    let plain = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    let after_month = month.is_some_and(|m| m.end == number.end()) && !(plain(old) || plain(new));
    !((same && long > 2) || (number.as_str().len() == 4 && long < 3) || after_month)
}

/// "Tuesday, no, make that Thursday": a day replaces a day, a number a number, a name a
/// name; anything else only when it is plain which words are meant.
fn corrected(text: &str) -> String {
    let mut text = text.to_string();
    let mut at = 0;
    loop {
        let (start, end, mark, lead, cue) = {
            let Ok(Some(m)) = CUE.captures_from_pos(text.as_str(), at) else {
                return text;
            };
            let whole = m.get(0).expect("group 0 always exists");
            let lead = group(&m, 2)
                .split([',', '.', ' '])
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            (
                whole.start(),
                whole.end(),
                group(&m, 1).to_string(),
                lead,
                group(&m, 3).to_lowercase(),
            )
        };
        at = end;
        let (head, rest) = (text[..start].to_string(), text[end..].to_string());
        let makes = cue.starts_with("make") || cue.starts_with("change");
        let sure = (makes && !lead.is_empty())
            || matches!(cue.as_str(), "i mean" | "i meant" | "that should be");
        let soft = !lead.is_empty() && matches!(mark.as_str(), "," | "\u{2014}" | "-");
        let bare = matches!(cue.as_str(), "it's" | "that's") && lead.is_empty();
        if head.is_empty() || rest.is_empty() || !(sure || soft) || bare {
            continue;
        }
        let found = unit(&rest, sure);
        let kind = found.map(|f| f.0);
        let mut size = found.map_or(0, |f| f.1);
        let mut spot = kind.and_then(|k| last_of(k, &head));
        let clause = clause_words(&rest);
        if spot.is_none() && sure && !cue.contains("mean") && mark == "," && !clause.is_empty() {
            // "the red one, no, make that the blue one"
            let tail = last_sentence(&head);
            let offset = head.len() - tail.len();
            let words: Vec<(usize, &str)> = tail
                .split_whitespace()
                .map(|w| (w.as_ptr() as usize - tail.as_ptr() as usize, w))
                .collect();
            let back = &words[words.len().saturating_sub(8)..];
            let first = clean(clause[0]);
            let same = back.iter().rfind(|(_, w)| clean(w) == first);
            let from = match same {
                Some((i, _)) => Some(*i),
                None if clause.len() <= 2 && back.len() > clause.len() => {
                    Some(back[back.len() - clause.len()].0)
                }
                None => None,
            };
            if let Some(from) = from {
                spot = Some(offset + from..head.len());
                size = clause.join(" ").len();
            }
        }
        let Some(spot) = spot else { continue };
        let (Some(new), Some(after)) = (rest.get(..size), rest.get(size..)) else {
            continue;
        };
        let mut middle = &head[spot.end..];
        if let (Some(a), Some(b)) = (
            middle.split_whitespace().next(),
            after.split_whitespace().next(),
        ) && clean(a) == clean(b)
        {
            middle = ""; // "five chairs, no, make that six chairs"
        }
        let before = &head[..spot.start];
        if let Some(k) = kind
            && k != Kind::Name
            && pieced(k, before, &head[spot.clone()], middle, new, after)
        {
            continue;
        }
        if !(makes || cue.starts_with("that should"))
            && !swapped(before, middle, after, kind == Some(Kind::Figure))
        {
            continue;
        }
        let mut after = after.to_string();
        if mark == "," && middle.is_empty() {
            // the comma only closed the remark
            let again = head[spot.end..].trim();
            let skip = [format!(" {again}"), String::new()]
                .into_iter()
                .find(|s| after.starts_with(s.as_str()) && after[s.len()..].starts_with(", "));
            if let Some(skip) = skip {
                after.remove(skip.len());
            }
        }
        let opens = spot.start == 0 || hits(&BREAK_AT_END, before);
        let new = if opens {
            upper_first(new)
        } else {
            new.to_string()
        };
        at = spot.start + new.len();
        text = format!("{before}{new}{middle}{after}");
    }
}

// ------------------------------------------------------------------ the whole thing

/// What was heard, as it should be written. `words` is the person's own list of
/// (what is heard, what to write).
pub fn written(text: &str, words: &[(String, String)]) -> String {
    let text = sub(&LEADING, text, |_| String::new());
    let mut text = sub(&LOOSE_MARK, &text, |m| format!("{} ", group(m, 1)))
        .trim_end_matches(' ')
        .to_string();
    text = sub(&FIRST_UM, &text, |m| {
        let first = m.get(0).is_some_and(|w| w.start() == 0);
        let next = group(m, 2);
        if first || !group(m, 1).is_empty() {
            format!("{}{}", group(m, 1), next.to_uppercase())
        } else {
            next.to_string()
        }
    });
    text = sub(&MORE_UM, &text, |m| {
        if group(m, 0).ends_with('.') { "." } else { "" }.to_string()
    });
    text = sub(&TWICE, &text, |m| group(m, 1).to_string());
    while let Ok(Some(m)) = TAKE_BACK.find(text.as_str()) {
        let rest = upper_first(&text[m.end()..]);
        let head = cut_last(text[..m.start()].trim_end());
        let gap = !head.is_empty() && !rest.is_empty() && !head.ends_with('\n');
        text = format!("{head}{}{rest}", if gap { " " } else { "" });
    }
    // "no, make it, make that Thursday": he looked for the word, and said it twice
    text = sub(&CUE_TWICE, &text, |m| {
        format!("{}{}", group(m, 1), group(m, 2))
    });
    text = corrected(&text);
    for (heard, right) in words {
        let heard = heard.trim();
        if heard.is_empty() {
            continue;
        }
        let pattern = format!(r"(?i)(?<!\w){}(?!\w)", fancy_regex::escape(heard));
        if let Ok(re) = Regex::new(&pattern) {
            text = sub(&re, &text, |_| right.clone());
        }
    }
    text = sub(&QUOTED, &text, |m| format!("\"{}\"", group(m, 1)));
    for re in [&*QUOTE_UNQUOTE, &*IN_QUOTES] {
        text = sub(re, &text, |m| {
            format!(" \"{}\"", group(m, 1).trim_matches([' ', ',']))
        });
    }
    text = sub(&AFTER, &text, |m| {
        format!("{} \"{}\"", group(m, 1), group(m, 2))
    });
    for re in [&*CAPS_ON, &*CAPS_ONE] {
        text = sub(re, &text, |m| group(m, 1).to_uppercase());
    }
    for (re, mark) in MARKS.iter() {
        text = sub(re, &text, |_| (*mark).to_string());
    }
    text = sub(&PARENS, &text, |m| format!(" ({})", group(m, 1)));
    text = lines(&text);
    if text.contains('\n') {
        text = sub(&LINE_CAPITAL, &text, |m| {
            format!("{}{}", group(m, 1), group(m, 2).to_uppercase())
        });
    }
    text = sub(&MARK_CAPITAL, &text, |m| {
        format!("{} {}", group(m, 1), group(m, 2).to_uppercase())
    });
    squeeze(&text)
}

/// A new line, a new paragraph or a point in a list. The comma that the listener puts
/// before the command stays only behind a greeting.
fn lines(text: &str) -> String {
    sub(&LINE, text, |m| {
        let before = &text[..m.get(0).map_or(0, |w| w.start())];
        let (comma, what) = (group(m, 1), group(m, 2).to_lowercase());
        let keep = comma == "." || (!comma.is_empty() && hits(&GREETS, before));
        let mark = if keep { comma } else { "" };
        let gap = if what.contains("paragraph") {
            "\n\n"
        } else if !what.contains("bullet") {
            "\n"
        } else if before.trim().is_empty() {
            "- "
        } else {
            "\n- "
        };
        format!("{mark}{gap}")
    })
}

/// One space where several stood, and none before a line break.
fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ' ' | '\t' if out.ends_with(' ') => {}
            '\t' => out.push(' '),
            '\n' => {
                out.truncate(out.trim_end_matches(' ').len());
                out.push('\n');
            }
            _ => out.push(c),
        }
    }
    out.trim_matches(' ').to_string()
}

// ------------------------------------------------------------------ checking a model

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The words, with "forty seven" as 47.
fn numbers(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<usize> = None; // the tens that a following digit belongs to
    for word in clean(text) {
        if let Some(n) = ONES.iter().position(|w| *w == word) {
            match open.take() {
                Some(tens) if (1..10).contains(&n) => {
                    if let Some(last) = out.last_mut() {
                        *last = (tens + n).to_string();
                    }
                }
                _ => out.push(n.to_string()),
            }
        } else if let Some(n) = TENS.iter().position(|w| *w == word) {
            open = Some((n + 2) * 10);
            out.push(((n + 2) * 10).to_string());
        } else {
            open = None;
            out.push(word);
        }
    }
    out
}

/// The same word, or another form of it: broke and broken, but not Anna and Annabel.
fn alike(x: &str, y: &str) -> bool {
    if x == y {
        return true;
    }
    let shared: usize = x
        .chars()
        .zip(y.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let ending = |t: &str| {
        matches!(
            t,
            "" | "e" | "s" | "es" | "d" | "ed" | "n" | "en" | "ing" | "y" | "ly" | "ies" | "ied"
        )
    };
    x[..shared].chars().count() > 3 && ending(&x[shared..]) && ending(&y[shared..])
}

/// May a model's tidy text stand for what was said? Every number, name, "not" and word that
/// carries something has to be in both, in the same order, with nothing new.
pub fn same_meaning(before: &str, after: &str) -> bool {
    fn parts(text: &str) -> Vec<String> {
        let mut t = text
            .replace("cannot", "can not")
            .replace("can't", "can not")
            .replace("won't", "will not");
        t = sub(&CONTRACTED_NOT, &t, |_| " not".into());
        // "don't have nothing" is one no, not two
        static DOUBLE: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
            [
                ("nothing", "anything"),
                ("nobody", "anybody"),
                ("no more", "anymore"),
            ]
            .into_iter()
            .map(|(wrong, right)| {
                let pattern = format!(r"(?i)(\bnot\b[^.,;!?\n]*)\b{wrong}\b");
                (rule(&pattern), right)
            })
            .collect()
        });
        for (re, right) in DOUBLE.iter() {
            t = sub(re, &t, |m| format!("{}{right}", group(m, 1)));
        }
        static WELL: LazyLock<Regex> = LazyLock::new(|| rule(r"\bwell\b"));
        t = sub(&WELL, &t, |_| "good".into());
        t = sub(&CONTRACTED, &t, |_| String::new());
        numbers(&t)
            .into_iter()
            .filter(|w| !LOOSE.contains(w.as_str()))
            .collect()
    }
    fn hard(words: &[String]) -> Vec<&String> {
        words
            .iter()
            .filter(|w| NOTS.contains(w.as_str()) || w.chars().any(|c| c.is_ascii_digit()))
            .collect()
    }
    let (a, b) = (parts(before), parts(after));
    if b.is_empty() || hard(&a) != hard(&b) || !a.iter().all(|x| b.iter().any(|y| alike(x, y))) {
        return false;
    }
    let mut at = 0;
    for y in &b {
        match a[at..].iter().position(|x| alike(x, y)) {
            Some(i) => at += i + 1,
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the listener writes it down -> as it should stand in the box. The table is
    /// TerpPilot's own (lab/dictate_test.py), so the port is held to the original.
    const WRITTEN: &[(&str, &str)] = &[
        (
            "Let's meet on Tuesday, no, make that Thursday, at the coffee place.",
            "Let's meet on Thursday at the coffee place.",
        ),
        (
            "Let's meet on Tuesday. No, make that Thursday.",
            "Let's meet on Thursday.",
        ),
        (
            "Let's meet Tuesday at 3, no, make that Thursday.",
            "Let's meet Thursday at 3.",
        ),
        (
            "Let's meet Tuesday at 3, no wait, make it Thursday at 4.",
            "Let's meet Thursday at 4.",
        ),
        (
            "We need five chairs, no, make that six chairs, and two tables.",
            "We need six chairs and two tables.",
        ),
        (
            "It costs $40, sorry, $45 per month.",
            "It costs $45 per month.",
        ),
        (
            "Come on June 5th, I mean June 6th, please.",
            "Come on June 6th please.",
        ),
        (
            "Send it to John, I mean Jane, by noon.",
            "Send it to Jane by noon.",
        ),
        ("Ask Tom, no, make that Jerry.", "Ask Jerry."),
        (
            "We fly to New York, no, make that Boston.",
            "We fly to Boston.",
        ),
        (
            "I want the red one, no, make that the blue one.",
            "I want the blue one.",
        ),
        (
            "I'll bring pizza, no, make that sushi.",
            "I'll bring sushi.",
        ),
        ("Tuesday, no, Thursday works.", "Thursday works."),
        // none of these is a correction
        ("Is it Monday? No, Tuesday.", "Is it Monday? No, Tuesday."),
        (
            "Of the ten hotels there were no five star ones.",
            "Of the ten hotels there were no five star ones.",
        ),
        ("Did Tom come? No, Anna did.", "Did Tom come? No, Anna did."),
        ("It is broken, I mean it.", "It is broken, I mean it."),
        (
            "We can actually make it work by Friday.",
            "We can actually make it work by Friday.",
        ),
        (
            "This is a test. No, make that a priority.",
            "This is a test. No, make that a priority.",
        ),
        (
            "I love it. Actually, it's Friday already.",
            "I love it. Actually, it's Friday already.",
        ),
        (
            "Please make that happen today.",
            "Please make that happen today.",
        ),
        (
            "On Monday I work, on Tuesday I rest, well, mostly.",
            "On Monday I work, on Tuesday I rest, well, mostly.",
        ),
        (
            "I can't on Monday, actually Tuesday works better.",
            "I can't on Monday, actually Tuesday works better.",
        ),
        (
            "It's not Monday, actually Tuesday.",
            "It's not Monday, actually Tuesday.",
        ),
        (
            "I like Monday, well, Tuesday is better.",
            "I like Monday, well, Tuesday is better.",
        ),
        (
            "Tuesday doesn't work, sorry, Wednesday does.",
            "Tuesday doesn't work, sorry, Wednesday does.",
        ),
        (
            "I finished chapter 3, well, two pages are missing.",
            "I finished chapter 3, well, two pages are missing.",
        ),
        (
            "We need five, I mean, five is plenty.",
            "We need five, I mean, five is plenty.",
        ),
        (
            "The colon, a part of the body, and the word comma.",
            "The colon, a part of the body, and the word comma.",
        ),
        // and these still are
        ("We need 5, no, 6 chairs.", "We need 6 chairs."),
        (
            "Let's meet Tuesday at 3, no, Thursday at 4.",
            "Let's meet Thursday at 4.",
        ),
        (
            "Call me Monday, sorry, Tuesday morning.",
            "Call me Tuesday morning.",
        ),
        // taken back
        (
            "I love this idea. I hate this idea. Scratch that. Let's build it.",
            "I love this idea. Let's build it.",
        ),
        ("I love this, scratch that, I like this.", "I like this."),
        (
            "I need to scratch that itch.",
            "I need to scratch that itch.",
        ),
        // lines, marks
        (
            "Dear Anna, new line, the package is here. New paragraph. Best regards",
            "Dear Anna,\nthe package is here.\n\nBest regards",
        ),
        ("Buy milk, new line, buy eggs.", "Buy milk\nbuy eggs."),
        (
            "We have a new line of products for the spring.",
            "We have a new line of products for the spring.",
        ),
        ("Our new line is great.", "Our new line is great."),
        (
            "To do: bullet point milk, bullet point eggs.",
            "To do:\n- Milk\n- Eggs.",
        ),
        (
            "Can you send me the file question mark?",
            "Can you send me the file?",
        ),
        (
            "That is a question mark over the plan.",
            "That is a question mark over the plan.",
        ),
        (
            "Great work exclamation point See you.",
            "Great work! See you.",
        ),
        ("Milk comma eggs comma and bread.", "Milk, eggs, and bread."),
        ("I love it. Period.", "I love it."),
        ("It was the trial period.", "It was the trial period."),
        // capitals and quotes
        (
            "This is all caps urgent, please call me.",
            "This is URGENT, please call me.",
        ),
        (
            "He wrote it in all caps and left.",
            "He wrote it in all caps and left.",
        ),
        (
            "All caps on do not touch all caps off, thanks.",
            "DO NOT TOUCH, thanks.",
        ),
        (
            "He called it, quote, a small problem, unquote, and left.",
            "He called it \"a small problem\" and left.",
        ),
        ("She is a quote unquote expert.", "She is a \"expert\"."),
        (
            "The so-called, in quotes, expert.",
            "The so-called \"expert\".",
        ),
        (
            "Write the word hello in quotes.",
            "Write the word \"hello\".",
        ),
        (
            "Put it in quotes and send it.",
            "Put it in quotes and send it.",
        ),
        ("I got a quote for the roof.", "I got a quote for the roof."),
        // fillers
        (
            "Um, so I was, uh, thinking that we could, um, start on Friday.",
            "So I was thinking that we could start on Friday.",
        ),
        ("The the plan and I I agree.", "The plan and I agree."),
        (
            "I had had enough of that that day.",
            "I had had enough of that that day.",
        ),
        ("He plays the drum, um.", "He plays the drum."),
        ("The album is out.", "The album is out."),
        // a number is put right only when it is clear which part of it is meant
        (
            "On 5/12/2027, no, 5/13/2027.",
            "On 5/12/2027, no, 5/13/2027.",
        ),
        (
            "My number is 555-1234, no, 555-1235.",
            "My number is 555-1234, no, 555-1235.",
        ),
        (
            "The shop is open from 9 to 5, no, 9 to 6.",
            "The shop is open from 9 to 5, no, 9 to 6.",
        ),
        ("At nine thirty, no, ten.", "At nine thirty, no, ten."),
        (
            "It costs $5 to $10, no, $6 to $10.",
            "It costs $5 to $10, no, $6 to $10.",
        ),
        (
            "Open Monday to Friday, no, Monday to Saturday.",
            "Open Monday to Friday, no, Monday to Saturday.",
        ),
        (
            "Take version 2.1.3, no, 2.1.4.",
            "Take version 2.1.3, no, 2.1.4.",
        ),
        ("Add 1/2 cup, no, 1 cup.", "Add 1/2 cup, no, 1 cup."),
        ("On 5/9, no, make that 10.", "On 5/10."),
        ("Come on 12/9, no, 10.", "Come on 12/10."),
        ("Until 5/12, no, 9.", "Until 5/9."),
        ("On 5/12/2026, no, 2027.", "On 5/12/2027."),
        ("Open from 9 to 5, no, 6.", "Open from 9 to 6."),
        ("Read pages 10, no, 10-20.", "Read pages 10-20."),
        ("On May 3 5 pm, no, 6 pm.", "On May 3 6 pm."),
    ];

    const PROSE: &str = "Thanks for the call yesterday. I went over the numbers again and I \
        think we should wait until the end of the month before we sign anything. The planner \
        said the carton boxes are too small, so somebody has to measure them, no matter how \
        long it takes. My sister is coming on Sunday and we will make it a long weekend. If you \
        want, I can change it to two rooms. That's all right for me, either way. No worries if \
        not, I mean, we have time. The new line at the airport was very long. We were told to \
        make that turn at the bridge, and in quotes from the paper they said the same. The \
        period after the war was hard. She is not only right, but also kind.";

    #[test]
    fn heard_becomes_written() {
        let wrong: Vec<String> = WRITTEN
            .iter()
            .filter_map(|(heard, want)| {
                let got = written(heard, &[]);
                (got != *want).then(|| format!("{heard}\n   got  {got:?}\n   want {want:?}"))
            })
            .collect();
        assert!(
            wrong.is_empty(),
            "{} wrong:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    #[test]
    fn reading_it_twice_changes_nothing_more() {
        for (_, want) in WRITTEN {
            assert_eq!(written(want, &[]), *want);
        }
    }

    #[test]
    fn plain_talk_stays_exactly_as_it_was() {
        assert_eq!(written(PROSE, &[]), PROSE);
    }

    #[test]
    fn what_the_owner_said_on_his_laptop() {
        assert_eq!(
            written("um hello there this is a test", &[]),
            "Hello there this is a test"
        );
        assert_eq!(
            written("Hello. This is a test.", &[]),
            "Hello. This is a test."
        );
    }

    #[test]
    fn a_stutter_inside_a_correction_is_still_a_correction() {
        for heard in [
            "Let's meet on Tuesday. No, make it, make that Thursday.", // his own words, 24 Dec
            "Let's meet on Tuesday, no, make that, make that Thursday.",
            "Let's meet on Tuesday, no, no, make it Thursday.",
        ] {
            assert_eq!(written(heard, &[]), "Let's meet on Thursday.", "{heard}");
        }
        // and without a "no" before it, it is none
        let plain = "Make it, make it now.";
        assert_eq!(written(plain, &[]), plain);
    }

    #[test]
    fn only_a_filler_leaves_nothing() {
        assert_eq!(written("Um.", &[]), "");
        assert_eq!(written("", &[]), "");
    }

    #[test]
    fn letters_beyond_ascii_do_not_break_it() {
        for text in [
            "Café on Tuesday — no, make that Thursday.",
            "Größe 5, no, 6 bitte.",
            "日本語のテスト。",
            "It costs £40, sorry, £45 per month.",
            "Naïve “quotes”, no, make that ‘ones’.",
        ] {
            let _ = written(text, &[]);
        }
        assert_eq!(
            written("It costs £40, sorry, £45 per month.", &[]),
            "It costs £45 per month."
        );
    }

    #[test]
    fn own_words_are_written_the_way_the_person_wants() {
        let words = vec![
            ("cloud code".to_string(), "Claude Code".to_string()),
            ("ken say".to_string(), "Kensei".to_string()),
        ];
        assert_eq!(
            written("Ask Ken say to open cloud code.", &words),
            "Ask Kensei to open Claude Code."
        );
        assert_eq!(
            written("The cloud codebase is big.", &words),
            "The cloud codebase is big."
        );
    }

    #[test]
    fn a_model_may_mend_but_not_change_the_meaning() {
        let said = "so i think we should not pay the 40 dollars because the lamp is broken";
        for (one, two, ok) in [
            (
                "so i think we we should not pay the 40 dollars because the lamp is broke",
                "I think we should not pay the 40 dollars because the lamp is broken.",
                true,
            ),
            (
                said,
                "I think we should pay the 40 dollars because the lamp is broken.",
                false,
            ),
            (
                said,
                "I think we should not pay the 45 dollars because the lamp is broken.",
                false,
            ),
            (
                said,
                "I think we should not pay the 40 dollars because the lamp is broken. Please refund me.",
                false,
            ),
            (said, "I think we should not pay the 40 dollars.", false),
            (said, "", false),
            (said, "Sure! Here is the text.", false),
            ("Tom owes Anna 5 dollars", "Anna owes Tom 5 dollars.", false),
            ("he said she is coming", "She said he is coming.", false),
            ("call Anna today", "Call Annabel today.", false),
            ("we meet next month", "We meet next Monday.", false),
            (
                "i'm not sure he don't want it",
                "I am not sure he doesn't want it.",
                true,
            ),
            (
                "Can you send me the file, I need it before 3 because the meeting start at 3 and I don't have nothing to show",
                "Can you send me the file? I need it before 3 because the meeting starts at 3 and I don't have anything to show.",
                true,
            ),
            (
                "the lamp is here. it work good.",
                "The lamp is here. It works well.",
                true,
            ),
            ("I have nothing for Tom", "I have anything for Tom.", false),
            ("I can't not use it", "I can't use it.", false),
            (
                "the lamp work but it need a new bulb",
                "The lamp works, but it needs a new bulb.",
                true,
            ),
        ] {
            assert_eq!(same_meaning(one, two), ok, "{one:?} -> {two:?}");
        }
    }

    #[test]
    fn it_is_quick_enough_to_be_free() {
        let long = PROSE.repeat(8); // about four minutes of talking
        let _ = written(&long, &[]); // the rules are built on first use
        let start = std::time::Instant::now();
        let _ = written(&long, &[]);
        assert!(start.elapsed().as_millis() < 1500, "{:?}", start.elapsed());
    }
}
