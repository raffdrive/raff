-- Emails about viruses are a choice of their own. Whoever wanted none about the server got none about
-- viruses either, and that stays.
update people set quiet = quiet || '{viruses}' where 'server' = any(quiet);

-- When did they get the last one about viruses?
create index news_virus_mailed on news (person_id, mailed_at) where kind = 'virus' and mailed_at is not null;
