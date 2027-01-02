//! La porte entre Kotlin et le cœur : `com.zogmate.core.Native`.

use crate::backdrop;
use crate::hub::{Host, Hub};
use anyhow::{Context, Result, anyhow, bail};
use jni::objects::{
    GlobalRef, JByteBuffer, JClass, JIntArray, JObject, JShortArray, JString, JValue,
};
use jni::sys::{jboolean, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use zogmate_client::device::relay::{self, Phone};
use zogmate_client::fed::{self, Plane};
use zogmate_proto::ClientId;

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

/// L'objet Kotlin qui reçoit les évènements et tient le micro.
#[derive(Clone)]
struct App {
    vm: Arc<JavaVM>,
    listener: GlobalRef,
}

impl App {
    fn with<T>(&self, act: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>) -> Result<T> {
        // Attaché une fois pour toutes : ces fils reviennent sans cesse.
        let mut env = self.vm.attach_current_thread_permanently()?;
        // Un fil de Rust ne rend la main à Java que lorsqu'il s'arrête : sans ce
        // cadre, chaque texte envoyé resterait en mémoire.
        let out = env.with_local_frame(8, |env| act(env));
        if env.exception_check()? {
            env.exception_describe()?;
            env.exception_clear()?;
        }
        Ok(out?)
    }
}

impl Host for App {
    fn event(&self, json: String) {
        let sent = self.with(|env| {
            let text = env.new_string(json)?;
            let args = [JValue::Object(&text)];
            env.call_method(&self.listener, "onEvent", "(Ljava/lang/String;)V", &args)
                .map(drop)
        });
        if let Err(e) = sent {
            tracing::warn!("évènement perdu : {e:#}");
        }
    }
}

impl Phone for App {
    fn open(&self, input: bool, ticket: u64) -> Result<u32> {
        let rate = self.with(|env| {
            let args = [JValue::Bool(input.into()), JValue::Long(ticket as i64)];
            env.call_method(&self.listener, "openAudio", "(ZJ)I", &args)?
                .i()
        })?;
        match rate {
            8_000..=192_000 => Ok(rate as u32),
            _ if input => bail!("micro indisponible"),
            _ => bail!("sortie audio indisponible"),
        }
    }

    fn close(&self, input: bool, ticket: u64) {
        let _ = self.with(|env| {
            let args = [JValue::Bool(input.into()), JValue::Long(ticket as i64)];
            env.call_method(&self.listener, "closeAudio", "(ZJ)V", &args)
                .map(drop)
        });
    }
}

fn start(env: &mut JNIEnv, home: &JString, listener: &JObject, context: &JObject) -> Result<()> {
    if HUB.get().is_some() {
        return Ok(());
    }
    let home = PathBuf::from(String::from(env.get_string(home)?));
    std::fs::create_dir_all(&home)?;
    // L'annuaire et les caches du client y rangent aussi leurs affaires.
    // SAFETY: rien d'autre ne tourne encore dans le cœur.
    unsafe { std::env::set_var("ZOGMATE_HOME", &home) };
    #[cfg(target_os = "android")]
    {
        logcat::start();
        let context = env.new_global_ref(context)?;
        // SAFETY: la machine Java vit autant que l'application, et le contexte n'est
        // jamais rendu. Sans eux, chercher l'alias d'un nom de domaine arrête tout.
        unsafe {
            let vm = env.get_java_vm()?.get_java_vm_pointer();
            ndk_context::initialize_android_context(vm.cast(), context.as_obj().as_raw().cast());
        }
        std::mem::forget(context);
    }
    #[cfg(not(target_os = "android"))]
    let _ = context;
    let app = App {
        vm: Arc::new(env.get_java_vm()?),
        listener: env.new_global_ref(listener)?,
    };
    relay::set_phone(Box::new(app.clone()));
    HUB.set(Hub::new(home, Arc::new(app)))
        .map_err(|_| anyhow!("déjà démarré"))
}

fn call(env: &mut JNIEnv, name: &JString, args: &JString) -> Result<Value> {
    let hub = HUB.get().context("cœur pas démarré")?;
    let name = String::from(env.get_string(name)?);
    let args = String::from(env.get_string(args)?);
    let args = serde_json::from_str(&args).context("demande illisible")?;
    hub.call(&name, args)
}

fn answer(env: &mut JNIEnv, result: Result<Value>) -> jstring {
    let text = match result {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": format!("{e:#}") }),
    };
    env.new_string(text.to_string())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_start<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    home: JString<'l>,
    listener: JObject<'l>,
    context: JObject<'l>,
) -> jstring {
    let done = start(&mut env, &home, &listener, &context).map(|_| Value::Null);
    answer(&mut env, done)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_call<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    name: JString<'l>,
    args: JString<'l>,
) -> jstring {
    let done = call(&mut env, &name, &args);
    answer(&mut env, done)
}

/// Dix millisecondes tiennent dans la pile, même à 192 kHz en stéréo.
const MOST: usize = 4096;

/// Du son du micro, en mono.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_capture<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    ticket: jlong,
    samples: JShortArray<'l>,
    count: jint,
) {
    let mut buffer = [0i16; MOST];
    let mut at = 0;
    while at < count.max(0) as usize {
        let n = (count as usize - at).min(MOST);
        if env
            .get_short_array_region(&samples, at as jint, &mut buffer[..n])
            .is_err()
        {
            let _ = env.exception_clear();
            return;
        }
        relay::capture(ticket as u64, &buffer[..n]);
        at += n;
    }
}

/// Remplit `out`, en stéréo entrelacée, avec ce qu'il faut faire entendre.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_play<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    ticket: jlong,
    out: JShortArray<'l>,
    count: jint,
) {
    let mut buffer = [0i16; MOST];
    let mut at = 0;
    while at < count.max(0) as usize {
        let n = (count as usize - at).min(MOST);
        relay::play(ticket as u64, &mut buffer[..n]);
        if env
            .set_short_array_region(&out, at as jint, &buffer[..n])
            .is_err()
        {
            let _ = env.exception_clear();
            return;
        }
        at += n;
    }
}

/// Où commence un tampon de Java, et sa taille.
fn memory(env: &JNIEnv, buffer: &JByteBuffer) -> Option<(*mut u8, usize)> {
    let size = env.get_direct_buffer_capacity(buffer).ok()?;
    let at = env.get_direct_buffer_address(buffer).ok()?;
    (!at.is_null()).then_some((at, size))
}

/// Ce que contient un tampon de Java, pour le lire.
///
/// # Safety
/// Le tampon doit rester en vie, et personne ne doit y écrire, tant que le morceau
/// rendu existe.
unsafe fn read<'a>(env: &JNIEnv, buffer: &JByteBuffer) -> Option<&'a [u8]> {
    let (at, size) = memory(env, buffer)?;
    // SAFETY: promis par qui appelle ; Java donne l'adresse et la taille.
    Some(unsafe { std::slice::from_raw_parts(at, size) })
}

/// L'image d'un partage, si elle a changé depuis `seen`. Écrit sa taille dans `size`
/// et rend son numéro : -1 s'il n'y a rien de neuf, 0 si le tampon est trop petit.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_picture<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    sharer: jlong,
    camera: jboolean,
    seen: jlong,
    out: JByteBuffer<'l>,
    size: JIntArray<'l>,
) -> jlong {
    let Some((at, room)) = memory(&env, &out) else {
        return -1;
    };
    // SAFETY: Kotlin ne touche à ce tampon qu'au retour.
    let out = unsafe { std::slice::from_raw_parts_mut(at, room) };
    let Some(hub) = HUB.get() else { return -1 };
    let Some(([w, h], version)) = hub.picture(sharer as ClientId, camera != 0, seen as u64, out)
    else {
        return -1;
    };
    match env.set_int_array_region(&size, 0, &[w as jint, h as jint]) {
        Ok(()) => version as jlong,
        Err(_) => {
            let _ = env.exception_clear();
            -1
        }
    }
}

/// Une image de l'écran du téléphone, en RGBA.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_screen<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    data: JByteBuffer<'l>,
    width: jint,
    height: jint,
    stride: jint,
) {
    // SAFETY: l'image reste à nous jusqu'au retour.
    if let Some(data) = unsafe { read(&env, &data) } {
        let size = |n: jint| n.max(0) as usize;
        if let Err(e) = fed::rgba(data, size(width), size(height), size(stride)) {
            tracing::debug!("image de l'écran : {e:#}");
        }
    }
}

/// Une image de la caméra : ses trois composantes, l'écart entre deux lignes puis
/// entre deux points de la première et des deux autres, et les quarts de tour à faire.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_camera<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    luma: JByteBuffer<'l>,
    blue: JByteBuffer<'l>,
    red: JByteBuffer<'l>,
    strides: JIntArray<'l>,
    width: jint,
    height: jint,
    turn: jint,
) {
    let mut s = [0; 3];
    if env.get_int_array_region(&strides, 0, &mut s).is_err() {
        let _ = env.exception_clear();
        return;
    }
    let [row, side, step] = s.map(|n: jint| n.max(0) as usize);
    // SAFETY: l'image reste à nous jusqu'au retour, et on ne fait que la lire.
    let part = |b: &JByteBuffer| unsafe { read(&env, b) };
    let (Some(l), Some(u), Some(v)) = (part(&luma), part(&blue), part(&red)) else {
        return;
    };
    let plane = |data, row, pixel| Plane { data, row, pixel };
    let planes = [plane(l, row, 1), plane(u, side, step), plane(v, side, step)];
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    if let Err(e) = fed::yuv(planes, w, h, turn.rem_euclid(4) as u8) {
        tracing::debug!("image de la caméra : {e:#}");
    }
}

/// Le lieu que l'application a dessiné pour le mettre derrière ma caméra, en RGBA.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_backdrop<'l>(
    env: JNIEnv<'l>,
    _: JClass<'l>,
    data: JByteBuffer<'l>,
    width: jint,
    height: jint,
) {
    // SAFETY: l'image reste à nous jusqu'au retour, et on ne fait que la lire.
    if let Some(data) = unsafe { read(&env, &data) } {
        let size = |n: jint| n.max(0) as usize;
        if let Err(e) = backdrop::set(data, size(width), size(height)) {
            tracing::debug!("décor de la caméra : {e:#}");
        }
    }
}

/// L'image d'avant ne doit pas ouvrir le partage suivant.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_blank<'l>(_: JNIEnv<'l>, _: JClass<'l>) {
    fed::clear();
}

/// Le système a perdu ce micro ou cette sortie.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_zogmate_core_Native_broke<'l>(
    _: JNIEnv<'l>,
    _: JClass<'l>,
    ticket: jlong,
) {
    relay::broke(ticket as u64);
}

/// Le journal du cœur, dans celui d'Android.
#[cfg(target_os = "android")]
mod logcat {
    use std::ffi::{CStr, CString, c_char, c_int};
    use std::io::{self, Write};

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(level: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    const TAG: &CStr = c"zogmate";
    const INFO: c_int = 4;

    struct Line;

    impl Write for Line {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let text: Vec<u8> = data.iter().copied().filter(|b| *b != 0).collect();
            if let Ok(text) = CString::new(text) {
                // SAFETY: deux textes terminés par un zéro, vivants pendant l'appel.
                unsafe { __android_log_write(INFO, TAG.as_ptr(), text.as_ptr()) };
            }
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    pub fn start() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("warn,zogmate_client=info,zogmate_mobile=info")
            .without_time()
            .with_ansi(false)
            .with_writer(|| Line)
            .try_init();
    }
}
