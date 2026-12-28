-- News by mail, for whoever is not at the website.

alter table news add column mailed_at timestamptz;
create index news_unmailed on news (at) where mailed_at is null and seen_at is null;

-- Their address did not take a mail, so the next one waits.
alter table people add column mail_after timestamptz not null default '-infinity';

alter table people add column quiet text[] not null default '{}'; -- no mails about these. See Topic in news.rs
