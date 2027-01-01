package com.synra.app;

import android.os.Bundle;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.content.Intent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import androidx.activity.OnBackPressedCallback;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import dev.gpui.mobile.GpuiInputActivity;

/** One surface for the entire Rust page. No device data crosses JNI. */
public final class MainActivity extends GpuiInputActivity implements SurfaceHolder.Callback {
    private native void attach();
    private native void surface(Surface surface, float density);
    private native void active(boolean active);
    private native boolean motion(int action, int id, float x, float y);
    private native void key(int key, int action, int modifiers);
    private int touchId = -1;
    private SurfaceView content;

    private View accessibilityHost;
    private FrameLayout frame;
    @Override public View gpuiA11yHost() { return accessibilityHost; }

    @Override protected void onDestroy() {
        if (accessibilityHost != null && accessibilityHost.getParent() == frame) {
            frame.removeView(accessibilityHost);
        }
        super.onDestroy();
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        new WorkspaceSession(this);
        if (state == null) Intents.receive(this, getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        Intents.receive(this, intent);
    }

    // GPUI consumes menu, modal and detail back presses before reaching the root.
    public void backgroundTask() {
        runOnUiThread(() -> {
            if (!isFinishing() && !isDestroyed()) moveTaskToBack(true);
        });
    }

    // The sibling AccessKit host exposes each GPUI control and its click action individually.
    @android.annotation.SuppressLint("ClickableViewAccessibility")
    void mount() {
        if (content != null) return;
        frame = new FrameLayout(this);
        content = new SurfaceView(this);
        content.getHolder().addCallback(this);
        content.setOnTouchListener((view, event) -> touch(event));
        frame.addView(content);
        accessibilityHost = ((SynraApplication) getApplication()).getAccessibilityHost();
        if (accessibilityHost.getParent() instanceof ViewGroup old) old.removeView(accessibilityHost);
        // Same bounds as the surface. All touch input falls through to GPUI.
        frame.addView(accessibilityHost);
        attach();
        setContentView(frame);
        if (getLifecycle().getCurrentState().isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) active(true);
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
    @Override protected void onResume() { super.onResume(); if (content != null) active(true); }
    @Override protected void onPause() { if (content != null) active(false); super.onPause(); }
}
