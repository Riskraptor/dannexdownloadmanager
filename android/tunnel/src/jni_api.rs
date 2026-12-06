//! The app's side (Kotlin `ke.co.kavangi.dannex.remote.Tunnel`): start the endpoint, open a
//! port for a computer, ask how it is reached. Nothing here may unwind into the JVM: every call
//! catches its panics and answers "nothing" instead.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock};

use iroh::EndpointId;
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jint, jstring};

use crate::{Path, Tunnel};

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("ddm-tunnel")
            .enable_all()
            .build()
            .expect("the tunnel's runtime")
    })
}

static TUNNEL: Mutex<Option<Arc<Tunnel>>> = Mutex::new(None);

fn tunnel() -> Option<Arc<Tunnel>> {
    TUNNEL.lock().ok()?.clone()
}

fn guarded<T>(fallback: T, f: impl FnOnce() -> Option<T>) -> T {
    catch_unwind(AssertUnwindSafe(f)).ok().flatten().unwrap_or(fallback)
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    env.get_string(s).ok().map(Into::into)
}

/// Start this phone's endpoint with its 32-byte key; its id, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_remote_Tunnel_start<'l>(
    env: JNIEnv<'l>,
    _class: JClass<'l>,
    key: JByteArray<'l>,
) -> jstring {
    let id = guarded(None, || {
        if let Some(t) = tunnel() {
            return Some(Some(t.id().to_string()));
        }
        let bytes = env.convert_byte_array(&key).ok()?;
        let secret: [u8; 32] = bytes.try_into().ok()?;
        let t = runtime().block_on(Tunnel::bind(secret)).ok()?;
        let id = t.id().to_string();
        *TUNNEL.lock().ok()? = Some(Arc::new(t));
        Some(Some(id))
    });
    match id {
        Some(id) => env.new_string(id).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// A local port reaching computer `node` (its iroh id) at the addresses in `known` (one a line:
/// its relay's `https://…` and its direct `ip:port`s; empty or null: looked up by id); 0 when it
/// can't be opened.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_remote_Tunnel_forward<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    node: JString<'l>,
    known: JString<'l>,
) -> jint {
    guarded(0, || {
        let id = EndpointId::from_str(string(&mut env, &node)?.trim()).ok()?;
        let known = if known.is_null() { String::new() } else { string(&mut env, &known).unwrap_or_default() };
        let t = tunnel()?;
        let port = runtime().block_on(t.forward(crate::address(id, &known))).ok()?;
        Some(jint::from(port))
    })
}

/// Stop forwarding `port`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_remote_Tunnel_close<'l>(_env: JNIEnv<'l>, _class: JClass<'l>, port: jint) {
    guarded((), || {
        tunnel()?.close(u16::try_from(port).ok()?);
        Some(())
    })
}

/// How computer `node` is reached: 0 not, 1 directly, 2 through a relay.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_remote_Tunnel_path<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    node: JString<'l>,
) -> jint {
    guarded(Path::None as jint, || {
        let id = EndpointId::from_str(string(&mut env, &node)?.trim()).ok()?;
        Some(tunnel()?.path(id) as jint)
    })
}

/// Why the last forwarded connection failed, or null; cleared once read.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_remote_Tunnel_lastError<'l>(env: JNIEnv<'l>, _class: JClass<'l>) -> jstring {
    let e = crate::LAST_ERROR.lock().ok().and_then(|mut g| g.take());
    match e {
        Some(text) => env.new_string(text).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}
