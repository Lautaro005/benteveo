//! Claves de los servicios, en el llavero del sistema. Nunca se escriben en un archivo ni vuelven a
//! la interfaz: solo se sabe si hay una.

use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

const SERVICE: &str = "Benteveo";
/// Lo que ya se leyó, para no ir al llavero en cada pedido.
static KNOWN: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Mutex::default);

pub fn get(base: &str) -> Option<String> {
    let mut k = KNOWN.lock().unwrap();
    k.entry(base.into()).or_insert_with(|| get_generic_password(SERVICE, base).ok().and_then(|b| String::from_utf8(b).ok())).clone()
}

pub fn set(base: &str, key: &str) -> bool {
    let ok = set_generic_password(SERVICE, base, key.as_bytes()).is_ok();
    if ok {
        KNOWN.lock().unwrap().insert(base.into(), Some(key.into()));
    }
    ok
}

/// Lo olvida acá, sin tocar el llavero: la próxima vez se lee de nuevo.
pub fn forget() {
    KNOWN.lock().unwrap().clear();
}

pub fn remove(base: &str) {
    let _ = delete_generic_password(SERVICE, base);
    KNOWN.lock().unwrap().insert(base.into(), None);
}
