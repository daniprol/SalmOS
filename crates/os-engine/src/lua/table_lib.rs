//! `table.insert` and `table.remove`. The originals move every item from the given position to
//! `#list`, and an app can build a table with a few items whose `#list` is about 2^62.

use mlua::{Lua, MultiValue, Table, Value};

use super::arguments::Arguments;

/// More items than fit into the memory of a sandbox.
const MAX_LENGTH: usize = 10_000_000;

pub fn install(lua: &Lua) -> mlua::Result<()> {
    let library: Table = lua.globals().get("table")?;
    let insert = |lua: &Lua, values: MultiValue| insert(&Arguments::new(lua, "insert", values));
    let remove = |lua: &Lua, values: MultiValue| remove(&Arguments::new(lua, "remove", values));
    library.set("insert", lua.create_function(insert)?)?;
    library.set("remove", lua.create_function(remove)?)
}

/// `table.insert(list, value)` or `table.insert(list, position, value)`
fn insert(arguments: &Arguments) -> mlua::Result<()> {
    let (list, length) = list_and_length(arguments)?;
    match arguments.count() {
        2 => list.raw_set(length + 1, arguments.value(2)),
        3 => {
            let position = arguments.whole(2)?;
            if !(1..=length + 1).contains(&position) {
                return Err(arguments.wrong(2, "position out of bounds"));
            }
            list.raw_insert(position, arguments.value(3))
        }
        _ => Err(arguments.error("wrong number of arguments to 'insert'")),
    }
}

/// `table.remove(list, position)` returns the removed item, which is the last one by default.
fn remove(arguments: &Arguments) -> mlua::Result<Value> {
    let (list, length) = list_and_length(arguments)?;
    let position = arguments.whole_or(2, length)?;
    if position != length && !(1..=length + 1).contains(&position) {
        return Err(arguments.wrong(2, "position out of bounds"));
    }
    let removed = list.raw_get(position)?;
    if (1..=length).contains(&position) {
        list.raw_remove(position)?;
    } else {
        list.raw_set(position, Value::Nil)?;
    }
    Ok(removed)
}

fn list_and_length(arguments: &Arguments) -> mlua::Result<(Table, i64)> {
    let Value::Table(list) = arguments.value(1) else {
        return Err(arguments.wrong_type(1, "table"));
    };
    let length = list.raw_len();
    if length > MAX_LENGTH {
        return Err(arguments.wrong(1, "the list has too many holes"));
    }
    Ok((list, length as i64))
}
