-- Every file says what it is, so the search can ask for all pictures or all tables. Its name decides,
-- unless its bytes say something else. The website and the app decide in the same way.

-- Not in plain SQL: Postgres would plan that anew for every file, and uploads would take twice as long.
create function what_is(kind text, name text, seen text) returns text
language plpgsql immutable parallel safe as $$
declare
  ending text := lower(substring(name from '.\.([^.]{1,9})$'));
  by_name text := case
    when ending = 'pdf' then 'pdf'
    when ending = any('{doc,docx,docm,odt,rtf,pages,ppt,pptx,pptm,odp,key,epub}') then 'doc'
    when ending = any('{xls,xlsx,xlsm,xlsb,ods,csv,tsv,numbers}') then 'sheet'
    when ending = any('{jpg,jpeg,png,gif,webp,avif,svg,bmp,ico,heic,heif,tif,tiff,raw,dng,cr2,nef,arw,psd}')
      then 'picture'
    when ending = any('{mp4,m4v,mov,webm,mkv,avi,divx,wmv,mpg,mpeg,vob,m2ts,mts,3gp,3g2,flv,f4v,mxf,ogv}')
      then 'video'
    when ending = any('{mp3,m4a,aac,wav,flac,ogg,opus,oga,wma,mka,ac3,dts,amr,aif,aiff,caf,ape,wv}')
      then 'sound'
    when ending = any('{txt,md,markdown,log,json,xml,yml,yaml,toml,ini,conf,env,sh,bat,ps1,sql,html,htm,css,js,mjs,ts,tsx,jsx,svelte,vue,py,rb,rs,go,java,kt,swift,c,h,cpp,hpp,cs,php,lua,srt,vtt}')
      then 'text'
    when ending = any('{zip,cbz,tar,gz,tgz,bz2,xz,zst,7z,rar,iso,dmg,apk,jar,deb,rpm}') then 'zip'
  end;
begin
  return case
    when kind = 'folder' then 'folder'
    when seen is null or by_name = 'sheet' and seen in ('text', 'zip', 'doc')
      or by_name = 'doc' and seen = 'zip' or ending in ('rtf', 'svg') and seen = 'text'
      or by_name = 'sound' and seen = 'video' or by_name = 'video' and seen = 'sound'
      then coalesce(by_name, seen, 'other')
    else seen
  end;
end $$;

alter table nodes add column what text not null default 'other';  -- folder, other, or see file_kind
update nodes n set what = what_is(n.kind, n.name, c.file_kind)
  from nodes i left join versions v on v.id = i.version_id left join contents c on c.id = v.content_id
  where i.id = n.id;

-- A new file has no line in versions yet, so only its name is known.
create function says_what_it_is() returns trigger language plpgsql as $$
begin
  if tg_op = 'INSERT' then
    new.what = what_is(new.kind, new.name, null);
  else
    new.what = what_is(new.kind, new.name, (select c.file_kind
      from versions v join contents c on c.id = v.content_id where v.id = new.version_id));
  end if;
  return new;
end $$;
create trigger nodes_what before insert or update of name, version_id on nodes
  for each row execute function says_what_it_is();

-- That line comes last. With bytes that are here already, it is known what they are. One by one,
-- because Postgres would read all files at once for this while a server is new and grows fast.
create function knows_what_it_is() returns trigger language plpgsql as $$
declare one record;
begin
  for one in select v.id, v.node_id,
    (select c.file_kind from contents c where c.id = v.content_id) as seen from saved v
  loop
    continue when one.seen is null;
    update nodes n set what = what_is(n.kind, n.name, one.seen)
      where n.id = one.node_id and n.version_id = one.id
        and n.what <> what_is(n.kind, n.name, one.seen);
  end loop;
  return null;
end $$;
create trigger versions_what after insert on versions
  referencing new table as saved for each statement execute function knows_what_it_is();

create index nodes_newest on nodes (drive_id, changed_at desc) where trashed_at is null;
create index nodes_what on nodes (drive_id, what, changed_at desc) where trashed_at is null;
create index nodes_changed_by on nodes (drive_id, changed_by, changed_at desc) where trashed_at is null;

-- Does this file or folder have all these words in its name, and does it pass these filters? An empty
-- one does not matter. The first word is the one to look up: the longest one is the rarest one.
create function fits(n nodes, words text[], what text, since timestamptz, until timestamptz,
  changed_by uuid, smallest bigint, biggest bigint) returns boolean
language sql immutable parallel safe as $$
  select n.trashed_at is null and n.parent_id is not null
    and (words[1] is null or n.name ilike words[1]) and n.name ilike all (words)
    and (fits.what is null or n.what = fits.what)
    and (since is null or n.changed_at >= since) and (until is null or n.changed_at < until)
    and (fits.changed_by is null or n.changed_by = fits.changed_by)
    and (smallest is null or n.kind = 'file' and n.bytes >= smallest)
    and (biggest is null or n.kind = 'file' and n.bytes <= biggest)
$$;
