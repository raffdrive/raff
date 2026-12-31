//! What the mails of Raff say.

use std::fmt::Write;

use raff_db::news::{NewsKind, ToMail};

use crate::languages::Language;

pub struct Letter {
    pub title: String,
    lines: Vec<String>,
    /// The words on the button, and where it leads.
    button: Option<(String, String)>,
    /// Why they get it.
    end: Option<String>,
    /// Where they choose that they get no more of these.
    choose: Option<String>,
    language: Language,
}

/// So many names are in one mail.
const MOST: usize = 20;

impl Letter {
    pub fn text(&self) -> String {
        let mut all = format!("{}\n", self.title);
        if !self.lines.is_empty() {
            let _ = write!(all, "\n{}\n", self.lines.join("\n"));
        }
        if let Some((words, link)) = &self.button {
            let _ = write!(all, "\n{words}:\n{link}\n");
        }
        if let Some(end) = &self.end {
            let choose = self.choose.as_deref().unwrap_or_default();
            let _ = write!(all, "\n--\n{end}\n{choose}\n");
        }
        all
    }

    /// The simplest that looks right in every mail program, also in the dark.
    pub fn html(&self) -> String {
        let mut all = String::new();
        for line in &self.lines {
            let _ = write!(all, "<p style=\"margin:0 0 12px\">{}</p>", safe(line));
        }
        if let Some((words, link)) = &self.button {
            let _ = write!(
                all,
                "<p style=\"margin:24px 0\"><a href=\"{}\" style=\"display:inline-block;\
                 padding:12px 20px;border-radius:10px;background:#1c3f94;color:#ffffff;\
                 text-decoration:none;font-weight:600\">{words}</a></p>",
                safe(link)
            );
        }
        if let Some(end) = &self.end {
            let end = match &self.choose {
                Some(link) => {
                    format!("<a href=\"{}\" style=\"color:inherit\">{end}</a>", safe(link))
                }
                None => end.clone(),
            };
            let _ = write!(all, "<p style=\"margin:0;font-size:13px;opacity:.7\">{end}</p>");
        }
        let title = safe(&self.title);
        let (language, direction) = (self.language.name(), self.language.direction());
        format!(
            "<!doctype html><html lang=\"{language}\" dir=\"{direction}\"><meta charset=\"utf-8\">\
             <meta name=\"color-scheme\" content=\"light dark\">\
             <body style=\"margin:0;padding:24px;font:16px/1.5 system-ui,sans-serif\">\
             <div style=\"max-width:520px;margin:0 auto\">\
             <h1 style=\"margin:0 0 16px;font-size:20px;line-height:1.3\">{title}</h1>{all}\
             </div></body></html>"
        )
    }
}

/// A name can have anything in it.
fn safe(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// To see whether the mail server works.
pub fn test(language: Language) -> Letter {
    let title = language.say("Email works", &[]);
    Letter { title, lines: vec![], button: None, end: None, choose: None, language }
}

/// `by` invites somebody, or helps them to get in again.
pub fn invitation(language: Language, by: &str, link: &str) -> Letter {
    let say = |text| language.say(text, &[("by", by)]);
    Letter {
        title: say("{by} invites you to Raff"),
        lines: vec![
            say("Raff is the place for your files. With this link you choose how you log in."),
            say("It works once, and for a week."),
        ],
        button: Some((say("Open the invitation"), link.into())),
        end: Some(say("If you do not know what this is about, you can ignore this email.")),
        choose: None,
        language,
    }
}

/// Somebody who can log in already gets a new way in. That ends all the old ones.
pub fn new_link(language: Language, by: &str, link: &str) -> Letter {
    let say = |text| language.say(text, &[("by", by)]);
    Letter {
        title: say("A new link to log in to Raff"),
        lines: vec![
            say("{by} made it for you. With this link you choose how you log in."),
            say("After that your old password, passkeys and devices do not work any more."),
            say("It works once, and for a week."),
        ],
        button: Some((say("Open the link"), link.into())),
        end: Some(say(
            "If you did not ask for it, you can ignore this email. Nothing changes then.",
        )),
        choose: None,
        language,
    }
}

/// These belong together: one kind, and from the same person.
pub fn news(address: &str, first: &ToMail, others: &[ToMail]) -> Letter {
    let language = Language::named(&first.language).unwrap_or(Language::ENGLISH);
    let word = |text| language.say(text, &[]);
    let name = first.name.clone().unwrap_or_else(|| word("a file"));
    let by = first.by.clone().unwrap_or_else(|| word("Somebody"));
    let ip = first.ip.clone().unwrap_or_default();
    let count = match first.kind {
        NewsKind::Damaged => first.count.unwrap_or(1).to_string(),
        _ => (others.len() + 1).to_string(),
    };
    let more = (others.len() + 1).saturating_sub(MOST);
    let places = [("name", &*name), ("by", &by), ("ip", &ip), ("count", &count)];
    let say = |text| language.say(text, &places);
    let is_one = count == "1";
    let server = || format!("{address}/admin/server");
    let (title, lines, words, link) = match first.kind {
        NewsKind::Shared if is_one => {
            let link = match first.item {
                Some(id) if first.is_folder => format!("{address}/folder/{id}"),
                Some(id) => format!("{address}/shared?open={id}"),
                None => format!("{address}/shared"),
            };
            (say("{by} shared “{name}” with you"), vec![], "Open", link)
        }
        NewsKind::Shared => {
            let names = [first].into_iter().chain(others).filter_map(|it| it.name.clone());
            let mut lines: Vec<_> = names.take(MOST).collect();
            if more > 0 {
                lines.push(language.say("and {count} more", &[("count", &more.to_string())]));
            }
            let title = say("{by} shared {count} files and folders with you");
            (title, lines, "Open", format!("{address}/shared"))
        }
        NewsKind::NewDevice => {
            let place = first.ip.is_some().then(|| say("The login came from {ip}."));
            let help = say("If this was not you, log that device out and change your password.");
            let lines = place.into_iter().chain([help]).collect();
            let devices = format!("{address}/settings#devices");
            (say("New login: {name}"), lines, "Show my devices", devices)
        }
        NewsKind::Virus => {
            let title =
                say(if is_one { "“{name}” has a virus" } else { "{count} files have a virus" });
            let line = say("Nobody can open it any more, and it can be deleted.");
            (title, vec![line], "Show", format!("{address}/notifications"))
        }
        NewsKind::DiskLow => (
            say("The disk of the server is nearly full"),
            vec![say("Empty the bin, or give the server a bigger disk.")],
            "Open Raff",
            server(),
        ),
        NewsKind::DiskFull => (
            say("The disk of the server is full"),
            vec![say("Nobody can upload anything until there is room again.")],
            "Open Raff",
            server(),
        ),
        NewsKind::Damaged => (
            say(if is_one {
                "One more file on the server is damaged"
            } else {
                "{count} more files on the server are damaged"
            }),
            vec![say(
                "The disk may be breaking. Copy the folder of Raff back from the last backup.",
            )],
            "Open Raff",
            server(),
        ),
        NewsKind::ScannerGone => (
            say("The virus scanner does not answer"),
            vec![say("New files can only be opened by whoever uploaded them until it is back.")],
            "Open Raff",
            server(),
        ),
    };
    let end = Some(word("You can choose in the settings of Raff which emails you get."));
    let choose = Some(format!("{address}/settings#notifications"));
    Letter { title, lines, button: Some((word(words), link)), end, choose, language }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_a_name() {
        let letter = invitation(
            Language::ENGLISH,
            "<b onclick=\"x\">Ida</b> & Leo",
            "https://a.example/invited#key",
        );
        assert!(letter.html().contains("&lt;b onclick=&quot;x&quot;&gt;Ida&lt;/b&gt; &amp; Leo"));
        assert!(letter.text().contains("Open the invitation:\nhttps://a.example/invited#key"));
        // Everybody reads it in their own language, and from the right side.
        let arabic = invitation(Language::named("ar").unwrap(), "Ida", "https://a.example");
        assert!(arabic.html().contains("<html lang=\"ar\" dir=\"rtl\">"));
        assert!(arabic.title.contains("Ida") && !arabic.title.contains("invites"));
    }

    #[test]
    fn a_test_says_one_thing() {
        assert_eq!(test(Language::ENGLISH).text(), "Email works\n");
        assert!(!test(Language::ENGLISH).html().contains("<a "));
    }
}
