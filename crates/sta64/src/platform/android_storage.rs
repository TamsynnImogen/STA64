//! Reading a game folder in the device's shared storage (Android only): the "All files
//! access" permission on Android 11 and later, the storage read permission before that.
//! The calls go to the activity through JNI; the APK has no Java code of its own.

use jni::objects::{JObject, JValue};
use jni::{JNIEnv, JavaVM};

/// The first API level with "All files access" (`MANAGE_EXTERNAL_STORAGE`).
const ALL_FILES_API: i32 = 30;
const READ_STORAGE: &str = "android.permission.READ_EXTERNAL_STORAGE";

/// The device's main shared storage, where a copied game folder usually lives.
pub const SHARED_STORAGE: &str = "/storage/emulated/0";

/// Run `f` with the activity on this thread, or `None` when the JVM is unavailable.
fn with_activity<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
    let app = bevy::android::ANDROID_APP.get()?;
    // SAFETY: both pointers come from the running activity's glue and stay valid while it
    // runs; the activity is a global reference this code never deletes.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let mut env = vm.attach_current_thread().ok()?;
    let result = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    result.ok()
}

/// Whether the app may read folders anywhere in shared storage.
pub fn has_access() -> bool {
    with_activity(|env, activity| {
        if bevy::android::android_activity::AndroidApp::sdk_version() >= ALL_FILES_API {
            env.call_static_method("android/os/Environment", "isExternalStorageManager", "()Z", &[])?.z()
        } else {
            let name = env.new_string(READ_STORAGE)?;
            let state = env.call_method(activity, "checkSelfPermission", "(Ljava/lang/String;)I", &[JValue::Object(&name)])?.i()?;
            Ok(state == 0)
        }
    })
    .unwrap_or(false)
}

/// Ask for access: Android 11 and later open the system's "All files access" page for
/// this app (the player turns it on and comes back); earlier versions show the
/// permission prompt. The answer is read again with [`has_access`] when the app resumes.
pub fn request_access() -> bool {
    with_activity(|env, activity| {
        if bevy::android::android_activity::AndroidApp::sdk_version() >= ALL_FILES_API {
            let package = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            let prefix = JObject::from(env.new_string("package:")?);
            let text = env.call_method(&prefix, "concat", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&package)])?.l()?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&text)])?.l()?;
            let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&uri)])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
        } else {
            let name = env.new_string(READ_STORAGE)?;
            let names = env.new_object_array(1, "java/lang/String", &name)?;
            env.call_method(activity, "requestPermissions", "([Ljava/lang/String;I)V", &[JValue::Object(&names), JValue::Int(1)])?;
        }
        Ok(())
    })
    .is_some()
}
