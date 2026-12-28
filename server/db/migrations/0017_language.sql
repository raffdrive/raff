-- For emails: the language in which somebody used Raff last, such as "ar".
alter table people add column language text not null default 'en';
