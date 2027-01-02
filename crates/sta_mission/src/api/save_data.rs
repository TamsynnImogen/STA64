//! The Roots loader's script save data: `Save` (`SaveData`) and `Load` (`LoadData`), one buffer of
//! bytes a script writes and reads back (ADR 0010 V9; the rules are the loader's, read from its
//! source, static).
//!
//! `Save:write(v)` appends a string (with its closing NUL), a number (a 4-byte float) or a boolean
//! (one byte) and answers false when the buffer would overflow. `Save.position` is the write
//! position, which may be moved. `Save:save()` commits the bytes up to it. `Load:load()` takes the
//! last committed bytes, and `readString`, `readNumber` and `readBoolean` read at `Load.position`,
//! which a load leaves where it is. Before the first commit the buffer is empty: every byte zero.
//!
//! The loader keeps the committed bytes in hidden craft on the map. STA64 spawns none: the bytes
//! live with the script state, which a loaded mission rebuilds by running the script again.
//! Where the loader reads or writes past its buffer, STA64 reads zeros and writes nothing.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Lua, UserData, UserDataFields, UserDataMethods, Value};

/// The loader's buffer: 255 packets of 125 bytes. A write must leave its last byte free.
const MAX_BYTES: usize = 255 * 125;

#[derive(Default)]
struct Buffers {
    written: Vec<u8>,
    write_at: usize,
    committed: Vec<u8>,
    loaded: Vec<u8>,
    read_at: usize,
}

impl Buffers {
    fn write(&mut self, bytes: &[u8]) -> bool {
        let end = self.write_at + bytes.len();
        if end >= MAX_BYTES {
            return false;
        }
        if self.written.len() < end {
            self.written.resize(end, 0);
        }
        self.written[self.write_at..end].copy_from_slice(bytes);
        self.write_at = end;
        true
    }

    fn commit(&mut self) {
        self.committed = (0..self.write_at).map(|i| self.written.get(i).copied().unwrap_or(0)).collect();
    }

    /// The next `N` loaded bytes, zeros past the end.
    fn read<const N: usize>(&mut self) -> [u8; N] {
        let out = std::array::from_fn(|i| self.loaded.get(self.read_at + i).copied().unwrap_or(0));
        self.read_at = (self.read_at + N).min(MAX_BYTES);
        out
    }

    fn read_string(&mut self) -> Vec<u8> {
        let rest = self.loaded.get(self.read_at..).unwrap_or_default();
        let text = rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())].to_vec();
        self.read_at = (self.read_at + text.len() + 1).min(MAX_BYTES);
        text
    }
}

/// A position a script sets, kept inside the buffer.
fn position(p: f64) -> usize {
    (p.max(0.0) as usize).min(MAX_BYTES)
}

struct Save(Rc<RefCell<Buffers>>);
struct Load(Rc<RefCell<Buffers>>);

impl UserData for Save {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("position", |_, s| Ok(s.0.borrow().write_at));
        f.add_field_method_set("position", |_, s, p: f64| {
            s.0.borrow_mut().write_at = position(p);
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("write", |_, s, v: Value| {
            let mut b = s.0.borrow_mut();
            match v {
                Value::String(text) => {
                    let mut bytes = text.as_bytes().to_vec();
                    bytes.push(0);
                    Ok(b.write(&bytes))
                }
                Value::Integer(n) => Ok(b.write(&(n as f32).to_le_bytes())),
                Value::Number(n) => Ok(b.write(&(n as f32).to_le_bytes())),
                Value::Boolean(on) => Ok(b.write(&[u8::from(on)])),
                _ => Err(mlua::Error::runtime("Save:write requires a string, a number or a boolean")),
            }
        });
        m.add_method("save", |_, s, ()| {
            s.0.borrow_mut().commit();
            Ok(())
        });
    }
}

impl UserData for Load {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("position", |_, l| Ok(l.0.borrow().read_at));
        f.add_field_method_set("position", |_, l, p: f64| {
            l.0.borrow_mut().read_at = position(p);
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("load", |_, l, ()| {
            let mut b = l.0.borrow_mut();
            b.loaded = b.committed.clone();
            Ok(())
        });
        m.add_method("readString", |lua, l, ()| lua.create_string(l.0.borrow_mut().read_string()));
        m.add_method("readNumber", |_, l, ()| Ok(f64::from(f32::from_le_bytes(l.0.borrow_mut().read()))));
        m.add_method("readBoolean", |_, l, ()| Ok(l.0.borrow_mut().read::<1>()[0] != 0));
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let buffers = Rc::new(RefCell::new(Buffers::default()));
    lua.globals().raw_set("Save", lua.create_userdata(Save(buffers.clone()))?)?;
    lua.globals().raw_set("Load", lua.create_userdata(Load(buffers))?)
}
