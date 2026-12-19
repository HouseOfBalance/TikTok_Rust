//! JNI 1.6 calls shared by the native hooks. Each hook receives a thread-local
//! environment and valid local references from ART. Nothing local escapes it.
//! All call sites use constant JVM descriptors matching the supplied jvalues.
use jni_sys::JNIEnv;
pub(crate) use jni_sys::{
    jfieldID as FieldId, jmethodID as MethodId, jobject as Obj, jvalue as Arg,
};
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
pub(crate) fn long(j: i64) -> Arg {
    Arg { j }
}
pub(crate) fn float(f: f32) -> Arg {
    Arg { f }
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

    pub fn drop_local(self, local: Obj) {
        if !local.is_null() {
            jni!(self, DeleteLocalRef, local);
        }
    }

    pub fn frame(self, capacity: i32, work: impl FnOnce() -> Option<()>) -> Option<()> {
        let result = jni!(self, PushLocalFrame, capacity);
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

    pub fn same_object(self, a: Obj, b: Obj) -> bool {
        jni!(self, IsSameObject, a, b)
    }

    pub fn class_of(self, object: Obj) -> Option<Obj> {
        if object.is_null() {
            return None;
        }
        self.reference(jni!(self, GetObjectClass, object))
    }

    pub fn method_id(self, class: Obj, name: &CStr, sig: &CStr) -> Option<MethodId> {
        self.reference(jni!(self, GetMethodID, class, name.as_ptr(), sig.as_ptr()))
    }

    pub fn static_method_id(self, class: Obj, name: &CStr, sig: &CStr) -> Option<MethodId> {
        self.reference(jni!(
            self,
            GetStaticMethodID,
            class,
            name.as_ptr(),
            sig.as_ptr()
        ))
    }

    pub fn field_id(self, class: Obj, name: &CStr, sig: &CStr) -> Option<FieldId> {
        self.reference(jni!(self, GetFieldID, class, name.as_ptr(), sig.as_ptr()))
    }

    pub fn get_obj_field(self, object: Obj, id: FieldId) -> Option<Obj> {
        self.reference(jni!(self, GetObjectField, object, id))
    }

    pub fn call_void_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<()> {
        jni!(self, CallVoidMethodA, receiver, id, args.as_ptr());
        self.checked(())
    }

    pub fn call_bool_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<bool> {
        let value = jni!(self, CallBooleanMethodA, receiver, id, args.as_ptr());
        self.checked(value)
    }

    pub fn call_int_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<i32> {
        let value = jni!(self, CallIntMethodA, receiver, id, args.as_ptr());
        self.checked(value)
    }

    pub fn call_long_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<i64> {
        let value = jni!(self, CallLongMethodA, receiver, id, args.as_ptr());
        self.checked(value)
    }

    pub fn call_nullable_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<Obj> {
        let value = jni!(self, CallObjectMethodA, receiver, id, args.as_ptr());
        self.checked(value)
    }

    pub fn call_obj_id(self, receiver: Obj, id: MethodId, args: &[Arg]) -> Option<Obj> {
        self.call_nullable_id(receiver, id, args)
            .filter(|o| !o.is_null())
    }

    pub fn call_static_bool_id(self, class: Obj, id: MethodId, args: &[Arg]) -> Option<bool> {
        let value = jni!(self, CallStaticBooleanMethodA, class, id, args.as_ptr());
        self.checked(value)
    }

    pub fn call_static_long_id(self, class: Obj, id: MethodId, args: &[Arg]) -> Option<i64> {
        let value = jni!(self, CallStaticLongMethodA, class, id, args.as_ptr());
        self.checked(value)
    }

    pub fn static_obj(self, owner: &CStr, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<Obj> {
        let class = self.class(owner)?;
        let method = match self.static_method_id(class, name, sig) {
            Some(m) => m,
            None => {
                self.drop_local(class);
                return None;
            }
        };
        let value = jni!(self, CallStaticObjectMethodA, class, method, args.as_ptr());
        self.drop_local(class);
        self.reference(value)
    }

    fn lookup(self, object: Obj, name: &CStr, sig: &CStr) -> Option<MethodId> {
        let class = self.class_of(object)?;
        let method = jni!(self, GetMethodID, class, name.as_ptr(), sig.as_ptr());
        jni!(self, DeleteLocalRef, class);
        self.reference(method)
    }

    pub fn field(self, object: Obj, name: &CStr, sig: &CStr) -> Option<Obj> {
        let class = self.class_of(object)?;
        let id = jni!(self, GetFieldID, class, name.as_ptr(), sig.as_ptr());
        jni!(self, DeleteLocalRef, class);
        let id = self.reference(id)?;
        self.reference(jni!(self, GetObjectField, object, id))
    }

    pub fn int_field(self, object: Obj, name: &CStr) -> Option<i32> {
        let class = self.class_of(object)?;
        let id = jni!(self, GetFieldID, class, name.as_ptr(), c"I".as_ptr());
        jni!(self, DeleteLocalRef, class);
        let id = self.reference(id)?;
        self.checked(jni!(self, GetIntField, object, id))
    }

    pub fn set_int_field(self, object: Obj, name: &CStr, value: i32) -> Option<()> {
        let class = self.class_of(object)?;
        let id = jni!(self, GetFieldID, class, name.as_ptr(), c"I".as_ptr());
        jni!(self, DeleteLocalRef, class);
        let id = self.reference(id)?;
        jni!(self, SetIntField, object, id, value);
        self.checked(())
    }

    pub fn set_obj_field(self, object: Obj, name: &CStr, sig: &CStr, value: Obj) -> Option<()> {
        let class = self.class_of(object)?;
        let id = jni!(self, GetFieldID, class, name.as_ptr(), sig.as_ptr());
        jni!(self, DeleteLocalRef, class);
        let id = self.reference(id)?;
        jni!(self, SetObjectField, object, id, value);
        self.checked(())
    }

    pub fn static_field(self, owner: &CStr, name: &CStr, sig: &CStr) -> Option<Obj> {
        let class = self.class(owner)?;
        let id = match self.reference(jni!(
            self,
            GetStaticFieldID,
            class,
            name.as_ptr(),
            sig.as_ptr()
        )) {
            Some(id) => id,
            None => {
                self.drop_local(class);
                return None;
            }
        };
        let val = self.reference(jni!(self, GetStaticObjectField, class, id));
        self.drop_local(class);
        val
    }

    pub fn int_array(self, values: &[i32]) -> Option<Obj> {
        let len = i32::try_from(values.len()).ok()?;
        let arr = self.reference(jni!(self, NewIntArray, len))?;
        jni!(self, SetIntArrayRegion, arr, 0, len, values.as_ptr());
        if self.checked(()).is_none() {
            self.drop_local(arr);
            return None;
        }
        Some(arr)
    }

    pub fn read_int_array(self, arr: Obj, out: &mut [i32]) -> bool {
        let Ok(len) = i32::try_from(out.len()) else {
            return false;
        };
        jni!(self, GetIntArrayRegion, arr, 0, len, out.as_mut_ptr());
        self.checked(()).is_some()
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
        let id = jni!(self, GetFieldID, class, c"density".as_ptr(), c"F".as_ptr());
        jni!(self, DeleteLocalRef, class);
        let id = self.reference(id)?;
        self.checked(jni!(self, GetFloatField, metrics, id))
    }

    pub fn construct(self, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<Obj> {
        let class = self.class(name)?;
        let constructor = jni!(self, GetMethodID, class, c"<init>".as_ptr(), sig.as_ptr());
        let constructor = match self.reference(constructor) {
            Some(c) => c,
            None => {
                jni!(self, DeleteLocalRef, class);
                return None;
            }
        };
        let obj = self.reference(jni!(self, NewObjectA, class, constructor, args.as_ptr()));
        jni!(self, DeleteLocalRef, class);
        obj
    }

    pub fn read_stream(self, stream: Obj, max: usize) -> Option<String> {
        let arr = self.reference(jni!(self, NewByteArray, max as i32))?;
        let n = self.int(stream, c"read", c"([B)I", &[obj(arr)])?;
        if n <= 0 {
            jni!(self, DeleteLocalRef, arr);
            return Some(String::new());
        }
        let len = (n as usize).min(max);
        let mut buf = vec![0i8; len];
        jni!(
            self,
            GetByteArrayRegion,
            arr,
            0,
            len as i32,
            buf.as_mut_ptr()
        );
        jni!(self, DeleteLocalRef, arr);
        self.checked(())?;
        let bytes: Vec<u8> = buf.into_iter().map(|b| b as u8).collect();
        String::from_utf8(bytes).ok()
    }

    instance_call!(void, CallVoidMethodA, ());
    instance_call!(bool, CallBooleanMethodA, bool);
    instance_call!(int, CallIntMethodA, i32);
    instance_call!(float, CallFloatMethodA, f32);
    instance_call!(nullable, CallObjectMethodA, Obj);

    pub fn call(self, receiver: Obj, name: &CStr, sig: &CStr, args: &[Arg]) -> Option<Obj> {
        self.nullable(receiver, name, sig, args)
            .filter(|o| !o.is_null())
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
