//! What the mails of Raff say.

use std::fmt::Write;

use raff_db::news::{NewsKind, ToMail};

pub struct Letter {
    pub title: String,
    lines: Vec<String>,
    /// The words on the button, and where it leads.
    button: (&'static str, String),
    /// Why they get it.
    end: &'static str,
}

/// So many names are in one mail.
const MOST: usize = 20;
const CHOOSE: &str = "You can choose in the settings of Raff which emails you get.";

impl Letter {
    pub fn text(&self) -> String {
        let Self { title, lines, button: (words, link), end } = self;
        format!("{title}\n\n{}\n\n{words}:\n{link}\n\n--\n{end}\n", lines.join("\n"))
    }

    /// The simplest that looks right in every mail program, also in the dark.
    pub fn html(&self) -> String {
        let Self { title, lines, button: (words, link), end } = self;
        let mut all = String::new();
        for line in lines {
            let _ = write!(all, "<p style=\"margin:0 0 12px\">{}</p>", safe(line));
        }
        let (title, link) = (safe(title), safe(link));
        format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
             <meta name=\"color-scheme\" content=\"light dark\">\
             <body style=\"margin:0;padding:24px;font:16px/1.5 system-ui,sans-serif\">\
             <div style=\"max-width:520px;margin:0 auto\">\
             <h1 style=\"margin:0 0 16px;font-size:20px;line-height:1.3\">{title}</h1>{all}\
             <p style=\"margin:24px 0\"><a href=\"{link}\" style=\"display:inline-block;\
             padding:12px 20px;border-radius:10px;background:#1c3f94;color:#ffffff;\
             text-decoration:none;font-weight:600\">{words}</a></p>\
             <p style=\"margin:0;font-size:13px;opacity:.7\">{end}</p></div></body></html>"
        )
    }
}

/// A name can have anything in it.
fn safe(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// To see whether the mail server works.
pub fn test(address: &str) -> Letter {
    Letter {
        title: "Emails from Raff work".into(),
        lines: vec![
            "From now on Raff sends invitations and notifications from this address.".into(),
        ],
        button: ("Open Raff", address.into()),
        end: "An admin of Raff asked for this email.",
    }
}

/// `by` invites somebody, or helps them to get in again.
pub fn invitation(by: &str, link: &str) -> Letter {
    Letter {
        title: format!("{by} invites you to Raff"),
        lines: vec![
            "Raff is the place for your files. With this link you choose how you log in.".into(),
            "It works once, and for a week.".into(),
        ],
        button: ("Open the invitation", link.into()),
        end: "If you do not know what this is about, you can ignore this email.",
    }
}

/// Somebody who can log in already gets a new way in. That ends all the old ones.
pub fn new_link(by: &str, link: &str) -> Letter {
    Letter {
        title: "A new link to log in to Raff".into(),
        lines: vec![
            format!("{by} made it for you. With this link you choose how you log in."),
            "After that your old password, passkeys and devices do not work any more.".into(),
            "It works once, and for a week.".into(),
        ],
        button: ("Open the link", link.into()),
        end: "If you did not ask for it, you can ignore this email. Nothing changes then.",
    }
}

/// These belong together: one kind, and from the same person.
pub fn news(address: &str, first: &ToMail, others: &[ToMail]) -> Letter {
    let name = first.name.as_deref().unwrap_or("a file");
    let all = format!("{address}/notifications");
    let server = format!("{address}/admin/server");
    let (title, lines, words, link) = match first.kind {
        NewsKind::Shared => {
            let by = first.by.as_deref().unwrap_or("Somebody");
            let link = match first.item {
                Some(id) if others.is_empty() && first.is_folder => {
                    format!("{address}/folder/{id}")
                }
                Some(id) if others.is_empty() => format!("{address}/shared?open={id}"),
                _ => format!("{address}/shared"),
            };
            let title = match others.len() {
                0 => format!("{by} shared “{name}” with you"),
                more => format!("{by} shared {} files and folders with you", more + 1),
            };
            let names = || [first].into_iter().chain(others).filter_map(|it| it.name.clone());
            let mut lines: Vec<_> = names().take(MOST).collect();
            match others.len() {
                0 => lines.clear(), // it is in the title
                more if more >= MOST => lines.push(format!("and {} more", more + 1 - MOST)),
                _ => {}
            }
            (title, lines, "Open", link)
        }
        NewsKind::NewDevice => {
            let place = first.ip.as_ref().map(|ip| format!("The login came from {ip}."));
            let help = "If this was not you, log that device out and change your password.";
            let lines = place.into_iter().chain([help.into()]).collect();
            (
                format!("New login: {name}"),
                lines,
                "Show my devices",
                format!("{address}/settings#devices"),
            )
        }
        NewsKind::Virus => {
            let title = match others.len() {
                0 => format!("“{name}” has a virus"),
                more => format!("{} files have a virus", more + 1),
            };
            (title, vec!["Nobody can open it any more, and it can be deleted.".into()], "Show", all)
        }
        NewsKind::DiskLow => (
            "The disk of the server is nearly full".into(),
            vec!["Empty the bin, or give the server a bigger disk.".into()],
            "Open Raff",
            server,
        ),
        NewsKind::DiskFull => (
            "The disk of the server is full".into(),
            vec!["Nobody can upload anything until there is room again.".into()],
            "Open Raff",
            server,
        ),
        NewsKind::Damaged => (
            match first.count {
                Some(count) if count > 1 => format!("{count} more files on the server are damaged"),
                _ => "One more file on the server is damaged".into(),
            },
            vec![
                "The disk may be breaking. Copy the folder of Raff back from the last backup."
                    .into(),
            ],
            "Open Raff",
            server,
        ),
        NewsKind::ScannerGone => (
            "The virus scanner does not answer".into(),
            vec!["New files can only be opened by whoever uploaded them until it is back.".into()],
            "Open Raff",
            server,
        ),
    };
    Letter { title, lines, button: (words, link), end: CHOOSE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_a_name() {
        let letter = invitation("<b onclick=\"x\">Ida</b> & Leo", "https://a.example/invited#key");
        assert!(letter.html().contains("&lt;b onclick=&quot;x&quot;&gt;Ida&lt;/b&gt; &amp; Leo"));
        assert!(letter.text().contains("Open the invitation:\nhttps://a.example/invited#key"));
    }
}
