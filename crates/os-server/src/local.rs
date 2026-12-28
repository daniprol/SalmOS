//! The server on an ordinary computer, for tests and for whoever wants one of their own. The storage is one
//! file with SQLite.

use std::io::Read;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::types::{Value as Stored, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Map, Value, json};
use tokio::net::TcpListener;
use tokio::task::spawn_blocking;

use crate::repository::hash;
use crate::{Ask, CHECKER, GITHUB_APP, Outside, TABLES, server};

/// Far more than a manifest or the code of an app has.
const MAX_PAGE: u64 = os_core::package::MAX_BYTES;
const PATIENCE: Duration = Duration::from_secs(10);

/// Runs until the program ends. Calls `ready` with its address first.
pub fn serve(
    address: SocketAddr,
    outside: Outside,
    ready: impl FnOnce(SocketAddr),
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    runtime.map_err(|error| error.to_string())?.block_on(async {
        let listener = TcpListener::bind(address).await;
        let listener = listener.map_err(|error| format!("{address}: {error}"))?;
        ready(listener.local_addr().map_err(|error| error.to_string())?);
        axum::serve(listener, server(outside)).await.map_err(|error| error.to_string())
    })
}

/// The database in a file, the web of this computer and its clock. Without a file, everything is forgotten in
/// the end.
pub fn outside(database: Option<&Path>) -> Result<Outside, String> {
    let open = || {
        let mut database = match database {
            Some(path) => Connection::open(path)?,
            None => Connection::open_in_memory()?,
        };
        update_tables(&mut database)?;
        Ok(database)
    };
    let database = open().map_err(|error: rusqlite::Error| error.to_string())?;
    let database = Arc::new(Mutex::new(database));
    Ok(Outside {
        sql: Arc::new(move |statement, values| {
            let database = database.clone();
            Box::pin(async move {
                let database = database.lock().unwrap_or_else(PoisonError::into_inner);
                run(&database, statement, &values).map_err(|error| error.to_string())
            })
        }),
        web: Arc::new(|ask| {
            Box::pin(async move {
                spawn_blocking(move || get(&ask)).await.map_err(|error| error.to_string())?
            })
        }),
        github_app: GITHUB_APP.into(),
        checker: CHECKER,
        clock: Arc::new(|| {
            SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
        }),
    })
}

/// Runs the files of [`TABLES`] that this database hasn't seen. SQLite keeps their number as `user_version`.
pub(crate) fn update_tables(database: &mut Connection) -> rusqlite::Result<()> {
    let seen: i64 = database.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (number, change) in (1..).zip(TABLES).filter(|(number, _)| *number > seen) {
        let transaction = database.transaction()?;
        transaction.execute_batch(change)?;
        transaction.pragma_update(None, "user_version", number)?;
        transaction.commit()?;
    }
    Ok(())
}

fn run(database: &Connection, statement: &str, values: &[Value]) -> rusqlite::Result<Vec<Value>> {
    let mut statement = database.prepare_cached(statement)?;
    let names: Vec<String> = statement.column_names().map(String::from).collect();
    let mut rows = statement.query(params_from_iter(values.iter().map(stored)))?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = Map::new();
        for (index, name) in names.iter().enumerate() {
            let value = match row.get_ref(index)? {
                ValueRef::Integer(number) => json!(number),
                ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
                _ => Value::Null,
            };
            object.insert(name.clone(), value);
        }
        found.push(Value::Object(object));
    }
    Ok(found)
}

fn stored(value: &Value) -> Stored {
    match value {
        Value::String(text) => Stored::Text(text.clone()),
        number => Stored::Integer(number.as_i64().unwrap_or_default()),
    }
}

fn get(ask: &Ask) -> Result<Option<String>, String> {
    let address = &ask.address;
    let settings = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(PATIENCE))
        .user_agent(Ask::NAME)
        .build();
    let agent: ureq::Agent = settings.new_agent();
    let failed = |error: ureq::Error| format!("{address}: {error}");
    let answer = match (&ask.form, &ask.token) {
        (Some(form), _) => agent
            .post(address)
            .header("accept", "application/json")
            .content_type("application/x-www-form-urlencoded")
            .send(form),
        (_, Some(token)) => {
            agent.get(address).header("authorization", format!("Bearer {token}")).call()
        }
        _ => agent.get(address).call(),
    };
    let mut answer = answer.map_err(failed)?;
    match answer.status().as_u16() {
        200 => {}
        // GitHub answers 401 to git when a repository isn't there or isn't public.
        401 | 404 => return Ok(None),
        status => return Err(format!("{address}: {status}")),
    }
    let mut text = Vec::new();
    let body = answer.body_mut().as_reader().take(MAX_PAGE).read_to_end(&mut text);
    body.map_err(|error| format!("{address}: {error}"))?;
    if ask.only_hash {
        return Ok(Some(hash(&text)));
    }
    Ok(Some(String::from_utf8_lossy(&text).into_owned()))
}
