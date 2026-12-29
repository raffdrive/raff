-- Which files are for machines: program code, its settings, and data. Nobody looks for them by what they
-- are about, and a folder with a program in it has thousands. Only the name decides. Their words can
-- still be found.
create function is_for_machines(name text) returns boolean
language sql immutable parallel safe as $$
  select coalesce(lower(substring(name from '\.([^.]{1,10})$')) = any('{
    js,mjs,cjs,jsx,ts,mts,cts,tsx,css,scss,sass,less,map,svelte,vue,astro,
    json,jsonl,json5,ndjson,geojson,xml,xsd,yml,yaml,toml,ini,conf,cfg,env,properties,lock,log,
    sh,bash,zsh,fish,bat,cmd,ps1,psm1,sql,py,pyi,ipynb,rb,rs,go,java,kt,kts,gradle,scala,groovy,
    swift,m,mm,c,h,cc,cpp,cxx,hh,hpp,cs,fs,vb,php,lua,pl,pm,r,jl,dart,ex,exs,erl,hs,clj,zig,asm,s,
    proto,graphql,gql,tf,cmake,mk,diff,patch,snap,pem,crt,key,pub,po,pot,resx,plist}'::text[]), false)
$$;

-- Is this content for people, under any of its names?
create function is_worth_learning(content bigint) returns boolean
language sql stable parallel safe as $$
  select exists (select from versions v join nodes n on n.id = v.node_id
    where v.content_id = content and not is_for_machines(n.name))
$$;
