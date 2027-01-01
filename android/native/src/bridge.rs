//! This module alone owns the JNI entry points for PilotActivity.
//! The VM supplies local references valid for the current call only.
#![allow(unsafe_code)]
use gpui_mobile::android::{host, jni as platform};
use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault, objects::JObject};
use ndk::native_window::NativeWindow;
use std::sync::Once;

// The pinned backend links NativeActivity glue even in host mode. Resolve
// its required Rust ABI symbol, but never start a second application loop.
#[unsafe(no_mangle)]
fn android_main(_: android_activity::AndroidApp) {
    log::error!("Synra requires MainActivity");
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_attach(mut env: EnvUnowned, activity: JObject) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        static LOG: Once = Once::new();
        LOG.call_once(|| {
            android_logger::init_once(
                android_logger::Config::default()
                    .with_tag("Synra")
                    .with_max_level(log::LevelFilter::Info),
            );
            platform::install_panic_hook();
        });
        if let Err(message) = platform::set_host_activity(env, &activity) {
            env.throw_new(
                jni::jni_str!("java/lang/IllegalStateException"),
                jni::strings::JNIString::from(message),
            )?;
            return Err(jni::errors::Error::JavaException);
        }
        let (owner, config) = super::OWNER
            .get()
            .and_then(|(weak, config)| Some((weak.upgrade()?, config.clone())))
            .ok_or(jni::errors::Error::NullPtr("Mobile host unavailable"))?;
        host::start(move |cx| {
            if let Some(service) = super::DIALOGS.get() {
                cx.set_global(service.clone());
            }
            if let Some(service) = super::TOUCH.get() {
                cx.set_global(service.clone());
            }
            if let Some(service) = super::CLIPBOARD.get() {
                cx.set_global(service.clone());
            }
            synra_app_ui::handoff::listen(
                cx,
                &super::REQUESTS
                    .get_or_init(synra_app_ui::handoff::channel)
                    .1,
            );
            super::pointer::listen(cx);
            cx.set_global(synra_app_ui::SingleWindow);
            cx.set_global(synra_app_ui::RootBack(background));
            synra_app_ui::open_hosted(cx, Default::default(), config, owner);
        });
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_surface(
    mut env: EnvUnowned,
    _: JObject,
    surface: JObject,
    density: f32,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        if surface.is_null() {
            host::surface_destroyed();
        } else {
            // SAFETY: surface is a live android.view.Surface from SurfaceHolder.
            // Both JNI references belong to this UI thread's current call.
            // The returned NativeWindow owns its acquired reference until drop.
            let window = unsafe {
                NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast())
            }
            .ok_or(jni::errors::Error::NullPtr("Android surface unavailable"))?;
            host::surface_created(window, density);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_active(
    mut env: EnvUnowned,
    _: JObject,
    active: u8,
) {
    env.with_env(|_| -> Result<(), jni::errors::Error> {
        if active != 0 {
            host::resumed()
        } else {
            host::paused()
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_key(
    mut env: EnvUnowned,
    _: JObject,
    code: i32,
    action: i32,
    meta: i32,
) {
    env.with_env(|_| -> Result<(), jni::errors::Error> {
        host::key(code, action, meta);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_synra_app_MainActivity_motion(
    mut env: EnvUnowned,
    _: JObject,
    action: i32,
    id: i32,
    x: f32,
    y: f32,
) -> u8 {
    env.with_env(|_| -> Result<u8, jni::errors::Error> {
        let pointer = host::Pointer { id, x, y };
        Ok(host::motion_event(action as u32, 0, &[pointer]).into())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn background() {
    let result = platform::with_env(|env| {
        let activity = platform::activity(env)?;
        env.call_method(
            &activity,
            jni::jni_str!("backgroundTask"),
            jni::jni_sig!("()V"),
            &[],
        )
        .map(|_| ())
        .map_err(|err| err.to_string())
    });
    if result.is_err() {
        log::warn!("Could not return to the Android launcher");
    }
}
