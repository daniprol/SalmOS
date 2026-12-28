//! A sandbox with the widget language, an app's source and its patches loaded, in that order.
//! Lua apps and the hooks of Rust apps are both built on this.

use mlua::{Function, Lua, MultiValue, Value as LuaValue};
use os_core::{Command, Message, OsError, UiNode};
use serde_json::Value;

use super::data;
use super::library::error_at_call;
use super::sandbox::{Sandbox, readable};

pub struct Script {
    pub(super) sandbox: Sandbox,
    pub(super) check_view: Function,
    check_commands: Function,
}

impl Script {
    /// Builds everything from the start. A patch is therefore never applied to a running
    /// script: the caller builds a new one and keeps the old one if that fails.
    pub fn build(name: &str, source: &str, patches: &[String]) -> Result<Script, OsError> {
        let sandbox = Sandbox::new()?;
        let constructor = sandbox.lua().create_function(constructor).map_err(readable)?;
        let check: LuaValue = sandbox.run("check.lua", include_str!("check.lua"), constructor)?;
        let (check_view, check_commands, tone): (Function, Function, LuaValue) =
            sandbox.run("dsl.lua", include_str!("dsl.lua"), &check)?;
        sandbox.run::<()>("parts.lua", include_str!("parts.lua"), (check, tone))?;
        sandbox.run::<()>(name, source, ())?;
        for (number, patch) in (1..).zip(patches) {
            sandbox.run::<()>(&format!("patch {number}"), patch, ())?;
        }
        Ok(Script { sandbox, check_view, check_commands })
    }

    /// A global variable as plain data.
    pub fn global(&self, name: &str) -> Result<Value, OsError> {
        data::from_lua(self.sandbox.global(name)?, name)
    }

    pub fn init(&self) -> Result<Value, OsError> {
        match self.sandbox.function("init") {
            Some(init) => as_model(self.sandbox.call(&init, ())?),
            None => as_model(LuaValue::Nil),
        }
    }

    /// Calls `view(model)`, or `view(model, default)` for a hook.
    pub fn view(&self, model: &Value, default: Option<&UiNode>) -> Result<UiNode, OsError> {
        let default =
            default.map(|view| data::view_to_lua(self.sandbox.lua(), view)).transpose()?;
        self.call_view(model, default)
    }

    /// Calls `view(model, name)` for one of the views in `app.views`.
    pub fn view_named(&self, model: &Value, name: &str) -> Result<UiNode, OsError> {
        let name = data::to_lua(self.sandbox.lua(), &Value::from(name))?;
        self.call_view(model, Some(name))
    }

    fn call_view(&self, model: &Value, second: Option<LuaValue>) -> Result<UiNode, OsError> {
        let model = data::to_lua(self.sandbox.lua(), model)?;
        let tree: LuaValue = self.sandbox.call(&self.required("view")?, (model, second))?;
        data::view_from_lua(self.sandbox.call(&self.check_view, tree)?)
    }

    /// Calls the `update(model, msg)` of an app. It returns the new model and the commands.
    pub fn update_app(
        &self,
        model: &Value,
        message: &Message,
    ) -> Result<(Value, Vec<Command>), OsError> {
        let lua = self.sandbox.lua();
        let model = data::to_lua(lua, model)?;
        let message = data::message_to_lua(lua, message)?;
        let (returned, commands): (LuaValue, LuaValue) =
            self.sandbox.call(&self.required("update")?, (&model, message))?;
        let new_model = if returned.is_nil() { model } else { returned };
        Ok((as_model(new_model)?, self.commands(commands)?))
    }

    /// Calls the `update(model, msg)` of a hook. It returns the commands to run instead of the
    /// Rust app's own `update`, or nothing to let the Rust app handle the message.
    pub fn update_hook(
        &self,
        model: &Value,
        message: &Message,
    ) -> Result<Option<Vec<Command>>, OsError> {
        let lua = self.sandbox.lua();
        let arguments = (data::to_lua(lua, model)?, data::message_to_lua(lua, message)?);
        let commands: LuaValue = self.sandbox.call(&self.required("update")?, arguments)?;
        if commands.is_nil() { Ok(None) } else { self.commands(commands).map(Some) }
    }

    fn commands(&self, commands: LuaValue) -> Result<Vec<Command>, OsError> {
        data::commands_from_lua(self.sandbox.call(&self.check_commands, commands)?)
    }

    pub fn required(&self, name: &str) -> Result<Function, OsError> {
        let missing = || OsError::Lua(format!("the app has no function `{name}`"));
        self.sandbox.function(name).ok_or_else(missing)
    }
}

/// Makes a function such as `Button` that apps call. `build` returns true and the widget, or
/// false and what is wrong with it.
///
/// What apps call has to be a Rust function. In `return Button { ... }` a Lua function would take
/// the place of its caller, and nobody would know the line anymore.
fn constructor(lua: &Lua, build: Function) -> mlua::Result<Function> {
    lua.create_function(move |lua, arguments: MultiValue| {
        let (is_right, result): (bool, LuaValue) = build.call(arguments)?;
        if is_right { Ok(result) } else { Err(error_at_call(lua, &result.to_string()?)) }
    })
}

/// A model is always an object, so that patches and agents can find its fields by name.
fn as_model(value: LuaValue) -> Result<Value, OsError> {
    match data::from_lua(value, "model")? {
        Value::Object(fields) => Ok(Value::Object(fields)),
        Value::Null => Ok(Value::Object(Default::default())),
        Value::Array(items) if items.is_empty() => Ok(Value::Object(Default::default())),
        _ => Err(OsError::Lua(
            "the model must be a table with named fields. `update` returns it first and then the \
             commands, as in `return m, { cmd.read_file(\"a.txt\") }`. Only the apps in Rust \
             return the commands alone"
                .into(),
        )),
    }
}
