//! What Raff says to people, in their language. There is one file per language in `languages/`, with
//! the English sentence and what it is there. The website and the app have their own words. From here
//! come errors and emails.

use std::collections::HashMap;
use std::iter::once;
use std::sync::LazyLock;

use axkit::axum::body::{HttpBody, to_bytes};
use axkit::axum::extract::Request;
use axkit::axum::http::{HeaderMap, header};
use axkit::axum::middleware::Next;
use axkit::axum::response::Response;
use axum_extra::extract::cookie::CookieJar;
use serde::{Serialize, Serializer};
use serde_json::Value;

#[derive(rust_embed::Embed)]
#[folder = "languages"]
struct Files;

/// The English sentence, and what it is in this language.
type Words = HashMap<String, String>;

static ALL: LazyLock<HashMap<String, Words>> = LazyLock::new(|| {
    let read = |file: &str| serde_json::from_slice(&Files::get(file)?.data).ok();
    let named = |file: &str| Some((file.strip_suffix(".json")?.to_owned(), read(file)?));
    Files::iter().filter_map(|file| named(&file)).collect()
});

tokio::task_local! {
    /// The one of whoever is asking right now.
    static ASKED_IN: Language;
}

/// A sentence with a reason with the name of a server in it. Nothing goes deeper.
const DEEPEST: usize = 3;

/// Errors are small. Everything else goes through as it is.
const LONGEST: u64 = 64 * 1024;

/// One that Raff speaks. What a language does not have is said in English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language(&'static str);

impl Language {
    pub const ENGLISH: Self = Self("en");

    pub fn named(name: &str) -> Option<Self> {
        ALL.get_key_value(name).map(|(name, _)| Self(name))
    }

    /// The one chosen on the website, or else the first that the browser or app wants and Raff has:
    /// "de-AT,de;q=0.9,en;q=0.8" is German.
    pub fn of(headers: &HeaderMap) -> Self {
        let cookies = CookieJar::from_headers(headers);
        if let Some(chosen) = cookies.get("language").and_then(|it| Self::named(it.value())) {
            return chosen;
        }
        let wanted = headers.get(header::ACCEPT_LANGUAGE).and_then(|value| value.to_str().ok());
        let mut names = wanted.unwrap_or_default().split(',');
        names
            .find_map(|one| Self::named(one.split([';', '-']).next()?.trim()))
            .unwrap_or(Self::ENGLISH)
    }

    /// Whoever is asking right now.
    pub fn asked() -> Self {
        ASKED_IN.try_with(|language| *language).unwrap_or(Self::ENGLISH)
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    /// For a page: does it begin on the right?
    pub fn direction(self) -> &'static str {
        if matches!(self.0, "ar" | "fa" | "he" | "ur") { "rtl" } else { "ltr" }
    }

    /// `say("New login: {name}", &[("name", "Phone")])`
    pub fn say(self, english: &str, places: &[(&str, &str)]) -> String {
        let text = ALL.get(self.0).and_then(|words| words.get(english));
        fill(text.map_or(english, String::as_str), places)
    }

    /// The same for a sentence that is whole already. Nothing if nobody wrote it down.
    fn translate(self, whole: &str) -> Option<String> {
        self.look_up(whole, DEEPEST)
    }

    fn look_up(self, whole: &str, deep: usize) -> Option<String> {
        let words = ALL.get(self.0).filter(|_| deep > 0)?;
        if let Some(text) = words.get(whole) {
            return Some(text.clone());
        }
        // If two fit, the longer one says more about it.
        // "{month} {year}" is no sentence, and any two words would fit.
        let sentences = words.iter().filter(|(english, _)| own_letters(english) > 4);
        let fits = sentences.filter_map(|(english, text)| {
            places_in(english, whole).map(|places| (english.len(), text, places))
        });
        let (_, text, places) = fits.max_by_key(|(length, ..)| *length)?;
        // One sentence can end with another one, such as the reason.
        let own = |(name, value): (_, &str)| {
            (name, self.look_up(value, deep - 1).unwrap_or_else(|| value.to_owned()))
        };
        let places: Vec<_> = places.into_iter().map(own).collect();
        let places: Vec<_> = places.iter().map(|(name, value)| (*name, &**value)).collect();
        Some(fill(text, &places))
    }
}

/// The beginning of a sentence, then every place in it with what follows: "a {b} c" is "a ", and "b"
/// with " c".
fn pieces(text: &str) -> (&str, impl Iterator<Item = (&str, &str)>) {
    let mut parts = text.split('{');
    let first = parts.next().unwrap_or_default();
    (first, parts.filter_map(|part| part.split_once('}')))
}

/// How many letters it has outside of its places.
fn own_letters(text: &str) -> usize {
    let (first, rest) = pieces(text);
    let parts = once(first).chain(rest.map(|(_, after)| after));
    parts.flat_map(str::chars).filter(|sign| sign.is_alphabetic()).count()
}

/// In one go, because a name can have such a place in it too.
fn fill(text: &str, places: &[(&str, &str)]) -> String {
    let (first, rest) = pieces(text);
    let mut all = first.to_owned();
    for (name, after) in rest {
        all += places.iter().find(|(known, _)| *known == name).map_or("", |(_, value)| value);
        all += after;
    }
    all
}

/// What stands in the places, if `whole` is this sentence.
fn places_in<'a>(english: &'a str, whole: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let (first, rest) = pieces(english);
    let mut left = whole.strip_prefix(first)?;
    let mut found = Vec::new();
    let mut rest = rest.peekable();
    while let Some((name, after)) = rest.next() {
        let (value, end) = match rest.peek() {
            Some(_) => left.split_once(after)?,
            // The last one takes all there is. An address can have the same point in it.
            None => (left.strip_suffix(after)?, ""),
        };
        found.push((name, value));
        left = end;
    }
    (!found.is_empty()).then_some(found)
}

/// Every error leaves Raff in the language of whoever asked. The code everywhere else only knows
/// English.
pub async fn speak(request: Request, next: Next) -> Response {
    let language = Language::of(request.headers());
    let answer = ASKED_IN.scope(language, next.run(request)).await;
    let is_error = answer.status().is_client_error() || answer.status().is_server_error();
    let is_json =
        answer.headers().get(header::CONTENT_TYPE).is_some_and(|it| it == "application/json");
    let is_small = answer.body().size_hint().upper().is_some_and(|bytes| bytes <= LONGEST);
    if language == Language::ENGLISH || !is_error || !is_json || !is_small {
        return answer;
    }
    let (mut parts, body) = answer.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap_or_default();
    let Some(text) = said_in(language, &bytes) else {
        return Response::from_parts(parts, bytes.into());
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, text.into())
}

/// For work that goes on by itself after the answer has begun.
pub fn kept_for<W: Future>(work: W) -> impl Future<Output = W::Output> {
    ASKED_IN.scope(Language::asked(), work)
}

/// For a sentence in an answer that is no error, such as why a mail was not sent:
/// `#[serde(serialize_with = "crate::languages::said")]`
pub fn said<S: Serializer, T: Clone + Into<Option<String>>>(
    sentence: &T,
    to: S,
) -> Result<S::Ok, S::Error> {
    sentence.clone().into().map(translated).serialize(to)
}

/// In the language of whoever is asking right now.
pub fn translated(sentence: String) -> String {
    Language::asked().translate(&sentence).unwrap_or(sentence)
}

fn said_in(language: Language, error: &[u8]) -> Option<String> {
    let mut error: Value = serde_json::from_slice(error).ok()?;
    let message = error.get_mut("message")?;
    *message = language.translate(message.as_str()?)?.into();
    Some(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_found_with_what_stands_in_it() {
        let sentence = "Nobody answers at {host}, port {port}.";
        let found = places_in(sentence, "Nobody answers at mail.example.com, port 25.");
        assert_eq!(found.unwrap(), [("host", "mail.example.com"), ("port", "25")]);
        assert_eq!(places_in(sentence, "Nobody answers at all."), None);
        assert_eq!(places_in("A {b}", "A long end"), Some(vec![("b", "long end")]));
        let sentence = "There is no server called {host}.";
        let found = places_in(sentence, "There is no server called mail.example.com.");
        assert_eq!(found, Some(vec![("host", "mail.example.com")]));
        // A name is only a name.
        assert_eq!(fill("{by} and {name}", &[("by", "{name}"), ("name", "Ida")]), "{name} and Ida");
    }

    #[test]
    fn everybody_gets_the_first_language_that_raff_has() {
        for (wanted, language) in [
            ("ar", "ar"),
            ("de-AT,de;q=0.9,en;q=0.8", "de"),
            ("xx, fr;q=0.5", "fr"),
            ("xx", "en"),
            ("", "en"),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::ACCEPT_LANGUAGE, wanted.parse().unwrap());
            assert_eq!(Language::of(&headers).name(), language, "{wanted}");
        }
        assert_eq!(Language::of(&HeaderMap::new()), Language::ENGLISH);
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT_LANGUAGE, "de".parse().unwrap());
        headers.insert(header::COOKIE, "a=b; language=tr".parse().unwrap());
        assert_eq!(Language::of(&headers).name(), "tr");
    }

    #[test]
    fn also_the_reason_at_the_end_is_translated() {
        let german = Language::named("de").unwrap();
        let whole = "The mail could not be sent. There is no server called x.example.";
        let said = german.translate(whole).unwrap();
        assert!(!said.contains("There is") && said.contains("x.example"), "{said}");
        assert_eq!(german.translate("Nobody wrote this down."), None);
        // Nobody can keep the server busy with a sentence in a sentence in a sentence.
        let many = "The mail could not be sent. ".repeat(1000);
        assert!(german.translate(&many).unwrap().contains("The mail could not"));
    }

    #[tokio::test]
    async fn a_sentence_in_a_good_answer_is_translated_too() {
        #[derive(Serialize)]
        struct Answer {
            #[serde(serialize_with = "said")]
            why: String,
            #[serde(serialize_with = "said")]
            trouble: Option<String>,
        }
        let answer = Answer { why: "It is damaged.".into(), trouble: None };
        let german = Language::named("de").unwrap();
        let said = ASKED_IN.scope(german, async { serde_json::to_value(&answer).unwrap() }).await;
        assert_eq!(said["why"], german.say("It is damaged.", &[]));
        assert_ne!(said["why"], "It is damaged.");
        assert_eq!(said["trouble"], Value::Null);
        assert_eq!(serde_json::to_value(&answer).unwrap()["why"], "It is damaged.");
    }
}
