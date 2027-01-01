package com.synra.pilot;

import android.os.Bundle;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.widget.FrameLayout;
import androidx.activity.OnBackPressedCallback;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import dev.gpui.mobile.GpuiInputActivity;

/** One surface for the entire Rust page. No device data crosses JNI. */
public final class PilotActivity extends GpuiInputActivity implements SurfaceHolder.Callback {
    private native void attach();
    private native void surface(Surface surface, float density);
    private native void active(boolean active);
    private native boolean motion(int action, int id, float x, float y);
    private native void key(int key, int action, int modifiers);
    private int touchId = -1;
    private SurfaceView content;

    // AccessKit and GPUI both use this surface's local coordinates. Applying
    // the NativeActivity decor offset again would tap a row above the target.
    @Override public SurfaceView gpuiA11yHost() { return content; }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        attach();
        FrameLayout frame = new FrameLayout(this);
        content = new SurfaceView(this);
        content.getHolder().addCallback(this);
        content.setOnTouchListener((view, event) -> touch(event));
        frame.addView(content);
        setContentView(frame);
        WindowCompat.getInsetsController(getWindow(), frame).setAppearanceLightStatusBars(true);
        ViewCompat.setOnApplyWindowInsetsListener(frame, (v, insets) -> {
            Insets safe = insets.getInsets(WindowInsetsCompat.Type.systemBars()
                    | WindowInsetsCompat.Type.displayCutout() | WindowInsetsCompat.Type.ime());
            v.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return insets;
        });
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override public void handleOnBackPressed() {
                key(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_DOWN, 0);
                key(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, 0);
            }
        });
    }

    // Single-finger controls only. Cancel a tap when a second finger lands.
    private boolean touch(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) touchId = event.getPointerId(0);
        if (touchId < 0) return true;
        int i = event.findPointerIndex(touchId);
        if (action == MotionEvent.ACTION_POINTER_DOWN || i < 0) action = MotionEvent.ACTION_CANCEL;
        boolean handled = motion(action, touchId, event.getX(Math.max(0, i)), event.getY(Math.max(0, i)));
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) touchId = -1;
        return handled;
    }

    @Override public boolean onKeyDown(int code, KeyEvent event) {
        if (event.isSystem()) return super.onKeyDown(code, event);
        key(code, KeyEvent.ACTION_DOWN, event.getMetaState());
        return true;
    }

    @Override public boolean onKeyUp(int code, KeyEvent event) {
        if (event.isSystem()) return super.onKeyUp(code, event);
        key(code, KeyEvent.ACTION_UP, event.getMetaState());
        return true;
    }

    @Override public void surfaceCreated(SurfaceHolder holder) {
        surface(holder.getSurface(), getResources().getDisplayMetrics().density);
    }
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        surfaceCreated(holder);
    }
    @Override public void surfaceDestroyed(SurfaceHolder holder) { surface(null, 1); }
    @Override protected void onResume() { super.onResume(); active(true); }
    @Override protected void onPause() { active(false); super.onPause(); }
}
