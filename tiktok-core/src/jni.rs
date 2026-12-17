//! JNI 1.6 calls shared by the native hooks. Each hook receives a thread-local
//! environment and valid local references from ART. Nothing local escapes it.
//! All call sites use constant JVM descriptors matching the supplied jvalues.
use jni_sys::{jmethodID, JNIEnv};
pub(crate) use jni_sys::{jobject as Obj, jvalue as Arg};
pub(crate) use std::ffi::CStr;
use std::ptr::null_mut;

#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct Env(*mut JNIEnv);

pub(crate) fn obj(l: Obj) -> Arg {
    Arg { l }
}
pub(crate) fn int(i: i32) -> Arg {
    Arg { i }
}
pub(crate) fn boolean(z: bool) -> Arg {
    Arg { z }
}

// Android can change or omit a method. Clear lookup failures at the native
// boundary and let the caller fall back to the original TikTok value.
macro_rules! jni {
    ($env:expr,$method:ident $(,$arg:expr)*) => {{
        let raw = $env.0;
        unsafe { ((**raw).v1_6.$method)(raw $(,$arg)*) }
    }};
}

macro_rules! instance_call {
    ($name:ident, $method:ident, $result:ty) => {
        pub fn $name(
            self,
            receiver: Obj,
            name: &CStr,
            sig: &CStr,
            args: &[Arg],
        ) -> Option<$result> {
            let method = self.lookup(receiver, name, sig)?;
            let value = jni!(self, $method, receiver, method, args.as_ptr());
            self.checked(value)
        }
    };
}

impl Env {
    fn checked<T>(self, value: T) -> Option<T> {
        if jni!(self, ExceptionCheck) {
            jni!(self, ExceptionClear);
            None
        } else {
            Some(value)
        }
    }

    fn reference<T>(self, value: *mut T) -> Option<*mut T> {
        self.checked(value).filter(|r| !r.is_null())
    }

    pub fn global(self, local: Obj) -> Option<Obj> {
        self.reference(jni!(self, NewGlobalRef, local))
    }

    pub fn drop_global(self, global: Obj) {
        jni!(self, DeleteGlobalRef, global)
    }

    pub fn frame(self, work: impl FnOnce() -> Option<()>) -> Option<()> {
        let result = jni!(self, PushLocalFrame, 32);
        if self.checked(result)? != 0 {
            return None;
        }
        let result = work();
        jni!(self, PopLocalFrame, null_mut());
        result
    }

    pub fn class(self, name: &CStr) -> Option<Obj> {
        self.reference(jni!(self, FindClass, name.as_ptr()))
    }

    pub fn instance_of(self, object: Obj, class: Obj) -> bool {
        !object.is_null() && jni!(self, IsInstanceOf, object, class)
    }

    fn class_of(self, object: Obj) -> Option<Obj> {
        if object.is_null() {
            return None;
        }
        self.reference(jni!(self, GetObjectClass, object))
    }

    fn lookup(self, object: Obj, name: &CStr, sig: &CStr) -> Option<jmethodID> {
        let class = self.class_of(object)?;
        let method = jni!(self, GetMethodID, class, name.as_ptr(), sig.as_ptr());
        jni!(self, DeleteLocalRef, class);
        self.reference(method)
    }

    pub fn field(self, object: Obj, name: &CStr, sig: &CStr) -> Option<Obj> {
        let class = self.class_of(object)?;
        let id = self.reference(jni!(self, GetFieldID, class, name.as_ptr(), sig.as_ptr()))?;
        self.reference(jni!(self, GetObjectField, object, id))
    }

    pub fn density(self, context: Obj) -> Option<f32> {
        let res = self.call(
            context,
            c"getResources",
            c"()Landroid/content/res/Resources;",
            &[],
        )?;
        let metrics = self.call(
            res,
            c"getDisplayMetrics",
            c"()Landroid/util/DisplayMetrics;",
            &[],
        )?;
        let class = self.class_of(metrics)?;
        let id = self.reference(jni!(
            self,
            GetFieldID,
            class,
            c"density".as_ptr(),
            c"F".as_ptr()
        ))?;
        self.checked(jni!(self, GetFloatField, metrics, id))
    }

    pub fn construct(self, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<Obj> {
        let class = self.class(name)?;
        let constructor = self.reference(jni!(
            self,
            GetMethodID,
            class,
            c"<init>".as_ptr(),
            sig.as_ptr()
        ))?;
        self.reference(jni!(self, NewObjectA, class, constructor, args.as_ptr()))
    }

    instance_call!(void, CallVoidMethodA, ());
    instance_call!(bool, CallBooleanMethodA, bool);
    instance_call!(int, CallIntMethodA, i32);
    instance_call!(long, CallLongMethodA, i64);
    instance_call!(float, CallFloatMethodA, f32);
    instance_call!(nullable, CallObjectMethodA, Obj);

    pub fn static_bool(self, owner: &CStr, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<bool> {
        let class = self.class(owner)?;
        let method = self.reference(jni!(
            self,
            GetStaticMethodID,
            class,
            name.as_ptr(),
            sig.as_ptr()
        ))?;
        self.checked(jni!(
            self,
            CallStaticBooleanMethodA,
            class,
            method,
            args.as_ptr()
        ))
    }

    pub fn call(self, receiver: Obj, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<Obj> {
        self.nullable(receiver, name, sig, args)
            .filter(|o| !o.is_null())
    }

    pub fn log(self, msg: &str) -> Option<()> {
        let class = self.class(c"android/util/Log")?;
        let method = self.reference(jni!(
            self,
            GetStaticMethodID,
            class,
            c"d".as_ptr(),
            c"(Ljava/lang/String;Ljava/lang/String;)I".as_ptr()
        ))?;
        let args = [self.string("TikTokRust")?, self.string(msg)?];
        jni!(self, CallStaticIntMethodA, class, method, args.as_ptr());
        self.checked(())
    }

    pub fn text(self, s: &str) -> Option<Obj> {
        let utf16: Vec<u16> = s.encode_utf16().collect();
        let len = i32::try_from(utf16.len()).ok()?;
        self.reference(jni!(self, NewString, utf16.as_ptr(), len))
    }

    pub fn string(self, s: &str) -> Option<Arg> {
        self.text(s).map(obj)
    }

    pub fn read(self, s: Obj) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let len = self.checked(jni!(self, GetStringLength, s))?;
        let mut buf = vec![0u16; len as usize];
        jni!(self, GetStringRegion, s, 0, len, buf.as_mut_ptr());
        self.checked(())?;
        String::from_utf16(&buf).ok()
    }
}
