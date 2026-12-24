//! The shield's side for the app (Kotlin `ke.co.kavangi.dannex.browser.ShieldNative`). Asked on
//! the web view's own threads, several at once; nothing here may unwind into the JVM: a call that
//! fails answers "let it pass".

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, RwLock};

use adblock::Engine;
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};

use crate::shield;

static ENGINE: RwLock<Option<Arc<Engine>>> = RwLock::new(None);

fn engine() -> Option<Arc<Engine>> {
    ENGINE.read().ok()?.clone()
}

fn guarded<T>(fallback: T, f: impl FnOnce() -> Option<T>) -> T {
    catch_unwind(AssertUnwindSafe(f)).ok().flatten().unwrap_or(fallback)
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() { None } else { env.get_string(s).ok().map(Into::into) }
}

/// Compiles the lists at `paths` (one a line) into the engine file `out`: how many rules, or -1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_browser_ShieldNative_compile<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    paths: JString<'l>,
    out: JString<'l>,
) -> jint {
    guarded(-1, || {
        let paths = string(&mut env, &paths)?;
        let out = string(&mut env, &out)?;
        let paths: Vec<&str> = paths.lines().filter(|l| !l.is_empty()).collect();
        shield::compile(&paths, &out).ok().map(|n| jint::try_from(n).unwrap_or(jint::MAX))
    })
}

/// Takes the engine kept at `path` into use; false when it can't be read.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_browser_ShieldNative_load<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    path: JString<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let fresh = shield::load(&string(&mut env, &path)?).ok()?;
        *ENGINE.write().ok()? = Some(Arc::new(fresh));
        Some(JNI_TRUE)
    })
}

/// Whether page `source`'s request for `url`, a `kind`, is stopped.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_browser_ShieldNative_blocks<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    url: JString<'l>,
    source: JString<'l>,
    kind: JString<'l>,
) -> jboolean {
    guarded(JNI_FALSE, || {
        let e = engine()?;
        let (url, source, kind) = (string(&mut env, &url)?, string(&mut env, &source)?, string(&mut env, &kind)?);
        Some(if shield::blocks(&e, &url, &source, &kind) { JNI_TRUE } else { JNI_FALSE })
    })
}

/// What to hide in the page `url` (selectors, one a line); with `classes` and `ids` (one a line
/// each), what to hide because of them. Null when there is nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_ke_co_kavangi_dannex_browser_ShieldNative_hides<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    url: JString<'l>,
    classes: JString<'l>,
    ids: JString<'l>,
) -> jstring {
    let found = guarded(None, || {
        let e = engine()?;
        let url = string(&mut env, &url)?;
        let (classes, ids) = (string(&mut env, &classes), string(&mut env, &ids));
        Some(Some(if classes.is_none() && ids.is_none() {
            shield::hides(&e, &url)
        } else {
            shield::hides_named(&e, &url, &classes.unwrap_or_default(), &ids.unwrap_or_default())
        }))
    });
    match found {
        Some(s) if !s.is_empty() => env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        _ => std::ptr::null_mut(),
    }
}
