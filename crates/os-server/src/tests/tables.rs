//! The tables of the server, on a database that is new and on one that is not.

use rusqlite::Connection;

use crate::TABLES;
use crate::local::update_tables;

#[test]
fn a_database_keeps_what_it_has_at_the_next_start() {
    let mut database = Connection::open_in_memory().unwrap();
    update_tables(&mut database).unwrap();
    database.execute("insert into uses (repo, who) values ('ana/trips', 'w')", []).unwrap();
    update_tables(&mut database).unwrap();
    let count = |sql: &str| database.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count("select count(*) from uses"), 1);
    assert_eq!(count("pragma user_version"), TABLES.len() as i64);
}

/// Cloudflare reads the folder, and a computer reads the list.
#[test]
fn each_file_with_tables_is_in_the_list() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tables");
    let mut files: Vec<_> =
        std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    let texts: Vec<String> =
        files.iter().map(|file| std::fs::read_to_string(file).unwrap()).collect();
    assert_eq!(texts, TABLES);
}
