//! Binding JNI C ABI tanpa crate eksternal (indeks tabel fungsi diverifikasi terhadap jni.h JDK 23).

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::slice;

use crate::engine::Engine;
use crate::vision::Frame;

type JNIEnv = *mut *const *const c_void;
type JObject = *mut c_void;
type JClass = *mut c_void;
type JString = *mut c_void;
type JFloatArray = *mut c_void;
type JInt = i32;
type JLong = i64;
type JDouble = f64;
type JSize = i32;

const IDX_NEW_STRING_UTF: usize = 167;
const IDX_GET_STRING_UTF_CHARS: usize = 169;
const IDX_RELEASE_STRING_UTF_CHARS: usize = 170;
const IDX_NEW_FLOAT_ARRAY: usize = 181;
const IDX_SET_FLOAT_ARRAY_REGION: usize = 213;
const IDX_GET_DIRECT_BUFFER_ADDRESS: usize = 230;
const IDX_GET_DIRECT_BUFFER_CAPACITY: usize = 231;

struct CoreHandle {
    engine: Engine,
    frame: Frame,
}

#[inline]
unsafe fn jni_fn(env: JNIEnv, idx: usize) -> *const c_void {
    let table = *env;
    *table.add(idx)
}

unsafe fn get_string(env: JNIEnv, js: JString) -> String {
    if js.is_null() {
        return String::new();
    }
    let get_fn: extern "C" fn(JNIEnv, JString, *mut u8) -> *const c_char =
        std::mem::transmute(jni_fn(env, IDX_GET_STRING_UTF_CHARS));
    let rel_fn: extern "C" fn(JNIEnv, JString, *const c_char) =
        std::mem::transmute(jni_fn(env, IDX_RELEASE_STRING_UTF_CHARS));
    let ptr = get_fn(env, js, std::ptr::null_mut());
    if ptr.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    rel_fn(env, js, ptr);
    s
}

unsafe fn new_string(env: JNIEnv, s: &str) -> JString {
    let cs = CString::new(s).unwrap_or_else(|_| CString::new("{}").unwrap());
    let f: extern "C" fn(JNIEnv, *const c_char) -> JString =
        std::mem::transmute(jni_fn(env, IDX_NEW_STRING_UTF));
    f(env, cs.as_ptr())
}

#[no_mangle]
pub extern "C" fn Java_com_mcai_nextopp_core_NativeCore_nativeCreate(
    env: JNIEnv,
    _cls: JClass,
    me: JString,
    gmax_hi: JInt,
    stable_min: JDouble,
) -> JLong {
    let me_str = unsafe { get_string(env, me) };
    let handle = Box::new(CoreHandle {
        engine: Engine::new(me_str, gmax_hi, stable_min),
        frame: Frame::new(),
    });
    Box::into_raw(handle) as JLong
}

#[no_mangle]
pub extern "C" fn Java_com_mcai_nextopp_core_NativeCore_nativeDestroy(
    _env: JNIEnv,
    _cls: JClass,
    handle: JLong,
) {
    if handle != 0 {
        unsafe {
            drop(Box::from_raw(handle as *mut CoreHandle));
        }
    }
}

#[no_mangle]
pub extern "C" fn Java_com_mcai_nextopp_core_NativeCore_nativeFeedRgba(
    env: JNIEnv,
    _cls: JClass,
    handle: JLong,
    buf: JObject,
    row_stride: JInt,
    pix_stride: JInt,
    src_w: JInt,
    src_h: JInt,
    t_sec: JInt,
) -> JString {
    if handle == 0 || buf.is_null() || src_w <= 0 || src_h <= 0 || row_stride <= 0 || pix_stride <= 0 {
        return unsafe { new_string(env, "{\"phase\":\"WAIT_LOBBY\",\"t\":0,\"round\":0,\"alive\":0,\"next\":[],\"events\":[]}") };
    }
    unsafe {
        let addr_fn: extern "C" fn(JNIEnv, JObject) -> *mut c_void =
            std::mem::transmute(jni_fn(env, IDX_GET_DIRECT_BUFFER_ADDRESS));
        let cap_fn: extern "C" fn(JNIEnv, JObject) -> JLong =
            std::mem::transmute(jni_fn(env, IDX_GET_DIRECT_BUFFER_CAPACITY));
        let ptr = addr_fn(env, buf) as *const u8;
        let cap = cap_fn(env, buf);
        if ptr.is_null() || cap <= 0 {
            return new_string(env, "{\"phase\":\"WAIT_LOBBY\",\"t\":0,\"round\":0,\"alive\":0,\"next\":[],\"events\":[]}");
        }
        let h = &mut *(handle as *mut CoreHandle);
        let data = slice::from_raw_parts(ptr, cap as usize);
        let json = h.engine.feed_rgba(
            &mut h.frame,
            data,
            row_stride as usize,
            pix_stride as usize,
            src_w as usize,
            src_h as usize,
            t_sec,
        );
        new_string(env, &json)
    }
}

#[no_mangle]
pub extern "C" fn Java_com_mcai_nextopp_core_NativeCore_nativeGlyph(
    env: JNIEnv,
    _cls: JClass,
    handle: JLong,
    name: JString,
) -> JFloatArray {
    if handle == 0 || name.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let nm = get_string(env, name);
        let h = &*(handle as *const CoreHandle);
        let g = match h.engine.glyph_of(&nm) {
            Some(v) => v,
            None => return std::ptr::null_mut(),
        };
        let new_fn: extern "C" fn(JNIEnv, JSize) -> JFloatArray =
            std::mem::transmute(jni_fn(env, IDX_NEW_FLOAT_ARRAY));
        let set_fn: extern "C" fn(JNIEnv, JFloatArray, JSize, JSize, *const f32) =
            std::mem::transmute(jni_fn(env, IDX_SET_FLOAT_ARRAY_REGION));
        let arr = new_fn(env, g.len() as JSize);
        if arr.is_null() {
            return std::ptr::null_mut();
        }
        set_fn(env, arr, 0, g.len() as JSize, g.as_ptr());
        arr
    }
}
