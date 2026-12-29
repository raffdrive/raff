//! No query may read a whole table that can grow. Checked for every query in the program.

use std::fs;

use raff_db::testing;
use serde_json::Value;
use sqlx::{AssertSqlSafe, Row, query_scalar};

/// These stay small, so reading all of them is fine. The last two are indexes of only a few rows.
const SMALL: [&str; 4] = ["settings", "sso_providers", "stored_files_holes", "contents_damaged"];

/// Postgres plans differently for empty tables. Every table that can grow gets a line here.
const MANY: &str = "
    insert into people (name, email) select n, n || '@example.com' from generate_series(1, 2000) n;
    insert into person_secrets (person_id) select id from people;
    insert into sessions (person_id, key_hash, kind, method, name, first_ip, last_ip, ends_at)
      select id, uuid_send(id), 'web', 'password', 'x', '::1', '::1', now() from people;
    insert into login_steps select uuid_send(id), '{}', now() from people;
    insert into actions (person_id, action) select id, 'login' from people;
    insert into invitations (person_id, key_hash, expires_at)
      select id, id::text::bytea, now() from people;
    insert into recovery_codes (person_id, code_hash) select id, 'x' from people;
    insert into passkeys (person_id, credential_id, data, name)
      select id, id::text::bytea, '{}', 'x' from people;
    insert into sso_providers (name, issuer, client_id, client_secret) values ('x', 'x', 'x', '');
    insert into sso_identities (provider_id, subject, person_id)
      select p.id, n.id, n.id from sso_providers p, people n;
    insert into groups (name) select n from generate_series(1, 2000) n;
    insert into group_members select g.id, p.id from groups g join people p on p.name = g.name;
    insert into drives (person_id) select id from people;
    insert into drive_usage (drive_id, slot) select id, 0 from drives;
    insert into nodes (drive_id, kind, name) select id, 'folder', '' from drives;
    insert into stored_files (path, removed_at) select n, now() from generate_series(1, 2000) n;
    insert into stored_files (path) select n from generate_series(2001, 4000) n;
    insert into contents (drive_id, hash, bytes, stored_file_id)
      select n.drive_id, sha256(uuid_send(n.id)), 1, s.id
      from (select *, row_number() over () from nodes) n join stored_files s on s.id = n.row_number;
    insert into nodes (drive_id, parent_id, kind, name, trashed_at)
      select n.drive_id, n.id, 'file', m, case when m = 1 then now() end
      from nodes n, generate_series(1, 5) m;
    insert into versions (node_id, content_id, changed_at, replaced_at)
      select n.id, c.id, now(), now() from nodes n join contents c using (drive_id)
      where n.kind = 'file';
    update nodes set has_old = true where kind = 'file';
    update nodes n set version_id = v.id from versions v where v.node_id = n.id;
    insert into uploads (person_id, drive_id, folder_id, path, if_exists, stored_file_id, bytes_total)
      select d.person_id, d.id, n.id, 'x', 'x', c.stored_file_id, 1
      from drives d join nodes n on n.drive_id = d.id and n.parent_id is null
      join contents c on c.drive_id = d.id;
    insert into access (node_id, person_id, level)
      select n.id, d.person_id, 40 from drives d join nodes n on n.drive_id = d.id;
    insert into access (node_id, group_id, level)
      select n.id, g.id, 10 from groups g join people p on p.name = g.name
      join drives d on d.person_id = p.id join nodes n on n.drive_id = d.id;
    insert into keeps (node_id, reason, created_by) select id, 'x', id from nodes where kind = 'file';
    insert into person_nodes select d.person_id, n.id, now(), now() from drives d join nodes n on n.drive_id = d.id;
    insert into links (node_id, key_hash, key_locked, created_by)
      select n.id, uuid_send(n.id), '', d.person_id from drives d join nodes n on n.drive_id = d.id;
    insert into actions (person_id, action, node_id, folder_id, detail)
      select id, 'moved', id, id, json_build_object('from', id) from nodes;
    insert into tags (person_id, name) select id, 'x' from people;
    insert into saved_searches (person_id, name, filters) select id, 'x', 'type=pdf' from people;
    insert into node_tags (person_id, node_id, tag_id)
      select t.person_id, n.id, t.id from tags t join drives d using (person_id)
      join nodes n on n.drive_id = d.id;
    insert into news (person_id, kind, node_id, session_id, at)
      select d.person_id, 'shared', n.id, s.id, now() - random() * interval '90 days' from drives d join nodes n on n.drive_id = d.id
      join sessions s on s.person_id = d.person_id;
    insert into locks (node_id, person_id, is_shared, is_deep, ends_at)
      select n.id, d.person_id, false, false, now() + random() * interval '10 minutes'
      from drives d join nodes n on n.drive_id = d.id and n.parent_id is null;
    insert into pushes (session_id, endpoint, key, auth) select id, id, '', '' from sessions;
    insert into changes (drive_id, node_id, kind) select drive_id, id, 'saved' from nodes;
    insert into meanings (hash, model, about) select distinct on (hash) hash, 'one', hash from contents;
    insert into writings (hash, text) select distinct on (hash) hash, '' from contents;
    analyze;
";

#[tokio::test]
async fn every_query_goes_straight_to_its_rows() {
    let db = testing::ready().await;
    sqlx::raw_sql(MANY).execute(&db).await.unwrap();
    let mut db = db.acquire().await.unwrap();

    // sqlx keeps every query of the program in this folder.
    let mut slow = vec![];
    let queries = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.sqlx")).unwrap();
    for file in queries {
        let file = fs::read_to_string(file.unwrap().path()).unwrap();
        let file: Value = serde_json::from_str(&file).unwrap();
        let sql = file["query"].as_str().unwrap();
        // As plain text, because the values ($1) stay open.
        let explain = AssertSqlSafe(format!("explain (generic_plan, format json) {sql}"));
        let plan: Value = sqlx::raw_sql(explain).fetch_one(&mut *db).await.unwrap().get(0);
        let whole = reads_all(&plan[0]["Plan"], false);
        slow.extend(whole.map(|name| format!("{name} is read completely by:\n{sql}")));
    }
    assert!(slow.is_empty(), "{}", slow.join("\n\n"));
}

/// The table or index that this step, or one below it, reads from start to end.
fn reads_all(step: &Value, stops_early: bool) -> Option<&str> {
    let kind = step["Node Type"].as_str()?;
    let (table, index) = (step["Relation Name"].as_str(), step["Index Name"].as_str());
    let whole = match kind {
        "Seq Scan" => true,
        "Index Scan" | "Index Only Scan" | "Bitmap Index Scan" => {
            step.get("Index Cond").is_none() && !(stops_early && step.get("Filter").is_none())
        }
        _ => false,
    };
    if whole && ![table, index].into_iter().flatten().any(|name| SMALL.contains(&name)) {
        return table.or(index);
    }
    // "The first 100 lines" is fine, as long as none are skipped on the way.
    let stops_early =
        kind == "Limit" || (stops_early && ["Append", "Merge Append"].contains(&kind));
    let below = step["Plans"].as_array().into_iter().flatten();
    below.into_iter().find_map(|step| reads_all(step, stops_early))
}

/// Deleting a row looks for rows that point to it. Without an index that reads the whole table.
#[tokio::test]
async fn every_link_between_tables_has_an_index() {
    let missing: Vec<String> = query_scalar(
        "select conrelid::regclass || ' ' || conname
         from pg_constraint c
         where contype = 'f'
           and not exists (
             select from pg_index i
             where i.indrelid = c.conrelid
               and i.indpred is null -- an index of only some rows does not help
               and (i.indkey::int2[])[0:cardinality(c.conkey) - 1] @> c.conkey
           )",
    )
    .fetch_all(&testing::ready().await)
    .await
    .unwrap();
    assert_eq!(missing, Vec::<String>::new());
}
